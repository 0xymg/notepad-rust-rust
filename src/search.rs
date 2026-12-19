mod paged;
use super::*;
use globset::Glob;
use regex::{Regex, RegexBuilder};
use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};
static CURRENT: AtomicU64 = AtomicU64::new(0);

fn pattern(q: &Value) -> Result<Regex> {
    let s = q["query"].as_str().ok_or("Missing query")?;
    if s.is_empty() || s.len() > 8192 {
        return Err("Enter a pattern of 1–8192 bytes".into());
    }
    let mut pat = match q["mode"].as_str() {
        Some("Regex") => s.to_owned(),
        Some("Escaped") => regex::escape(
            &s.replace("\\n", "\n")
                .replace("\\r", "\r")
                .replace("\\t", "\t"),
        ),
        _ => regex::escape(s),
    };
    if q["word"] == true {
        pat = format!(r"\b(?:{pat})\b")
    }
    Ok(RegexBuilder::new(&pat)
        .multi_line(true)
        .case_insensitive(q["case"] != true)
        .size_limit(4_000_000)
        .build()?)
}
fn stream(p: &Path, needle: &[u8], start: u64, id: u64) -> Result<Value> {
    use std::io::{Seek, SeekFrom};
    if needle.is_empty() || needle.len() > 8192 {
        return Err("Invalid literal".into());
    }
    let mut f = fs::File::open(p)?;
    let stamp = files::version(&f.metadata()?);
    f.seek(SeekFrom::Start(start))?;
    let mut at = start;
    let mut buf = vec![0; files::PAGE + needle.len()];
    let mut tail = 0;
    let finder = memchr::memmem::Finder::new(needle);
    while CURRENT.load(Ordering::Relaxed) == id {
        let n = f.read(&mut buf[tail..])?;
        if n == 0 {
            break;
        }
        if let Some(i) = finder.find(&buf[..tail + n]) {
            if stamp != files::version(&fs::metadata(p)?) {
                return Err("File rotated".into());
            }
            return Ok(json!({"offset":at-tail as u64+i as u64,"stamp":stamp}));
        }
        let keep = (needle.len() - 1).min(tail + n);
        buf.copy_within(tail + n - keep..tail + n, 0);
        tail = keep;
        at += n as u64;
    }
    Ok(json!({}))
}
pub struct FileResults {
    pub rows: Vec<(std::path::PathBuf, Hit)>,
    pub limited: bool,
}
fn folder(
    root: &Path,
    pat: &Regex,
    filters: &str,
    recursive: bool,
    cancelled: impl Fn() -> bool,
) -> Result<FileResults> {
    if !root.is_dir() {
        return Err("Choose an accessible directory".into());
    }
    let mut out = vec![];
    let patterns = filters
        .split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| Glob::new(if s == "*.*" { "*" } else { s }).map(|glob| glob.compile_matcher()))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let mut pending = vec![root.to_path_buf()];
    let mut seen = 0;
    while let Some(dir) = pending.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        let ignore_file = dir.join(".gitignore");
        let ignores = fs::symlink_metadata(&ignore_file)
            .ok()
            .filter(|m| m.is_file() && m.len() < 65536)
            .and_then(|_| fs::read_to_string(ignore_file).ok())
            .unwrap_or_default()
            .lines()
            .take(500)
            .filter(|s| !s.starts_with(['!', '#']) && !s.is_empty())
            .filter_map(|s| Glob::new(s.trim_matches('/')).ok())
            .map(|g| g.compile_matcher())
            .collect::<Vec<_>>();
        for item in entries.flatten() {
            if cancelled() {
                return Err("Cancelled".into());
            }
            seen += 1;
            if seen > 50000 || out.len() >= 500 {
                return Ok(FileResults {
                    rows: out,
                    limited: true,
                });
            }
            let p = item.path();
            let Some(name) = p.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if name.starts_with('.')
                || matches!(name, "target" | "node_modules" | "build" | "dist")
                || ignores.iter().any(|g| g.is_match(name))
            {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(&p) else {
                continue;
            };
            if meta.is_dir() {
                if recursive {
                    pending.push(p);
                }
                continue;
            }
            if !patterns.is_empty() && !patterns.iter().any(|g| g.is_match(name)) {
                continue;
            }
            if !meta.is_file() || meta.len() > 4 * 1024 * 1024 {
                continue;
            }
            let Ok(f) = fs::File::open(&p) else { continue };
            let mut b = Vec::new();
            if f.take(4194305).read_to_end(&mut b).is_err() || b.len() > 4194304 {
                continue;
            }
            let Ok((text, _)) = files::decode(&b, "") else {
                continue;
            };
            let stamp = files::version(&meta);
            let mut offset = 0;
            for (i, raw) in text.split_inclusive('\n').enumerate() {
                let line = raw.trim_end_matches(['\r', '\n']);
                if cancelled() {
                    return Err("Cancelled".into());
                }
                if let Some(m) = pat.find(line) {
                    out.push((
                        p.clone(),
                        Hit {
                            range: offset + m.start()..offset + m.end(),
                            line: i + 1,
                            preview: line.trim().chars().take(140).collect(),
                            stamp: Some(stamp.clone()),
                        },
                    ));
                    if out.len() >= 500 {
                        break;
                    }
                }
                offset += raw.len();
            }
        }
    }
    Ok(FileResults {
        limited: out.len() >= 500,
        rows: out,
    })
}
pub fn run(q: &Value, p: &Path) -> Result<Value> {
    let id = q["id"].as_u64().unwrap_or_default();
    match q["op"].as_str() {
        Some("cancel") => {
            CURRENT.store(id, Ordering::Relaxed);
            Ok(json!({}))
        }
        Some("stream") => stream(
            p,
            q["query"].as_str().unwrap_or_default().as_bytes(),
            q["offset"].as_u64().unwrap_or(0),
            id,
        ),
        Some("folder") => {
            let data = folder(p, &pattern(q)?, "", true, || {
                CURRENT.load(Ordering::Relaxed) != id
            })?;
            let results = data
                .rows
                .into_iter()
                .map(|(path, hit)| {
                    json!({
                        "path":path, "line":hit.line, "preview":hit.preview
                    })
                })
                .collect::<Vec<_>>();
            Ok(json!({"results":results,"limited":data.limited}))
        }
        _ => {
            let pat = pattern(q)?;
            let text = q["text"].as_str().ok_or("Missing input")?;
            let mut matches = Vec::new();
            let mut expansion = 0usize;
            if q["replacement"].as_str().is_some_and(|s| s.len() > 65536) {
                return Err("Replacement too long".into());
            }
            let mut last = 0;
            let mut pos = 0;
            for cap in pat.captures_iter(text) {
                if matches.len() >= 50000 {
                    return Err("Over 50,000 matches. Narrow your search.".into());
                }
                let m = cap.get(0).unwrap();
                pos += text[last..m.start()].encode_utf16().count();
                let len = m.as_str().encode_utf16().count();
                let mut replacement = String::new();
                if let Some(s) = q["replacement"].as_str() {
                    if q["mode"] == "Regex" {
                        cap.expand(s, &mut replacement)
                    } else if q["mode"] == "Escaped" {
                        replacement = s
                            .replace("\\n", "\n")
                            .replace("\\t", "\t")
                            .replace("\\r", "\r")
                    } else {
                        replacement = s.to_owned()
                    }
                }
                expansion += replacement.len();
                if expansion > 16 * 1024 * 1024 {
                    return Err("Replacement output too large".into());
                }
                matches.push(json!([pos, len, replacement]));
                pos += len;
                last = m.end();
            }
            Ok(json!({"matches":matches}))
        }
    }
}

/// Front-end search uses UTF-8 byte ranges, as required by the GPUI editor.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Literal,
    Escaped,
    Regex,
}

pub struct Query {
    case: bool,
    regex: Regex,
    mode: Mode,
}

#[derive(Debug, Clone)]
pub struct Hit {
    pub range: std::ops::Range<usize>,
    pub line: usize,
    pub preview: String,
    pub stamp: Option<String>,
}

impl Query {
    pub fn new(
        needle: &str,
        mode: Mode,
        case: bool,
        word: bool,
    ) -> std::result::Result<Self, String> {
        let name = match mode {
            Mode::Literal => "Literal",
            Mode::Escaped => "Escaped",
            Mode::Regex => "Regex",
        };
        let regex = pattern(&json!({"query":needle, "mode":name, "case":case, "word":word}))
            .map_err(|e| e.to_string())?;
        Ok(Self { regex, mode, case })
    }

    pub fn files(
        &self,
        root: &Path,
        cancelled: impl Fn() -> bool,
    ) -> std::result::Result<FileResults, String> {
        self.filtered_files(root, "", true, cancelled)
    }

    pub fn filtered_files(
        &self,
        root: &Path,
        filters: &str,
        recursive: bool,
        cancelled: impl Fn() -> bool,
    ) -> std::result::Result<FileResults, String> {
        if filters.len() > 4096 || filters.split(';').count() > 64 {
            return Err("Use up to 64 filters and 4096 bytes".into());
        }
        folder(root, &self.regex, filters, recursive, cancelled).map_err(|e| e.to_string())
    }

    pub fn hits(&self, text: &str, scope: std::ops::Range<usize>, limit: usize) -> Vec<Hit> {
        let Some(part) = text.get(scope.clone()) else {
            return vec![];
        };
        let mut line = 1;
        let mut previous = 0;
        self.regex
            .find_iter(part)
            .take(limit)
            .map(|m| {
                let start = m.start() + scope.start;
                let end = m.end() + scope.start;
                line += memchr::memchr_iter(b'\n', &text.as_bytes()[previous..start]).count();
                previous = start;
                let left = text[..start]
                    .chars()
                    .rev()
                    .take(45)
                    .take_while(|&ch| ch != '\n')
                    .map(char::len_utf8)
                    .sum::<usize>();
                let preview = text[start - left..]
                    .chars()
                    .take(140)
                    .take_while(|&c| c != '\n')
                    .collect::<String>();
                Hit {
                    range: start..end,
                    line,
                    preview: preview.trim().to_owned(),
                    stamp: None,
                }
            })
            .collect()
    }

    pub fn count_matches(
        &self,
        text: &str,
        cancelled: impl Fn() -> bool,
    ) -> std::result::Result<usize, String> {
        let mut count = 0;
        for _ in self.regex.find_iter(text) {
            if cancelled() {
                return Err("Cancelled".into());
            }
            count += 1;
        }
        Ok(count)
    }

    /// Search in the original document so anchors and word boundaries retain their context.
    pub fn step(
        &self,
        text: &str,
        selection: std::ops::Range<usize>,
        backward: bool,
        wrap: bool,
        skip_empty: bool,
        cancelled: impl Fn() -> bool,
    ) -> std::result::Result<Option<std::ops::Range<usize>>, String> {
        let mut candidate = None;
        let mut fallback = None;
        for m in self.regex.find_iter(text) {
            if cancelled() {
                return Err("Cancelled".into());
            }
            if skip_empty && m.is_empty() && m.range() == selection {
                continue;
            }
            if backward {
                if m.end() <= selection.start {
                    candidate = Some(m.range());
                } else if candidate.is_some() || !wrap {
                    break;
                }
                fallback = Some(m.range());
            } else {
                if m.start() >= selection.end {
                    return Ok(Some(m.range()));
                }
                if fallback.is_none() {
                    fallback = Some(m.range());
                }
            }
        }
        Ok(candidate.or(if wrap { fallback } else { None }))
    }

    /// Replace only an exact match. A substring that merely looks like a match
    /// outside of its surrounding text must not be changed.
    pub fn replacement_at(
        &self,
        text: &str,
        range: std::ops::Range<usize>,
        replacement: &str,
    ) -> std::result::Result<Option<String>, String> {
        if text.get(range.clone()).is_none() {
            return Err("Invalid selection".into());
        }
        let Some(cap) = self.regex.captures_at(text, range.start) else {
            return Ok(None);
        };
        if cap.get(0).unwrap().range() != range {
            return Ok(None);
        }
        if replacement.len() > 65536 {
            return Err("Replacement too long".into());
        }
        let mut out = String::new();
        self.expand(&cap, &self.replacement_text(replacement), &mut out)?;
        Ok(Some(out))
    }

    /// Zero-based physical lines touched by a match, without building result previews.
    /// A trailing LF does not create an extra line to copy or remove.
    pub fn matching_rows(
        &self,
        text: &str,
        scope: std::ops::Range<usize>,
        limit: usize,
        cancelled: impl Fn() -> bool,
    ) -> std::result::Result<Vec<usize>, String> {
        let part = text.get(scope.clone()).ok_or("Invalid selection")?;
        let mut rows = Vec::new();
        let mut line = 0;
        let mut previous = 0;
        for m in self.regex.find_iter(part) {
            if cancelled() {
                return Err("Cancelled".into());
            }
            let start = scope.start + m.start();
            if m.is_empty() && m.start() == part.len() && (part.is_empty() || part.ends_with('\n'))
            {
                break;
            }
            line += memchr::memchr_iter(b'\n', &text.as_bytes()[previous..start]).count();
            let body = m.as_str();
            let breaks = memchr::memchr_iter(b'\n', body.as_bytes()).count();
            // The newline belongs to the line it ends.
            let end = line + breaks - usize::from(body.ends_with('\n'));
            let first = line + usize::from(rows.last() == Some(&line));
            if first <= end {
                if rows.len() + end + 1 - first > limit {
                    return Err(format!("Over {limit} matching lines. Narrow your search."));
                }
                rows.extend(first..=end);
            }
            line += breaks;
            previous = scope.start + m.end();
        }
        Ok(rows)
    }

    fn replacement_text(&self, replacement: &str) -> String {
        if self.mode == Mode::Escaped {
            replacement
                .replace("\\n", "\n")
                .replace("\\r", "\r")
                .replace("\\t", "\t")
        } else {
            replacement.into()
        }
    }

    fn expand(
        &self,
        cap: &regex::Captures<'_>,
        literal: &str,
        out: &mut String,
    ) -> std::result::Result<(), String> {
        if self.mode == Mode::Regex {
            // Bound expansion before allocating repeated capture groups.
            let refs = literal.matches('$').count();
            if refs.saturating_mul(cap.get(0).unwrap().len()) > 16 * 1024 * 1024 {
                return Err("Replacement too large".into());
            }
            cap.expand(literal, out);
        } else {
            out.push_str(literal)
        }
        if out.len() > 16 * 1024 * 1024 {
            return Err("Replacement too large".into());
        }
        Ok(())
    }

    pub fn replace(
        &self,
        text: &str,
        replacement: &str,
    ) -> std::result::Result<(String, usize), String> {
        if replacement.len() > 65536 {
            return Err("Replacement too long".into());
        }
        let mut out = String::new();
        let mut previous = 0;
        let mut count = 0;
        let literal = self.replacement_text(replacement);
        for cap in self.regex.captures_iter(text) {
            let m = cap.get(0).unwrap();
            count += 1;
            if count > 50000 {
                return Err("Over 50,000 matches. Narrow your search.".into());
            }
            out.push_str(&text[previous..m.start()]);
            self.expand(&cap, &literal, &mut out)?;
            previous = m.end();
        }
        out.push_str(&text[previous..]);
        Ok((out, count))
    }
}

#[cfg(test)]
mod native_tests {
    use super::*;
    #[test]
    fn search_editor_offsets() {
        let text = "🦀İ\r\nHello hello! hellos";
        let q = Query::new("(hello)", Mode::Regex, false, true).unwrap();
        let hits = q.hits(text, 0..text.len(), 20);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].line, 2);
        assert_eq!(&text[hits[1].range.clone()], "hello");
        assert_eq!(
            q.replace(text, "[$1]").unwrap(),
            ("🦀İ\r\n[Hello] [hello]! hellos".into(), 2)
        );
        let q = Query::new("\\r\\n", Mode::Escaped, true, false).unwrap();
        assert_eq!(
            q.replace(text, "\\t").unwrap().0,
            "🦀İ\tHello hello! hellos"
        );
        assert_eq!(q.hits(text, 8..text.len(), 10).len(), 0);
    }
    #[test]
    fn step_in_both_directions_and_wrap() {
        let q = Query::new("x", Mode::Literal, true, true).unwrap();
        let text = "é x xx x";
        let step = |at, back, wrap| q.step(text, at, back, wrap, false, || false).unwrap();
        assert_eq!(step(0..0, false, false), Some(3..4));
        assert_eq!(step(3..4, false, false), Some(8..9));
        assert_eq!(step(8..9, true, false), Some(3..4));
        assert_eq!(step(8..9, false, false), None);
        assert_eq!(step(8..9, false, true), Some(3..4));
        assert_eq!(step(3..4, true, true), Some(8..9));
        assert_eq!(q.count_matches(text, || false).unwrap(), 2);
        assert!(q.count_matches(text, || true).is_err());
    }

    #[test]
    fn zero_width_and_exact_replacement() {
        let q = Query::new("^", Mode::Regex, true, false).unwrap();
        assert_eq!(
            q.step("a\nb", 0..0, false, true, true, || false).unwrap(),
            Some(2..2)
        );
        let q = Query::new(r"^(\w+)", Mode::Regex, true, false).unwrap();
        assert_eq!(
            q.replacement_at("abc\né", 4..6, "[$1]").unwrap().unwrap(),
            "[é]"
        );
        assert_eq!(q.replacement_at("abc\né", 1..3, "z").unwrap(), None);
        let q = Query::new("x", Mode::Escaped, true, false).unwrap();
        assert_eq!(q.replacement_at("x", 0..1, r"\t").unwrap().unwrap(), "\t");
    }

    #[test]
    fn matching_rows_preserve_document_numbers_and_deduplicate() {
        let text = "one\n🦀 ERROR error errors\r\nerror\nerror";
        let q = Query::new("error", Mode::Literal, false, true).unwrap();
        let scope = 4..text.rfind("error").unwrap();
        assert_eq!(q.matching_rows(text, scope, 2, || false).unwrap(), [1, 2]);
        assert!(q.matching_rows(text, 5..text.len(), 10, || false).is_err());
        let sensitive = Query::new("ERROR", Mode::Literal, true, true).unwrap();
        assert_eq!(
            sensitive
                .matching_rows(text, 0..text.len(), 1, || false)
                .unwrap(),
            [1]
        );
    }

    #[test]
    fn matching_rows_include_multiline_but_exclude_next_line() {
        let text = "a\r\nb\nc\n\n";
        let q = Query::new(r"a\r\nb\n", Mode::Escaped, true, false).unwrap();
        assert_eq!(
            q.matching_rows(text, 0..text.len(), 2, || false).unwrap(),
            [0, 1]
        );
        let q = Query::new(r"^", Mode::Regex, true, false).unwrap();
        assert_eq!(
            q.matching_rows(text, 0..text.len(), 5, || false).unwrap(),
            [0, 1, 2, 3]
        );
        assert_eq!(q.matching_rows(text, 3..5, 5, || false).unwrap(), [1]);
        assert!(q.matching_rows("", 0..0, 5, || false).unwrap().is_empty());
    }

    #[test]
    fn matching_rows_do_not_truncate_to_preview_limit() {
        let text = "a a\n".repeat(601);
        let q = Query::new("a", Mode::Literal, true, false).unwrap();
        assert_eq!(
            q.matching_rows(&text, 0..text.len(), 601, || false)
                .unwrap()
                .len(),
            601
        );
        assert!(
            q.matching_rows(&text, 0..text.len(), 600, || false)
                .is_err()
        );
        assert!(q.matching_rows(&text, 0..text.len(), 601, || true).is_err());
    }

    #[test]
    fn folder_byte_ranges_and_cancel() {
        let temp = tempfile::tempdir().unwrap();
        let body = "é\r\n🦀 hello";
        fs::write(temp.path().join("test.txt"), body).unwrap();
        let q = Query::new("hello", Mode::Literal, true, false).unwrap();
        let hits = q.files(temp.path(), || false).unwrap();
        assert_eq!(&body[hits.rows[0].1.range.clone()], "hello");
        assert!(q.files(temp.path(), || true).is_err());
        let sub = temp.path().join("sub");
        fs::create_dir(&sub).unwrap();
        fs::write(sub.join("code.rs"), body).unwrap();
        assert_eq!(
            q.filtered_files(temp.path(), "*.rs; *.py", true, || false)
                .unwrap()
                .rows
                .len(),
            1
        );
        assert!(
            q.filtered_files(temp.path(), "*.rs", false, || false)
                .unwrap()
                .rows
                .is_empty()
        );
        assert_eq!(
            q.filtered_files(temp.path(), "*.*", true, || false)
                .unwrap()
                .rows
                .len(),
            2
        );
    }
}
