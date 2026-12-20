use super::*;
use input::{GutterColumn, GutterDecoration, InputHitArea, Rope, RopeExt};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

const MAX_COLUMN_ROWS: usize = 5_000;
const MAX_COLUMN_BYTES: usize = 32 * 1024 * 1024;

pub(super) struct ColumnTarget {
    range: Range<usize>,
    before: usize,
    after: usize,
}

pub(super) struct ColumnPatch {
    pub range: Range<usize>,
    pub replacement: String,
}

impl ColumnTarget {
    fn new(range: Range<usize>) -> Self {
        Self {
            range,
            before: 0,
            after: 0,
        }
    }
}

fn content_end(text: &Rope, row: usize) -> usize {
    let end = text.line_end_offset(row);
    if end > 0 && text.get_byte(end - 1) == Some(b'\r') && text.get_byte(end) == Some(b'\n') {
        end - 1
    } else {
        end
    }
}

fn next_column(column: usize, grapheme: &str, tab_size: usize) -> usize {
    column
        + if grapheme == "\t" {
            tab_size - column % tab_size
        } else {
            1
        }
}

fn column_at(text: &Rope, row: usize, offset: usize, tab_size: usize) -> usize {
    let start = text.line_start_offset(row);
    let end = offset.min(content_end(text, row));
    text.slice(start..end)
        .to_string()
        .graphemes(true)
        .fold(0, |col, grapheme| next_column(col, grapheme, tab_size))
}

fn column_boundary(line: &str, target_col: usize, tab_size: usize) -> ColumnTarget {
    let mut col = 0;
    for (offset, grapheme) in line.grapheme_indices(true) {
        let next = next_column(col, grapheme, tab_size);
        if target_col == col {
            return ColumnTarget::new(offset..offset);
        }
        if target_col < next {
            // Only a tab covers more than one column. Retain its unselected space.
            return ColumnTarget {
                range: offset..offset + 1,
                before: target_col - col,
                after: next - target_col,
            };
        }
        col = next;
    }
    ColumnTarget {
        range: line.len()..line.len(),
        before: target_col - col,
        after: 0,
    }
}

fn target_at_columns(
    text: &Rope,
    row: usize,
    left: usize,
    right: usize,
    tab_size: usize,
) -> ColumnTarget {
    let start = text.line_start_offset(row);
    let line = text.slice(start..content_end(text, row)).to_string();
    let from = column_boundary(&line, left, tab_size);
    let (end, after) = if right == left {
        (from.range.end, from.after)
    } else {
        let to = column_boundary(&line, right, tab_size);
        (to.range.end, to.after)
    };
    ColumnTarget {
        range: start + from.range.start..start + end,
        before: from.before,
        after,
    }
}

pub(super) fn column_targets(
    text: &Rope,
    mut selections: Vec<(Range<usize>, bool)>,
    tab_size: usize,
) -> Result<Vec<ColumnTarget>, &'static str> {
    let tab_size = tab_size.max(1);
    if selections.len() > MAX_COLUMN_ROWS {
        return Err("Select up to 5,000 insertion points.");
    }
    if selections.len() > 1 {
        selections.sort_unstable_by_key(|(range, _)| range.start);
        let first = &selections[0].0;
        let last = &selections[selections.len() - 1].0;
        let first_row = text.offset_to_point(first.start).row;
        if last.end - text.line_start_offset(first_row) > MAX_COLUMN_BYTES {
            return Err("Select a smaller area for the column edit.");
        }
        return Ok(multi_targets(text, selections, tab_size));
    }

    let range = &selections
        .first()
        .ok_or("Place the cursor in the document.")?
        .0;
    let first = text.offset_to_point(range.start);
    let last = text.offset_to_point(range.end);
    if first.row == last.row && !range.is_empty() {
        let end = content_end(text, first.row);
        return Ok(vec![ColumnTarget::new(
            range.start.min(end)..range.end.min(end),
        )]);
    }

    let end_row = if range.is_empty() {
        // A final line ending creates a trailing empty line in the editor.
        let last_row = text.lines_len() - 1;
        if last_row > first.row && text.line_start_offset(last_row) == text.len() {
            last_row - 1
        } else {
            last_row
        }
    } else if last.column == 0 {
        last.row - 1
    } else {
        last.row
    };
    if end_row - first.row >= MAX_COLUMN_ROWS {
        return Err("Select up to 5,000 lines for the column edit.");
    }
    if content_end(text, end_row) - text.line_start_offset(first.row) > MAX_COLUMN_BYTES {
        return Err("Select a smaller area for the column edit.");
    }
    let col = column_at(text, first.row, range.start, tab_size);
    Ok((first.row..=end_row)
        .map(|row| target_at_columns(text, row, col, col, tab_size))
        .collect())
}

fn byte_rectangle(
    text: &Rope,
    rows: &[usize],
    targets: &[ColumnTarget],
    tab_size: usize,
) -> Option<(usize, usize)> {
    let line_ranges: Vec<_> = rows
        .iter()
        .map(|&row| text.line_start_offset(row)..content_end(text, row))
        .collect();
    let byte_columns = |right: bool| {
        let offsets: Vec<_> = targets
            .iter()
            .map(|target| {
                if right {
                    target.range.end
                } else {
                    target.range.start
                }
            })
            .collect();
        let column = line_ranges
            .iter()
            .zip(&offsets)
            .map(|(line, &off)| off - line.start)
            .max()?;
        let matches = line_ranges.iter().zip(&offsets).all(|(line, &off)| {
            let mut expected = (line.start + column).min(line.end);
            while !text.is_char_boundary(expected) {
                expected -= 1;
            }
            expected == off
        });
        if !matches {
            return None;
        }
        for ((line, offset), &row) in line_ranges.iter().zip(offsets).zip(rows) {
            if offset - line.start == column && (right || offset < line.end) {
                return Some(column_at(text, row, offset, tab_size));
            }
        }
        None
    };
    let left = byte_columns(false)?;
    let right = byte_columns(true)?;
    Some((left, right.max(left)))
}

fn multi_targets(
    text: &Rope,
    selections: Vec<(Range<usize>, bool)>,
    tab_size: usize,
) -> Vec<ColumnTarget> {
    let rows: Vec<_> = selections
        .iter()
        .map(|(range, _)| text.offset_to_point(range.start).row)
        .collect();
    let mut targets: Vec<_> = selections
        .into_iter()
        .zip(&rows)
        .map(|((range, _), &row)| {
            let end = content_end(text, row);
            if text.offset_to_point(range.end).row == row {
                ColumnTarget::new(range.start.min(end)..range.end.min(end))
            } else {
                ColumnTarget::new(range)
            }
        })
        .collect();
    if !targets
        .iter()
        .zip(&rows)
        .enumerate()
        .all(|(i, (target, &row))| row == rows[0] + i && target.range.end <= content_end(text, row))
    {
        return targets;
    }

    // GPUI's Option-drag selection clips byte columns on every row. Recover
    // the rectangle on a row that actually reaches each boundary, then apply
    // it in grapheme columns so wide UTF-8 characters and tabs cannot skew it.
    if let Some((left, right)) = byte_rectangle(text, &rows, &targets, tab_size) {
        return rows
            .into_iter()
            .map(|row| target_at_columns(text, row, left, right, tab_size))
            .collect();
    }

    // The editor clips the range on each short row to EOL. Infer the original
    // column when the ranges are consecutive and the unclipped starts agree.
    let points: Vec<_> = targets
        .iter()
        .zip(rows)
        .map(|(target, row)| {
            let start = target.range.start;
            (
                column_at(text, row, start, tab_size),
                start == content_end(text, row),
            )
        })
        .collect();
    let column = points.iter().map(|&(col, _)| col).max().unwrap_or(0);
    let rectangular = points.iter().any(|&(_, at_end)| !at_end)
        && points.iter().all(|&(col, at_end)| at_end || col == column);
    if rectangular {
        for (target, (col, _)) in targets.iter_mut().zip(points) {
            target.before = column - col;
        }
    }
    targets
}

pub(super) fn column_patch<'a>(
    text: &Rope,
    targets: &[ColumnTarget],
    values: impl IntoIterator<Item = &'a str>,
) -> Result<ColumnPatch, &'static str> {
    let range = targets[0].range.start..targets[targets.len() - 1].range.end;
    let mut replacement = String::new();
    let mut last = range.start;
    for (target, value) in targets.iter().zip(values) {
        let size = replacement.len()
            + (target.range.start - last)
            + target.before
            + value.len()
            + target.after;
        if size > MAX_COLUMN_BYTES {
            return Err("The column edit exceeds 32 MiB. Select a smaller area.");
        }
        for chunk in text.slice(last..target.range.start).chunks() {
            replacement.push_str(chunk);
        }
        replacement.extend(std::iter::repeat_n(' ', target.before));
        replacement.push_str(value);
        replacement.extend(std::iter::repeat_n(' ', target.after));
        last = target.range.end;
    }
    Ok(ColumnPatch { range, replacement })
}

pub(super) fn column_bookmarks(
    text: &Rope,
    targets: &[ColumnTarget],
    mut rows: Vec<usize>,
) -> Vec<usize> {
    let mut removed = targets
        .iter()
        .filter_map(|target| {
            let start = text.offset_to_point(target.range.start).row + 1;
            let end = text.offset_to_point(target.range.end).row + 1;
            (start < end).then_some(start..end)
        })
        .peekable();
    let mut shift = 0;
    for row in &mut rows {
        while let Some(range) = removed.next_if(|range| range.end <= *row) {
            shift += range.len();
        }
        let joined = removed
            .peek()
            .map_or(0, |range| (*row + 1).saturating_sub(range.start));
        *row -= shift + joined;
    }
    rows.dedup();
    rows
}

fn columns(text: &Rope, range: Range<usize>) -> Result<Vec<usize>, &'static str> {
    let first = text.offset_to_position(range.start);
    let last = text.offset_to_position(range.end);
    let end = if last.character == 0 && last.line > first.line {
        last.line - 1
    } else {
        last.line
    };
    if end == first.line {
        return Err("Select two or more lines first.");
    }
    if (end - first.line) as usize >= MAX_COLUMN_ROWS {
        return Err("Select up to 5,000 lines.");
    }
    Ok((first.line..=end)
        .map(|row| {
            let offset = text.position_to_offset(&input::Position::new(row, first.character));
            offset.min(content_end(text, row as usize))
        })
        .collect())
}

fn numbered(text: &Rope, positions: &[usize]) -> String {
    use std::fmt::Write;
    let mut result = String::new();
    let mut last = positions[0];
    for (index, &pos) in positions.iter().enumerate() {
        write!(result, "{}{} ", text.slice(last..pos), index + 1).unwrap();
        last = pos;
    }
    result
}

pub(super) fn adjacent_mark(rows: &[usize], here: usize, back: bool) -> Option<usize> {
    if rows.is_empty() {
        return None;
    }
    let i = if back {
        (rows.partition_point(|&r| r < here) + rows.len() - 1) % rows.len()
    } else {
        rows.partition_point(|&r| r <= here) % rows.len()
    };
    Some(rows[i])
}

impl Tab {
    pub(super) fn marked_rows(&self, cx: &App) -> Vec<usize> {
        let text = self.editor.read(cx).text();
        let mut lines: Vec<_> = self
            .marks
            .get_ranges(cx)
            .into_iter()
            .map(|r| text.offset_to_point(r.start).row)
            .collect();
        lines.sort_unstable();
        lines.dedup();
        lines
    }
    pub(super) fn set_marks(&self, rows: &[usize], cx: &mut App) {
        let text = self.editor.read(cx).text();
        let decorations = rows
            .iter()
            .filter(|&&row| row < text.lines_len())
            .map(|&row| {
                let start = text.line_start_offset(row);
                let end = text.line_end_offset(row);
                GutterDecoration::new(start..end)
            })
            .collect();
        self.marks.set(decorations, cx);
    }
}

impl Pad {
    pub(super) fn gutter_click(
        &mut self,
        event: &MouseDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.button != MouseButton::Left {
            return;
        }
        let tab = &self.tabs[self.active];
        if let Some(hit) = tab.editor.read(cx).hit_test(event.position)
            && !hit.spacer
            && let Some(row) = hit.row
            && matches!(
                hit.area,
                InputHitArea::Gutter {
                    column: Some(GutterColumn::LineNumbers | GutterColumn::Decorations),
                    ..
                }
            )
        {
            w.prevent_default();
            cx.stop_propagation();
            if event.click_count == 1 {
                self.bookmark(Some(row), cx);
            }
        }
    }

    pub(super) fn bookmark(&mut self, row: Option<usize>, cx: &mut Context<Self>) {
        let tab = &self.tabs[self.active];
        if tab.file.as_ref().and_then(Source::page).is_some() {
            self.status = "Bookmarks require an editable document".into();
        } else {
            let row = row.unwrap_or_else(|| tab.editor.read(cx).cursor_position().line as usize);
            let mut rows = tab.marked_rows(cx);
            match rows.binary_search(&row) {
                Ok(i) => {
                    rows.remove(i);
                }
                Err(i) => rows.insert(i, row),
            }
            tab.set_marks(&rows, cx);
            self.status = if rows.len() == 1 {
                "1 bookmark".into()
            } else {
                format!("{} bookmarks", rows.len())
            };
            self.schedule(cx);
        }
        cx.notify();
    }

    pub(super) fn step_mark(&mut self, back: bool, w: &mut Window, cx: &mut Context<Self>) {
        let tab = &self.tabs[self.active];
        let rows = tab.marked_rows(cx);
        let here = tab.editor.read(cx).cursor_position().line as usize;
        if let Some(row) = adjacent_mark(&rows, here, back) {
            let editor = tab.editor.clone();
            editor.update(cx, |state, cx| {
                state.set_cursor_position(input::Position::new(row as u32, 0), w, cx)
            });
            self.capture_command(
                &editor,
                rspad::recovery::macros::Step::Bookmark {
                    previous_bookmark: back,
                },
                false,
                cx,
            );
            self.status = format!("Bookmark on line {}", row + 1);
            self.schedule(cx);
        } else {
            self.status = "No bookmarks in this tab".into();
        }
        cx.notify();
    }

    pub(super) fn column_edit(&mut self, number: bool, w: &mut Window, cx: &mut Context<Self>) {
        let tab = &self.tabs[self.active];
        let state = tab.editor.read(cx);
        if tab.file.as_ref().and_then(Source::page).is_some() {
            self.status = "Paged files are read-only".into();
        } else if number && (tab.read_only || !state.is_editable()) {
            self.status = "This document is read-only".into();
        } else {
            match columns(state.text(), state.selected_range()) {
                Err(message) => self.status = message.into(),
                Ok(offsets) => {
                    self.status = format!("{} lines", offsets.len());
                    let marks = tab.marked_rows(cx);
                    tab.editor.update(cx, |state, cx| {
                        if number {
                            let new = numbered(state.text(), &offsets);
                            state.set_selected_range(offsets[0]..*offsets.last().unwrap(), cx);
                            state.replace(new, w, cx);
                        } else {
                            state.set_selections(
                                offsets.into_iter().map(|pos| (pos..pos, false)).collect(),
                                cx,
                            );
                        }
                        state.focus(w, cx);
                    });
                    if number {
                        tab.set_marks(&marks, cx);
                    }
                }
            }
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{Rope, RopeExt, column_patch, column_targets, columns, numbered};

    fn apply(
        text: &str,
        selections: Vec<(std::ops::Range<usize>, bool)>,
        values: &[&str],
    ) -> String {
        let mut text = Rope::from(text);
        let targets = column_targets(&text, selections, 4).unwrap();
        assert_eq!(targets.len(), values.len());
        let patch = column_patch(&text, &targets, values.iter().copied()).unwrap();
        text.replace(patch.range, &patch.replacement);
        text.to_string()
    }

    #[test]
    fn caret_inserts_at_tab_stops_and_pads_short_mixed_endings() {
        assert_eq!(
            apply("ab\r\n\tB\nx\r\n", vec![(2..2, false)], &["!", "?", "."]),
            "ab!\r\n  ?  B\nx .\r\n"
        );
    }

    #[test]
    fn column_stays_between_whole_graphemes() {
        let text = "🧑🏽‍💻abc\r\ne\u{301}def\n\r\n東京\nleave";
        let start = "🧑🏽‍💻".len();
        let end = text.find("leave").unwrap();
        assert_eq!(
            apply(text, vec![(start..end, true)], &["1", "2", "3", "4"]),
            "🧑🏽‍💻1abc\r\ne\u{301}2def\n 3\r\n東4京\nleave"
        );
    }

    #[test]
    fn rectangular_selections_replace_in_order_and_reach_short_rows() {
        assert_eq!(
            apply(
                "ABc\r\nx\nABéZ",
                vec![(9..11, true), (2..3, false), (6..6, false)],
                &["1", "2", "3"]
            ),
            "AB1\r\nx 2\nAB3Z"
        );
    }

    #[test]
    fn byte_column_rectangle_is_reconstructed_across_emoji_and_tabs() {
        let text = "abcz\r\n\tD\n🧑🏽‍💻123\nxyzw";
        let tab_line_end = text.find("D\n").unwrap() + 1;
        let emoji_line = text.find('🧑').unwrap();
        let last = text.find('x').unwrap();
        let selected = vec![
            (2..3, false),
            (tab_line_end..tab_line_end, false),
            (emoji_line..emoji_line, false),
            (last + 2..last + 3, false),
        ];
        assert_eq!(
            apply(text, selected, &["!", "?", ".", ":"]),
            "ab!z\r\n  ? D\n🧑🏽‍💻1.3\nxy:w"
        );
    }

    #[test]
    fn unrelated_selections_keep_their_own_offsets() {
        assert_eq!(
            apply(
                "abc xyd\naZ\n\n",
                vec![(9..9, true), (0..1, false), (4..6, false)],
                &["1", "2", "3"]
            ),
            "1bc 2d\na3Z\n\n"
        );
    }

    #[test]
    fn unicode_column_respects_line_endings() {
        let text = Rope::from("🦀Z!\r\nx\r\n東京.\nend");
        let offsets = columns(&text, 5..text.line_start_offset(3)).unwrap();
        assert_eq!(offsets, vec![5, 9, 17]);
        assert_eq!(numbered(&text, &offsets), "1 !\r\nx2 \r\n東京3 ");
    }
    #[test]
    fn empty_last_line_is_excluded() {
        let text = Rope::from("a\n\nc\n");
        assert_eq!(columns(&text, 0..text.len()).unwrap(), vec![0, 2, 3]);
        assert!(columns(&text, 0..1).is_err());
    }
}

// Both endpoints are inclusive by row. Snap to complete graphemes and tabs.
// Short rows end at their actual line end, without inserting padding.
fn rectangle(
    text: &Rope,
    anchor: usize,
    end: usize,
    tab_size: usize,
) -> Result<Vec<(Range<usize>, bool)>, &'static str> {
    let a = text.offset_to_point(anchor).row;
    let b = text.offset_to_point(end).row;
    let (top, bottom) = (a.min(b), a.max(b));
    if bottom - top >= MAX_COLUMN_ROWS
        || content_end(text, bottom) - text.line_start_offset(top) > MAX_COLUMN_BYTES
    {
        return Err("Select a smaller rectangle (up to 5,000 lines and 32 MiB)");
    }
    let x = column_at(text, a, anchor, tab_size);
    let y = column_at(text, b, end, tab_size);
    let mut selections = Vec::with_capacity(bottom - top + 1);
    for row in top..=bottom {
        let target = target_at_columns(text, row, x.min(y), x.max(y), tab_size);
        let range = if x == y {
            target.range.start..target.range.start
        } else {
            target.range
        };
        selections.push((range, y < x));
    }
    if b > a {
        selections.reverse();
    }
    Ok(selections)
}

impl Pad {
    pub(super) fn begin_end_select(
        &mut self,
        column: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.panes.comparing() {
            return;
        }
        let tab = &mut self.tabs[self.active];
        let state = tab.editor.read(cx);
        let end = state.cursor();
        if tab.reading
            || tab.monitor.is_some()
            || state.is_composing()
            || tab.file.as_ref().and_then(Source::page).is_some()
        {
            self.status = "Use a fully loaded document for Begin/End Select".into();
        } else if let Some((anchor, mode)) = tab.selection_anchor {
            if anchor > state.text().len() || !state.text().is_char_boundary(anchor) {
                tab.selection_anchor = None;
                self.status = "Document changed. Start the selection again.".into();
            } else if mode != column {
                self.status = "Finish the current selection mode first".into();
            } else {
                let selections = if column {
                    rectangle(state.text(), anchor, end, state.indent_tab_size().tab_size)
                } else {
                    Ok(vec![(anchor.min(end)..anchor.max(end), end < anchor)])
                };
                match selections {
                    Ok(ranges) => {
                        tab.editor.update(cx, |state, cx| {
                            state.set_selections(ranges, cx);
                            state.focus(w, cx);
                        });
                        self.status.clear();
                    }
                    Err(message) => self.status = message.into(),
                }
                tab.selection_anchor = None;
            }
        } else {
            tab.selection_anchor = Some((end, column));
            self.status = if column {
                "Column start set · run Begin/End Select in Column Mode again to finish"
            } else {
                "Selection start set · run Begin/End Select again to finish"
            }
            .into();
        }
        self.frame.dirty = true;
        cx.notify();
    }
}

#[cfg(test)]
mod rectangle_tests {
    use super::{Rope, rectangle};
    #[test]
    fn both_corners_work_and_short_rows_keep_their_endings() {
        let s = "a🦀c\r\nx\r\ndéz";
        let rope = Rope::from(s);
        let end = s.len() - 1;
        let selected = |a, b| {
            rectangle(&rope, a, b, 4)
                .unwrap()
                .into_iter()
                .map(|(r, back)| (&s[r], back))
                .collect::<Vec<_>>()
        };
        assert_eq!(selected(1, end), [("é", false), ("", false), ("🦀", false)]);
        assert_eq!(selected(end, 1), [("🦀", true), ("", true), ("é", true)]);
    }

    #[test]
    fn rectangle_respects_tabs_graphemes_and_equal_columns() {
        let s = "ab\n\tb\ne\u{301}x";
        let t = Rope::from(s);
        let ranges = rectangle(&t, 1, s.len(), 4).unwrap();
        assert_eq!(
            ranges
                .iter()
                .map(|(r, _)| &s[r.clone()])
                .collect::<Vec<_>>(),
            ["x", "\t", "b"]
        );
        assert!(
            rectangle(&t, 1, s.len() - 1, 4)
                .unwrap()
                .iter()
                .all(|(r, _)| r.is_empty())
        );
        let many = Rope::from("\n".repeat(5000).as_str());
        assert!(rectangle(&many, 0, many.len(), 4).is_err());
    }
}
