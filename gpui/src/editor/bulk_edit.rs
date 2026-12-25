//! Many edits reported as one. Shared by the staged input engine and the
//! editor's unit tests.
//!
//! The engine keeps a copy of the text for every edit of a batch. The copies
//! share what they have in common, but each holds on to the pieces that change
//! after it, which adds up over thousands of edits. A large batch keeps only
//! the region it changed as a whole and the rows each edit touched.
use std::ops::Range;

#[derive(Default)]
pub(super) struct Bulk {
    /// The changed region starts at the same offset before and after.
    pub start: usize,
    pub old_end: usize,
    pub new_end: usize,
    /// The first row of each edit, then its last row before and after.
    pub rows: Vec<[usize; 3]>,
}

impl Bulk {
    /// Take in an edit that is about to put `inserted` in the place of `range`.
    /// `row` tells the row of an offset in the text as it is at that moment.
    pub(super) fn note(
        &mut self,
        range: &Range<usize>,
        inserted: &str,
        row: impl Fn(usize) -> usize,
    ) {
        if self.rows.is_empty() {
            (self.start, self.old_end, self.new_end) = (range.start, range.start, range.start);
        }
        // The text below the region has only moved so far.
        let end = self.new_end.max(range.end);
        self.old_end += end - self.new_end;
        self.new_end = end - range.len() + inserted.len();
        self.start = self.start.min(range.start);
        let first = row(range.start);
        let breaks = inserted.bytes().filter(|&b| b == b'\n').count();
        self.rows.push([first, row(range.end), first + breaks]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_region_covers_edits_in_any_order() {
        let original = "one\ntwo\nthree\nfour\nfive\n";
        let batches: [&[(Range<usize>, &str)]; 4] = [
            // From the end to the start, as edits are applied.
            &[(19..23, "5\n5"), (8..13, ""), (4..5, "TT")],
            // From the start to the end, as undo and redo may replay them.
            &[(4..5, "TT"), (9..14, ""), (15..19, "5\n5")],
            // Over an earlier edit, and next to it.
            &[(4..7, "\n\n"), (3..9, "x"), (4..4, "y"), (0..1, "")],
            &[(24..24, "end")],
        ];
        for edits in batches {
            let mut text = original.to_owned();
            let mut bulk = Bulk::default();
            for (range, inserted) in edits {
                let row = |at: usize| text[..at].matches('\n').count();
                bulk.note(range, inserted, row);
                let [first, old, new] = *bulk.rows.last().unwrap();
                assert_eq!(first, row(range.start));
                assert_eq!(old, row(range.end));
                text.replace_range(range.clone(), inserted);
                let at = range.start + inserted.len();
                assert_eq!(new, text[..at].matches('\n').count());
            }
            let Bulk {
                start,
                old_end,
                new_end,
                rows,
            } = bulk;
            assert_eq!(rows.len(), edits.len());
            assert_eq!(text[..start], original[..start]);
            assert_eq!(text[new_end..], original[old_end..]);
            let first = edits.iter().map(|(range, _)| range.start).min();
            assert_eq!(Some(start), first);
        }
    }
}
