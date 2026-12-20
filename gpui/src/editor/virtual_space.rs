//! Single-caret distance beyond the last glyph. Shared by the staged input
//! engine and the editor's unit tests. No virtual offset enters the rope.
use std::borrow::Cow;

#[derive(Default)]
pub(super) struct Gap {
    columns: usize,
}

impl Gap {
    pub(super) fn columns(&self) -> usize {
        self.columns
    }

    pub(super) fn place(&mut self, columns: usize) {
        self.columns = columns.min(4096);
    }

    pub(super) fn from_pixels(distance: f32, space: f32) -> usize {
        if space > 0.0 && distance.is_finite() {
            (distance / space).round() as usize
        } else {
            0
        }
    }

    pub(super) fn consume<'a>(&mut self, at_caret: bool, value: &'a str) -> Cow<'a, str> {
        let n = std::mem::take(&mut self.columns);
        if n == 0 || !at_caret || value.is_empty() || value.starts_with(['\n', '\r']) {
            Cow::Borrowed(value)
        } else {
            Cow::Owned(" ".repeat(n) + value)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cursor_travel_does_not_pad_until_insertion() {
        let mut gap = Gap::default();
        gap.place(Gap::from_pixels(29., 7.));
        assert_eq!(gap.columns(), 4);
        gap.place(gap.columns() - 1);
        assert_eq!(gap.consume(true, "🦀\r\nİ"), "   🦀\r\nİ");
        assert_eq!(gap.columns(), 0);
        assert_eq!(gap.consume(true, "more"), "more");
    }
    #[test]
    fn blank_lines_replacements_and_invalid_coordinates_do_not_pad() {
        let mut gap = Gap::default();
        for s in ["", "\r\n", "\n"] {
            gap.place(20);
            assert_eq!(gap.consume(true, s), s);
        }
        gap.place(usize::MAX);
        assert_eq!(gap.columns(), 4096);
        assert_eq!(gap.consume(false, "other"), "other");
        assert_eq!(Gap::from_pixels(60., 0.), 0);
        assert_eq!(Gap::from_pixels(-15., 8.), 0);
        assert_eq!(Gap::from_pixels(f32::NAN, 8.), 0);
    }
}
