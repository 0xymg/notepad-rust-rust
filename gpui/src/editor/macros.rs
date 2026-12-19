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
    runs: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Repeat {
    Count(usize),
    UntilEnd,
}

impl Repeat {
    pub fn count(value: &str) -> Option<Self> {
        value
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|n| (1..=10000).contains(n))
            .map(Self::Count)
    }
}

// Simulate all edits before touching the editor. Track the prefix and suffix
// that stayed unchanged, then submit one atomic replacement for Undo.
fn simulate(original: &Rope, origin: usize, steps: &[Step], repeat: Repeat) -> Option<Patch> {
    if steps.is_empty() || matches!(repeat, Repeat::Count(0 | 10001..)) {
        return None;
    }
    let insert_bytes: usize = steps.iter().map(|s| s.insert.len()).sum();
    let mut runs = 0;
    let mut work = original.clone();
    let mut pos = work.byte_to_char_idx(origin);
    let mut prefix = original.len();
    let mut suffix = original.len();
    loop {
        let remaining = work.len_chars() - pos;
        if repeat == Repeat::UntilEnd && remaining == 0 {
            break;
        }
        runs += 1;
        if runs > 10000 || runs * steps.len() > 50000 || runs * insert_bytes > LIMIT {
            return None;
        }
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
        // Pure insertion advances the caret but never consumes the original suffix.
        match repeat {
            Repeat::Count(n) if runs == n => break,
            Repeat::UntilEnd if work.len_chars() - pos >= remaining => return None,
            _ => {}
        }
    }
    if runs == 0 {
        return None;
    }
    let cursor = work.char_to_byte_idx(pos);
    if cursor > 0 && work.byte(cursor - 1) == b'\r' && work.get_byte(cursor) == Some(b'\n') {
        return None;
    }
    Some(Patch {
        runs,
        range: prefix..original.len() - suffix,
        replacement: work.slice(prefix..work.len() - suffix).to_string(),
        cursor,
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
        if tab.reading
            || tab.saving
            || self.panes.comparing()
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
        self.play_steps(&self.tape.steps.clone(), Repeat::Count(1), w, cx);
    }

    pub(super) fn play_steps(
        &mut self,
        steps: &[Step],
        repeat: Repeat,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = self.macro_editor(cx) else {
            return;
        };
        let state = editor.read(cx);
        let Some(patch) = simulate(state.text(), state.selected_range().start, steps, repeat)
        else {
            self.status = if repeat == Repeat::UntilEnd {
                "Macro must consume text and fit to the end within limits. No changes made."
            } else {
                "Macro does not fit here or exceeds playback limits. No changes made."
            }
            .into();
            cx.notify();
            return;
        };
        self.status = format!(
            "Macro completed · {} run{}",
            patch.runs,
            if patch.runs == 1 { "" } else { "s" }
        );
        self.library.close();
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
    use super::{Patch, Repeat, Rope, Step, simulate};
    fn replay(original: &Rope, origin: usize, steps: &[Step]) -> Option<Patch> {
        simulate(original, origin, steps, Repeat::Count(1))
    }

    #[test]
    fn repeat_is_one_unicode_patch_or_nothing() {
        let text = Rope::from("a🦀İd");
        let steps = [step(0, 1, "Z")];
        let patch = simulate(&text, 1, &steps, Repeat::Count(2)).unwrap();
        assert_eq!(
            (patch.range, patch.replacement, patch.cursor, patch.runs),
            (1..7, "ZZ".into(), 3, 2)
        );
        assert!(simulate(&text, 1, &steps, Repeat::Count(4)).is_none());
        assert_eq!(text.to_string(), "a🦀İd");
    }

    #[test]
    fn until_end_requires_progress_and_respects_crlf() {
        let end = Repeat::UntilEnd;
        let text = Rope::from("a🦀İ");
        assert!(simulate(&text, 0, &[step(0, 0, "x")], end).is_none());
        assert!(simulate(&text, 0, &[step(0, 0, "")], end).is_none());
        let patch = simulate(&text, 1, &[step(0, 1, "")], end).unwrap();
        assert_eq!((patch.runs, patch.range, patch.cursor), (2, 1..7, 1));
        assert!(simulate(&Rope::from("ab\r\n"), 0, &[step(0, 1, "!")], end).is_none());
    }

    #[test]
    fn repeat_limits_apply_to_whole_operation() {
        assert_eq!(Repeat::count(" 42 "), Some(Repeat::Count(42)));
        for value in ["", "0", "-1", "1.5", "10001"] {
            assert!(Repeat::count(value).is_none());
        }
        assert!(
            simulate(
                &Rope::from(""),
                0,
                &[step(0, 0, &"x".repeat(1024))],
                Repeat::Count(1025)
            )
            .is_none()
        );
        assert!(
            simulate(
                &Rope::from(""),
                0,
                &vec![step(0, 0, ""); 6],
                Repeat::Count(10000)
            )
            .is_none()
        );
    }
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
        assert!(replay(&Rope::from("a\nb"), 1, &[step(0, 0, "\r")]).is_none());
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
