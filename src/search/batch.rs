//! Search and replacement share the same traversal, filters and decoder.
//! A replacement plan owns the exact bytes approved for each file.
use super::*;
use std::collections::HashSet;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;

use crate::document::{PAGED_THRESHOLD, Source};

const MAX_REPLACE_FILE: u64 = 32 * 1024 * 1024;
const MAX_ENTRIES: usize = 50_000;
pub(super) const DEFAULT_ROWS: usize = 500;
const MAX_ROWS: usize = 5000;

pub struct FileScope {
    pub paths: Vec<PathBuf>,
    pub filters: String,
    pub recursive: bool,
    pub hidden: bool,
}

#[derive(Default, Debug, Clone, Copy, serde::Serialize)]
pub struct ScanSkips {
    pub unreadable: usize,
    pub unsupported: usize,
    pub oversized: usize,
    pub unbounded: usize,
    pub paged_failed: usize,
}

impl ScanSkips {
    pub fn summary(self) -> String {
        let mut reasons = Vec::new();
        for (n, reason) in [
            (self.unreadable, "unreadable or changed"),
            (self.unsupported, "binary or unsupported encoding"),
            (self.oversized, "over 32 MiB"),
            (self.unbounded, "over 64 MiB and need a bounded pattern"),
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
    meta: fs::Metadata,
}

fn read_document(path: PathBuf, meta: fs::Metadata, skipped: &mut ScanSkips) -> Option<Document> {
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
    let Ok((text, encoding)) = files::decode(&bytes, "") else {
        skipped.unsupported += 1;
        return None;
    };
    Some(Document {
        path,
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
        if !(1..=MAX_ROWS).contains(&limit) {
            return Err(format!("Use a result limit of 1–{MAX_ROWS}").into());
        }
        let mut rows = Vec::new();
        let mut skipped = ScanSkips::default();
        let mut width = None;
        let limited = self.visit(&cancelled, &mut skipped, |path, meta, skipped| {
            let stamp = files::version(&meta);
            if meta.len() >= PAGED_THRESHOLD {
                let width = *width.get_or_insert_with(|| query.paged_width());
                let hits = Source::open_editor(&path)
                    .map_err(paged::ScanError::File)
                    .and_then(|(source, _)| {
                        if source.stamp() != stamp {
                            return Err("File changed".into());
                        }
                        query.scan_pages(&source, limit - rows.len(), width, true, &cancelled)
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
            let Some(doc) = read_document(path, meta, skipped) else {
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
            let paged = doc.text.split(['\r', '\n']).enumerate().any(|(i, line)| {
                disk_width(line) + if i == 0 { bom } else { 0 } >= files::LONG_LINE
            });
            let mut disk = bom;
            let mut text_end = 0;
            let mut line = 1;
            let mut offset = 0;
            let mut last_line = 0;
            for m in checked(query.regex.find_iter(&doc.text), &cancelled) {
                let m = m?;
                line += memchr::memchr_iter(b'\n', &doc.text.as_bytes()[offset..m.start]).count();
                offset = m.start;
                if line == last_line {
                    continue;
                }
                last_line = line;
                let start = doc.text[..offset].rfind('\n').map_or(0, |p| p + 1);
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

struct Change {
    path: PathBuf,
    stamp: String,
    bytes: Vec<u8>,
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
            files::save(&c.path, &c.stamp, &c.bytes)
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

    pub fn plan_replacement(
        &self,
        scope: &FileScope,
        replacement: &str,
        open: &[PathBuf],
        cancelled: impl Fn() -> bool,
    ) -> std::result::Result<ReplacementPlan, String> {
        let protected = open
            .iter()
            .filter_map(|p| fs::metadata(p).ok())
            .map(|m| (m.dev(), m.ino()))
            .collect::<HashSet<_>>();
        let mut plan = ReplacementPlan::default();
        let mut bytes_total = 0;
        let limited = scope
            .visit(&cancelled, &mut plan.scan_skips, |path, meta, skipped| {
                if meta.len() > MAX_REPLACE_FILE {
                    skipped.oversized += 1;
                    return Ok(false);
                }
                let Some(doc) = read_document(path, meta, skipped) else {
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
                if bytes_total > 64 * 1024 * 1024 || plan.changes.len() >= 500 {
                    return Err("Over 500 files or 64 MiB of output. Narrow your search.".into());
                }
                plan.changes.push(Change {
                    path: doc.path,
                    stamp: files::version(&doc.meta),
                    bytes,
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
        }
    }
    fn query() -> Query {
        Query::new("x([0-9])", Mode::Regex, true, false).unwrap()
    }

    #[test]
    fn replacement_beyond_four_mib_skips_binary_and_oversized_files() {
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
        assert_eq!(plan.scan_skips.oversized, 0);
        assert_eq!(plan.scan_skips.unsupported, 1);
        assert_eq!(fs::read_to_string(&path).unwrap(), body);
        plan.apply().unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            body.replace("x1", "edited")
        );
        fs::File::create(&path)
            .unwrap()
            .set_len(MAX_REPLACE_FILE + 1)
            .unwrap();
        let skipped = query()
            .plan_replacement(&scope, "edited", &[], || false)
            .unwrap();
        assert_eq!(skipped.scan_skips.oversized, 1);
        assert!(skipped.scan_skips.summary().contains("over 32 MiB"));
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
    fn folder_search_streams_large_files_once_per_line_and_reopens_a_cross_page_hit() {
        let d = tempdir().unwrap();
        let path = d.path().join("large.txt");
        let mut body = "a".repeat(PAGED_THRESHOLD as usize - 1);
        body.push_str("x1 x2\r\nx3");
        fs::write(&path, &body).unwrap();
        let scope = scope(d.path());
        let hits = query().search_in(&scope, || false).unwrap();
        assert_eq!(hits.skipped.summary(), "");
        assert_eq!(hits.rows.len(), 2);
        let source = Source::open_editor(&path).unwrap().0;
        for (i, expected) in ["x1", "x3"].into_iter().enumerate() {
            let hit = &hits.rows[i].1;
            assert_eq!(hit.line, i + 1);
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
        assert_eq!(plan.scan_skips.oversized, 0);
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
        let custom = q.search_in_with_limit(&scope, 600, || false).unwrap();
        assert_eq!(custom.rows.len(), 600);
        assert_eq!(
            custom
                .rows
                .iter()
                .filter(|(path, _)| path == &large)
                .count(),
            300
        );
        assert!(custom.limited);
        assert!(
            !q.search_in_with_limit(&scope, 700, || false)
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
        assert_eq!(hits.rows.len(), 2);
        assert_eq!(hits.rows[1].1.line, 2);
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
