//! Sparse LF index for the status bar. It reads no bytes beyond the displayed
//! page start and can be abandoned when a different tab or page becomes active.
use crate::{
    document::Source,
    files::{self, Utf16},
};
use std::{
    collections::BTreeMap,
    io::{Read, Seek, SeekFrom},
};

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
        let mut file = files::open_regular(source.path()).ok()?;
        if files::version(&file.metadata().ok()?) != self.stamp {
            return None;
        }
        file.seek(SeekFrom::Start(base)).ok()?;
        let mut buf = vec![0u8; files::PAGE];
        let mut offset = base;
        let mut current = line;
        let codec = Utf16::for_encoding(source.encoding());
        while offset < start {
            if cancelled() {
                return None;
            }
            let len = (start - offset).min(buf.len() as u64) as usize;
            file.read_exact(&mut buf[..len]).ok()?;
            current += if let Some(codec) = codec {
                buf[..len]
                    .chunks_exact(2)
                    .filter(|bytes| codec.unit(bytes) == 10)
                    .count()
            } else {
                memchr::memchr_iter(b'\n', &buf[..len]).count()
            } as u64;
            offset += len as u64;
            if offset == start || (offset - base).is_multiple_of(4 * 1024 * 1024) {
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
