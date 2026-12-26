//! Search the text of an editor where it is, without copying the document.
use super::*;
use rspad::search::Text;

pub(in crate::editor) struct Buffer(pub input::Rope);

impl Text for Buffer {
    fn size(&self) -> usize {
        self.0.len()
    }
    fn covers(&self, range: &Range<usize>) -> bool {
        range.start <= range.end
            && range.end <= self.0.len()
            && self.0.is_char_boundary(range.start)
            && self.0.is_char_boundary(range.end)
    }
    fn read<'a>(&'a self, range: Range<usize>, buffer: &'a mut String) -> &'a str {
        let [start, end] = [range.start, range.end].map(|at| self.0.floor_char_boundary(at));
        let part = self.0.slice(start..end);
        if let Some(text) = part.as_str() {
            return text;
        }
        buffer.clear();
        buffer.extend(part.chunks());
        buffer
    }
    fn line_start(&self, offset: usize) -> usize {
        self.0.line_start_offset(self.0.offset_to_point(offset).row)
    }
    fn next_line(&self, offset: usize) -> usize {
        let row = self.0.offset_to_point(offset).row + 1;
        if row < self.0.lines_len() {
            self.0.line_start_offset(row)
        } else {
            self.0.len()
        }
    }
    fn breaks(&self, range: Range<usize>) -> usize {
        self.0.offset_to_point(range.end).row - self.0.offset_to_point(range.start).row
    }
}

#[cfg(test)]
mod tests {
    use super::{Buffer, Text, input::Rope};

    #[test]
    fn a_rope_reads_like_its_string() {
        // More than one piece, with characters across every offset.
        let text = "aé🦀\r\nlong line\n\n東京\rx\n".repeat(300) + "end";
        let rope = Buffer(Rope::from(text.as_str()));
        assert!(rope.0.slice(..).as_str().is_none());
        let whole = text.as_str();
        assert_eq!(rope.size(), whole.size());
        let mut buffers = [String::new(), String::new()];
        let [first, second] = &mut buffers;
        for start in (0..=text.len()).step_by(7) {
            assert_eq!(rope.line_start(start), whole.line_start(start), "{start}");
            assert_eq!(rope.next_line(start), whole.next_line(start), "{start}");
            for len in [0, 1, 2, 3, 30, 5000] {
                let range = start..(start + len).min(text.len());
                assert_eq!(rope.covers(&range), whole.covers(&range), "{range:?}");
                assert_eq!(rope.breaks(range.clone()), whole.breaks(range.clone()));
                assert_eq!(rope.ends_line(&range), whole.ends_line(&range));
                assert_eq!(rope.read(range.clone(), first), whole.read(range, second));
            }
        }
        assert!(!rope.covers(&(0..text.len() + 1)));
    }
}
