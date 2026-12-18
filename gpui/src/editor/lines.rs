use super::*;
use input::{GutterColumn, GutterDecoration, InputHitArea, Rope, RopeExt};
use std::ops::Range;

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
    if end - first.line >= 5000 {
        return Err("Select up to 5,000 lines.");
    }
    Ok((first.line..=end)
        .map(|row| {
            let offset = text.position_to_offset(&input::Position::new(row, first.character));
            // A short CRLF line ends before the carriage return.
            if offset > 0
                && text.char_at(offset - 1) == Some('\r')
                && text.char_at(offset) == Some('\n')
            {
                offset - 1
            } else {
                offset
            }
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
        if rows.is_empty() {
            self.status = "No bookmarks in this tab".into();
        } else {
            let here = tab.editor.read(cx).cursor_position().line as usize;
            let row = if back {
                rows.iter()
                    .rev()
                    .find(|&&r| r < here)
                    .unwrap_or(rows.last().unwrap())
            } else {
                rows.iter().find(|&&r| r > here).unwrap_or(&rows[0])
            };
            tab.editor.update(cx, |state, cx| {
                state.set_cursor_position(input::Position::new(*row as u32, 0), w, cx)
            });
            self.status = format!("Bookmark on line {}", row + 1);
            self.schedule(cx);
        }
        cx.notify();
    }

    pub(super) fn column_edit(&mut self, number: bool, w: &mut Window, cx: &mut Context<Self>) {
        let tab = &self.tabs[self.active];
        let state = tab.editor.read(cx);
        if tab.file.as_ref().and_then(Source::page).is_some() {
            self.status = "Paged files are read-only".into();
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
    use super::{Rope, RopeExt, columns, numbered};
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
