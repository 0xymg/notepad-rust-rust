//! Search and replacement share the same traversal, filters and decoder.
//! A replacement plan owns the exact bytes approved for each file.
use super::*;
use std::collections::HashSet;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;

const MAX_FILE: u64 = 4 * 1024 * 1024;
const MAX_ENTRIES: usize = 50_000;
const MAX_ROWS: usize = 500;

pub struct FileScope {
    pub paths: Vec<PathBuf>,
    pub filters: String,
    pub recursive: bool,
    pub hidden: bool,
}

struct Document {
    path: PathBuf,
    text: String,
    encoding: String,
    meta: fs::Metadata,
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
        mut visit: impl FnMut(Document) -> Result<bool>,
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
            if !meta.is_file() || meta.len() > MAX_FILE {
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
            let Ok(f) = fs::File::open(&path) else {
                continue;
            };
            if files::version(&f.metadata()?) != files::version(&meta) {
                continue;
            }
            let mut bytes = Vec::new();
            if f.take(MAX_FILE + 1).read_to_end(&mut bytes).is_err()
                || bytes.len() as u64 > MAX_FILE
            {
                continue;
            }
            let Ok((text, encoding)) = files::decode(&bytes, "") else {
                continue;
            };
            if visit(Document {
                path,
                text,
                encoding,
                meta,
            })? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(super) fn search(&self, pat: &Regex, cancelled: impl Fn() -> bool) -> Result<FileResults> {
        let mut rows = Vec::new();
        let limited = self.visit(&cancelled, |doc| {
            let stamp = files::version(&doc.meta);
            let mut line = 1;
            let mut offset = 0;
            let mut last_line = 0;
            for m in pat.find_iter(&doc.text) {
                if cancelled() {
                    return Err("Cancelled".into());
                }
                line += memchr::memchr_iter(b'\n', &doc.text.as_bytes()[offset..m.start()]).count();
                offset = m.start();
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
                rows.push((
                    doc.path.clone(),
                    Hit {
                        range: m.range(),
                        line,
                        preview: preview.trim().to_owned(),
                        stamp: Some(stamp.clone()),
                    },
                ));
                if rows.len() == MAX_ROWS {
                    return Ok(true);
                }
            }
            Ok(false)
        })?;
        Ok(FileResults { rows, limited })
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
        scope
            .search(&self.regex, cancelled)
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
            .visit(&cancelled, |doc| {
                if !self.regex.is_match(&doc.text) {
                    return Ok(false);
                }
                if open.contains(&doc.path)
                    || protected.contains(&(doc.meta.dev(), doc.meta.ino()))
                    || !files::safe(&doc.meta)
                {
                    plan.skipped += 1;
                    return Ok(false);
                }
                let (output, matches) = self.replace(&doc.text, replacement)?;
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
