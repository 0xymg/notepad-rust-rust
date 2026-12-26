//! Search and replacement share the same traversal, filters and decoder.
//! A replacement plan owns the exact bytes approved for each file.
use super::*;
use std::collections::HashSet;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;

use crate::document::{PAGED_THRESHOLD, Source};
use crate::encoding::Encoding;

const BUFFERED_REPLACE: u64 = 32 * 1024 * 1024;
const MAX_FILES: usize = 500;
const PLAN_BYTES: usize = 64 * 1024 * 1024;
const MAX_PATCHES: usize = 250_000;
fn check_budget(files: usize, bytes: usize, patches: usize) -> std::result::Result<(), String> {
    if files > MAX_FILES {
        return Err("Over 500 changed files. Narrow your search.".into());
    }
    if bytes > PLAN_BYTES {
        return Err("Over 64 MiB of planned output. Narrow your search.".into());
    }
    if patches > MAX_PATCHES {
        return Err("Over 250,000 streamed edits. Narrow your search.".into());
    }
    Ok(())
}
const MAX_ENTRIES: usize = 50_000;
pub(super) const DEFAULT_ROWS: usize = 500;
const MAX_ROWS: usize = 5000;

pub struct FileScope {
    pub paths: Vec<PathBuf>,
    pub filters: String,
    pub recursive: bool,
    pub hidden: bool,
    pub fallback: Option<Encoding>,
}

#[derive(Default, Debug, Clone, Copy, serde::Serialize)]
pub struct ScanSkips {
    pub unreadable: usize,
    pub unsupported: usize,
    pub unbounded: usize,
    pub paged_failed: usize,
}

impl ScanSkips {
    pub fn summary(self) -> String {
        let mut reasons = Vec::new();
        for (n, reason) in [
            (self.unreadable, "unreadable or changed"),
            (self.unsupported, "binary or unsupported encoding"),
            (
                self.unbounded,
                "need a bounded pattern or shorter lines (64 MiB search fallback)",
            ),
            (
                self.paged_failed,
                "unreadable or invalid text in large files",
            ),
        ] {
            if n > 0 {
                reasons.push(format!("{n} {reason}"));
            }
        }
        if reasons.is_empty() {
            String::new()
        } else {
            format!(" · skipped {}", reasons.join(", "))
        }
    }
}

struct Document {
    path: PathBuf,
    text: String,
    encoding: String,
    encoding_hint: Option<Encoding>,
    meta: fs::Metadata,
}

fn read_document(
    path: PathBuf,
    meta: fs::Metadata,
    skipped: &mut ScanSkips,
    fallback: Option<Encoding>,
) -> Option<Document> {
    let read = || -> std::io::Result<Vec<u8>> {
        let file = fs::File::open(&path)?;
        let mut bytes = Vec::with_capacity(meta.len() as usize);
        if files::version(&file.metadata()?) == files::version(&meta) {
            (&file).take(meta.len() + 1).read_to_end(&mut bytes)?;
            if bytes.len() as u64 == meta.len()
                && files::version(&file.metadata()?) == files::version(&meta)
            {
                return Ok(bytes);
            }
        }
        Err(std::io::Error::other("File changed"))
    };
    let Ok(bytes) = read() else {
        skipped.unreadable += 1;
        return None;
    };
    let mut encoding_hint = None;
    let (text, encoding) = match files::decode(&bytes, "") {
        Ok(decoded) => decoded,
        Err(_) => {
            // Never reinterpret a malformed BOM file, binary NULs or paged data.
            let decoded = fallback
                .filter(|e| matches!(e, Encoding::Turkish | Encoding::Western))
                .filter(|_| {
                    files::detect(&bytes, "").1 == 0
                        && meta.len() < PAGED_THRESHOLD
                        && !bytes
                            .split(|b| matches!(b, b'\r' | b'\n'))
                            .any(|l| l.len() >= files::LONG_LINE)
                })
                .and_then(|e| {
                    let decoded = files::decode(&bytes, e.label()).ok()?;
                    if files::encode(&decoded.0, e.label()).ok()? != bytes {
                        return None;
                    }
                    encoding_hint = Some(e);
                    Some(decoded)
                });
            let Some(decoded) = decoded else {
                skipped.unsupported += 1;
                return None;
            };
            decoded
        }
    };
    Some(Document {
        path,
        encoding_hint,
        text,
        encoding,
        meta,
    })
}

fn ignores(dir: &Path) -> Vec<globset::GlobMatcher> {
    let path = dir.join(".gitignore");
    fs::symlink_metadata(&path)
        .ok()
        .filter(|m| m.is_file() && m.len() < 65536)
        .and_then(|_| fs::read_to_string(path).ok())
        .unwrap_or_default()
        .lines()
        .take(500)
        .filter(|s| !s.starts_with(['!', '#']) && !s.is_empty())
        .filter_map(|s| Glob::new(s.trim_matches('/')).ok())
        .map(|g| g.compile_matcher())
        .collect()
}

impl FileScope {
    // Return true on a bounded or deliberately stopped scan.
    fn visit(
        &self,
        cancelled: &impl Fn() -> bool,
        skipped: &mut ScanSkips,
        mut visit: impl FnMut(PathBuf, fs::Metadata, &mut ScanSkips) -> Result<bool>,
    ) -> Result<bool> {
        if self.paths.is_empty() {
            return Err("Select a project panel or directory".into());
        }
        if self.filters.len() > 4096 || self.filters.split(';').count() > 64 {
            return Err("Use up to 64 filters and 4096 bytes".into());
        }
        let patterns = self
            .filters
            .split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| Glob::new(if s == "*.*" { "*" } else { s }).map(|g| g.compile_matcher()))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let mut pending = Vec::new();
        let mut seen = HashSet::new();
        let mut entries = 0;
        if self.paths.len() > MAX_ENTRIES {
            return Ok(true);
        }
        for root in &self.paths {
            if cancelled() {
                return Err("Cancelled".into());
            }
            let meta = fs::symlink_metadata(root)?;
            if !(meta.is_dir() || meta.is_file()) {
                return Err("Choose a regular file or directory".into());
            }
            pending.push(root.clone());
        }
        while let Some(path) = pending.pop() {
            if cancelled() {
                return Err("Cancelled".into());
            }
            let Ok(meta) = fs::symlink_metadata(&path) else {
                skipped.unreadable += 1;
                continue;
            };
            let identity = (meta.dev(), meta.ino());
            if meta.is_dir() {
                if !seen.insert(identity) {
                    continue;
                }
                let ignore = ignores(&path);
                for entry in fs::read_dir(&path)? {
                    if cancelled() {
                        return Err("Cancelled".into());
                    }
                    entries += 1;
                    if entries > MAX_ENTRIES {
                        return Ok(true);
                    }
                    let entry = entry?;
                    let name = entry.file_name();
                    let Some(name) = name.to_str() else { continue };
                    if matches!(
                        name,
                        ".git" | ".hg" | ".svn" | "target" | "node_modules" | "build" | "dist"
                    ) || ignore.iter().any(|g| g.is_match(name))
                    {
                        continue;
                    }
                    let Ok(kind) = entry.file_type() else {
                        skipped.unreadable += 1;
                        continue;
                    };
                    if kind.is_dir() {
                        if !self.recursive {
                            continue;
                        }
                        if name.starts_with('.') && !self.hidden {
                            continue;
                        }
                    } else if !kind.is_file() || name.starts_with('.') {
                        continue;
                    }
                    pending.push(entry.path());
                }
                continue;
            }
            if !meta.is_file() {
                continue;
            }
            let Some(name) = path.file_name() else {
                continue;
            };
            if !patterns.is_empty() && !patterns.iter().any(|g| g.is_match(name)) {
                continue;
            }
            if !seen.insert(identity) {
                continue;
            }
            if visit(path, meta, skipped)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(super) fn search(
        &self,
        query: &Query,
        limit: usize,
        cancelled: impl Fn() -> bool,
    ) -> Result<FileResults> {
        self.search_buffers(query, limit, cancelled, |_| None::<&str>)
    }

    fn search_buffers<'a, T: Text + ?Sized + 'a>(
        &self,
        query: &Query,
        limit: usize,
        cancelled: impl Fn() -> bool,
        mut buffer: impl FnMut(&Path) -> Option<&'a T>,
    ) -> Result<FileResults> {
        if !(1..=MAX_ROWS).contains(&limit) {
            return Err(format!("Use a result limit of 1–{MAX_ROWS}").into());
        }
        let mut rows = Vec::new();
        let mut skipped = ScanSkips::default();
        let mut width = None;
        let limited = self.visit(&cancelled, &mut skipped, |path, meta, skipped| {
            // Only substitute a buffer after traversal, filters and identity checks.
            // No stamp denotes an editor hit. Even zero hits must shadow the disk copy.
            if let Some(text) = buffer(&path) {
                let hits = query.try_hits(text, 0..text.size(), limit - rows.len(), &cancelled)?;
                rows.extend(hits.into_iter().map(|hit| (path.clone(), hit)));
                return Ok(rows.len() == limit);
            }
            let stamp = files::version(&meta);
            if meta.len() >= PAGED_THRESHOLD {
                let width = *width.get_or_insert_with(|| query.paged_width());
                let hits = Source::open_editor(&path)
                    .map_err(paged::ScanError::File)
                    .and_then(|(source, _)| {
                        if source.stamp() != stamp {
                            return Err("File changed".into());
                        }
                        query.scan_pages(&source, limit - rows.len(), width, &cancelled)
                    });
                match hits {
                    Ok(hits) => rows.extend(hits.into_iter().map(|hit| (path.clone(), hit))),
                    Err(_) if cancelled() => return Err("Cancelled".into()),
                    Err(paged::ScanError::NeedsStream) => skipped.unbounded += 1,
                    Err(paged::ScanError::Pattern(e)) => return Err(e.into()),
                    Err(paged::ScanError::File(_)) => skipped.paged_failed += 1,
                }
                return Ok(rows.len() == limit);
            }
            let Some(doc) = read_document(path, meta, skipped, self.fallback) else {
                return Ok(false);
            };
            // A very long line also selects the paged viewer. Its byte offsets
            // include the BOM, unlike offsets into a decoded editor buffer.
            let utf16 = files::Utf16::for_encoding(&doc.encoding).is_some();
            let disk_width = |text: &str| {
                if utf16 {
                    text.encode_utf16().count() * 2
                } else {
                    text.len()
                }
            };
            let bom = if utf16 {
                2
            } else if doc.encoding == "UTF-8 BOM" {
                3
            } else {
                0
            };
            let paged = doc.encoding_hint.is_none()
                && doc.text.split(['\r', '\n']).enumerate().any(|(i, line)| {
                    disk_width(line) + if i == 0 { bom } else { 0 } >= files::LONG_LINE
                });
            let mut disk = bom;
            let mut text_end = 0;
            let mut line = 1;
            let mut offset = 0;
            for m in checked(query.regex.find_iter(&doc.text), &cancelled) {
                let m = m?;
                line += memchr::memchr_iter(b'\n', &doc.text.as_bytes()[offset..m.start]).count();
                offset = m.start;
                let left = doc.text[..offset]
                    .chars()
                    .rev()
                    .take(45)
                    .take_while(|&c| c != '\n')
                    .map(char::len_utf8)
                    .sum::<usize>();
                let start = offset - left;
                let preview = doc.text[start..]
                    .chars()
                    .take_while(|c| *c != '\n')
                    .take(140)
                    .collect::<String>();
                let range = if paged {
                    let start = disk + disk_width(&doc.text[text_end..m.start]);
                    disk = start + disk_width(&doc.text[m.start..m.end]);
                    text_end = m.end;
                    start..disk
                } else {
                    m.start..m.end
                };
                rows.push((
                    doc.path.clone(),
                    Hit {
                        range,
                        line,
                        preview: preview.trim().to_owned(),
                        stamp: Some(stamp.clone()),
                        disk_offsets: paged,
                        encoding_hint: doc.encoding_hint,
                    },
                ));
                if rows.len() == limit {
                    return Ok(true);
                }
            }
            Ok(false)
        })?;
        Ok(FileResults {
            rows,
            limited,
            skipped,
        })
    }
}

enum Output {
    Full(Vec<u8>),
    Patches(Vec<files::Patch>),
}
struct Change {
    path: PathBuf,
    stamp: String,
    output: Output,
    matches: usize,
}

#[derive(Default)]
pub struct ReplacementPlan {
    changes: Vec<Change>,
    pub skipped: usize,
    pub scan_skips: ScanSkips,
}

impl ReplacementPlan {
    pub fn paths(&self) -> impl ExactSizeIterator<Item = &Path> {
        self.changes.iter().map(|change| change.path.as_path())
    }
    pub fn matches(&self) -> usize {
        self.changes.iter().map(|change| change.matches).sum()
    }
    // Preflight the entire plan, then check again during each atomic save.
    pub fn apply(self) -> std::result::Result<(), String> {
        for c in &self.changes {
            if fs::symlink_metadata(&c.path)
                .ok()
                .is_none_or(|m| files::version(&m) != c.stamp)
            {
                return Err(format!(
                    "Nothing written. File changed: {}",
                    c.path.display()
                ));
            }
        }
        for (i, c) in self.changes.into_iter().enumerate() {
            match c.output {
                Output::Full(bytes) => files::save(&c.path, &c.stamp, &bytes),
                Output::Patches(edits) => files::save_patches(&c.path, &c.stamp, &edits),
            }
            .map_err(|e| format!("{i} files saved. Stopped at {}: {e}", c.path.display()))?;
        }
        Ok(())
    }
}

impl Query {
    pub fn search_in(
        &self,
        scope: &FileScope,
        cancelled: impl Fn() -> bool,
    ) -> std::result::Result<FileResults, String> {
        self.search_in_with_limit(scope, DEFAULT_ROWS, cancelled)
    }

    pub fn search_in_with_limit(
        &self,
        scope: &FileScope,
        limit: usize,
        cancelled: impl Fn() -> bool,
    ) -> std::result::Result<FileResults, String> {
        scope
            .search(self, limit, cancelled)
            .map_err(|e| e.to_string())
    }

    /// Optional in-memory snapshots are read-only and never enter a disk write plan.
    pub fn search_in_with_buffers<'a, T: Text + ?Sized + 'a>(
        &self,
        scope: &FileScope,
        limit: usize,
        cancelled: impl Fn() -> bool,
        buffer: impl FnMut(&Path) -> Option<&'a T>,
    ) -> std::result::Result<FileResults, String> {
        scope
            .search_buffers(self, limit, cancelled, buffer)
            .map_err(|e| e.to_string())
    }

    pub fn plan_replacement(
        &self,
        scope: &FileScope,
        replacement: &str,
        open: &[PathBuf],
        cancelled: impl Fn() -> bool,
    ) -> std::result::Result<ReplacementPlan, String> {
        if replacement.len() > 65536 {
            return Err("Replacement too long".into());
        }
        let template = self.template(replacement)?;
        let mut width = None;
        let mut patches_total = 0;
        let protected = open
            .iter()
            .filter_map(|p| fs::metadata(p).ok())
            .map(|m| (m.dev(), m.ino()))
            .collect::<HashSet<_>>();
        let mut plan = ReplacementPlan::default();
        let mut bytes_total = 0;
        let limited = scope
            .visit(&cancelled, &mut plan.scan_skips, |path, meta, skipped| {
                if meta.len() > BUFFERED_REPLACE {
                    let stamp = files::version(&meta);
                    let locked = open.contains(&path)
                        || protected.contains(&(meta.dev(), meta.ino()))
                        || !files::safe(&meta);
                    let Ok((source, _)) = Source::open_editor(&path) else {
                        skipped.paged_failed += 1;
                        return Ok(false);
                    };
                    if source.stamp() != stamp {
                        return Err("File changed during preview".into());
                    }
                    let mut edits = vec![];
                    let mut expanded = String::new();
                    let mut expansion = 0;
                    let mut stored = 0;
                    let mut count = 0;
                    let result = self.stream_matches(
                        &source,
                        *width.get_or_insert_with(|| self.paged_width()),
                        &cancelled,
                        |text, range, disk, _| {
                            count += 1;
                            if locked {
                                return Ok(true);
                            }
                            if count > 50_000 {
                                return Err("Over 50,000 matches. Narrow your search.".into());
                            }
                            let cap = self
                                .regex
                                .captures_at(text, range.start)?
                                .filter(|c| c.range() == range)
                                .ok_or("Inconsistent streamed match")?;
                            expanded.clear();
                            template.expand(&cap, &mut expanded)?;
                            expansion += expanded.len();
                            if expansion > syntax::MAX_OUTPUT {
                                return Err("Replacement expansion exceeds 16 MiB".into());
                            }
                            if text[range] != expanded {
                                let bytes = files::fragment(&expanded, source.encoding())
                                    .map_err(|e| e.to_string())?;
                                stored += bytes.len();
                                check_budget(
                                    plan.changes.len() + 1,
                                    bytes_total + stored,
                                    patches_total + edits.len() + 1,
                                )?;
                                edits.push(files::Patch {
                                    range: disk.start as u64..disk.end as u64,
                                    bytes,
                                });
                            }
                            Ok(false)
                        },
                    );
                    match result {
                        Err(_) if cancelled() => return Err("Cancelled".into()),
                        Err(paged::ScanError::Pattern(e)) => return Err(e.into()),
                        Err(paged::ScanError::NeedsStream) => skipped.unbounded += 1,
                        Err(paged::ScanError::File(_)) => skipped.paged_failed += 1,
                        Ok(()) if locked && count > 0 => plan.skipped += 1,
                        Ok(()) if !edits.is_empty() => {
                            bytes_total += stored;
                            patches_total += edits.len();
                            plan.changes.push(Change {
                                path,
                                stamp,
                                matches: edits.len(),
                                output: Output::Patches(edits),
                            });
                        }
                        Ok(()) => {}
                    }
                    return Ok(false);
                }
                let Some(doc) = read_document(path, meta, skipped, scope.fallback) else {
                    return Ok(false);
                };
                if checked(self.regex.find_iter(&doc.text), &cancelled)
                    .next()
                    .transpose()?
                    .is_none()
                {
                    return Ok(false);
                }
                if open.contains(&doc.path)
                    || protected.contains(&(doc.meta.dev(), doc.meta.ino()))
                    || !files::safe(&doc.meta)
                {
                    plan.skipped += 1;
                    return Ok(false);
                }
                let (output, matches) =
                    self.replace_cancelled(&doc.text, replacement, &cancelled)?;
                if output == doc.text {
                    return Ok(false);
                }
                let bytes = files::encode(&output, &doc.encoding)?;
                bytes_total += bytes.len();
                check_budget(plan.changes.len() + 1, bytes_total, patches_total)?;
                plan.changes.push(Change {
                    path: doc.path,
                    stamp: files::version(&doc.meta),
                    output: Output::Full(bytes),
                    matches,
                });
                Ok(false)
            })
            .map_err(|e| e.to_string())?;
        if limited {
            return Err("Over 50,000 entries. Narrow your search.".into());
        }
        Ok(plan)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use tempfile::tempdir;
    fn scope(root: &Path) -> FileScope {
        FileScope {
            paths: vec![root.into()],
            filters: "*.txt;*.rs".into(),
            recursive: true,
            hidden: false,
            fallback: None,
        }
    }
    fn query() -> Query {
        Query::new("x([0-9])", Mode::Regex, true, false).unwrap()
    }

    #[test]
    fn open_buffer_overrides_only_filtered_files_and_never_changes_disk() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("a.txt");
        fs::write(&file, "x1").unwrap();
        fs::write(dir.path().join("b.log"), "x2").unwrap();
        let mut input = scope(dir.path());
        input.paths.push(file.clone());
        let q = query();
        let mut calls = 0;
        let found = q
            .search_in_with_buffers(
                &input,
                2,
                || false,
                |path| {
                    assert_eq!(path, file);
                    calls += 1;
                    Some("🦀\nx3 x4 x5")
                },
            )
            .unwrap();
        assert_eq!(calls, 1);
        assert!(found.limited);
        assert_eq!(found.rows.len(), 2);
        let hit = &found.rows[0].1;
        assert_eq!(
            (hit.line, hit.range.clone(), hit.stamp.as_ref()),
            (2, 5..7, None)
        );
        let empty = q
            .search_in_with_buffers(&input, 10, || false, |_| Some("clean"))
            .unwrap();
        assert!(empty.rows.is_empty());
        assert!(
            q.search_in_with_buffers(&input, 10, || true, |_| -> Option<&str> { panic!() })
                .is_err()
        );
        let old = q.search_in_with_limit(&input, 10, || false).unwrap();
        assert_eq!(old.rows[0].1.preview, "x1");
        assert!(old.rows[0].1.stamp.is_some());
        assert_eq!(fs::read_to_string(file).unwrap(), "x1");
    }
    #[test]
    fn byte_limits_stream_across_boundaries_without_touching_other_bytes() {
        use std::io::{Seek, SeekFrom, Write};
        use std::os::unix::fs::FileExt;
        let dir = tempdir().unwrap();
        let path = dir.path().join("limits.txt");
        let scope = scope(&path);
        let q = query();
        let line = Query::new(r"x[0-9]+", Mode::Regex, true, false).unwrap();
        let block = "a".repeat(4095) + "\n";
        for threshold in [BUFFERED_REPLACE, crate::document::SEARCH_BUFFER_LIMIT] {
            for size in threshold - 1..=threshold + 1 {
                let mut file = fs::File::create(&path).unwrap();
                for _ in 0..size / 4096 {
                    file.write_all(block.as_bytes()).unwrap();
                }
                file.write_all(&block.as_bytes()[..(size % 4096) as usize])
                    .unwrap();
                let offset = files::PAGE as u64 - 1;
                file.seek(SeekFrom::Start(offset)).unwrap();
                file.write_all(b"x7").unwrap();
                file.write_all_at(b"x8", size - 2).unwrap();
                drop(file);
                let found = line.search_in(&scope, || false).unwrap();
                assert_eq!(found.rows.len(), 2, "length {size}");
                assert_eq!(found.rows[1].1.range.start, size as usize - 2);
                let plan = q.plan_replacement(&scope, "z$1!", &[], || false).unwrap();
                assert_eq!(plan.matches(), 2);
                plan.apply().unwrap();
                let file = fs::File::open(&path).unwrap();
                assert_eq!(file.metadata().unwrap().len(), size + 2);
                let mut check = [0; 5];
                file.read_exact_at(&mut check, offset - 1).unwrap();
                assert_eq!(&check, b"az7!a");
                file.read_exact_at(&mut check, size - 3).unwrap();
                assert_eq!(&check[2..], b"z8!");
            }
        }
    }

    #[test]
    fn streamed_utf16_preview_cancellation_and_stale_refusal() {
        use std::io::Write;
        use std::os::unix::fs::FileExt;
        let d = tempdir().unwrap();
        let path = d.path().join("wide.txt");
        let scope = scope(&path);
        let q = Query::new("x([0-9]+)", Mode::Regex, true, false).unwrap();
        for name in ["UTF-16 LE", "UTF-16 BE"] {
            let mut f = fs::File::create(&path).unwrap();
            f.write_all(&files::encode("", name).unwrap()).unwrap();
            let block = files::fragment(&"abcd\r\n".repeat(8192), name).unwrap();
            for _ in 0..350 {
                f.write_all(&block).unwrap();
            }
            let offset = files::PAGE as u64 - 2;
            f.write_all_at(&files::fragment("x77", name).unwrap(), offset)
                .unwrap();
            let checks = std::cell::Cell::new(0);
            assert!(
                q.plan_replacement(&scope, "$1🦀", &[], || {
                    checks.set(checks.get() + 1);
                    checks.get() > 6
                })
                .is_err()
            );
            let preview = || q.plan_replacement(&scope, "$1🦀", &[], || false).unwrap();
            let plan = preview();
            assert_eq!(plan.matches(), 1);
            f.write_all_at(&files::fragment("Z", name).unwrap(), 8)
                .unwrap();
            assert!(plan.apply().is_err());
            let locked = q
                .plan_replacement(&scope, "y", std::slice::from_ref(&path), || false)
                .unwrap();
            assert_eq!((locked.skipped, locked.matches()), (1, 0));
            preview().apply().unwrap();
            let mut check = vec![0; 8];
            fs::File::open(&path)
                .unwrap()
                .read_exact_at(&mut check, offset)
                .unwrap();
            assert_eq!(check, files::fragment("77🦀", name).unwrap());
        }
    }
    #[test]
    fn entry_file_output_and_patch_limits_are_independent() {
        let mut too_many = scope(Path::new("unused"));
        too_many.paths.resize(MAX_ENTRIES + 1, PathBuf::new());
        assert!(
            query()
                .plan_replacement(&too_many, "done", &[], || false)
                .err()
                .unwrap()
                .contains("50,000 entries")
        );
        assert!(check_budget(MAX_FILES, PLAN_BYTES, MAX_PATCHES).is_ok());
        assert!(
            check_budget(MAX_FILES + 1, 0, 0)
                .unwrap_err()
                .contains("files")
        );
        assert!(
            check_budget(1, PLAN_BYTES + 1, 0)
                .unwrap_err()
                .contains("output")
        );
        assert!(
            check_budget(1, 0, MAX_PATCHES + 1)
                .unwrap_err()
                .contains("edits")
        );
    }

    #[test]
    fn replacement_beyond_four_mib_skips_binary_and_invalid_paged_files() {
        let d = tempdir().unwrap();
        let path = d.path().join("medium.txt");
        let body = format!("{}x1", "abc\n".repeat(1_048_576));
        fs::write(&path, &body).unwrap();
        fs::write(d.path().join("binary.txt"), b"x2\0").unwrap();
        fs::write(d.path().join("filtered.bin"), b"x3\0").unwrap();
        let scope = scope(d.path());
        let results = query().search_in(&scope, || false).unwrap();
        assert_eq!(results.rows.len(), 1);
        assert_eq!(results.rows[0].1.line, 1_048_577);
        assert_eq!(results.skipped.unsupported, 1);
        let plan = query()
            .plan_replacement(&scope, "edited", &[], || false)
            .unwrap();
        assert_eq!(plan.paths().len(), 1);
        assert_eq!(plan.scan_skips.paged_failed, 0);
        assert_eq!(plan.scan_skips.unsupported, 1);
        assert_eq!(fs::read_to_string(&path).unwrap(), body);
        plan.apply().unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            body.replace("x1", "edited")
        );
        fs::File::create(&path)
            .unwrap()
            .set_len(BUFFERED_REPLACE + 1)
            .unwrap();
        let skipped = query()
            .plan_replacement(&scope, "edited", &[], || false)
            .unwrap();
        assert_eq!(skipped.scan_skips.paged_failed, 1);
        assert!(skipped.scan_skips.summary().contains("invalid text"));
    }

    #[test]
    fn late_replacement_preserves_bom_and_newlines_and_honors_stamps() {
        let d = tempdir().unwrap();
        let path = d.path().join("late.txt");
        let mut bytes = vec![b'.'; 17 * 1024 * 1024];
        bytes[..3].copy_from_slice(b"\xef\xbb\xbf");
        bytes.extend_from_slice("🦀\rx1\r\n".as_bytes());
        fs::write(&path, &bytes).unwrap();
        let scope = scope(d.path());
        let plan = || {
            query()
                .plan_replacement(&scope, "y$1", &[], || false)
                .unwrap()
        };
        let protected = query()
            .plan_replacement(&scope, "y$1", std::slice::from_ref(&path), || false)
            .unwrap();
        assert_eq!(protected.skipped, 1);
        assert_eq!(protected.matches(), 0);
        let stale = plan();
        fs::write(&path, b"external").unwrap();
        assert!(stale.apply().is_err());
        assert_eq!(fs::read(&path).unwrap(), b"external");
        fs::write(&path, &bytes).unwrap();
        plan().apply().unwrap();
        let at = bytes.len() - 4;
        bytes[at] = b'y';
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }

    #[test]
    fn repeated_matches_and_zero_width_offsets_survive_disk_search() {
        let d = tempdir().unwrap();
        fs::write(d.path().join("f.txt"), "abc abc abc\n").unwrap();
        let files = scope(d.path());
        for pattern in ["abc", "(?=abc)"] {
            let q = Query::new(pattern, Mode::Regex, true, false).unwrap();
            let found = q.search_in(&files, || false).unwrap();
            assert_eq!(
                found
                    .rows
                    .iter()
                    .map(|(_, h)| h.range.start)
                    .collect::<Vec<_>>(),
                [0, 4, 8]
            );
            assert_eq!(
                q.plan_replacement(&files, "X", &[], || false)
                    .unwrap()
                    .matches(),
                3
            );
            let limited = q.search_in_with_limit(&files, 2, || false).unwrap();
            assert_eq!(limited.rows.len(), 2);
            assert!(limited.limited);
        }
    }

    #[test]
    fn fallback_preserves_legacy_mixed_folders_and_refuses_lossy_output() {
        let d = tempdir().unwrap();
        let legacy = d.path().join("legacy.txt");
        let utf8 = d.path().join("utf8.txt");
        let bom = d.path().join("bom.txt");
        let bad = d.path().join("invalid.txt");
        fs::write(&legacy, b"\xfd abc\r\n").unwrap();
        fs::write(&utf8, "ı abc\n").unwrap();
        fs::write(&bom, files::encode("ı abc\n", "UTF-16 LE").unwrap()).unwrap();
        fs::write(&bad, b"\xef\xbb\xbf\xfd abc").unwrap();
        let mut files = scope(d.path());
        let q = Query::new("abc", Mode::Literal, true, false).unwrap();
        assert_eq!(
            q.search_in(&files, || false).unwrap().skipped.unsupported,
            2
        );
        files.fallback = Some(Encoding::Turkish);
        let found = q.search_in(&files, || false).unwrap();
        assert_eq!(found.skipped.unsupported, 1);
        assert_eq!(found.rows.len(), 3);
        for (path, h) in found.rows {
            let hint = h.encoding_hint.map(Encoding::label).unwrap_or("");
            let (_, text) = Source::open_with_hint(&path, hint).unwrap();
            assert_eq!(&text[h.range], "abc");
            assert!(text.starts_with("ı "));
        }
        let count = |needle| {
            Query::new(needle, Mode::Literal, true, false)
                .unwrap()
                .search_in(&files, || false)
                .unwrap()
                .rows
                .len()
        };
        assert_eq!(count("ı"), 3);
        assert!(q.plan_replacement(&files, "🦀", &[], || false).is_err());
        assert_eq!(fs::read(&legacy).unwrap(), b"\xfd abc\r\n");
        assert_eq!(fs::read_to_string(&utf8).unwrap(), "ı abc\n");
        let plan = q.plan_replacement(&files, "X", &[], || false).unwrap();
        assert_eq!(plan.matches(), 3);
        plan.apply().unwrap();
        assert_eq!(fs::read(&legacy).unwrap(), b"\xfd X\r\n");
        assert_eq!(
            fs::read(&bom).unwrap(),
            files::encode("ı X\n", "UTF-16 LE").unwrap()
        );
        assert_eq!(fs::read(&bad).unwrap(), b"\xef\xbb\xbf\xfd abc");
        files.fallback = Some(Encoding::Western);
        let western = Query::new("ý", Mode::Literal, true, false).unwrap();
        assert_eq!(western.search_in(&files, || false).unwrap().rows.len(), 1);
        western
            .plan_replacement(&files, "é", &[], || false)
            .unwrap()
            .apply()
            .unwrap();
        assert_eq!(fs::read(legacy).unwrap(), b"\xe9 X\r\n");
    }

    #[test]
    fn conditional_disk_plan_validates_before_any_write() {
        let d = tempdir().unwrap();
        let path = d.path().join("a.txt");
        let files = scope(d.path());
        let q = Query::new("(a)|(b)", Mode::Regex, true, false).unwrap();
        assert!(
            q.plan_replacement(&files, "(?9X:Y)", &[], || false)
                .is_err()
        );
        fs::write(&path, "ab").unwrap();
        assert!(
            q.plan_replacement(&files, "(?1X:(?9X:Y))", &[], || false)
                .is_err()
        );
        assert!(q.plan_replacement(&files, "(?1X:Y)", &[], || true).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "ab");
        let plan = q
            .plan_replacement(&files, "(?1X:Y)", &[], || false)
            .unwrap();
        assert_eq!(plan.matches(), 2);
        plan.apply().unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), "XY");
    }

    #[test]
    fn folder_search_preserves_repeated_hits_and_reopens_a_cross_page_hit() {
        let d = tempdir().unwrap();
        let path = d.path().join("large.txt");
        let mut body = "a".repeat(PAGED_THRESHOLD as usize - 1);
        body.push_str("x1 x2\r\nx3");
        fs::write(&path, &body).unwrap();
        let scope = scope(d.path());
        let hits = query().search_in(&scope, || false).unwrap();
        assert_eq!(hits.skipped.summary(), "");
        assert_eq!(hits.rows.len(), 3);
        let source = Source::open_editor(&path).unwrap().0;
        for (i, expected) in ["x1", "x2", "x3"].into_iter().enumerate() {
            let hit = &hits.rows[i].1;
            assert_eq!(hit.line, [1, 1, 2][i]);
            let page = source.read_match(hit).unwrap();
            assert_eq!(&page.text[page.range], expected);
        }
        let unbounded = Query::new("x.*", Mode::Regex, true, false).unwrap();
        let partial = unbounded.search_in(&scope, || false).unwrap();
        assert_eq!(partial.rows.len(), 2);
        assert_eq!(partial.skipped.unbounded, 0);
        let first = source.read_match(&partial.rows[0].1).unwrap();
        assert_eq!(&first.text[first.range], "x1 x2");
        let checks = std::cell::Cell::new(0);
        let cancelled = query().search_in(&scope, || {
            checks.set(checks.get() + 1);
            checks.get() > 15
        });
        assert!(cancelled.is_err());
    }

    #[test]
    fn advanced_regex_uses_bounded_document_search_and_replacement() {
        let d = tempdir().unwrap();
        let small = d.path().join("small.txt");
        let large = d.path().join("large.txt");
        fs::write(&small, "🦀 key=abc abc\r\n").unwrap();
        let body = format!("🦀 key=abc abc\r\n{}", "x".repeat(PAGED_THRESHOLD as usize));
        fs::write(&large, &body).unwrap();
        let query = Query::new(r"\A🦀 key=(\w+) \1", Mode::Regex, true, false).unwrap();
        let scope = scope(d.path());
        let results = query.search_in(&scope, || false).unwrap();
        assert_eq!(results.rows.len(), 2);
        assert_eq!(results.skipped.summary(), "");
        let source = Source::open_editor(&large).unwrap().0;
        let found = query.paged(&source, 10, || false).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].range, 0..16);

        let plan = query
            .plan_replacement(&scope, "🦀 key=[$1]", &[], || false)
            .unwrap();
        assert_eq!(plan.matches(), 2);
        assert_eq!(plan.scan_skips.paged_failed, 0);
        assert_eq!(fs::read_to_string(&small).unwrap(), "🦀 key=abc abc\r\n");
        plan.apply().unwrap();
        assert_eq!(fs::read_to_string(&small).unwrap(), "🦀 key=[abc]\r\n");
        assert_eq!(
            fs::read_to_string(&large).unwrap(),
            body.replace("abc abc", "[abc]")
        );
    }

    #[test]
    fn configurable_result_limit_counts_paged_and_editable_files_together() {
        let d = tempdir().unwrap();
        let small = d.path().join("small.txt");
        let large = d.path().join("large.txt");
        fs::write(&small, "x1 x2\n".repeat(350)).unwrap();
        fs::write(
            &large,
            format!(
                "{}{}",
                "x3 x4\n".repeat(300),
                "a".repeat(PAGED_THRESHOLD as usize)
            ),
        )
        .unwrap();
        let scope = FileScope {
            paths: vec![small, large.clone()],
            ..scope(d.path())
        };
        let q = query();
        let default = q.search_in(&scope, || false).unwrap();
        assert_eq!(default.rows.len(), DEFAULT_ROWS);
        assert!(default.limited);
        let custom = q.search_in_with_limit(&scope, 900, || false).unwrap();
        assert_eq!(custom.rows.len(), 900);
        assert_eq!(
            custom
                .rows
                .iter()
                .filter(|(path, _)| path == &large)
                .count(),
            600
        );
        assert!(custom.limited);
        assert!(
            !q.search_in_with_limit(&scope, 1400, || false)
                .unwrap()
                .limited
        );
        for invalid in [0, MAX_ROWS + 1] {
            assert!(q.search_in_with_limit(&scope, invalid, || false).is_err());
        }
    }

    #[test]
    fn long_line_bom_offsets_are_physical_only_for_the_paged_viewer() {
        let d = tempdir().unwrap();
        for n in [7, files::LONG_LINE] {
            let path = d.path().join("test.txt");
            fs::write(&path, format!("\u{feff}{}x4", "a".repeat(n))).unwrap();
            let results = query().search_in(&scope(d.path()), || false).unwrap();
            let hit = &results.rows[0].1;
            let (source, text) = Source::open_editor(&path).unwrap();
            if source.page().is_some() {
                let page = source.read_match(hit).unwrap();
                assert_eq!(&page.text[page.range], "x4");
            } else {
                assert_eq!(&text[hit.range.clone()], "x4");
            }
        }
    }

    #[test]
    fn overlapping_projects_and_multiline_results() {
        let d = tempdir().unwrap();
        let sub = d.path().join("sub");
        fs::create_dir(&sub).unwrap();
        let p = sub.join("hello.rs");
        fs::write(&p, "🦀x1 x2\nx3").unwrap();
        fs::write(sub.join("other.csv"), "x1").unwrap();
        let mut s = scope(d.path());
        s.paths.extend([sub, p.clone()]);
        let hits = query().search_in(&s, || false).unwrap();
        assert_eq!(hits.rows.len(), 3);
        assert_eq!(hits.rows[1].1.line, 1);
        assert_eq!(hits.rows[2].1.line, 2);
        let q = Query::new("x2\\nx3", Mode::Escaped, true, false).unwrap();
        assert_eq!(q.search_in(&s, || false).unwrap().rows[0].1.range, 7..12);
        let plan = query().plan_replacement(&s, "Z$1", &[], || false).unwrap();
        assert_eq!(plan.paths().len(), 1);
        assert_eq!(plan.matches(), 3);
        assert_eq!(fs::read_to_string(&p).unwrap(), "🦀x1 x2\nx3");
        plan.apply().unwrap();
        assert_eq!(fs::read_to_string(&p).unwrap(), "🦀Z1 Z2\nZ3");
    }

    #[test]
    fn preview_cancel_and_external_change_leave_all_files_alone() {
        let d = tempdir().unwrap();
        let s = scope(d.path());
        let a = d.path().join("a.txt");
        let b = d.path().join("b.txt");
        fs::write(&a, "x1").unwrap();
        fs::write(&b, "x2").unwrap();
        assert!(query().plan_replacement(&s, "gone", &[], || true).is_err());
        let plan = query().plan_replacement(&s, "gone", &[], || false).unwrap();
        fs::write(&b, "third party").unwrap();
        assert!(plan.apply().is_err());
        assert_eq!(fs::read_to_string(a).unwrap(), "x1");
        assert_eq!(fs::read_to_string(b).unwrap(), "third party");
    }

    #[test]
    fn preserve_boms_and_crlf() {
        let d = tempdir().unwrap();
        let encodings = ["UTF-8 BOM", "UTF-8", "UTF-16 BE", "UTF-16 LE"];
        for enc in encodings {
            fs::write(
                d.path().join(format!("{enc}.txt")),
                files::encode("İx2\r\n🦀", enc).unwrap(),
            )
            .unwrap();
        }
        let plan = query()
            .plan_replacement(&scope(d.path()), "ü$1", &[], || false)
            .unwrap();
        assert_eq!(plan.matches(), 4);
        plan.apply().unwrap();
        for enc in encodings {
            assert_eq!(
                fs::read(d.path().join(format!("{enc}.txt"))).unwrap(),
                files::encode("İü2\r\n🦀", enc).unwrap()
            );
        }
    }

    #[test]
    fn open_aliases_binary_and_linked_files_are_excluded() {
        let d = tempdir().unwrap();
        let p = d.path().join("live.txt");
        let alias = d.path().join("link.txt");
        fs::write(&p, "x1").unwrap();
        symlink(&p, &alias).unwrap();
        fs::write(d.path().join("binary.txt"), b"x1\x00").unwrap();
        let linked = d.path().join("linked.txt");
        fs::write(&linked, "x2").unwrap();
        fs::hard_link(&linked, d.path().join("copy.txt")).unwrap();
        let plan = query()
            .plan_replacement(&scope(d.path()), "gone", &[alias], || false)
            .unwrap();
        assert_eq!(plan.paths().len(), 0);
        assert_eq!(plan.skipped, 2);
    }

    #[test]
    fn hidden_folders_opt_in_and_ignore_rules_apply_to_both_operations() {
        let d = tempdir().unwrap();
        for dir in [".private", ".git", "build", "ignored"] {
            fs::create_dir(d.path().join(dir)).unwrap();
            fs::write(d.path().join(dir).join("a.txt"), "x1").unwrap();
        }
        fs::write(d.path().join(".gitignore"), "ignored/").unwrap();
        let mut s = scope(d.path());
        assert!(query().search_in(&s, || false).unwrap().rows.is_empty());
        s.hidden = true;
        assert_eq!(query().search_in(&s, || false).unwrap().rows.len(), 1);
        assert_eq!(
            query()
                .plan_replacement(&s, "stop", &[], || false)
                .unwrap()
                .matches(),
            1
        );
        s.recursive = false;
        assert_eq!(
            query()
                .plan_replacement(&s, "stop", &[], || false)
                .unwrap()
                .matches(),
            0
        );
    }
}
