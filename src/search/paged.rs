//! Streaming search over UTF-8 and UTF-16 files. Match ranges are physical file offsets.
use super::{Hit, Query};
use crate::{
    document::{SEARCH_BUFFER_LIMIT, Source},
    files::{self, PAGE, Utf16, version},
};
use std::{borrow::Cow, io::Read};

// Directory search skips unreadable files, but should never silently
// suppress a failing pattern or count it as a file decoding problem.
#[derive(Debug)]
pub(super) enum ScanError {
    File(String),
    Pattern(String),
    NeedsStream,
}

impl From<String> for ScanError {
    fn from(reason: String) -> Self {
        Self::File(reason)
    }
}

impl From<&str> for ScanError {
    fn from(reason: &str) -> Self {
        Self::File(reason.into())
    }
}

const MAX_WIDTH: usize = 1 << 20;
const MAX_LINE_WINDOW: usize = (8 << 20) + 16;
const NEEDS_STREAM: &str = "This pattern needs the whole file (limit 64 MiB) or a line exceeds the 8 MiB scan window. Use a bounded pattern or search the current page.";

struct DecodedWindow<'a> {
    text: Cow<'a, str>,
    // Sparse UTF-8 / physical byte pairs keep the offset index small for long lines.
    offsets: Vec<(usize, usize)>,
    utf16: bool,
}

impl<'a> DecodedWindow<'a> {
    fn new(
        bytes: &'a [u8],
        utf16: Option<Utf16>,
        eof: bool,
        source: &Source,
    ) -> Result<Self, String> {
        let mut offsets = Vec::new();
        let text = if source.single_byte() {
            let decoded =
                files::decode_body(bytes, source.encoding()).map_err(|e| e.to_string())?;
            offsets.extend(
                decoded
                    .char_indices()
                    .enumerate()
                    .step_by(128)
                    .map(|(disk, (i, _))| (i, disk)),
            );
            offsets.push((decoded.len(), bytes.len()));
            Cow::Owned(decoded)
        } else if let Some(codec) = utf16 {
            let mut end = bytes.len();
            if !eof && end >= 2 && (0xd800..=0xdbff).contains(&codec.unit(&bytes[end - 2..])) {
                end -= 2;
            }
            let mut text = String::new();
            let mut disk = 0;
            for (i, ch) in char::decode_utf16(
                bytes[..end]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|p| codec.unit(p)),
            )
            .enumerate()
            {
                let ch = ch.map_err(|_| "Paged search requires valid UTF-16")?;
                if i % 128 == 0 {
                    offsets.push((text.len(), disk));
                }
                disk += ch.len_utf16() * 2;
                text.push(ch);
            }
            offsets.push((text.len(), disk));
            Cow::Owned(text)
        } else {
            let text = match std::str::from_utf8(bytes) {
                Ok(s) => s,
                Err(e) if !eof && e.error_len().is_none() => {
                    std::str::from_utf8(&bytes[..e.valid_up_to()]).unwrap()
                }
                Err(_) => return Err("Paged search requires valid UTF-8".into()),
            };
            Cow::Borrowed(text)
        };
        if text.as_bytes().contains(&0) {
            return Err("Binary data or embedded NUL".into());
        }
        let text = files::page_lines(&text).map(Cow::Owned).unwrap_or(text);
        Ok(Self {
            text,
            offsets,
            utf16: utf16.is_some(),
        })
    }

    fn disk_offset(&self, offset: usize) -> usize {
        if self.offsets.is_empty() {
            return offset;
        }
        let i = self.offsets.partition_point(|&(text, _)| text <= offset);
        let (start, disk) = self.offsets[i - 1];
        let tail = &self.text[start..offset];
        disk + if self.utf16 {
            tail.encode_utf16().count() * 2
        } else {
            tail.chars().count()
        }
    }

    fn text_offset(&self, offset: usize) -> usize {
        if self.offsets.is_empty() {
            return offset;
        }
        let i = self.offsets.partition_point(|&(_, disk)| disk <= offset);
        let (start, mut disk) = self.offsets[i - 1];
        let mut text = start;
        for ch in self.text[start..].chars() {
            if disk >= offset {
                break;
            }
            disk += if self.utf16 { ch.len_utf16() * 2 } else { 1 };
            text += ch.len_utf8();
        }
        text
    }
}

impl Query {
    pub fn paged(
        &self,
        source: &Source,
        limit: usize,
        cancelled: impl Fn() -> bool,
    ) -> Result<Vec<Hit>, String> {
        self.paged_where(source, limit, |_| true, cancelled)
    }

    /// Apply a result-line filter before truncation, using physical offsets
    /// and the same streaming or buffered scan as a regular paged search.
    pub fn paged_where(
        &self,
        source: &Source,
        limit: usize,
        include: impl Fn(usize) -> bool,
        cancelled: impl Fn() -> bool,
    ) -> Result<Vec<Hit>, String> {
        self.scan_pages_where(source, limit, self.paged_width(), include, cancelled)
            .map_err(|error| match error {
                ScanError::File(e) | ScanError::Pattern(e) => e,
                ScanError::NeedsStream => NEEDS_STREAM.into(),
            })
    }

    pub(super) fn paged_width(&self) -> Option<usize> {
        // Reserve a complete trailing match plus context for Unicode boundaries.
        // An unbounded expression cannot be answered reliably with fixed overlap.
        regex_syntax::ParserBuilder::new()
            .case_insensitive(!self.case)
            .multi_line(true)
            .crlf(self.mode == super::Mode::Regex)
            .build()
            .parse(self.regex.regular()?.as_str())
            .ok()?
            .properties()
            .maximum_len()
            .filter(|n| *n <= MAX_WIDTH)
    }

    pub(super) fn scan_pages(
        &self,
        source: &Source,
        limit: usize,
        width: Option<usize>,
        cancelled: impl Fn() -> bool,
    ) -> Result<Vec<Hit>, ScanError> {
        self.scan_pages_where(source, limit, width, |_| true, cancelled)
    }

    fn buffered_hits(
        &self,
        source: &Source,
        raw: Vec<u8>,
        limit: usize,
        include: impl Fn(usize) -> bool,
        cancelled: impl Fn() -> bool,
    ) -> Result<Vec<Hit>, ScanError> {
        let (mut text, _) = files::decode(&raw, source.encoding()).map_err(|e| e.to_string())?;
        drop(raw);
        if let Some(normalized) = files::page_lines(&text) {
            text = normalized;
        }
        let mut hits = self
            .try_hits_where(text.as_str(), 0..text.len(), limit, include, &cancelled)
            .map_err(ScanError::Pattern)?;
        let mut previous = 0;
        let mut disk = source.content_start();
        for hit in &mut hits {
            if cancelled() {
                return Err("Search cancelled".into());
            }
            for offset in [&mut hit.range.start, &mut hit.range.end] {
                let part = &text[previous..*offset];
                disk += if source.single_byte() {
                    part.chars().count()
                } else if Utf16::for_encoding(source.encoding()).is_some() {
                    part.encode_utf16().count() * 2
                } else {
                    part.len()
                };
                previous = *offset;
                *offset = disk;
            }
            hit.disk_offsets = true;
            hit.stamp = Some(source.stamp().to_owned());
        }
        if cancelled() {
            return Err("Search cancelled".into());
        }
        Ok(hits)
    }

    fn scan_pages_where(
        &self,
        source: &Source,
        limit: usize,
        width: Option<usize>,
        include: impl Fn(usize) -> bool,
        cancelled: impl Fn() -> bool,
    ) -> Result<Vec<Hit>, ScanError> {
        let page = source.page().ok_or("Expected a paged file")?;
        let utf16 = Utf16::for_encoding(source.encoding());
        if utf16.is_some() && !page.size.is_multiple_of(2) {
            return Err("Odd UTF-16 length".into());
        }
        if width.is_none() && page.size <= SEARCH_BUFFER_LIMIT {
            let mut file = files::open_regular(source.path()).map_err(|e| e.to_string())?;
            let changed = "File changed on disk. Close and reopen it.";
            let metadata = file.metadata().map_err(|e| e.to_string())?;
            if !metadata.is_file()
                || version(&metadata) != source.stamp()
                || metadata.len() != page.size
            {
                return Err(changed.into());
            }
            // Fixed overlap cannot prove where a greedy expression ends.
            // Decode once within a known byte budget and map only returned
            // hits, avoiding a per-codepoint index for multi-MiB UTF-16.
            if cancelled() {
                return Err("Search cancelled".into());
            }
            let mut raw = vec![0; page.size as usize];
            for chunk in raw.chunks_mut(PAGE) {
                if cancelled() {
                    return Err("Search cancelled".into());
                }
                file.read_exact(chunk).map_err(|e| e.to_string())?;
            }
            let hits = self.buffered_hits(source, raw, limit, include, cancelled)?;
            files::verify_open(&file, source.path(), source.stamp(), changed)
                .map_err(|e| e.to_string())?;
            return Ok(hits);
        }
        let mut hits = vec![];
        if limit == 0 {
            return Ok(hits);
        }
        self.stream_matches(source, width, cancelled, |text, range, disk, line| {
            if !include(line) {
                return Ok(false);
            }
            let from = text.ceil_char_boundary(range.start.saturating_sub(45));
            let to = text.floor_char_boundary((range.start + 140).min(text.len()));
            let preview = format!(
                "{}{}",
                text[from..range.start].rsplit('\n').next().unwrap(),
                text[range.start..to].split('\n').next().unwrap()
            );
            hits.push(Hit {
                range: disk,
                line,
                preview: preview.trim().to_owned(),
                stamp: Some(source.stamp().into()),
                disk_offsets: true,
                encoding_hint: None,
            });
            Ok(hits.len() >= limit)
        })?;
        Ok(hits)
    }

    // Unbounded repetitions are safe at complete line cuts only when no
    // branch can consume LF and no absolute anchor can see an artificial edge.
    pub(super) fn line_local(&self) -> bool {
        use regex_syntax::hir::{Class, Hir, HirKind, Look};
        fn local(h: &Hir) -> bool {
            match h.kind() {
                HirKind::Literal(l) => !l.0.contains(&b'\n'),
                HirKind::Class(Class::Unicode(c)) => {
                    !c.iter().any(|r| r.start() <= '\n' && r.end() >= '\n')
                }
                HirKind::Class(Class::Bytes(c)) => {
                    !c.iter().any(|r| r.start() <= 10 && r.end() >= 10)
                }
                HirKind::Look(Look::Start | Look::End) => false,
                k => k.subs().iter().all(local),
            }
        }
        let Some(regex) = self.regex.regular() else {
            return false;
        };
        regex_syntax::ParserBuilder::new()
            .case_insensitive(!self.case)
            .multi_line(true)
            .crlf(self.mode == super::Mode::Regex)
            .build()
            .parse(regex.as_str())
            .is_ok_and(|h| local(&h))
    }

    pub(super) fn stream_matches(
        &self,
        source: &Source,
        width: Option<usize>,
        cancelled: impl Fn() -> bool,
        mut visit: impl FnMut(
            &str,
            std::ops::Range<usize>,
            std::ops::Range<usize>,
            usize,
        ) -> Result<bool, String>,
    ) -> Result<(), ScanError> {
        let page = source.page().ok_or("Expected a paged file")?;
        let utf16 = Utf16::for_encoding(source.encoding());
        let factor = if utf16.is_some() { 2 } else { 1 };
        let block = PAGE.max(width.unwrap_or_default());
        let lines = width.is_none();
        if lines && !self.by_line {
            return Err(ScanError::NeedsStream);
        }
        let changed = "File changed during scan";
        let mut file = files::open_regular(source.path()).map_err(|e| e.to_string())?;
        let meta = file.metadata().map_err(|e| e.to_string())?;
        if version(&meta) != source.stamp() || meta.len() != page.size {
            return Err(changed.into());
        }
        let regex = self.regex.regular().ok_or("Expected a bounded pattern")?;
        let mut buf = vec![
            0;
            if lines {
                1024 * 1024 + 16
            } else {
                (block + width.unwrap_or_default() + 16) * factor
            }
        ];
        let (mut base, mut filled, mut cursor, mut line) = (0usize, 0usize, 0usize, 1usize);
        let size = usize::try_from(page.size).map_err(|_| "File too large")?;
        let mut last_end = None;
        'windows: loop {
            if cancelled() {
                return Err("Search cancelled".into());
            }
            let n = (size - base).min(buf.len());
            for chunk in buf[filled..n].chunks_mut(PAGE) {
                if cancelled() {
                    return Err("Search cancelled".into());
                }
                file.read_exact(chunk).map_err(|e| e.to_string())?;
            }
            let eof = base + n == size;
            let skip = if base == 0 { source.content_start() } else { 0 };
            let window = DecodedWindow::new(&buf[skip..n], utf16, eof, source)?;
            let text = &*window.text;
            let origin = base + skip;
            let cut = if eof {
                text.len()
            } else if lines {
                // Leave the final scalar undecided. A CR may precede an LF in the next read.
                let safe = text.floor_char_boundary(text.len().saturating_sub(1));
                if let Some(i) = text[..safe].rfind('\n') {
                    i + 1
                } else if buf.len() < MAX_LINE_WINDOW {
                    // Grow only when there is no complete line. Nothing was emitted
                    // from this window, so keep its bytes and retry at the same origin.
                    filled = n;
                    buf.resize((n * 2).min(MAX_LINE_WINDOW), 0);
                    continue;
                } else {
                    return Err(ScanError::NeedsStream);
                }
            } else {
                text.floor_char_boundary(block)
            };
            let mut scanned = window.text_offset(cursor.saturating_sub(origin));
            let mut next = scanned;
            while next <= text.len() {
                let Some(m) = regex.find_at(text, next) else {
                    break;
                };
                if cancelled() {
                    return Err("Search cancelled".into());
                }
                if !eof && m.start() >= cut {
                    break;
                }
                let start = origin + window.disk_offset(m.start());
                let end = origin + window.disk_offset(m.end());
                next = if m.is_empty() {
                    m.end() + text[m.end()..].chars().next().map_or(1, char::len_utf8)
                } else {
                    m.end()
                };
                if m.is_empty() && last_end == Some(start) {
                    continue;
                }
                line += memchr::memchr_iter(b'\n', &text.as_bytes()[scanned..m.start()]).count();
                scanned = m.start();
                last_end = Some(end);
                if visit(text, m.range(), start..end, line).map_err(ScanError::Pattern)? {
                    break 'windows;
                }
            }
            if eof {
                break;
            }
            let resume = cut.max(next);
            line += memchr::memchr_iter(b'\n', &text.as_bytes()[scanned..resume]).count();
            cursor = origin + window.disk_offset(resume);
            // Keep the preceding scalar so ^, \A and word boundaries see context.
            let drop = skip
                + window.disk_offset(if lines {
                    cut
                } else {
                    text.floor_char_boundary(cut - 4)
                });
            buf.copy_within(drop..n, 0);
            filled = n - drop;
            base += drop;
        }
        files::verify_open(&file, source.path(), source.stamp(), changed)
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::Mode;
    use std::fs;
    fn fixture(text: &str) -> (tempfile::TempDir, Source) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.log");
        fs::write(&path, text).unwrap();
        let source = Source::open_editor(&path).unwrap().0;
        assert!(source.page().is_some());
        (dir, source)
    }

    #[test]
    fn wider_bounded_multiline_pattern_crosses_page_and_can_be_cancelled() {
        let q = Query::new(r"STARTx{33000}\nEND", Mode::Regex, true, false).unwrap();
        let width = q.paged_width().unwrap();
        assert!(width * 2 > PAGE);
        let text = format!(
            "{}START{}\nEND{}",
            "p".repeat(PAGE - 2),
            "x".repeat(33000),
            "t".repeat(PAGE * 4)
        );
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("wide.txt");
        fs::write(&path, files::encode(&text, "UTF-16 LE").unwrap()).unwrap();
        let source = Source::open_editor(&path).unwrap().0;
        let expected = q.hits(&text, 0..text.len(), 10);
        let actual = q.paged(&source, 10, || false).unwrap();
        assert_eq!(actual.len(), 1);
        assert!(actual[0].disk_offsets);
        assert_eq!(
            actual[0].range,
            2 + expected[0].range.start * 2..2 + expected[0].range.end * 2
        );
        let calls = std::cell::Cell::new(0);
        let err = q
            .paged(&source, 10, || {
                calls.set(calls.get() + 1);
                calls.get() > 2
            })
            .unwrap_err();
        assert!(err.contains("cancelled"));
    }

    #[test]
    fn adaptive_window_stops_at_budget_without_partial_matches() {
        let (_d, source) = fixture(&"x".repeat(MAX_LINE_WINDOW + 64));
        let q = Query::new("^x+$", Mode::Regex, true, false).unwrap();
        let mut count = 0;
        let result = q.stream_matches(
            &source,
            None,
            || false,
            |_, _, _, _| {
                count += 1;
                Ok(false)
            },
        );
        assert!(matches!(result, Err(ScanError::NeedsStream)));
        assert_eq!(count, 0);
    }

    #[test]
    fn adaptive_stream_matches_buffer_offsets_anchors_and_captures() {
        let text = format!(
            "head\r\nBEGIN {}🦀 END\r\nBEGIN ü END\n",
            "a".repeat(1_100_000)
        );
        let q = Query::new(r"^BEGIN (.+) END$", Mode::Regex, true, false).unwrap();
        let buffered = q
            .try_hits(text.as_str(), 0..text.len(), 10, || false)
            .unwrap();
        assert_eq!(buffered.len(), 2);
        for codec in ["UTF-8 BOM", "UTF-16 BE", "UTF-16 LE"] {
            let d = tempfile::tempdir().unwrap();
            let path = d.path().join("long.txt");
            fs::write(&path, files::encode(&text, codec).unwrap()).unwrap();
            let source = Source::open_editor(&path).unwrap().0;
            let mut found = vec![];
            q.stream_matches(
                &source,
                None,
                || false,
                |part, range, disk, line| {
                    let replacement = q.replacement_at(part, range, "<$1>")?.unwrap();
                    found.push((disk, line, replacement));
                    Ok(false)
                },
            )
            .unwrap();
            assert_eq!(found.len(), buffered.len());
            for ((disk, line, replacement), hit) in found.into_iter().zip(&buffered) {
                let offset = |n| files::encode(&text[..n], codec).unwrap().len();
                assert_eq!(disk, offset(hit.range.start)..offset(hit.range.end));
                assert_eq!(line, hit.line);
                assert!(
                    replacement
                        == q.replacement_at(text.as_str(), hit.range.clone(), "<$1>")
                            .unwrap()
                            .unwrap()
                );
            }
        }
    }

    #[test]
    fn result_line_filter_runs_before_the_limit_on_pages_and_in_buffers() {
        let text = format!(
            "{}\n{}\r\n🦀 key KEY\nKEY",
            "x".repeat(300_000),
            "key ".repeat(6000)
        );
        let (_d, source) = fixture(&text);
        let q = Query::new("key", Mode::Literal, false, true).unwrap();
        let wanted = |n| n == 3;
        let paged = q.paged_where(&source, 2, wanted, || false).unwrap();
        let buffer = q
            .try_hits_where(text.as_str(), 0..text.len(), 2, wanted, || false)
            .unwrap();
        assert_eq!(paged.len(), 2);
        assert_eq!(buffer.len(), 2);
        for (page, hit) in paged.iter().zip(buffer) {
            assert_eq!(page.line, 3);
            assert_eq!(hit.line, 3);
            assert_eq!(page.range, hit.range);
            let loaded = source.read_match(page).unwrap();
            assert_eq!(&loaded.text[loaded.range], &text[hit.range]);
        }
        let q = Query::new(r"KEY\nKEY", Mode::Escaped, true, false).unwrap();
        assert_eq!(
            q.paged_where(&source, 2, wanted, || false).unwrap().len(),
            1
        );
        assert!(
            q.try_hits_where(text.as_str(), 0..text.len(), 2, |_| false, || true)
                .is_err()
        );
    }

    #[test]
    fn utf16_streaming_hits_use_absolute_disk_ranges() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wide.log");
        let text = format!(
            "{}🦀東京\r\n{}\n🦀東京",
            "a".repeat(PAGE / 2 - 2),
            "中".repeat(PAGE * 2)
        );
        let query = Query::new("🦀東京", Mode::Literal, true, false).unwrap();
        for encoding in ["UTF-16 LE", "UTF-16 BE"] {
            let bytes = crate::files::encode(&text, encoding).unwrap();
            fs::write(&path, &bytes).unwrap();
            let source = Source::open_editor(&path).unwrap().0;
            let hits = query.paged(&source, 10, || false).unwrap();
            assert_eq!(hits.iter().map(|h| h.line).collect::<Vec<_>>(), [1, 3]);
            assert_eq!(hits[0].range, PAGE - 2..PAGE + 6);
            let (editor, full, _) = source.edit_large_file().unwrap();
            for hit in hits {
                let page = source.read_match(&hit).unwrap();
                assert_eq!(&page.text[page.range], "🦀東京");
                let range = editor.editor_hit(&hit, full.chars()).unwrap();
                assert_eq!(&full[range], "🦀東京");
            }
        }
    }

    #[test]
    fn boundaries_match_whole_buffer() {
        let mut body = String::from("first\n");
        body.push_str(&" ".repeat(PAGE - body.len() - 5));
        body.push_str("🦀Foo\r\n");
        body.push_str(&"x".repeat(PAGE * 5));
        body.push_str("\nfoo\nFoo\n");
        let (_dir, file) = fixture(&format!("\u{feff}{body}"));
        for (pat, mode, word) in [
            ("🦀foo", Mode::Literal, false),
            ("foo", Mode::Literal, true),
            ("foo\\r\\n", Mode::Escaped, false),
            (r"foo\R", Mode::Regex, false),
            ("(?i)foo.{0,3}", Mode::Regex, false),
            ("^foo$|\\Afirst|\\z", Mode::Regex, false),
            ("x{4}\\n", Mode::Regex, false),
        ] {
            let query = Query::new(pat, mode, false, word).unwrap();
            let found = query.paged(&file, 500, || false).unwrap();
            let expected = query.hits(&body, 0..body.len(), 500);
            assert!(!expected.is_empty());
            assert_eq!(found.len(), expected.len(), "{pat}");
            for (hit, want) in found.iter().zip(expected) {
                assert_eq!(hit.range, want.range.start + 3..want.range.end + 3, "{pat}");
                assert_eq!(hit.line, want.line);
                let view = file.read_match(hit).unwrap();
                assert_eq!(&view.text[view.range], &body[want.range]);
            }
        }
    }

    #[test]
    fn crlf_and_spanning_selection() {
        let text = format!(
            "{}\r\nBEGIN{}END",
            "a".repeat(PAGE - 1),
            "b".repeat(PAGE * 5)
        );
        let (_dir, file) = fixture(&text);
        for term in ["a\r\nBEGIN", "\nBEGIN", "\r"] {
            let query = Query::new(term, Mode::Literal, true, false).unwrap();
            let hits = query.paged(&file, 2, || false).unwrap();
            assert_eq!(hits.len(), 1);
            let page = file.read_match(&hits[0]).unwrap();
            assert_eq!(&page.text[page.range], term);
            assert_eq!(
                page.source.page().unwrap().extra_pages != 0,
                term.contains("BEGIN")
            );
        }
    }

    #[test]
    fn search_eleven_mib_log_and_select_on_distant_pages() {
        let mut body = "00000 sample line for log test.\n".repeat(11 * 1024 * 1024 / 32);
        let offsets = [PAGE * 5 - 3, PAGE * 160 + 100];
        for start in offsets {
            body.replace_range(start..start + 7, "rustpad");
        }
        let (_dir, file) = fixture(&body);
        assert_eq!(file.page().unwrap().count, 176);
        let query = Query::new("RUSTPAD", Mode::Literal, false, false).unwrap();
        let hits = query.paged(&file, 500, || false).unwrap();
        assert_eq!(hits.len(), 2);
        for (hit, start) in hits.iter().zip(offsets) {
            assert_eq!(hit.range, start..start + 7);
            assert_eq!(
                hit.line,
                body[..start].bytes().filter(|&b| b == b'\n').count() + 1
            );
            let loaded = file.read_match(hit).unwrap();
            assert_eq!(&loaded.text[loaded.range], "rustpad");
            let page = loaded.source.page().unwrap();
            assert_eq!(page.index as usize, start / PAGE);
            assert_eq!(page.extra_pages != 0, start == offsets[0]);
        }
        let calls = std::cell::Cell::new(0);
        assert!(
            query
                .paged(&file, 500, || {
                    calls.set(calls.get() + 1);
                    calls.get() > 4
                })
                .is_err()
        );
        assert_eq!(calls.get(), 5);
    }

    #[test]
    fn buffered_matches_preserve_disk_offsets_across_pages_and_classic_breaks() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("buffered.log");
        let body = format!("🦀BEGIN東京END\r🦀BEGIN{}END\r\n東京", "字".repeat(145_000));
        let query = Query::new("BEGIN.*END", Mode::Regex, true, false).unwrap();
        for encoding in ["UTF-8 BOM", "UTF-16 BE", "UTF-16 LE"] {
            fs::write(&path, files::encode(&body, encoding).unwrap()).unwrap();
            let source = Source::open_editor(&path).unwrap().0;
            let hits = query.paged_where(&source, 1, |n| n == 2, || false).unwrap();
            assert_eq!(hits.len(), 1);
            let hit = &hits[0];
            assert_eq!(hit.line, 2);
            let start = files::encode("🦀BEGIN東京END\r🦀", encoding).unwrap().len();
            assert_eq!(hit.range.start, start);
            assert!(hit.range.len() > PAGE * 4);
            let found = source.read_match(hit).unwrap();
            assert_eq!(
                found.source.page().unwrap().extra_pages,
                (hit.range.end as u64 - 1) / PAGE as u64
            );
            assert_eq!(
                &found.text[found.range],
                body.split('\r').nth(1).unwrap().trim_start_matches('🦀')
            );
            let look = Query::new("(?<=🦀)BEGIN", Mode::Regex, true, false).unwrap();
            let both = look.paged(&source, 2, || false).unwrap();
            assert_eq!(both.len(), 2);
            assert_eq!(both[1].range.start, start);
            let calls = std::cell::Cell::new(0);
            assert!(
                query
                    .paged(&source, 10, || {
                        calls.set(calls.get() + 1);
                        calls.get() > 2
                    })
                    .unwrap_err()
                    .contains("cancelled")
            );
            fs::write(&path, "changed").unwrap();
            assert!(
                query
                    .paged(&source, 1, || false)
                    .unwrap_err()
                    .contains("changed")
            );
        }
    }

    #[test]
    fn oversized_files_keep_streaming_without_whole_file_allocations() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("oversized.log");
        fs::write(&path, vec![b'x'; PAGE * 2]).unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(SEARCH_BUFFER_LIMIT + 1)
            .unwrap();
        let source = Source::open_editor(&path).unwrap().0;
        let query = Query::new("(?s)x.*", Mode::Regex, true, false).unwrap();
        assert_eq!(query.paged(&source, 1, || false).unwrap_err(), NEEDS_STREAM);
        let direct = Query::new("xx", Mode::Literal, true, false).unwrap();
        assert_eq!(direct.paged(&source, 1, || false).unwrap()[0].range, 0..2);
        let scope = crate::search::FileScope {
            paths: vec![path],
            filters: String::new(),
            recursive: false,
            hidden: false,
            fallback: None,
        };
        let report = query.search_in(&scope, || false).unwrap();
        assert_eq!(report.skipped.unbounded, 1);
        assert!(report.skipped.summary().contains("64 MiB"));
    }

    #[test]
    fn cancellation_limits_and_rotation() {
        let (_dir, file) = fixture(&"x".repeat(PAGE * 6));
        let query = Query::new("x", Mode::Literal, true, false).unwrap();
        let hits = query.paged(&file, 3, || false).unwrap();
        assert_eq!(hits.len(), 3);
        assert!(query.paged(&file, 3, || true).is_err());
        assert!(
            Query::new("a.*b", Mode::Regex, true, false)
                .unwrap()
                .paged(&file, 3, || false)
                .unwrap()
                .is_empty()
        );
        fs::write(file.path(), "new").unwrap();
        assert!(file.read_match(&hits[0]).is_err());
        assert!(query.paged(&file, 3, || false).is_err());
    }
}
