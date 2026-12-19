//! Streaming search over UTF-8 files. Match ranges are physical file offsets.
use super::{Hit, Query};
use crate::{
    document::Source,
    files::{PAGE, version},
};
use std::{fs, io::Read};

impl Query {
    pub fn paged(
        &self,
        source: &Source,
        limit: usize,
        cancelled: impl Fn() -> bool,
    ) -> Result<Vec<Hit>, String> {
        let width = self
            .paged_width()
            .ok_or("Use a bounded pattern for paged files, e.g. .{0,80} instead of .*")?;
        self.scan_pages(source, limit, width, false, cancelled)
    }

    pub(super) fn paged_width(&self) -> Option<usize> {
        // Reserve a complete trailing match plus context for Unicode boundaries.
        // An unbounded expression cannot be answered reliably with fixed overlap.
        regex_syntax::ParserBuilder::new()
            .case_insensitive(!self.case)
            .multi_line(true)
            .crlf(self.mode == super::Mode::Regex)
            .build()
            .parse(self.regex.as_str())
            .ok()?
            .properties()
            .maximum_len()
            .filter(|n| *n <= PAGE - 8)
    }

    pub(super) fn scan_pages(
        &self,
        source: &Source,
        limit: usize,
        width: usize,
        one_per_line: bool,
        cancelled: impl Fn() -> bool,
    ) -> Result<Vec<Hit>, String> {
        let page = source.page().ok_or("Expected a paged file")?;
        let mut file = fs::File::open(source.path()).map_err(|e| e.to_string())?;
        let changed = "File changed on disk. Close and reopen it.";
        let metadata = file.metadata().map_err(|e| e.to_string())?;
        if !metadata.is_file()
            || version(&metadata) != source.stamp()
            || metadata.len() != page.size
        {
            return Err(changed.into());
        }
        let mut hits = vec![];
        let mut buf = vec![0; PAGE + width + 16];
        let (mut base, mut filled, mut cursor, mut line) = (0usize, 0usize, 0usize, 1usize);
        let size = usize::try_from(page.size).map_err(|_| "File too large")?;
        let mut last_end = None;
        while hits.len() < limit {
            if cancelled() {
                return Err("Search cancelled".into());
            }
            let n = (size - base).min(buf.len());
            file.read_exact(&mut buf[filled..n])
                .map_err(|e| e.to_string())?;
            let eof = base + n == size;
            let skip = if base == 0 && buf[..n].starts_with(b"\xef\xbb\xbf") {
                3
            } else {
                0
            };
            let text = match std::str::from_utf8(&buf[skip..n]) {
                Ok(s) => s,
                Err(e) if !eof && e.error_len().is_none() => {
                    std::str::from_utf8(&buf[skip..skip + e.valid_up_to()]).unwrap()
                }
                Err(_) => return Err("Paged search requires valid UTF-8".into()),
            };
            if text.as_bytes().contains(&0) {
                return Err("Binary data or embedded NUL".into());
            }
            let origin = base + skip;
            let cut = if eof {
                text.len()
            } else {
                text.floor_char_boundary(PAGE)
            };
            let mut scanned = cursor.saturating_sub(origin);
            let mut next = scanned;
            while next <= text.len() && hits.len() < limit {
                let Some(m) = self.regex.find_at(text, next) else {
                    break;
                };
                if !eof && m.start() >= cut {
                    break;
                }
                let start = origin + m.start();
                let end = origin + m.end();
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
                if one_per_line && hits.last().is_some_and(|h: &Hit| h.line == line) {
                    continue;
                }
                let from = text.ceil_char_boundary(m.start().saturating_sub(45));
                let to = text.floor_char_boundary((m.start() + 140).min(text.len()));
                let preview = format!(
                    "{}{}",
                    text[from..m.start()].rsplit('\n').next().unwrap(),
                    text[m.start()..to].split('\n').next().unwrap()
                );
                hits.push(Hit {
                    range: start..end,
                    line,
                    preview: preview.trim().to_owned(),
                    stamp: Some(source.stamp().into()),
                });
            }
            if eof || hits.len() >= limit {
                break;
            }
            let resume = cut.max(next);
            line += memchr::memchr_iter(b'\n', &text.as_bytes()[scanned..resume]).count();
            cursor = origin + resume;
            // Keep the preceding scalar so ^, \A and word boundaries see context.
            let drop = skip + text.floor_char_boundary(cut - 4);
            buf.copy_within(drop..n, 0);
            filled = n - drop;
            base += drop;
        }
        if version(&file.metadata().map_err(|e| e.to_string())?) != source.stamp()
            || version(&fs::metadata(source.path()).map_err(|e| e.to_string())?) != source.stamp()
        {
            return Err(changed.into());
        }
        Ok(hits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::Mode;
    fn fixture(text: &str) -> (tempfile::TempDir, Source) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.log");
        fs::write(&path, text).unwrap();
        let source = Source::open_editor(&path).unwrap().0;
        assert!(source.page().is_some());
        (dir, source)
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
            assert_eq!(page.source.page().unwrap().extended, term.contains("BEGIN"));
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
            assert_eq!(page.extended, start == offsets[0]);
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
                .is_err()
        );
        fs::write(file.path(), "new").unwrap();
        assert!(file.read_match(&hits[0]).is_err());
        assert!(query.paged(&file, 3, || false).is_err());
    }
}
