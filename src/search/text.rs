//! Search text that is kept in pieces, such as a rope, without joining it.
//!
//! A pattern that cannot match a line break finds the same in a few whole lines
//! as in the complete text. The other patterns still read everything at once.
use super::Query;
use std::ops::Range;

/// How much is read at a time. Searches from the caret begin with less, since
/// the nearest match is usually close. Tests cut their short texts as well.
const BLOCK: usize = if cfg!(test) { 9 } else { 1 << 20 };
const NEAR: usize = if cfg!(test) { 3 } else { 1 << 16 };

/// Text addressed by byte offsets. Line breaks are LF, as in the editor.
pub trait Text {
    fn size(&self) -> usize;
    /// Whether `range` lies in the text and holds whole characters.
    fn covers(&self, range: &Range<usize>) -> bool;
    /// The text in `range`, joined in `buffer` if it is in several pieces.
    /// An offset inside a character counts as the start of that character.
    fn read<'a>(&'a self, range: Range<usize>, buffer: &'a mut String) -> &'a str;
    /// The start of the line `offset` is in.
    fn line_start(&self, offset: usize) -> usize;
    /// The start of the line below, or the end of the text.
    fn next_line(&self, offset: usize) -> usize;
    /// The number of line breaks in `range`.
    fn breaks(&self, range: Range<usize>) -> usize;

    /// Whether the last character in `range` is a line break.
    fn ends_line(&self, range: &Range<usize>) -> bool {
        !range.is_empty() && self.read(range.end - 1..range.end, &mut String::new()) == "\n"
    }
}

impl Text for str {
    fn size(&self) -> usize {
        self.len()
    }
    fn covers(&self, range: &Range<usize>) -> bool {
        self.get(range.clone()).is_some()
    }
    fn read<'a>(&'a self, range: Range<usize>, _: &'a mut String) -> &'a str {
        &self[self.floor_char_boundary(range.start)..self.floor_char_boundary(range.end)]
    }
    fn line_start(&self, offset: usize) -> usize {
        memchr::memrchr(b'\n', &self.as_bytes()[..offset]).map_or(0, |i| i + 1)
    }
    fn next_line(&self, offset: usize) -> usize {
        memchr::memchr(b'\n', &self.as_bytes()[offset..]).map_or(self.len(), |i| offset + i + 1)
    }
    fn breaks(&self, range: Range<usize>) -> usize {
        memchr::memchr_iter(b'\n', &self.as_bytes()[range]).count()
    }
}

impl Query {
    /// Hand over the lines in `part` block by block until `visit` returns true.
    /// The pattern sees nothing beyond `scope`. One that can match a line break
    /// gets the whole scope, whatever the part.
    ///
    /// `visit` gets the block, its offset, and the end up to which a match may
    /// start. An empty match at the end of a block belongs to the line below.
    pub(super) fn blocks<T: Text + ?Sized>(
        &self,
        text: &T,
        scope: &Range<usize>,
        part: Range<usize>,
        cancelled: impl Fn() -> bool,
        mut visit: impl FnMut(&str, usize, usize) -> Result<bool, String>,
    ) -> Result<(), String> {
        let mut buffer = String::new();
        let part = if self.by_line { part } else { scope.clone() };
        let (mut start, mut size) = (part.start, NEAR);
        loop {
            if cancelled() {
                return Err("Cancelled".into());
            }
            let end = if self.by_line && part.end - start > size {
                text.next_line(start + size).min(part.end)
            } else {
                part.end
            };
            let limit = end + usize::from(end == scope.end);
            if visit(text.read(start..end, &mut buffer), start, limit)? || end == part.end {
                return Ok(());
            }
            (start, size) = (end, BLOCK);
        }
    }

    /// Visit the matches in `part` in order until `visit` returns true.
    pub(super) fn scan<T: Text + ?Sized>(
        &self,
        text: &T,
        scope: &Range<usize>,
        part: Range<usize>,
        cancelled: impl Fn() -> bool,
        mut visit: impl FnMut(Range<usize>) -> Result<bool, String>,
    ) -> Result<(), String> {
        self.blocks(text, scope, part, &cancelled, |block, start, limit| {
            for found in self.regex.find_iter(block) {
                if cancelled() {
                    return Err("Cancelled".into());
                }
                let found = found?;
                let found = start + found.start..start + found.end;
                if found.start >= limit {
                    break;
                }
                if visit(found)? {
                    return Ok(true);
                }
            }
            Ok(false)
        })
    }

    /// The first match in `part` that starts at `from` or later.
    fn first<T: Text + ?Sized>(
        &self,
        text: &T,
        part: Range<usize>,
        from: usize,
        wanted: impl Fn(&Range<usize>) -> bool,
        cancelled: impl Fn() -> bool,
    ) -> Result<Option<Range<usize>>, String> {
        let mut found = None;
        self.scan(text, &(0..text.size()), part, cancelled, |m| {
            if m.start >= from && wanted(&m) {
                found = Some(m);
            }
            Ok(found.is_some())
        })?;
        Ok(found)
    }

    /// The last match in `part` that ends at `to` or earlier, looking upwards.
    fn last<T: Text + ?Sized>(
        &self,
        text: &T,
        part: Range<usize>,
        to: usize,
        wanted: impl Fn(&Range<usize>) -> bool,
        cancelled: impl Fn() -> bool,
    ) -> Result<Option<Range<usize>>, String> {
        let (mut end, mut size) = (part.end, NEAR);
        loop {
            let start = if self.by_line {
                text.line_start(end.saturating_sub(size)).max(part.start)
            } else {
                part.start
            };
            let mut found = None;
            self.scan(text, &(0..text.size()), start..end, &cancelled, |m| {
                if m.end > to {
                    return Ok(true);
                }
                if wanted(&m) {
                    found = Some(m);
                }
                Ok(false)
            })?;
            if found.is_some() || start == part.start {
                return Ok(found);
            }
            (end, size) = (start, BLOCK);
        }
    }

    /// Search in the original document so anchors and word boundaries retain their context.
    pub fn step<T: Text + ?Sized>(
        &self,
        text: &T,
        selection: Range<usize>,
        backward: bool,
        wrap: bool,
        skip_empty: bool,
        cancelled: impl Fn() -> bool,
    ) -> Result<Option<Range<usize>>, String> {
        let wanted = |m: &Range<usize>| !(skip_empty && m.is_empty() && *m == selection);
        let caret = if backward {
            selection.start
        } else {
            selection.end
        };
        // Both parts include the line of the caret.
        let above = 0..text.next_line(caret);
        let below = text.line_start(caret)..text.size();
        let found = if backward {
            self.last(text, above.clone(), caret, wanted, &cancelled)?
        } else {
            self.first(text, below.clone(), caret, wanted, &cancelled)?
        };
        if found.is_some() || !wrap {
            Ok(found)
        } else if backward {
            self.last(text, below, usize::MAX, wanted, cancelled)
        } else {
            self.first(text, above, 0, wanted, cancelled)
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::search::{Mode, Query};

    fn random(state: &mut u32, end: usize) -> usize {
        *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (*state >> 8) as usize % end
    }

    #[test]
    fn blocks_find_the_same_as_the_whole_text() {
        const PARTS: [&str; 12] = [
            "x",
            "xx",
            "ax",
            "\n",
            "\n",
            "\r\n",
            "\r",
            " ",
            "-",
            "é",
            "🦀",
            "0123456789",
        ];
        let patterns = [
            ("x", false),
            ("x", true),
            ("🦀", false),
            (r"x+", false),
            (r"x*", false),
            (r"^", false),
            (r"$", false),
            (r"^x*$", false),
            (r"\b", false),
            (r"\B", false),
            (r"[^x\r\n]+", false),
            (r".*", false),
            (r"(?-m:^)x|é", false),
            (r"\s+", false),
            (r"x\n", false),
            (r"(?<=x)-", false),
        ]
        .map(|(needle, word)| {
            let query = || Query::new(needle, Mode::Regex, true, word).unwrap();
            let mut whole = query();
            whole.by_line = false;
            (needle, query(), whole)
        });
        let split = patterns.iter().filter(|(_, query, _)| query.by_line);
        assert_eq!(split.count(), 12);
        let state = &mut 1;
        for round in 0..300 {
            let text = (0..random(state, 40))
                .map(|_| PARTS[random(state, PARTS.len())])
                .collect::<String>();
            let text = text.as_str();
            let mut range = || {
                let ends = [0; 2].map(|_| text.floor_char_boundary(random(state, text.len() + 1)));
                ends[0].min(ends[1])..ends[0].max(ends[1])
            };
            let (selection, part) = (range(), range());
            for (needle, blocks, whole) in &patterns {
                let place = format!("{round}: {needle} in {text:?}, {selection:?}, {part:?}");
                for scope in [0..text.len(), part.clone()] {
                    let [found, expected] = [blocks, whole].map(|query| {
                        let hits = query.try_hits(text, scope.clone(), 9, || false).unwrap();
                        (
                            format!("{hits:?}"),
                            query.matching_ranges(text, scope.clone(), 99, || false),
                            query.matching_rows(text, scope.clone(), 99, || false),
                            query.count_matches(text, scope.clone(), || false),
                            query.replacements(text, scope.clone(), "x", || false),
                        )
                    });
                    assert_eq!(found, expected, "{place}");
                    // The edits give the same text as a replacement in the whole scope.
                    let (edits, count) = found.4.unwrap();
                    let mut output = text[scope.clone()].to_owned();
                    for (range, new) in edits.iter().rev() {
                        let range = range.start - scope.start..range.end - scope.start;
                        output.replace_range(range, new);
                    }
                    let direct = blocks.replace(&text[scope], "x").unwrap();
                    assert_eq!((output, count), direct, "{place}");
                }
                for flags in 0..8 {
                    let [backward, wrap, skip] = [1, 2, 4].map(|flag| flags & flag != 0);
                    let [found, expected] = [blocks, whole].map(|query| {
                        let next =
                            query.step(text, selection.clone(), backward, wrap, skip, || false);
                        let next = next.unwrap();
                        let at = next.clone().unwrap_or(selection.clone());
                        (next, query.replacement_at(text, at, "[$0]").unwrap())
                    });
                    assert_eq!(found, expected, "{flags}, {place}");
                }
            }
        }
    }
}
