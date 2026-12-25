use super::*;
use input::{InputEditsEvent, Rope, RopeExt};
use std::collections::BTreeMap;
mod navigation;
use std::ops::Range;

use rspad::recovery::macros::{
    MAX_INSERT as LIMIT, MAX_STEPS, Motion, SearchOperation, SearchStep, Step,
};
use rspad::search::Query;

pub(super) use rspad::recovery::macros::{ClipboardAction, Destination};
const SEARCH_BUDGET: usize = 64 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Tape {
    source: Option<Recording>,
    pending: Option<Task<()>>,
    pub(super) steps: Vec<Step>,
}
struct Recording {
    id: EntityId,
    before: Rope,
    cursor: usize,
    selected: Range<usize>,
    _movement: Subscription,
    bytes: usize,
    command_edit: Option<Rope>,
}

// Moves and deletions count Unicode scalars, never byte offsets from another document.
struct Patch {
    range: Range<usize>,
    replacement: String,
    selection: Range<usize>,
    reversed: bool,
    marks: Vec<usize>,
}

struct Playback {
    patches: BTreeMap<usize, Patch>,
    runs: usize,
    clipboard: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Checkpoint {
    revision: u64,
    selection: Range<usize>,
    reversed: bool,
    marks: Vec<usize>,
}

impl Checkpoint {
    fn read(tab: &Tab, cx: &App) -> Self {
        let state = tab.editor.read(cx);
        Self {
            revision: tab.revision,
            selection: state.selected_range(),
            reversed: state.is_selection_reversed(),
            marks: tab.marked_rows(cx),
        }
    }

    fn all_current(before: &BTreeMap<usize, Self>, read: impl Fn(usize) -> Option<Self>) -> bool {
        before
            .iter()
            .all(|(&index, expected)| read(index).as_ref() == Some(expected))
    }
}

#[derive(Clone)]
struct Document {
    text: Rope,
    selection: Range<usize>,
    reversed: bool,
    marks: Vec<usize>,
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
#[cfg(test)]
fn simulate(
    original: &Rope,
    selection: Range<usize>,
    steps: &[Step],
    repeat: Repeat,
) -> Option<Patch> {
    simulate_with_clipboard(original, selection, steps, repeat, None)?
        .patches
        .remove(&0)
}

#[cfg(test)]
fn simulate_with_clipboard(
    original: &Rope,
    selection: Range<usize>,
    steps: &[Step],
    repeat: Repeat,
    clipboard: Option<String>,
) -> Option<Playback> {
    let doc = Document {
        text: original.clone(),
        selection,
        reversed: false,
        marks: vec![],
    };
    simulate_batch(BTreeMap::from([(0, doc)]), &[0], steps, repeat, clipboard)
}

fn simulate_batch(
    documents: BTreeMap<usize, Document>,
    visits: &[usize],
    steps: &[Step],
    repeat: Repeat,
    mut clipboard: Option<String>,
) -> Option<Playback> {
    if steps.is_empty() || matches!(repeat, Repeat::Count(0 | 10001..)) {
        return None;
    }
    let mut states = BTreeMap::new();
    for (i, doc) in documents {
        states.insert(i, Simulation::new(doc)?);
    }
    let mut route = visits.iter().copied();
    let mut active = route.next()?;
    let mut wrote_clipboard = false;
    let mut copied_bytes = 0;
    let mut runs = 0;
    let mut budget = Budget::default();
    loop {
        let remaining = states.get(&active)?.remaining();
        if repeat == Repeat::UntilEnd && remaining == 0 {
            break;
        }
        runs += 1;
        if runs > 10000 || runs * steps.len() > 50000 {
            return None;
        }
        for step in steps {
            let state = states.get_mut(&active)?;
            state.budget = budget;
            match step {
                Step::Switch { .. } => {
                    state.last_empty = None;
                    active = route.next()?;
                }
                Step::Bookmark { previous_bookmark } => {
                    let head = if state.reversed {
                        state.selection.start
                    } else {
                        state.selection.end
                    };
                    let here = state.work.offset_to_point(head).row;
                    let row = lines::adjacent_mark(&state.marks, here, *previous_bookmark)?;
                    let pos = state.work.line_start_offset(row);
                    state.selection = pos..pos;
                    state.reversed = false;
                    state.last_empty = None;
                }
                Step::Clipboard { clipboard: action } => match action {
                    ClipboardAction::Copy | ClipboardAction::Cut => {
                        copied_bytes += state.selection.len();
                        if state.selection.is_empty()
                            || copied_bytes > SEARCH_BUDGET
                            || state.selection.len() > LIMIT
                        {
                            return None;
                        }
                        clipboard = Some(state.work.slice(state.selection.clone()).to_string());
                        wrote_clipboard = true;
                        if *action == ClipboardAction::Cut {
                            state.replace(state.selection.clone(), "", false)?;
                        }
                    }
                    ClipboardAction::Paste => {
                        let value = clipboard
                            .as_deref()
                            .filter(|v| !v.is_empty() && v.len() <= LIMIT && !v.contains('\0'))?;
                        state.replace(state.selection.clone(), value, false)?;
                    }
                },
                Step::Move { motion, extend } => state.navigate(motion, *extend)?,
                Step::Type { typed } => state.replace(state.selection.clone(), typed, false)?,
                Step::Erase { backspace } => {
                    let mut range = state.selection.clone();
                    if range.is_empty() {
                        let dest =
                            EditorState::nrr_boundary(&state.work, range.start, false, !backspace);
                        range = dest.min(range.start)..dest.max(range.end);
                    }
                    if range.is_empty() {
                        return None;
                    }
                    state.replace(range, "", false)?;
                }
                Step::Edit {
                    skip,
                    remove,
                    insert,
                } => {
                    let start = state
                        .work
                        .byte_to_char_idx(state.selection.start)
                        .checked_add_signed(*skip)?;
                    let end = start.checked_add(*remove)?;
                    if end > state.work.len_chars() {
                        return None;
                    }
                    let range =
                        state.work.char_to_byte_idx(start)..state.work.char_to_byte_idx(end);
                    state.replace(range, insert, false)?;
                }
                Step::Command {
                    command,
                    has_selection,
                    tab_width,
                } => {
                    if *has_selection == state.selection.is_empty() {
                        return None;
                    }
                    state.budget.scanned += state.work.len();
                    if state.budget.scanned > SEARCH_BUDGET {
                        return None;
                    }
                    state.last_empty = None;
                    if let Some(patch) = transform::replay_command(
                        &state.work,
                        state.selection.clone(),
                        *command,
                        *tab_width,
                    ) {
                        state.replace(patch.range, &patch.replacement, false)?;
                        if !editor_boundary(&state.work, patch.selection.start)
                            || !editor_boundary(&state.work, patch.selection.end)
                        {
                            return None;
                        }
                        state.selection = patch.selection;
                    }
                }
                Step::Search { search } => state.search(search)?,
            }
            budget = state.budget;
        }
        // Pure insertion advances the caret but never consumes the original suffix.
        match repeat {
            Repeat::Count(n) if runs == n => break,
            Repeat::UntilEnd if states.get(&active)?.remaining() >= remaining => return None,
            _ => {}
        }
    }
    if runs == 0 || route.next().is_some() {
        return None;
    }
    let mut patches = BTreeMap::new();
    let mut replaced = 0;
    for (i, state) in states {
        let patch = state.finish()?;
        replaced += patch.range.len();
        if replaced > LIMIT {
            return None;
        }
        patches.insert(i, patch);
    }
    Some(Playback {
        patches,
        runs,
        clipboard: if wrote_clipboard { clipboard } else { None },
    })
}

fn editor_boundary(text: &Rope, i: usize) -> bool {
    i <= text.len()
        && text.is_char_boundary(i)
        && !(i > 0 && text.byte(i - 1) == b'\r' && text.get_byte(i) == Some(b'\n'))
}

// These limits apply across all steps and documents in a single playback.
#[derive(Default, Clone, Copy)]
struct Budget {
    inserted: usize,
    scanned: usize,
    mark_work: usize,
}

struct Simulation<'a> {
    work: Rope,
    marks: Vec<usize>,
    budget: Budget,
    reversed: bool,
    selection: Range<usize>,
    prefix: usize,
    suffix: usize,
    original_len: usize,
    last_empty: Option<&'a SearchStep>,
    query: Option<(&'a SearchStep, Query)>,
}

impl<'a> Simulation<'a> {
    fn new(doc: Document) -> Option<Self> {
        let Document {
            text,
            selection,
            reversed,
            marks,
        } = doc;
        if !editor_boundary(&text, selection.start)
            || !editor_boundary(&text, selection.end)
            || selection.start > selection.end
            || marks.last().is_some_and(|&row| row >= text.lines_len())
        {
            return None;
        }
        let len = text.len();
        Some(Self {
            work: text,
            selection,
            reversed,
            marks,
            budget: Budget::default(),
            prefix: len,
            suffix: len,
            original_len: len,
            last_empty: None,
            query: None,
        })
    }

    fn finish(self) -> Option<Patch> {
        if !editor_boundary(&self.work, self.selection.start)
            || !editor_boundary(&self.work, self.selection.end)
        {
            return None;
        }
        let (range, replacement) = if self.prefix + self.suffix > self.original_len {
            (0..0, String::new())
        } else {
            (
                self.prefix..self.original_len - self.suffix,
                self.work
                    .slice(self.prefix..self.work.len() - self.suffix)
                    .to_string(),
            )
        };
        Some(Patch {
            range,
            replacement,
            selection: self.selection,
            reversed: self.reversed,
            marks: self.marks,
        })
    }

    fn navigate(&mut self, motion: &Motion, extend: bool) -> Option<()> {
        use Motion::*;
        use input::RopeExt;
        self.last_empty = None;
        let s = &self.selection;
        let text = &self.work;
        if matches!(motion, All) {
            self.selection = 0..text.len();
            self.reversed = false;
            return Some(());
        }
        let fixed = if self.reversed { s.end } else { s.start };
        let head = if fixed == s.start { s.end } else { s.start };
        let pos = text.offset_to_position(head);
        let row = pos.line as usize;
        let next = match motion {
            Left if !extend && !s.is_empty() => s.start,
            Right if !extend && !s.is_empty() => s.end,
            Left | Right | WordLeft | WordEnd => EditorState::nrr_boundary(
                text,
                head,
                matches!(motion, WordLeft | WordEnd),
                matches!(motion, Right | WordEnd),
            ),
            WordRight => {
                // Scintilla stops at the next word start, Option-Right at the word end.
                let mut n = head;
                let class = |ch: char| {
                    if ch.is_whitespace() {
                        0
                    } else if ch.is_alphanumeric() || ch == '_' {
                        1
                    } else {
                        2
                    }
                };
                let first = text.char_at(n).map(class);
                while let Some(c) = text.char_at(n) {
                    if Some(class(c)) != first {
                        break;
                    }
                    n += c.len_utf8();
                }
                while let Some(c) = text.char_at(n).filter(|c| c.is_whitespace()) {
                    n += c.len_utf8();
                }
                self.budget.scanned += n - head;
                if self.budget.scanned > SEARCH_BUDGET {
                    return None;
                }
                n
            }
            Home => text.line_start_offset(row),
            End => text.line_end_offset(row),
            Start => 0,
            Finish => text.len(),
            Up if row == 0 => 0,
            Down if row + 1 >= text.lines_len() => text.len(),
            Up | Down => text.position_to_offset(&input::Position::new(
                if matches!(motion, Up) {
                    pos.line - 1
                } else {
                    pos.line + 1
                },
                pos.character,
            )),
            All => unreachable!(),
        };
        let next = if !editor_boundary(text, next) {
            next.checked_sub(1)?
        } else {
            next
        };
        self.reversed = extend && next < fixed;
        self.selection = if extend {
            fixed.min(next)..fixed.max(next)
        } else {
            next..next
        };
        Some(())
    }

    fn remaining(&self) -> usize {
        self.work.len_chars() - self.work.byte_to_char_idx(self.selection.start)
    }

    fn replace(&mut self, range: Range<usize>, output: &str, backward: bool) -> Option<()> {
        if !editor_boundary(&self.work, range.start) || !editor_boundary(&self.work, range.end) {
            return None;
        }
        self.budget.inserted += output.len();
        self.prefix = self.prefix.min(range.start);
        self.suffix = self.suffix.min(self.work.len() - range.end);
        if self.budget.inserted > LIMIT || self.original_len - self.prefix - self.suffix > LIMIT {
            return None;
        }
        // Preserve the gutter's start affinity. Remap each bookmark after each
        // edit, before a later step can navigate to it.
        self.budget.mark_work += self.marks.len();
        if self.budget.mark_work > 1_000_000 {
            return None;
        }
        for row in &mut self.marks {
            let at = self.work.line_start_offset(*row);
            *row = if at >= range.end {
                at - range.len() + output.len()
            } else {
                at.min(range.start)
            };
        }
        self.work.remove(range.clone());
        self.work.insert(range.start, output);
        for at in &mut self.marks {
            *at = self.work.offset_to_point(*at).row;
        }
        self.marks.dedup();
        let caret = range.start + if backward { 0 } else { output.len() };
        self.selection = caret..caret;
        self.reversed = false;
        self.last_empty = None;
        Some(())
    }

    fn search(&mut self, search: &'a SearchStep) -> Option<()> {
        let scope = if search.operation == SearchOperation::ReplaceAll && search.in_selection {
            if self.selection.is_empty() {
                return None;
            }
            self.selection.clone()
        } else {
            0..self.work.len()
        };
        self.budget.scanned += scope.len();
        if self.budget.scanned > SEARCH_BUDGET {
            return None;
        }
        if self
            .query
            .as_ref()
            .is_none_or(|(last, _)| !search.same_query(last))
        {
            self.query = Some((search, search.query().ok()?));
        }
        let (_, query) = self.query.as_ref()?;
        let skip_empty = self
            .last_empty
            .take()
            .is_some_and(|last| search.same_query(last));
        if search.operation == SearchOperation::ReplaceAll {
            let text = self.work.slice(scope.clone()).to_string();
            let (output, count) = query.replace(&text, &search.replacement).ok()?;
            if count > 0 {
                self.replace(scope, &output, false)?;
            }
            return Some(());
        }
        let text = find::Buffer(self.work.clone());
        if search.operation == SearchOperation::ReplaceOne
            && (!self.selection.is_empty() || skip_empty)
            && let Some(output) = query
                .replacement_at(&text, self.selection.clone(), &search.replacement)
                .ok()?
        {
            return self.replace(self.selection.clone(), &output, search.backward);
        }
        let range = query
            .step(
                &text,
                self.selection.clone(),
                search.backward,
                search.wrap,
                skip_empty,
                || false,
            )
            .ok()??;
        if range.is_empty() {
            self.last_empty = Some(search);
        }
        self.selection = range;
        self.reversed = false;
        Some(())
    }
}

fn movement(name: &str) -> Option<Step> {
    use Motion::*;
    let motion = match name {
        "MoveLeft" | "SelectLeft" => Left,
        "MoveRight" | "SelectRight" => Right,
        "MoveUp" | "SelectUp" => Up,
        "MoveDown" | "SelectDown" => Down,
        "MoveHome" | "MoveToStartOfLine" | "SelectToStartOfLine" => Home,
        "MoveEnd" | "MoveToEndOfLine" | "SelectToEndOfLine" => End,
        "MoveToStart" | "SelectToStart" => Start,
        "MoveToEnd" | "SelectToEnd" => Finish,
        "MoveToPreviousWord" | "SelectToPreviousWordStart" => WordLeft,
        "MoveToNextWord" | "SelectToNextWordEnd" => WordEnd,
        "SelectAll" => All,
        _ => return None,
    };
    Some(Step::Move {
        motion,
        extend: name.starts_with("Select") && name != "SelectAll",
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
        self.tape.pending = None;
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
            if source
                .command_edit
                .take()
                .is_some_and(|expected| &expected == after)
            {
                continue;
            }
            let a = edit.start_byte;
            let b = edit.old_end_byte;
            let c = edit.new_end_byte;
            if event.nrr_bulk()
                || a > b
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
            let step = if source.selected == (a..b) {
                Step::Type {
                    typed: after.slice(a..c).to_string(),
                }
            } else if c == a
                && source.selected.is_empty()
                && ((b == source.selected.start
                    && EditorState::nrr_boundary(&source.before, b, false, false) == a)
                    || (a == source.selected.end
                        && EditorState::nrr_boundary(&source.before, a, false, true) == b))
            {
                Step::Erase {
                    backspace: b == source.selected.start,
                }
            } else {
                Step::Edit {
                    skip: start as isize - source.cursor as isize,
                    remove: source.before.byte_to_char_idx(b) - start,
                    insert: after.slice(a..c).to_string(),
                }
            };
            self.tape.steps.push(step);
            source.selected = c..c;
            source.cursor = after.byte_to_char_idx(c);
            source.before = after.clone();
            source.bytes += c - a;
        }
    }

    pub(super) fn capture_command(
        &mut self,
        editor: &Entity<EditorState>,
        step: Step,
        edited: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(source) = self
            .tape
            .source
            .as_mut()
            .filter(|s| s.id == editor.entity_id())
        else {
            return;
        };
        if self.tape.steps.len() >= MAX_STEPS || source.bytes + step.bytes() > LIMIT {
            self.tape = Tape::default();
            self.status = "Macro stopped. Recording too large.".into();
            cx.notify();
            return;
        }
        let state = editor.read(cx);
        source.before = state.text().clone();
        source.selected = state.selected_range();
        source.cursor = source.before.byte_to_char_idx(source.selected.start);
        source.command_edit = edited.then(|| source.before.clone());
        source.bytes += step.bytes();
        self.tape.steps.push(step);
    }

    /// Intercept only single-selection recording. Capture the operation, never its payload.
    pub(super) fn record_clipboard(
        &mut self,
        action: ClipboardAction,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(recording) = &self.tape.source else {
            cx.propagate();
            return;
        };
        let Some(tab) = self.tabs.get(self.active).filter(|tab| {
            tab.editor.entity_id() == recording.id && tab.editor.focus_handle(cx).is_focused(w)
        }) else {
            cx.propagate();
            return;
        };
        cx.stop_propagation();
        let editor = tab.editor.clone();
        let state = editor.read(cx);
        if tab.read_only
            || !state.is_editable()
            || state.selections().len() != 1
            || !state.is_copyable()
        {
            self.status = "Macros require an editable tab and one cursor".into();
            cx.notify();
            return;
        }
        let selection = state.selected_range();
        let replacement = match action {
            ClipboardAction::Copy | ClipboardAction::Cut => {
                if selection.is_empty() {
                    return;
                }
                if selection.len() > LIMIT {
                    self.status = "Macro clipboard limit is 1 MiB".into();
                    cx.notify();
                    return;
                }
                let text = state.text().slice(selection).to_string();
                panels::remember_clipboard(&text, cx);
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                (action == ClipboardAction::Cut).then(String::new)
            }
            ClipboardAction::Paste => {
                let Some(text) = cx
                    .read_from_clipboard()
                    .and_then(|item| item.text())
                    .filter(|s| !s.is_empty() && !s.contains('\0') && s.len() <= LIMIT)
                else {
                    self.status = "Select clipboard text up to 1 MiB".into();
                    cx.notify();
                    return;
                };
                Some(text)
            }
        };
        let edited = replacement.is_some();
        if let Some(text) = replacement {
            editor.update(cx, |state, cx| state.replace(text, w, cx));
        }
        self.capture_command(&editor, Step::Clipboard { clipboard: action }, edited, cx);
        cx.notify();
    }

    fn macro_target(&self, index: usize, cx: &App) -> Option<&Tab> {
        self.tabs.get(index).filter(|tab| {
            let state = tab.editor.read(cx);
            !tab.reading
                && !tab.saving
                && !tab.read_only
                && !self.panes.comparing()
                && tab.file.as_ref().and_then(Source::page).is_none()
                && state.is_editable()
                && state.selections().len() == 1
        })
    }

    fn macro_editor(&mut self, cx: &mut Context<Self>) -> Option<Entity<EditorState>> {
        if let Some(tab) = self.macro_target(self.active, cx) {
            return Some(tab.editor.clone());
        }
        self.status = "Macros require an editable tab and one cursor".into();
        cx.notify();
        None
    }

    pub(super) fn cancel_playback(&mut self, cx: &mut Context<Self>) -> bool {
        if self.tape.pending.take().is_none() {
            return false;
        }
        self.macro_message("Macro cancelled. No changes made.", cx);
        true
    }

    fn macro_message(&mut self, message: &str, cx: &mut Context<Self>) {
        self.status = message.into();
        if self.library.visible() {
            self.library.message = self.status.clone();
        }
        cx.notify();
    }

    pub(super) fn record(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.tape.pending = None;
        self.dismiss_tools();
        self.library.close();
        if self.tape.recording() {
            self.stop_recording();
            self.status = format!("Recorded {} steps", self.tape.steps.len());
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
                selected: state.selected_range(),
                _movement: cx.observe_keystrokes(|pad, event, w, cx| {
                    if w.window_handle() != pad.handle {
                        return;
                    }
                    let Some(editor) = pad
                        .tabs
                        .get(pad.active)
                        .map(|t| t.editor.clone())
                        .filter(|e| e.focus_handle(cx).is_focused(w))
                    else {
                        return;
                    };
                    let Some(action) = event.action.as_ref() else {
                        return;
                    };
                    let name = action.name().rsplit("::").next().unwrap_or_default();
                    if let Some(step) = movement(name) {
                        pad.capture_command(&editor, step, false, cx);
                    }
                }),
                cursor,
                before,
                bytes: 0,
                command_edit: None,
            });
            self.status = "Recording editor actions".into();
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
        if self.tape.pending.is_some() || self.tape.recording() {
            return;
        }
        let layout = self.macro_layout();
        let Some(route) = layout.clone().plan(steps, repeat) else {
            self.macro_message("Check the tab or view. Switching requires a fixed repeat count and separate documents.",cx);
            return;
        };
        let ids = self
            .tabs
            .iter()
            .map(|t| t.editor.entity_id())
            .collect::<Vec<_>>();
        let mut documents = BTreeMap::new();
        let mut before = BTreeMap::new();
        for &i in &route.visits {
            if documents.contains_key(&i) {
                continue;
            }
            let Some(tab) = self.macro_target(i, cx) else {
                self.macro_message("Macros require an editable tab and one cursor", cx);
                return;
            };
            let checkpoint = Checkpoint::read(tab, cx);
            let doc = Document {
                text: tab.editor.read(cx).text().clone(),
                selection: checkpoint.selection.clone(),
                reversed: checkpoint.reversed,
                marks: checkpoint.marks.clone(),
            };
            before.insert(i, checkpoint);
            documents.insert(i, doc);
        }
        let library = self.library.visible();
        let steps = steps.to_vec();
        // Read only if a paste can occur before an internal copy or cut.
        let first = steps.iter().find_map(|s| {
            if let Step::Clipboard { clipboard } = s {
                Some(*clipboard)
            } else {
                None
            }
        });
        let clipboard = if first == Some(ClipboardAction::Paste) {
            cx.read_from_clipboard()
                .and_then(|item| item.text())
                .filter(|s| s.len() <= LIMIT)
        } else {
            None
        };
        self.macro_message("Running macro…", cx);
        let job = cx.background_spawn(async move {
            simulate_batch(documents, &route.visits, &steps, repeat, clipboard)
        });
        self.tape.pending = Some(cx.spawn_in(w, async move |view, cx| {
            let result = job.await;
            let _ = view.update_in(cx, |pad, w, cx| {
                pad.tape.pending = None;
                // Validate every visited tab before committing any of them, including
                // the tab order and which document is visible on the opposite side.
                let current = pad.library.visible() == library
                    && pad.macro_layout() == layout
                    && pad.tabs.iter().map(|t| t.editor.entity_id()).eq(ids)
                    && Checkpoint::all_current(&before, |i| {
                        pad.macro_target(i, cx).map(|tab| Checkpoint::read(tab, cx))
                    });
                if !current {
                    pad.macro_message("Macro cancelled because the document or selection changed",cx);
                } else if let Some(batch) = result {
                    pad.apply_playback(batch,route.end,w,cx);
                } else {
                    pad.macro_message(if repeat == Repeat::UntilEnd {
                        "Macro must consume text and fit to the end within limits. No changes made."
                    } else {
                        "No match, missing bookmark, incompatible selection or playback limit reached. No changes made."
                    },cx);
                }
            });
        }));
    }

    fn apply_playback(
        &mut self,
        batch: Playback,
        end: navigation::Layout,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let status = format!(
            "Macro completed · {} run{}",
            batch.runs,
            if batch.runs == 1 { "" } else { "s" }
        );
        self.library.close();
        self.close_search(cx);
        for (i, patch) in batch.patches {
            let tab = &self.tabs[i];
            let changed =
                tab.editor.read(cx).text().slice(patch.range.clone()) != patch.replacement.as_str();
            tab.editor.update(cx, |state, cx| {
                if changed {
                    state.set_selected_range(patch.range, cx);
                    state.replace(patch.replacement, w, cx);
                }
                state.set_selected_range_with_direction(patch.selection, patch.reversed, cx);
            });
            if changed {
                tab.set_marks(&patch.marks, cx);
            }
        }
        if let Some(text) = batch.clipboard {
            panels::remember_clipboard(&text, cx);
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
        if let Some(pair) = end.pair
            && self.pane_indices() != Some(pair)
        {
            let other = 1 - end.side;
            self.select_in_view(pair[other], other, w, cx);
        }
        if self.active != end.active || self.active_side() != end.side {
            self.select_in_view(end.active, end.side, w, cx);
        }
        self.tabs[end.active].editor.focus_handle(cx).focus(w, cx);
        self.schedule(cx);
        let pad = cx.weak_entity();
        cx.defer(move |cx| {
            let _ = pad.update(cx, |pad, cx| {
                pad.status = status;
                cx.notify();
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{Patch, Repeat, Rope, SearchOperation, SearchStep, Step, simulate};
    use rspad::recovery::macros::SearchMode;

    #[test]
    fn changed_selection_revision_marks_or_unavailable_target_veto_the_whole_batch() {
        use super::{BTreeMap, Checkpoint};
        let stamp = Checkpoint {
            revision: 2,
            selection: 0..5,
            reversed: false,
            marks: vec![1, 3],
        };
        let before = BTreeMap::from([(0, stamp.clone()), (1, stamp.clone())]);
        let current = |second: Option<Checkpoint>| {
            Checkpoint::all_current(&before, |i| {
                if i == 0 {
                    Some(stamp.clone())
                } else {
                    second.clone()
                }
            })
        };
        assert!(current(Some(stamp.clone())));
        assert!(!current(None));
        for change in [
            Checkpoint {
                revision: 3,
                ..stamp.clone()
            },
            Checkpoint {
                selection: 1..5,
                ..stamp.clone()
            },
            Checkpoint {
                reversed: true,
                ..stamp.clone()
            },
            Checkpoint {
                marks: vec![],
                ..stamp.clone()
            },
        ] {
            assert!(!current(Some(change)));
        }
    }

    #[test]
    fn reversed_selection_uses_the_caret_in_each_document() {
        use super::{Destination, Document, simulate_batch};
        let doc = Document {
            text: Rope::from("a\nb\nc"),
            selection: 0..3,
            reversed: true,
            marks: vec![1, 2],
        };
        let steps = [
            Step::Switch {
                switch: Destination::OtherView,
            },
            Step::Bookmark {
                previous_bookmark: false,
            },
        ];
        let result = simulate_batch(
            [(0, doc.clone()), (1, doc)].into(),
            &[0, 1],
            &steps,
            Repeat::Count(1),
            None,
        )
        .unwrap();
        assert_eq!(result.patches[&1].selection, 2..2);
        assert!(result.patches[&0].reversed);
    }

    #[test]
    fn bookmark_navigation_tracks_inserted_lines_and_wraps() {
        use super::{Document, simulate_batch};
        let text = Rope::from("a\r\n🦀\r\nend");
        let doc = Document {
            text,
            selection: 0..0,
            reversed: false,
            marks: vec![1, 2],
        };
        let previous = Step::Bookmark {
            previous_bookmark: true,
        };
        let next = Step::Bookmark {
            previous_bookmark: false,
        };
        let run = |steps: &[Step]| {
            simulate_batch(
                [(0, doc.clone())].into(),
                &[0],
                steps,
                Repeat::Count(1),
                None,
            )
            .unwrap()
            .patches
            .remove(&0)
            .unwrap()
        };
        assert_eq!(run(std::slice::from_ref(&previous)).selection, 9..9);
        let patch = run(&[
            Step::Type {
                typed: "x\r\n".into(),
            },
            next.clone(),
            next.clone(),
            next,
            previous,
        ]);
        assert_eq!(patch.marks, [2, 3]);
        assert_eq!(patch.selection, 12..12);
        assert_eq!(patch.replacement, "x\r\n");
    }

    #[test]
    fn cross_tab_clipboard_uses_each_selection_and_late_failure_discards_every_patch() {
        use super::{ClipboardAction::*, Destination, Document, simulate_batch};
        let doc = |text: &str, selection| Document {
            text: Rope::from(text),
            selection,
            reversed: false,
            marks: vec![],
        };
        let docs = [(0, doc("a🦀", 1..5)), (1, doc("old", 0..3))];
        let mut steps = vec![
            Step::Clipboard { clipboard: Cut },
            Step::Switch {
                switch: Destination::NextTab,
            },
            Step::Clipboard { clipboard: Paste },
            Step::Switch {
                switch: Destination::PreviousTab,
            },
            Step::Type { typed: "!".into() },
        ];
        let run = |steps: &[Step]| {
            simulate_batch(
                docs.clone().into(),
                &[0, 1, 0],
                steps,
                Repeat::Count(1),
                None,
            )
        };
        let batch = run(&steps).unwrap();
        assert_eq!(batch.patches.len(), 2);
        assert_eq!(batch.patches[&0].range, 1..5);
        assert_eq!(batch.patches[&0].replacement, "!");
        assert_eq!(batch.patches[&1].range, 0..3);
        assert_eq!(batch.patches[&1].replacement, "🦀");
        assert_eq!(batch.clipboard.as_deref(), Some("🦀"));
        steps.push(Step::Bookmark {
            previous_bookmark: false,
        });
        assert!(run(&steps).is_none());
        assert_eq!(docs[0].1.text.to_string(), "a🦀");
        assert_eq!(docs[1].1.text.to_string(), "old");
    }

    #[test]
    fn batch_limits_cannot_be_reset_by_changing_tabs() {
        use super::{Destination, Document, LIMIT, simulate_batch};
        let doc = Document {
            text: Rope::from(""),
            selection: 0..0,
            reversed: false,
            marks: vec![],
        };
        let paste = Step::Clipboard {
            clipboard: super::ClipboardAction::Paste,
        };
        let steps = [
            paste.clone(),
            Step::Switch {
                switch: Destination::OtherView,
            },
            paste,
        ];
        let run = |n| {
            simulate_batch(
                [(0, doc.clone()), (1, doc.clone())].into(),
                &[0, 1],
                &steps,
                Repeat::Count(1),
                Some("x".repeat(n)),
            )
        };
        assert!(run(LIMIT / 2).is_some());
        assert!(run(LIMIT / 2 + 1).is_none());
    }

    #[test]
    fn clipboard_steps_resolve_at_playback_and_commit_only_on_success() {
        use super::{ClipboardAction::*, simulate_with_clipboard};
        let text = Rope::from("a🦀b");
        let op = |clipboard| Step::Clipboard { clipboard };
        let run = |steps: &[Step], paste: &str| {
            simulate_with_clipboard(&text, 1..5, steps, Repeat::Count(1), Some(paste.into()))
        };
        for value in ["different", "şu an"] {
            let patch = run(&[op(Paste)], value).unwrap();
            assert_eq!(patch.patches[&0].replacement, value);
            assert!(patch.clipboard.is_none());
        }
        let patch = run(&[op(Cut), op(Paste)], "unused").unwrap();
        assert_eq!(patch.patches[&0].replacement, "🦀");
        assert_eq!(patch.clipboard.as_deref(), Some("🦀"));
        assert!(run(&[op(Cut), op(Copy)], "unused").is_none());
        assert!(run(&[op(Paste)], "").is_none());
        assert!(run(&[op(Paste)], "a\0b").is_none());
        assert!(run(&[op(Paste)], &"a".repeat(super::LIMIT + 1)).is_none());
    }
    fn replay(original: &Rope, origin: usize, steps: &[Step]) -> Option<Patch> {
        simulate(original, origin..origin, steps, Repeat::Count(1))
    }

    #[test]
    fn repeat_is_one_unicode_patch_or_nothing() {
        let text = Rope::from("a🦀İd");
        let steps = [step(0, 1, "Z")];
        let mut result =
            super::simulate_with_clipboard(&text, 1..1, &steps, Repeat::Count(2), None).unwrap();
        let patch = result.patches.remove(&0).unwrap();
        assert_eq!(
            (patch.range, patch.replacement, patch.selection, result.runs),
            (1..7, "ZZ".into(), 3..3, 2)
        );
        assert!(simulate(&text, 1..1, &steps, Repeat::Count(4)).is_none());
        assert_eq!(text.to_string(), "a🦀İd");
    }

    #[test]
    fn until_end_requires_progress_and_respects_crlf() {
        let end = Repeat::UntilEnd;
        let text = Rope::from("a🦀İ");
        assert!(simulate(&text, 0..0, &[step(0, 0, "x")], end).is_none());
        assert!(simulate(&text, 0..0, &[step(0, 0, "")], end).is_none());
        let mut result =
            super::simulate_with_clipboard(&text, 1..1, &[step(0, 1, "")], end, None).unwrap();
        let patch = result.patches.remove(&0).unwrap();
        assert_eq!((result.runs, patch.range, patch.selection), (2, 1..7, 1..1));
        assert!(simulate(&Rope::from("ab\r\n"), 0..0, &[step(0, 1, "!")], end).is_none());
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
                0..0,
                &[step(0, 0, &"x".repeat(1024))],
                Repeat::Count(1025)
            )
            .is_none()
        );
        assert!(
            simulate(
                &Rope::from(""),
                0..0,
                &vec![step(0, 0, ""); 6],
                Repeat::Count(10000)
            )
            .is_none()
        );
    }
    fn step(skip: isize, remove: usize, insert: &str) -> Step {
        Step::Edit {
            skip,
            remove,
            insert: insert.into(),
        }
    }
    #[test]
    fn motion_and_selection_adapt_to_different_input() {
        let mv = |s| super::movement(s).unwrap();
        for word in ["a", "değişken"] {
            let original = Rope::from(format!("{word} rest\r\n🦀!"));
            let patch = replay(
                &original,
                0,
                &[mv("SelectToNextWordEnd"), Step::Type { typed: "X".into() }],
            )
            .unwrap();
            assert_eq!(patch.range, 0..word.len());
            let patch = replay(
                &original,
                0,
                &[
                    mv("MoveToEnd"),
                    mv("SelectLeft"),
                    mv("SelectLeft"),
                    mv("SelectRight"),
                    Step::Type { typed: "".into() },
                ],
            )
            .unwrap();
            assert_eq!(patch.range, original.len() - 1..original.len());
            let patch = replay(
                &original,
                0,
                &[mv("MoveDown"), Step::Erase { backspace: true }],
            )
            .unwrap();
            assert_eq!(original.slice(patch.range).to_string(), "\r\n");
        }
        let text = Rope::from("e\u{301}🦀");
        let p = replay(&text, 0, &[Step::Erase { backspace: false }]).unwrap();
        assert_eq!(p.range, 0..3);
        assert!(super::movement("Save").is_none());
    }
    #[test]
    fn replay_unicode_and_reverse_moves() {
        let text = Rope::from("a🦀cd");
        let patch = replay(&text, 1, &[step(1, 1, "İ"), step(-2, 1, "😃")]).unwrap();
        assert_eq!(patch.range, 1..6);
        assert_eq!(patch.replacement, "😃İ");
        assert_eq!(patch.selection, 5..5);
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
            (patch.range, patch.replacement, patch.selection),
            (1..1, "1Z3".into(), 3..3)
        );
    }

    fn search(operation: SearchOperation, needle: &str, replacement: &str) -> SearchStep {
        SearchStep {
            operation,
            needle: needle.into(),
            replacement: replacement.into(),
            mode: SearchMode::Regex,
            case: false,
            word: false,
            dot_all: false,
            backward: false,
            wrap: false,
            in_selection: false,
        }
    }

    #[test]
    fn conditional_and_extended_macros_respect_selection_and_abort_bad_replacements() {
        let text = Rope::from("ab ab");
        let mut step = search(SearchOperation::ReplaceAll, "(a)|(b)", "(?1X:Y)");
        step.in_selection = true;
        let apply = |s| simulate(&text, 3..5, &[Step::Search { search: s }], Repeat::Count(1));
        let patch = apply(step.clone()).unwrap();
        assert_eq!((patch.range, patch.replacement), (3..5, "XY".into()));
        step.replacement = "(?9X:Y)".into();
        assert!(apply(step).is_none());
        let mut extended = search(SearchOperation::ReplaceAll, r"\x61", r"\u0130");
        extended.mode = SearchMode::Escaped;
        let patch = apply(extended).unwrap();
        let mut result = text.to_string();
        result.replace_range(patch.range, &patch.replacement);
        assert_eq!(result, "İb İb");
    }
    #[test]
    fn recorded_commands_use_current_text_and_never_edit_after_a_failed_find() {
        use rspad::recovery::macros::TextCommand;
        let commands = [
            Step::Search {
                search: search(SearchOperation::FindNext, r"\w+", ""),
            },
            Step::Command {
                command: TextCommand::Upper,
                has_selection: true,
                tab_width: 4,
            },
        ];
        let text = Rope::from("straße  new");
        let p = simulate(&text, 0..0, &commands, Repeat::Count(2)).unwrap();
        assert_eq!(p.replacement, "STRASSE  NEW");
        assert!(simulate(&text, 0..0, &commands, Repeat::Count(3)).is_none());
        assert!(replay(&text, 0, &commands[1..]).is_none());
        let join = Step::Command {
            command: TextCommand::JoinLines,
            has_selection: false,
            tab_width: 4,
        };
        assert_eq!(
            replay(&Rope::from("longer\r\n  ç"), 0, &[join])
                .unwrap()
                .replacement,
            "longer ç"
        );
    }

    #[test]
    fn find_and_replace_resolve_new_ranges_on_each_run() {
        let find = search(SearchOperation::FindNext, "(a+)", "<$1>");
        let replace = SearchStep {
            operation: SearchOperation::ReplaceOne,
            ..find.clone()
        };
        let text = Rope::from("a · AAAA");
        let steps = [
            Step::Search { search: find },
            Step::Search { search: replace },
        ];
        let patch = simulate(&text, 0..0, &steps, Repeat::Count(2)).unwrap();
        assert_eq!(patch.range, 0..text.len());
        assert_eq!(patch.replacement, "<a> · <AAAA>");
        assert_eq!(patch.selection, 13..13);
    }

    #[test]
    fn find_only_changes_selection_and_zero_width_queries_can_advance() {
        let find = Step::Search {
            search: search(SearchOperation::FindNext, "^", ""),
        };
        let text = Rope::from("first\nsecond");
        let patch = simulate(&text, 0..0, &[find], Repeat::Count(2)).unwrap();
        assert!(patch.range.is_empty());
        assert!(patch.replacement.is_empty());
        assert_eq!(patch.selection, 6..6);
    }

    #[test]
    fn replace_one_reuses_the_zero_width_match_from_find() {
        let find = search(SearchOperation::FindNext, "^", "");
        let replace = SearchStep {
            operation: SearchOperation::ReplaceOne,
            replacement: ">".into(),
            ..find.clone()
        };
        let text = Rope::from("first\nsecond");
        let steps = [
            Step::Search { search: find },
            Step::Search { search: replace },
        ];
        let patch = replay(&text, 1, &steps).unwrap();
        assert_eq!(
            (patch.range, patch.replacement, patch.selection),
            (6..6, ">".into(), 7..7)
        );
    }

    #[test]
    fn replace_all_uses_current_selection_and_keeps_playback_atomic() {
        let replace = Step::Search {
            search: SearchStep {
                in_selection: true,
                ..search(SearchOperation::ReplaceAll, "a+", "x")
            },
        };
        let text = Rope::from("aaa aa a");
        let patch = simulate(
            &text,
            4..8,
            std::slice::from_ref(&replace),
            Repeat::Count(1),
        )
        .unwrap();
        assert_eq!(patch.range, 4..8);
        assert_eq!(patch.replacement, "x x");
        assert!(simulate(&text, 4..8, &[replace], Repeat::Count(2)).is_none());
        assert_eq!(text.to_string(), "aaa aa a");
    }
}
