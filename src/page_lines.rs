//! Sparse CR, LF and CRLF index for the status bar. It reads no bytes beyond the displayed
//! page start and can be abandoned when a different tab or page becomes active.
use crate::{
    document::Source,
    files::{self, Utf16},
};
use std::collections::BTreeMap;

#[derive(Default, Clone)]
pub struct PageLines {
    stamp: String,
    offsets: BTreeMap<u64, u64>,
}

impl PageLines {
    pub fn first_line(&mut self, source: &Source, cancelled: impl Fn() -> bool) -> Option<u64> {
        let start = source.page()?.start;
        if self.stamp != source.stamp() {
            self.offsets.clear();
            self.stamp = source.stamp().to_owned();
        }
        let (&base, &line) = self.offsets.range(..=start).next_back().unwrap_or((&0, &1));
        if base == start {
            return Some(line);
        }
        let file = files::open_regular(source.path()).ok()?;
        if files::version(&file.metadata().ok()?) != self.stamp {
            return None;
        }
        let mut buf = vec![0u8; files::PAGE];
        let mut offset = base;
        let mut current = line;
        let mut checkpoint = base;
        let codec = Utf16::for_encoding(source.encoding());
        while offset < start {
            if cancelled() {
                return None;
            }
            let bytes = files::line_chunk(&file, offset, start, &mut buf, codec).ok()?;
            current += files::line_ends(bytes, codec).count() as u64;
            offset += bytes.len() as u64;
            if offset == start || offset - checkpoint >= 4 * 1024 * 1024 {
                checkpoint = offset;
                if self.offsets.len() >= 4096 {
                    self.offsets.pop_first();
                }
                self.offsets.insert(offset, current);
            }
        }
        files::verify_open(&file, source.path(), &self.stamp, "File changed").ok()?;
        Some(current)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mixed_breaks_survive_chunk_edges_search_and_absolute_navigation() {
        use crate::search::{Mode, Query};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("classic.log");
        for (enc, width, bom) in [
            ("UTF-8", 1, 0),
            ("UTF-8 BOM", 1, 3),
            ("UTF-16 LE", 2, 2),
            ("UTF-16 BE", 2, 2),
        ] {
            // First CRLF crosses the navigation scanner boundary, second CR
            // ends a physical page. Include non-newline UTF-16 units with 0x0D.
            let prefix = "A".repeat(files::PAGE / width - 1);
            let first = format!("{prefix}\r\n");
            let padding = (2 * files::PAGE - files::encode(&first, enc).unwrap().len()) / width - 1;
            let body = format!(
                "{first}{}\r🦀\rneedle\r\r\n\u{0d0a}\n{}\r",
                "B".repeat(padding),
                "x".repeat(300_000)
            );
            let original = files::encode(&body, enc).unwrap();
            std::fs::write(&path, &original).unwrap();
            let source = Source::open_editor(&path).unwrap().0;
            assert_eq!(
                source.line_hit(2, || false).unwrap().range.start,
                files::PAGE + bom + width
            );
            assert!(source.read_offset((files::PAGE + bom) as u64).is_err());
            let (page, text) = source.read_page(2).unwrap();
            assert!(text.starts_with("🦀\nneedle\n\r\n\u{0d0a}\n"));
            let mut index = PageLines::default();
            let last = source
                .read_page(source.page().unwrap().count - 1)
                .unwrap()
                .0;
            assert_eq!(index.first_line(&last, || false), Some(7));
            assert_eq!(index.first_line(&page, || false), Some(3));
            let result = Query::new("needle", Mode::Literal, true, false)
                .unwrap()
                .paged(&source, 10, || false)
                .unwrap();
            assert_eq!(result.len(), 1);
            let hit = &result[0];
            assert_eq!(hit.line, 4);
            assert_eq!(
                hit.range.start,
                source.line_hit(4, || false).unwrap().range.start
            );
            let found = source.read_match(hit).unwrap();
            assert_eq!(&found.text[found.range], "needle");
            assert_eq!(
                source.line_hit(8, || false).unwrap().range.start,
                original.len()
            );
            assert!(source.line_hit(9, || false).is_err());
            assert_eq!(std::fs::read(&path).unwrap(), original);
        }
    }

    #[test]
    fn page_lines_handle_both_byte_orders_reverse_jumps_and_revisions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("log");
        let mut index = PageLines::default();
        for enc in ["UTF-8 BOM", "UTF-16 LE", "UTF-16 BE"] {
            let text = format!("{}{}", "ç🦀\r\n".repeat(12_000), "x".repeat(300_000));
            std::fs::write(&path, files::encode(&text, enc).unwrap()).unwrap();
            let source = Source::open_editor(&path).unwrap().0;
            let (last, _) = source.read_page(source.page().unwrap().count - 1).unwrap();
            assert!(index.first_line(&last, || true).is_none());
            assert_eq!(index.first_line(&last, || false), Some(12_001));
            assert_eq!(index.first_line(&source, || false), Some(1));
            let (next, _) = source.read_page(1).unwrap();
            let char_bytes = if enc.starts_with("UTF-16") { 10 } else { 8 };
            let bom = if char_bytes == 10 { 2 } else { 3 };
            assert_eq!(
                index.first_line(&next, || false),
                Some(1 + (next.page().unwrap().start - bom) / char_bytes)
            );
        }
    }
}
