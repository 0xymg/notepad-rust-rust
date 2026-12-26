mod engine;
mod paged;
mod syntax;
mod text;
use super::*;
use engine::Engine;
use globset::Glob;
use std::io::Read;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use syntax::Template;
pub use text::Text;
static CURRENT: AtomicU64 = AtomicU64::new(0);

#[test]
fn extended_decoder_preserves_literals_and_decodes_once() {
    for s in [r"\x41", r"\u0041", r"\b01000001", r"\o101", r"\d065"] {
        let q = Query::new(s, Mode::Escaped, true, false).unwrap();
        assert_eq!(
            q.replace("A", r"\u0130\r\n\t\\n").unwrap(),
            ("İ\r\n\t\\n".into(), 1)
        );
    }
    for value in [r"\x4", r"\b012", r"\o899", r"\d2Ş", r"\u004", r"\q", "\\"] {
        assert_eq!(escaped(value), value);
    }
    assert_eq!(escaped(r"\0\uD83E\uDD80"), "\0🦀");
    assert_eq!(escaped(r"\\x41\\n"), r"\x41\n");
}
// Extended mode reads fixed-width numbers. Leave malformed and incomplete
// escapes intact, and do not interpret a decoded backslash a second time.
fn escaped(mut s: &str) -> String {
    fn number(s: &str, width: usize, radix: u32) -> Option<u32> {
        let digits = s.get(..width)?;
        digits
            .chars()
            .all(|c| c.is_digit(radix))
            .then(|| u32::from_str_radix(digits, radix).ok())
            .flatten()
    }
    let mut out = String::with_capacity(s.len());
    while let Some((before, rest)) = s.split_once('\\') {
        out.push_str(before);
        let Some(c) = rest.chars().next() else {
            out.push('\\');
            return out;
        };
        s = &rest[c.len_utf8()..];
        let (width, radix) = match c {
            'b' => (8, 2),
            'o' => (3, 8),
            'd' => (3, 10),
            'x' => (2, 16),
            'u' => (4, 16),
            _ => {
                let ch = match c {
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    '0' => '\0',
                    '\\' => '\\',
                    _ => {
                        out.push('\\');
                        c
                    }
                };
                out.push(ch);
                continue;
            }
        };
        if let Some(mut value) = number(s, width, radix) {
            let mut used = width;
            if (0xd800..=0xdbff).contains(&value)
                && let Some(low) = s[width..]
                    .strip_prefix(r"\u")
                    .and_then(|tail| number(tail, 4, 16))
                && (0xdc00..=0xdfff).contains(&low)
            {
                value = 0x10000 + ((value - 0xd800) << 10) + (low - 0xdc00);
                used += 6;
            }
            if let Some(ch) = char::from_u32(value) {
                out.push(ch);
                s = &s[used..];
                continue;
            }
        }
        out.push('\\');
        out.push(c);
    }
    out.push_str(s);
    out
}
fn pattern(
    needle: &str,
    mode: Mode,
    case: bool,
    word: bool,
) -> std::result::Result<Engine, String> {
    if needle.is_empty() || needle.len() > 8192 {
        return Err("Enter a pattern of 1–8192 bytes".into());
    }
    let mut pat = match mode {
        Mode::Regex => syntax::pattern(needle),
        Mode::Escaped => regex::escape(&escaped(needle)),
        Mode::Literal => regex::escape(needle),
    };
    if word {
        pat = format!(r"\b(?:{pat})\b")
    }
    Engine::new(&pat, case, mode == Mode::Regex)
}

fn checked<T>(
    mut matches: impl Iterator<Item = std::result::Result<T, String>>,
    cancelled: impl Fn() -> bool,
) -> impl Iterator<Item = std::result::Result<T, String>> {
    std::iter::from_fn(move || {
        if cancelled() {
            return Some(Err("Cancelled".into()));
        }
        matches.next()
    })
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
    pub skipped: ScanSkips,
}
mod batch;
pub use batch::{FileScope, ReplacementPlan, ScanSkips};

fn folder(
    root: &Path,
    pat: &Query,
    filters: &str,
    recursive: bool,
    cancelled: impl Fn() -> bool,
) -> Result<FileResults> {
    if !root.is_dir() {
        return Err("Choose an accessible directory".into());
    }
    FileScope {
        paths: vec![root.into()],
        filters: filters.into(),
        recursive,
        hidden: false,
        fallback: None,
    }
    .search(pat, batch::DEFAULT_ROWS, cancelled)
}
pub fn run(q: &Value, p: &Path) -> Result<Value> {
    let id = q["id"].as_u64().unwrap_or_default();
    let query = || {
        Query::new(
            q["query"].as_str().ok_or("Missing query")?,
            match q["mode"].as_str() {
                Some("Regex") => Mode::Regex,
                Some("Escaped") => Mode::Escaped,
                _ => Mode::Literal,
            },
            q["case"] == true,
            q["word"] == true,
        )
    };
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
            let query = query()?;
            let data = folder(p, &query, "", true, || {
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
            Ok(json!({"results":results,"limited":data.limited,"skipped":data.skipped}))
        }
        _ => {
            let query = query()?;
            let pat = &query.regex;
            let text = q["text"].as_str().ok_or("Missing input")?;
            let mut matches = Vec::new();
            let mut expansion = 0usize;
            if q["replacement"].as_str().is_some_and(|s| s.len() > 65536) {
                return Err("Replacement too long".into());
            }
            let template = q["replacement"]
                .as_str()
                .map(|s| match q["mode"].as_str() {
                    Some("Regex") => Template::parse(pat, s, false),
                    Some("Escaped") => Ok(Template::literal(escaped(s))),
                    _ => Ok(Template::literal(s.to_owned())),
                })
                .transpose()?;
            let mut last = 0;
            let mut pos = 0;
            for cap in pat.captures_iter(text) {
                if matches.len() >= 50000 {
                    return Err("Over 50,000 matches. Narrow your search.".into());
                }
                let cap = cap?;
                let m = cap.range();
                pos += text[last..m.start].encode_utf16().count();
                let len = text[m.clone()].encode_utf16().count();
                let mut replacement = String::new();
                if let Some(template) = &template {
                    template.expand(&cap, &mut replacement)?;
                }
                expansion += replacement.len();
                if expansion > 16 * 1024 * 1024 {
                    return Err("Replacement output too large".into());
                }
                matches.push(json!([pos, len, replacement]));
                pos += len;
                last = m.end;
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

/// The text to put in place of a byte range.
pub type Edit = (Range<usize>, String);

pub struct Query {
    case: bool,
    regex: Engine,
    mode: Mode,
    /// Every line can be searched on its own, with the same matches.
    by_line: bool,
}

#[derive(Debug, Clone)]
pub struct Hit {
    pub range: std::ops::Range<usize>,
    pub line: usize,
    pub preview: String,
    pub stamp: Option<String>,
    pub disk_offsets: bool,
    pub encoding_hint: Option<crate::encoding::Encoding>,
}

/// The line around the match at `at`, cut to fit into a list of results.
fn preview<T: Text + ?Sized>(text: &T, at: usize) -> String {
    let mut buffer = String::new();
    // A character takes up to four bytes.
    let before = text.read(at.saturating_sub(45 * 4)..at, &mut buffer);
    let before = before.chars().rev().take(45).take_while(|&c| c != '\n');
    let before = before.collect::<Vec<_>>();
    let mut preview = before.iter().rev().collect::<String>();
    let room = 140 - before.len();
    let after = text.read(at..(at + room * 4).min(text.size()), &mut buffer);
    preview.extend(after.chars().take(room).take_while(|&c| c != '\n'));
    preview.trim().to_owned()
}

impl Query {
    pub fn new(
        needle: &str,
        mode: Mode,
        case: bool,
        word: bool,
    ) -> std::result::Result<Self, String> {
        let regex = pattern(needle, mode, case, word)?;
        let mut query = Self {
            regex,
            mode,
            case,
            by_line: false,
        };
        query.by_line = query.line_local();
        Ok(query)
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
        folder(root, self, filters, recursive, cancelled).map_err(|e| e.to_string())
    }

    pub fn hits(&self, text: &str, scope: Range<usize>, limit: usize) -> Vec<Hit> {
        self.try_hits(text, scope, limit, || false)
            .unwrap_or_default()
    }

    pub fn try_hits<T: Text + ?Sized>(
        &self,
        text: &T,
        scope: Range<usize>,
        limit: usize,
        cancelled: impl Fn() -> bool,
    ) -> std::result::Result<Vec<Hit>, String> {
        self.try_hits_where(text, scope, limit, |_| true, cancelled)
    }

    /// Keep matches starting on eligible one-based lines. Filter before
    /// counting results, retaining full document context for regex anchors.
    pub fn try_hits_where<T: Text + ?Sized>(
        &self,
        text: &T,
        scope: Range<usize>,
        limit: usize,
        include: impl Fn(usize) -> bool,
        cancelled: impl Fn() -> bool,
    ) -> std::result::Result<Vec<Hit>, String> {
        if !text.covers(&scope) {
            return Err("Invalid selection".into());
        }
        let mut hits = Vec::new();
        if limit == 0 {
            return Ok(hits);
        }
        let (mut at, mut line) = (0, 1);
        self.scan(text, &scope, scope.clone(), cancelled, |range| {
            line += text.breaks(at..range.start);
            at = range.start;
            if include(line) {
                hits.push(Hit {
                    preview: preview(text, at),
                    range,
                    line,
                    stamp: None,
                    disk_offsets: false,
                    encoding_hint: None,
                });
            }
            Ok(hits.len() == limit)
        })?;
        Ok(hits)
    }

    pub fn matching_ranges<T: Text + ?Sized>(
        &self,
        text: &T,
        scope: Range<usize>,
        limit: usize,
        cancelled: impl Fn() -> bool,
    ) -> std::result::Result<Vec<Range<usize>>, String> {
        if !text.covers(&scope) {
            return Err("Invalid selection".into());
        }
        let mut ranges = Vec::new();
        self.scan(text, &scope, scope.clone(), cancelled, |range| {
            if range.is_empty() {
                return Ok(false);
            }
            if ranges.len() >= limit {
                return Err(format!("Over {limit} matches. Narrow your search."));
            }
            ranges.push(range);
            Ok(false)
        })?;
        Ok(ranges)
    }

    pub fn count_matches<T: Text + ?Sized>(
        &self,
        text: &T,
        scope: Range<usize>,
        cancelled: impl Fn() -> bool,
    ) -> std::result::Result<usize, String> {
        if !text.covers(&scope) {
            return Err("Invalid selection".into());
        }
        let mut count = 0;
        self.scan(text, &scope, scope.clone(), cancelled, |_| {
            count += 1;
            Ok(false)
        })?;
        Ok(count)
    }

    /// Replace only an exact match. A substring that merely looks like a match
    /// outside of its surrounding text must not be changed.
    pub fn replacement_at<T: Text + ?Sized>(
        &self,
        text: &T,
        range: std::ops::Range<usize>,
        replacement: &str,
    ) -> std::result::Result<Option<String>, String> {
        if !text.covers(&range) {
            return Err("Invalid selection".into());
        }
        let template = self.template(replacement)?;
        let context = if self.by_line {
            text.line_start(range.start)..text.next_line(range.end)
        } else {
            0..text.size()
        };
        let range = range.start - context.start..range.end - context.start;
        let mut buffer = String::new();
        let context = text.read(context, &mut buffer);
        let Some(cap) = self.regex.captures_at(context, range.start)? else {
            return Ok(None);
        };
        if cap.range() != range {
            return Ok(None);
        }
        if replacement.len() > 65536 {
            return Err("Replacement too long".into());
        }
        let mut out = String::new();
        template.expand(&cap, &mut out)?;
        Ok(Some(out))
    }

    /// Zero-based physical lines touched by a match, without building result previews.
    /// A trailing LF does not create an extra line to copy or remove.
    pub fn matching_rows<T: Text + ?Sized>(
        &self,
        text: &T,
        scope: std::ops::Range<usize>,
        limit: usize,
        cancelled: impl Fn() -> bool,
    ) -> std::result::Result<Vec<usize>, String> {
        if !text.covers(&scope) {
            return Err("Invalid selection".into());
        }
        let mut rows = Vec::new();
        let (mut at, mut line) = (0, 0);
        self.scan(text, &scope, scope.clone(), cancelled, |range| {
            if range.start == scope.end && (scope.is_empty() || text.ends_line(&scope)) {
                return Ok(true);
            }
            line += text.breaks(at..range.start);
            at = range.start;
            // The newline belongs to the line it ends.
            let end = line + text.breaks(range.clone()) - usize::from(text.ends_line(&range));
            let first = line + usize::from(rows.last() == Some(&line));
            if first <= end {
                if rows.len() + end + 1 - first > limit {
                    return Err(format!("Over {limit} matching lines. Narrow your search."));
                }
                rows.extend(first..=end);
            }
            Ok(false)
        })?;
        Ok(rows)
    }

    fn template(&self, replacement: &str) -> std::result::Result<Template, String> {
        match self.mode {
            Mode::Regex => Template::parse(&self.regex, replacement, true),
            Mode::Escaped => Ok(Template::literal(escaped(replacement))),
            Mode::Literal => Ok(Template::literal(replacement.to_owned())),
        }
    }

    pub fn replace(
        &self,
        text: &str,
        replacement: &str,
    ) -> std::result::Result<(String, usize), String> {
        self.replace_cancelled(text, replacement, || false)
    }

    pub fn replace_cancelled(
        &self,
        text: &str,
        replacement: &str,
        cancelled: impl Fn() -> bool,
    ) -> std::result::Result<(String, usize), String> {
        let mut out = String::new();
        let mut previous = 0;
        let count = self.expand(
            text,
            0..text.len(),
            replacement,
            cancelled,
            |range, _, new| {
                out.push_str(&text[previous..range.start]);
                out.push_str(new);
                previous = range.end;
            },
        )?;
        out.push_str(&text[previous..]);
        Ok((out, count))
    }

    /// The edits that replace every match in `scope`, and how many matches
    /// there are. A match that equals its replacement needs no edit.
    pub fn replacements<T: Text + ?Sized>(
        &self,
        text: &T,
        scope: Range<usize>,
        replacement: &str,
        cancelled: impl Fn() -> bool,
    ) -> std::result::Result<(Vec<Edit>, usize), String> {
        let mut edits = Vec::new();
        let count = self.expand(text, scope, replacement, cancelled, |range, old, new| {
            if old != new {
                edits.push((range, new.to_owned()));
            }
        })?;
        Ok((edits, count))
    }

    /// Visit every match in `scope` with its text and its replacement.
    fn expand<T: Text + ?Sized>(
        &self,
        text: &T,
        scope: Range<usize>,
        replacement: &str,
        cancelled: impl Fn() -> bool,
        mut visit: impl FnMut(Range<usize>, &str, &str),
    ) -> std::result::Result<usize, String> {
        if replacement.len() > 65536 {
            return Err("Replacement too long".into());
        }
        if !text.covers(&scope) {
            return Err("Invalid selection".into());
        }
        let mut count = 0;
        let template = self.template(replacement)?;
        // Bound expansion independently of untouched input. A late match in
        // a large file should cost the same budget as one at the beginning.
        let mut expanded = String::new();
        let mut expansion = 0;
        self.blocks(
            text,
            &scope,
            scope.clone(),
            &cancelled,
            |block, start, limit| {
                for cap in self.regex.captures_iter(block) {
                    if cancelled() {
                        return Err("Cancelled".into());
                    }
                    let cap = cap?;
                    let m = cap.range();
                    if start + m.start >= limit {
                        break;
                    }
                    count += 1;
                    if count > 50000 {
                        return Err("Over 50,000 matches. Narrow your search.".into());
                    }
                    expanded.clear();
                    template.expand(&cap, &mut expanded)?;
                    expansion += expanded.len();
                    if expansion > syntax::MAX_OUTPUT {
                        return Err("Replacement expansion exceeds 16 MiB".into());
                    }
                    visit(start + m.start..start + m.end, &block[m], &expanded);
                }
                Ok(false)
            },
        )?;
        Ok(count)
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
        let all = 0..text.len();
        assert_eq!(q.count_matches(text, all.clone(), || false).unwrap(), 2);
        assert_eq!(q.count_matches(text, 5..9, || false).unwrap(), 1);
        assert!(q.count_matches(text, all, || true).is_err());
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
    fn lookaround_preserves_crlf_anchors_and_exact_match_context() {
        let text = "🦀 key=one\r\nkey=skip\rkey=two!\nkey=three\r\n";
        let q = Query::new(r"(?<=key=)(?!skip).+(?=$)", Mode::Regex, true, false).unwrap();
        let ranges = q.matching_ranges(text, 0..text.len(), 3, || false).unwrap();
        assert_eq!(
            ranges
                .iter()
                .map(|range| &text[range.clone()])
                .collect::<Vec<_>>(),
            ["one", "two!", "three"]
        );
        assert_eq!(
            q.step(text, ranges[0].clone(), false, false, false, || false)
                .unwrap(),
            Some(ranges[1].clone())
        );
        assert_eq!(
            q.replacement_at(text, ranges[0].clone(), "$&!").unwrap(),
            Some("one!".into())
        );
        assert_eq!(q.replacement_at("one", 0..3, "$&!").unwrap(), None);
        assert!(q.matching_ranges(text, 0..text.len(), 2, || false).is_err());
        assert_eq!(
            Query::new(r"(?<!-)key(?==)", Mode::Regex, true, false)
                .unwrap()
                .count_matches("🦀 key= -key= key!", 0..20, || false)
                .unwrap(),
            1
        );
        let dot_all = Query::new(r"(?s:(?<=start).+(?=end))", Mode::Regex, true, false).unwrap();
        assert_eq!(
            dot_all.replace("start\r\nend", "|$0|").unwrap(),
            ("start|\r\n|end".into(), 1)
        );
        assert!(Query::new(r"(?<=a+)b", Mode::Regex, true, false).is_err());
    }

    #[test]
    fn numbered_and_named_pattern_backreferences_have_independent_replacements() {
        let text = "🦀 Ada ada\r\nLovelace lovelace\r\nGrace gina";
        let numbered = Query::new(r"(\w+)\h+\1", Mode::Regex, false, true).unwrap();
        assert_eq!(
            numbered.replace(text, r"\U$1\E").unwrap(),
            ("🦀 ADA\r\nLOVELACE\r\nGrace gina".into(), 2)
        );
        let named = Query::new(r"^(?<name>\w+)\h+\k<name>$", Mode::Regex, false, false).unwrap();
        assert_eq!(
            named.replace(text, r"\u${name}").unwrap(),
            ("🦀 Ada ada\r\nLovelace\r\nGrace gina".into(), 1)
        );
        assert!(named.replace(text, "$missing").is_err());
        assert!(
            Query::new(r"(\w+)\h+\1", Mode::Regex, true, true)
                .unwrap()
                .try_hits(text, 0..text.len(), 50, || false)
                .unwrap()
                .is_empty()
        );
        let native = run(
            &json!({
                "op": "find", "mode": "Regex", "case": false,
                "query": r"(\w+)\h+\1", "text": "🦀 Ada ada", "replacement": r"\U\1"
            }),
            Path::new(""),
        )
        .unwrap();
        assert_eq!(native["matches"], json!([[3, 7, "ADA"]]));
    }

    #[test]
    fn zero_width_captures_expansion_and_cancellation() {
        let q = Query::new(r"(?=(é))", Mode::Regex, true, false).unwrap();
        let text = "éé";
        assert_eq!(q.count_matches(text, 0..text.len(), || false).unwrap(), 2);
        assert_eq!(q.replace(text, "$1-").unwrap(), ("é-éé-é".into(), 2));
        assert_eq!(
            q.replacement_at(text, 2..2, "$1-").unwrap(),
            Some("é-".into())
        );
        assert_eq!(
            q.step(text, 0..0, false, true, true, || false).unwrap(),
            Some(2..2)
        );
        assert!(
            q.matching_ranges(text, 0..text.len(), 0, || false)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            q.try_hits(text, 0..text.len(), 10, || true).unwrap_err(),
            "Cancelled"
        );
        assert_eq!(
            q.replace_cancelled(text, "$1", || true).unwrap_err(),
            "Cancelled"
        );
    }

    #[test]
    fn backtracking_limit_is_a_search_error() {
        let q = Query::new(r"^((a|aa)+)\1$", Mode::Regex, true, false).unwrap();
        let text = format!("{}x", "a".repeat(80));
        let text = text.as_str();
        for error in [
            q.try_hits(text, 0..text.len(), 10, || false).unwrap_err(),
            q.count_matches(text, 0..text.len(), || false).unwrap_err(),
            q.replace(text, "$1").unwrap_err(),
        ] {
            assert!(error.to_lowercase().contains("backtrack"), "{error}");
        }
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
        let text = text.as_str();
        let q = Query::new("a", Mode::Literal, true, false).unwrap();
        assert_eq!(
            q.matching_rows(text, 0..text.len(), 601, || false)
                .unwrap()
                .len(),
            601
        );
        assert!(q.matching_rows(text, 0..text.len(), 600, || false).is_err());
        assert!(q.matching_rows(text, 0..text.len(), 601, || true).is_err());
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
