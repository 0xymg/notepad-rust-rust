use super::*;
use input::{InputEditsEvent, Rope};
use std::ops::Range;

use rspad::recovery::macros::{MAX_INSERT as LIMIT, MAX_STEPS, Step};

#[derive(Default)]
pub(super) struct Tape {
    source: Option<Recording>,
    pub(super) steps: Vec<Step>,
}
struct Recording {
    id: EntityId,
    before: Rope,
    cursor: usize,
    bytes: usize,
}

// Moves and deletions count Unicode scalars, never byte offsets from another document.
struct Patch {
    range: Range<usize>,
    replacement: String,
    cursor: usize,
}

// Simulate all edits before touching the editor. Track the prefix and suffix
// that stayed unchanged, then submit one atomic replacement for Undo.
fn replay(original: &Rope, origin: usize, steps: &[Step]) -> Option<Patch> {
    let mut work = original.clone();
    let mut pos = work.byte_to_char_idx(origin);
    let mut prefix = original.len();
    let mut suffix = original.len();
    for step in steps {
        let start = pos.checked_add_signed(step.skip)?;
        let end = start.checked_add(step.remove)?;
        if end > work.len_chars() {
            return None;
        }
        let a = work.char_to_byte_idx(start);
        let b = work.char_to_byte_idx(end);
        // An LF-recorded move can land between the halves of a CRLF.
        if [a, b]
            .into_iter()
            .any(|i| i > 0 && work.byte(i - 1) == b'\r' && work.get_byte(i) == Some(b'\n'))
        {
            return None;
        }
        prefix = prefix.min(a);
        suffix = suffix.min(work.len() - b);
        if original.len() - prefix - suffix > LIMIT {
            return None;
        }
        work.remove(a..b);
        work.insert(a, &step.insert);
        pos = start + step.insert.chars().count();
    }
    if steps.is_empty() {
        return None;
    }
    Some(Patch {
        range: prefix..original.len() - suffix,
        replacement: work.slice(prefix..work.len() - suffix).to_string(),
        cursor: work.char_to_byte_idx(pos),
    })
}

impl Tape {
    pub fn recording(&self) -> bool {
        self.source.is_some()
    }
    pub fn ready(&self) -> bool {
        !self.recording() && !self.steps.is_empty()
    }
}

impl Pad {
    pub(super) fn stop_recording(&mut self) {
        self.tape.source = None;
    }

    pub(super) fn clear_macro(&mut self, cx: &mut Context<Self>) {
        self.tape = Tape::default();
        self.status = "Macro cleared".into();
        cx.notify();
    }

    pub(super) fn capture_edits(
        &mut self,
        id: EntityId,
        event: &InputEditsEvent,
        cx: &mut Context<Self>,
    ) {
        let Some(source) = self.tape.source.as_mut().filter(|s| s.id == id) else {
            return;
        };
        for (edit, after) in event.edits() {
            let a = edit.start_byte;
            let b = edit.old_end_byte;
            let c = edit.new_end_byte;
            if a > b
                || a > c
                || b > source.before.len()
                || c > after.len()
                || source.before.len() - b != after.len() - c
                || self.tape.steps.len() >= MAX_STEPS
                || source.bytes + c - a > LIMIT
                || b - a > LIMIT
            {
                self.tape = Tape::default();
                self.status = "Macro stopped. Edit or recording too large.".into();
                cx.notify();
                return;
            }
            let start = source.before.byte_to_char_idx(a);
            self.tape.steps.push(Step {
                skip: start as isize - source.cursor as isize,
                remove: source.before.byte_to_char_idx(b) - start,
                insert: after.slice(a..c).to_string(),
            });
            source.cursor = after.byte_to_char_idx(c);
            source.before = after.clone();
            source.bytes += c - a;
        }
    }

    fn macro_editor(&mut self, cx: &mut Context<Self>) -> Option<Entity<EditorState>> {
        let tab = &self.tabs[self.active];
        if self.panes.comparing()
            || tab.file.as_ref().and_then(Source::page).is_some()
            || tab.editor.read(cx).selections().len() != 1
        {
            self.status = "Macros require an editable tab and one cursor".into();
            cx.notify();
            return None;
        }
        Some(tab.editor.clone())
    }

    pub(super) fn record(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.dismiss_tools();
        self.library.close();
        if self.tape.recording() {
            self.stop_recording();
            self.status = format!("Recorded {} edits", self.tape.steps.len());
        } else {
            let Some(editor) = self.macro_editor(cx) else {
                return;
            };
            let state = editor.read(cx);
            let before = state.text().clone();
            let cursor = before.byte_to_char_idx(state.selected_range().start);
            self.tape.steps.clear();
            self.tape.source = Some(Recording {
                id: editor.entity_id(),
                cursor,
                before,
                bytes: 0,
            });
            self.status = "Recording text edits".into();
            editor.focus_handle(cx).focus(w, cx);
        }
        cx.notify();
    }

    pub(super) fn play(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.tape.ready() {
            self.status = "Record and stop a macro first".into();
            cx.notify();
            return;
        }
        let Some(editor) = self.macro_editor(cx) else {
            return;
        };
        let state = editor.read(cx);
        let Some(patch) = replay(state.text(), state.selected_range().start, &self.tape.steps)
        else {
            self.status = "Macro does not fit here. No changes made.".into();
            cx.notify();
            return;
        };
        editor.update(cx, |state, cx| {
            state.set_selected_range(patch.range, cx);
            state.replace(patch.replacement, w, cx);
            state.set_selected_range(patch.cursor..patch.cursor, cx);
            state.focus(w, cx);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{Rope, Step, replay};
    fn step(skip: isize, remove: usize, insert: &str) -> Step {
        Step {
            skip,
            remove,
            insert: insert.into(),
        }
    }
    #[test]
    fn replay_unicode_and_reverse_moves() {
        let text = Rope::from("a🦀cd");
        let patch = replay(&text, 1, &[step(1, 1, "İ"), step(-2, 1, "😃")]).unwrap();
        assert_eq!(patch.range, 1..6);
        assert_eq!(patch.replacement, "😃İ");
        assert_eq!(patch.cursor, 5);
    }
    #[test]
    fn invalid_late_move_rejects_all() {
        let text = Rope::from("a");
        assert!(replay(&text, 0, &[step(0, 0, "abc"), step(0, 2, "")]).is_none());
        assert!(replay(&text, 0, &[step(-1, 0, "")]).is_none());
        assert_eq!(text.to_string(), "a");
    }
    #[test]
    fn never_split_crlf() {
        let text = Rope::from("a\r\nb");
        assert!(replay(&text, 1, &[step(1, 0, "z")]).is_none());
        assert!(replay(&text, 1, &[step(0, 1, "")]).is_none());
        assert_eq!(replay(&text, 1, &[step(0, 2, "")]).unwrap().range, 1..3);
    }

    #[test]
    fn replace_inside_insertion() {
        let patch = replay(&Rope::from("ab"), 1, &[step(0, 0, "123"), step(-2, 1, "Z")]).unwrap();
        assert_eq!(
            (patch.range, patch.replacement, patch.cursor),
            (1..1, "1Z3".into(), 3)
        );
    }
}
