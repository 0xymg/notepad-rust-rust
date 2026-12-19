use super::*;
use input::{Rope, RopeExt};
use std::ops::Range;

pub(super) const LIMIT: usize = 10_000;

pub(super) fn menu() -> Menu {
    Menu::new("Bookmark").items([
        MenuItem::action("Toggle Bookmark", ToggleMark),
        MenuItem::action("Next Bookmark", NextMark),
        MenuItem::action("Previous Bookmark", PreviousMark),
        MenuItem::action("Clear Bookmarks", ClearMarks),
        MenuItem::action("Invert Bookmarks", InvertMarks),
        MenuItem::Separator,
        MenuItem::action("Copy Bookmarked Lines", CopyMarked),
        MenuItem::action("Cut Bookmarked Lines", CutMarked),
        MenuItem::action("Paste to (Replace) Bookmarked Lines", PasteMarked),
        MenuItem::action("Remove Bookmarked Lines", RemoveMarked),
        MenuItem::action("Remove Unmarked Lines", KeepMarked),
    ])
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Operation {
    Copy,
    Cut,
    Paste,
    Remove,
    Keep,
}
use Operation::*;

fn physical_lines(text: &Rope) -> usize {
    let count = text.lines_len();
    count - usize::from(text.line_start_offset(count - 1) == text.len())
}

fn inverted(count: usize, rows: &[usize]) -> Result<Vec<usize>, &'static str> {
    let mut next = rows.iter().copied().peekable();
    let mut out = vec![];
    for row in 0..count {
        if next.next_if_eq(&row).is_none() {
            if out.len() == LIMIT {
                return Err("Inverting would exceed 10,000 bookmarks");
            }
            out.push(row);
        }
    }
    Ok(out)
}

pub(super) fn merged(
    mut rows: Vec<usize>,
    matches: Vec<usize>,
) -> Result<Vec<usize>, &'static str> {
    rows.extend(matches);
    rows.sort_unstable();
    rows.dedup();
    if rows.len() > LIMIT {
        return Err("Over 10,000 bookmarks. Clear bookmarks or narrow your search.");
    }
    Ok(rows)
}

fn paste_text(value: Option<String>, count: usize) -> Result<String, &'static str> {
    let Some(value) = value.filter(|v| !v.is_empty() && !v.contains('\0')) else {
        return Err("Copy some text before replacing bookmarked lines");
    };
    if value.len().saturating_mul(count) > 16 * 1024 * 1024 {
        return Err("Replacement exceeds 16 MiB. Copy less text or use fewer bookmarks.");
    }
    Ok(value)
}

fn shifted_rows(rows: &[usize], value: &str) -> Vec<usize> {
    let added = value.bytes().filter(|&b| b == b'\n').count();
    rows.iter()
        .enumerate()
        .map(|(i, row)| row + i * added)
        .collect()
}

// Edit only affected ranges to preserve gutter decorations on undo.
struct Plan {
    clipboard: Option<String>,
    ranges: Vec<Range<usize>>,
    count: usize,
}

fn plan(text: &str, rows: &[usize], op: Operation) -> Result<Plan, &'static str> {
    let mut clipboard = matches!(op, Copy | Cut).then(String::new);
    let mut ranges: Vec<Range<usize>> = Vec::new();
    let mut next = rows.iter().copied().peekable();
    let (mut marked, mut removed, mut offset) = (0, 0, 0);
    for (row, line) in text.split_inclusive('\n').enumerate() {
        let selected = next.next_if_eq(&row).is_some();
        if selected {
            marked += 1;
            if let Some(copy) = &mut clipboard {
                copy.push_str(line);
            }
        }
        let end = offset + line.len();
        if op == Paste {
            if selected {
                let body = line
                    .strip_suffix("\r\n")
                    .or_else(|| line.strip_suffix('\n'))
                    .unwrap_or(line);
                ranges.push(offset..offset + body.len());
            }
        } else if op != Copy && selected != (op == Keep) {
            if let Some(last) = ranges.last_mut().filter(|r| r.end == offset) {
                last.end = end;
            } else {
                ranges.push(offset..end);
            }
            removed += 1;
        }
        offset = end;
    }
    if marked == 0 {
        return Err("No bookmarked lines in this tab");
    }
    if op == Keep && removed == 0 {
        return Err("All lines are already bookmarked");
    }
    Ok(Plan {
        clipboard,
        ranges,
        count: if op == Keep { removed } else { marked },
    })
}

impl Pad {
    pub(super) fn invert_marks(&mut self, cx: &mut Context<Self>) {
        let tab = &self.tabs[self.active];
        if tab.file.as_ref().and_then(Source::page).is_some() {
            self.status = "Bookmarks require an editable document".into();
        } else {
            match inverted(
                physical_lines(tab.editor.read(cx).text()),
                &tab.marked_rows(cx),
            ) {
                Ok(rows) => {
                    tab.set_marks(&rows, cx);
                    self.status = format!("Bookmarks inverted · {}", rows.len());
                    self.schedule(cx);
                }
                Err(message) => self.status = message.into(),
            }
        }
        cx.notify();
    }

    pub(super) fn marked_lines(&mut self, op: Operation, w: &mut Window, cx: &mut Context<Self>) {
        let tab = &self.tabs[self.active];
        let state = tab.editor.read(cx);
        if tab.file.as_ref().and_then(Source::page).is_some()
            || (op != Copy && (tab.read_only || state.selections().len() != 1))
        {
            self.status = "Use one selection in an editable document".into();
            cx.notify();
            return;
        }
        let rows = tab.marked_rows(cx);
        if rows.is_empty() {
            self.status = "No bookmarks in this tab".into();
            cx.notify();
            return;
        }
        let editor = tab.editor.clone();
        let revision = tab.revision;
        let text = state.text().clone();
        let replacement = if op == Paste {
            match paste_text(
                cx.read_from_clipboard().and_then(|item| item.text()),
                rows.len(),
            ) {
                Ok(value) => value,
                Err(message) => {
                    self.status = message.into();
                    cx.notify();
                    return;
                }
            }
        } else {
            String::new()
        };
        let job = cx.background_spawn(async move {
            let result = plan(&text.to_string(), &rows, op);
            (rows, result)
        });
        cx.spawn_in(w, async move |view, cx| {
            let (rows, result) = job.await;
            let _ = view.update_in(cx, |pad, w, cx| {
                let Some(t) = pad.tabs.get(pad.active) else {
                    return;
                };
                cx.notify();
                if t.editor != editor
                    || t.revision != revision
                    || pad.panes.comparing()
                    || t.file.as_ref().and_then(Source::page).is_some()
                    || (op != Copy && (t.read_only || editor.read(cx).selections().len() != 1))
                    || t.marked_rows(cx) != rows
                {
                    pad.status = "Document or bookmarks changed. Try again.".into();
                    return;
                }
                let plan = match result {
                    Ok(plan) => plan,
                    Err(message) => {
                        pad.status = message.into();
                        return;
                    }
                };
                if let Some(copy) = plan.clipboard {
                    cx.write_to_clipboard(ClipboardItem::new_string(copy));
                }
                if let Some(first) = plan.ranges.first() {
                    let caret = first.start;
                    let new_marks = (op == Paste).then(|| shifted_rows(&rows, &replacement));
                    editor.update(cx, |state, cx| {
                        state.set_selections(
                            plan.ranges.into_iter().map(|r| (r, false)).collect(),
                            cx,
                        );
                        state.replace(replacement, w, cx);
                        state.set_selected_range(caret..caret, cx);
                        state.focus(w, cx);
                    });
                    if let Some(marks) = new_marks {
                        t.set_marks(&marks, cx);
                    } else if op == Keep {
                        let count = physical_lines(editor.read(cx).text());
                        t.set_marks(&(0..count).collect::<Vec<_>>(), cx);
                    } else {
                        t.marks.clear(cx);
                    }
                    pad.schedule(cx);
                }
                let verb = match op {
                    Copy => "Copied",
                    Cut => "Cut",
                    Paste => "Replaced",
                    Remove | Keep => "Removed",
                };
                pad.status = format!(
                    "{verb} {} line{}",
                    plan.count,
                    if plan.count == 1 { "" } else { "s" }
                );
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{LIMIT, Operation::*, Rope, inverted, merged, physical_lines, plan};

    fn applied(text: &str, edit: &super::Plan) -> String {
        let mut out = text.to_owned();
        for range in edit.ranges.iter().rev() {
            out.replace_range(range.clone(), "");
        }
        out
    }

    #[test]
    fn search_to_bookmark_to_copy_with_existing_marks() {
        use rspad::search::{Mode, Query};
        let text = "prior\nINFO 🦀\nERROR 1 ERROR\r\nok\nERROR 2";
        let found = Query::new("ERROR", Mode::Literal, true, true)
            .unwrap()
            .matching_rows(text, 0..text.len(), LIMIT, || false)
            .unwrap();
        let rows = merged(vec![0, 2], found).unwrap();
        assert_eq!(rows, [0, 2, 4]);
        let copied = plan(text, &rows, Copy).unwrap();
        assert_eq!(
            copied.clipboard.as_deref(),
            Some("prior\nERROR 1 ERROR\r\nERROR 2")
        );
        let rest = inverted(5, &rows).unwrap();
        assert_eq!(
            Some(applied(text, &plan(text, &rest, Remove).unwrap())),
            copied.clipboard
        );
    }

    #[test]
    fn cut_and_keep_preserve_exact_bytes_and_document_order() {
        let text = "🦀\r\n\nkeep\r\nİstanbul";
        let cut = plan(text, &[0, 1, 3], Cut).unwrap();
        assert_eq!(cut.clipboard.as_deref(), Some("🦀\r\n\nİstanbul"));
        assert_eq!(applied(text, &cut), "keep\r\n");
        assert_eq!(cut.count, 3);
        let keep = plan(text, &[0, 1, 3], Keep).unwrap();
        assert_eq!(Some(applied(text, &keep)), cut.clipboard);
        assert!(keep.clipboard.is_none());
        assert_eq!(keep.count, 1);
        assert_eq!(keep.ranges[0].start, "🦀\r\n\n".len());
    }

    #[test]
    fn empty_or_virtual_final_marks_cannot_erase_the_document() {
        for op in [Copy, Cut, Remove, Keep] {
            assert!(plan("hello\n", &[], op).is_err());
            assert!(plan("hello\n", &[1], op).is_err());
            assert!(plan("", &[0], op).is_err());
        }
        assert!(plan("hello\n", &[0], Keep).is_err());
        assert_eq!(
            applied("hello\n", &plan("hello\n", &[0], Remove).unwrap()),
            ""
        );
    }

    #[test]
    fn paste_replaces_each_body_and_keeps_mixed_line_endings() {
        let mut text = "🦀\r\n\nkeep\r\nİstanbul".to_string();
        let rows = [0, 1, 3];
        let value = "yeni\nλ";
        let edit = plan(&text, &rows, Paste).unwrap();
        assert_eq!(edit.count, 3);
        assert!(edit.clipboard.is_none());
        for range in edit.ranges.into_iter().rev() {
            text.replace_range(range, value);
        }
        assert_eq!(text, "yeni\nλ\r\nyeni\nλ\nkeep\r\nyeni\nλ");
        assert_eq!(super::shifted_rows(&rows, value), [0, 2, 5]);
        assert!(plan("hello\n", &[1], Paste).is_err());
    }

    #[test]
    fn paste_requires_nonempty_text_and_limits_total_replacement() {
        for input in [None, Some(""), Some("a\0b")] {
            assert!(super::paste_text(input.map(str::to_owned), 1).is_err());
        }
        assert!(super::paste_text(Some("x".repeat(2048)), LIMIT).is_err());
        assert_eq!(super::paste_text(Some(" ".into()), LIMIT).unwrap(), " ");
    }

    #[test]
    fn copy_only_and_remove_only() {
        let text = "one\r\ntwo🐈\nthree";
        let copied = plan(text, &[1], Copy).unwrap();
        assert!(copied.ranges.is_empty());
        assert_eq!(copied.clipboard.as_deref(), Some("two🐈\n"));
        let deleted = plan(text, &[1], Remove).unwrap();
        assert!(deleted.clipboard.is_none());
        assert_eq!(applied(text, &deleted), "one\r\nthree");
        assert_eq!(deleted.ranges[0].start, 5);
    }

    #[test]
    fn invert_and_merge_are_bounded_and_exclude_the_phantom_line() {
        for (text, n) in [
            ("", 0),
            ("\r\n", 1),
            ("\n\n", 2),
            ("a\nb", 2),
            ("a\nb\n", 2),
        ] {
            assert_eq!(physical_lines(&Rope::from(text)), n);
        }
        assert_eq!(inverted(4, &[0, 2, 4]).unwrap(), [1, 3]);
        assert_eq!(merged(vec![2, 4], vec![0, 2, 3]).unwrap(), [0, 2, 3, 4]);
        assert!(inverted(LIMIT + 1, &[]).is_err());
        assert!(merged(vec![LIMIT], (0..LIMIT).collect()).is_err());
    }
}
