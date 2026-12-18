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
fn folder(root: &Path, pat: &Regex, cancelled: impl Fn() -> bool) -> Result<FileResults> {
    if !root.is_dir() {
        return Err("Choose an accessible directory".into());
    }
    let mut out = vec![];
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
                pending.push(p);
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
            let data = folder(p, &pattern(q)?, || CURRENT.load(Ordering::Relaxed) != id)?;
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
        folder(root, &self.regex, cancelled).map_err(|e| e.to_string())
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
        let literal = if self.mode == Mode::Escaped {
            replacement
                .replace("\\n", "\n")
                .replace("\\r", "\r")
                .replace("\\t", "\t")
        } else {
            replacement.into()
        };
        for cap in self.regex.captures_iter(text) {
            let m = cap.get(0).unwrap();
            count += 1;
            if count > 50000 {
                return Err("Over 50,000 matches. Narrow your search.".into());
            }
            out.push_str(&text[previous..m.start()]);
            if self.mode == Mode::Regex {
                // Bound expansion before allocating repeated capture groups.
                let refs = literal.matches('$').count();
                if refs.saturating_mul(m.len()) > 16 * 1024 * 1024 {
                    return Err("Replacement too large".into());
                }
                cap.expand(&literal, &mut out);
            } else {
                out.push_str(&literal)
            }
            if out.len() > 16 * 1024 * 1024 {
                return Err("Replacement too large".into());
            }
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
    fn folder_byte_ranges_and_cancel() {
        let temp = tempfile::tempdir().unwrap();
        let body = "é\r\n🦀 hello";
        fs::write(temp.path().join("test.txt"), body).unwrap();
        let q = Query::new("hello", Mode::Literal, true, false).unwrap();
        let hits = q.files(temp.path(), || false).unwrap();
        assert_eq!(&body[hits.rows[0].1.range.clone()], "hello");
        assert!(q.files(temp.path(), || true).is_err());
    }
}
