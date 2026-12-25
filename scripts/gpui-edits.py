"""Let GPUI's input engine apply and replay thousands of edits as one change.

Run by gpui-views.py against a fresh staged copy. Fail on changed upstream
anchors instead of silently publishing an engine missing one of the hooks.
"""
import shutil


def edit(path, changes):
    text = path.read_text()
    for old, new, *count in changes:
        assert text.count(old) == (count or [1])[0], old
        text = text.replace(old, new)
    path.write_text(text)


shutil.copyfile(bulk, base / "nrr_bulk.rs")
# Undo hands out its texts without copying them.
edit(base / "change.rs", [
    ("use std::fmt::Debug;\n", "use std::{fmt::Debug, rc::Rc};\n"),
    ("old_text: String,", "old_text: Rc<String>,"),
    ("new_text: String,", "new_text: Rc<String>,"),
    ("        old_text: &str,\n", "        old_text: impl Into<String>,\n"),
    ("old_text: old_text.to_string(),", "old_text: Rc::new(old_text.into()),"),
    ("new_text: new_text.to_string(),", "new_text: Rc::new(new_text.to_string()),"),
])
edit(base / "undo_manager.rs", [
    ("""                last.new_text
                    .truncate(change.old_range.start - last.new_range.start);
                last.new_text.push_str(&change.new_text);
""", """                let typed = std::rc::Rc::make_mut(&mut last.new_text);
                typed.truncate(change.old_range.start - last.new_range.start);
                typed.push_str(&change.new_text);
"""),
    ("    nrr_state: u64,\n", "    nrr_state: u64,\n    nrr_bulk: bool,\n"),
    ("            nrr_state: self.nrr_next,\n", "            nrr_state: self.nrr_next,\n            nrr_bulk: false,\n"),
    ("pub(crate) struct Replay {\n", "pub(crate) struct Replay {\n    pub(super) nrr_bulk: bool,\n"),
    ("        let replay = Replay {\n", "        let replay = Replay {\n            nrr_bulk: transaction.nrr_bulk,\n", 2),
    ("    pub(super) fn nrr_savepoint(", """    /// Undo and redo the last entry the way it was made, as one large change.
    pub(super) fn nrr_mark_bulk(&mut self) {
        if let Some(transaction) = self.undo_transactions.last_mut() {
            transaction.nrr_bulk = true;
        }
    }

    pub(super) fn nrr_savepoint("""),
    # The manager's own test compares the texts.
    ("assert_eq!(transaction[0].new_text,", "assert_eq!(*transaction[0].new_text,"),
    ("assert_eq!(transaction[1].new_text,", "assert_eq!(*transaction[1].new_text,"),
])
# An edit may come before the first frame, which creates the highlighter. The
# text around the edit is just as new to it.
edit(base / "mode.rs", [
    ("""                if !ensure_highlighter(highlighter, highlighter_factory.as_ref(), language) {
                    return;
                }

                let edit = update.input_edit""", """                let first = highlighter.borrow().is_none();
                if !ensure_highlighter(highlighter, highlighter_factory.as_ref(), language) {
                    return;
                }

                let edit = first.then(|| nrr_whole(update.new_text)).or(update.input_edit);
                let edit = edit"""),
    ("""        if !ensure_highlighter(highlighter, highlighter_factory.as_ref(), language) {
            return;
        }
        M::drive_highlighter_batch(""", """        let first = highlighter.borrow().is_none();
        if !ensure_highlighter(highlighter, highlighter_factory.as_ref(), language) {
            return;
        }
        let whole = edits.last().filter(|_| first).map(|(_, text)| [(nrr_whole(text), text.clone())]);
        let edits = whole.as_ref().map_or(edits, |whole| whole);
        M::drive_highlighter_batch("""),
    ("/// Builds the tree-sitter edit for a text replacement.\n", """/// The edit that puts `text` into an empty document.
fn nrr_whole(text: &Rope) -> InputEdit {
    InputEdit {
        start_byte: 0,
        old_end_byte: 0,
        new_end_byte: text.len(),
        start_position: crate::input::Point::new(0, 0),
        old_end_position: crate::input::Point::new(0, 0),
        new_end_position: text.offset_to_point(text.len()),
    }
}

/// Builds the tree-sitter edit for a text replacement.
"""),
])
edit(base / "state.rs", [
    ("Change::new(range, &old_text, new_range, new_text)", "Change::new(range, old_text, new_range, new_text)"),
    # Observers of a large batch get one edit, and the rows of all of them.
    ("""pub struct InputEditsEvent {
    edits: Vec<(InputEdit, Rope)>,
""", """pub struct InputEditsEvent {
    edits: Vec<(InputEdit, Rope)>,
    nrr_rows: Vec<[usize; 3]>,
"""),
    ("""    pub fn edits(&self) -> &[(InputEdit, Rope)] {
        &self.edits
    }
""", """    pub fn edits(&self) -> &[(InputEdit, Rope)] {
        &self.edits
    }

    /// Whether [`Self::edits`] describes many edits by the region they changed.
    pub fn nrr_bulk(&self) -> bool {
        !self.nrr_rows.is_empty()
    }

    /// The first row of every edit, then its last row before and after, in
    /// application order.
    pub fn nrr_rows(&self) -> impl Iterator<Item = [usize; 3]> {
        let edits = if self.nrr_bulk() { &[][..] } else { &self.edits };
        let rows = |(edit, _): &(InputEdit, Rope)| {
            [edit.start_position, edit.old_end_position, edit.new_end_position].map(|at| at.row)
        };
        edits.iter().map(rows).chain(self.nrr_rows.iter().copied())
    }
"""),
    ("            edits: self.last_input_edits.clone(),\n", """            edits: self.last_input_edits.clone(),
            nrr_rows: std::mem::take(&mut self.nrr_rows),
"""),
    ("    nrr_crlf: bool,\n", """    nrr_crlf: bool,
    nrr_max_single: usize,
    nrr_rows: Vec<[usize; 3]>,
"""),
    ("            nrr_crlf: false,\n", """            nrr_crlf: false,
            nrr_max_single: NRR_MAX_SINGLE,
            nrr_rows: Vec::new(),
"""),
    ("""            this.emit_events = true;
            this.undo_manager.set_ignoring(false);
        });
        self.set_selections(selections, cx);
""", """            this.emit_events = true;
            this.undo_manager.set_ignoring(false);
            if event.nrr_bulk() {
                this.update_fold_candidates();
            }
        });
        self.set_selections(selections, cx);
"""),
    ("    pub fn nrr_hide_lines(", """    /// Apply `edits` as one change, whatever their number. Leave one caret
    /// where the text after `end` begins, an offset behind all of them. Undo
    /// brings back the selection.
    pub fn nrr_replace_all(&mut self, edits: &[(Range<usize>, String)], end: usize, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_editable() || edits.is_empty() {
            return;
        }
        let before = self.selections.iter().copied().collect();
        let contents = self.undo_manager.nrr_content_state();
        self.nrr_max_single = 0;
        self.replace_text_in_ranges(edits, window, cx);
        self.nrr_max_single = NRR_MAX_SINGLE;
        let caret = edits.iter().fold(end, |end, (range, text)| end - range.len() + text.len());
        self.set_selected_range(caret..caret, cx);
        if self.undo_manager.nrr_content_state() != contents {
            let after = self.selections.iter().copied().collect();
            self.undo_manager.record_selections(before, after);
            self.undo_manager.nrr_mark_bulk();
        }
    }

    // Publish the edits noted since `before` as one. Returns it for the highlighter.
    fn nrr_report(&mut self, before: &Rope, bulk: nrr_bulk::Bulk) -> (InputEdit, Rope) {
        let edit = InputEdit {
            start_byte: bulk.start,
            old_end_byte: bulk.old_end,
            new_end_byte: bulk.new_end,
            start_position: before.offset_to_point(bulk.start),
            old_end_position: before.offset_to_point(bulk.old_end),
            new_end_position: self.text.offset_to_point(bulk.new_end),
        };
        if self.emit_events || self.replaying_history {
            self.last_input_edits.push((edit, self.text.clone()));
        }
        if self.emit_events {
            self.nrr_rows = bulk.rows;
        }
        (edit, self.text.clone())
    }

    pub fn nrr_hide_lines("""),
    # Edits go from the end to the start, so all their ranges still read the
    # same in the text before the first one.
    ("""        for (range, new_text) in &sorted {
            let old_text = self.text.clone();
""", """        let mut nrr_bulk = (sorted.len() > self.nrr_max_single).then(nrr_bulk::Bulk::default);
        let nrr_folds = nrr_bulk.is_some();
        for (range, new_text) in &sorted {
            let old_text = if nrr_bulk.is_some() { initial_text.clone() } else { self.text.clone() };
"""),
    ("""                selection_before,
                None,
            );

            let edit = super::mode::replacement_input_edit(&old_text, &self.text, range, new_text);
""", """                selection_before,
                None,
            );
            if let Some(bulk) = &mut nrr_bulk {
                bulk.note(range, new_text, |at| initial_text.byte_to_line_idx(at, ropey::LineType::LF));
                continue;
            }

            let edit = super::mode::replacement_input_edit(&old_text, &self.text, range, new_text);
"""),
    ("""        // One batched update for annotations, folds, and wrap layout instead of one per edit.
""", """        if let Some(bulk) = nrr_bulk {
            let edit = self.nrr_report(&initial_text, bulk);
            if self.is_code_editor() {
                highlighter_edits.push(edit);
            }
        }

        // One batched update for annotations, folds, and wrap layout instead of one per edit.
"""),
    # They may also change what the lines between and after them mean.
    ("            if self.mode.is_folding() {\n                // Fold", """            if nrr_folds {
                self.update_fold_candidates();
            } else if self.mode.is_folding() {
                // Fold"""),
    ("            self.update_fold_candidates_incremental(range, new_text);\n", """            if nrr_folds {
                self.update_fold_candidates();
            } else {
                self.update_fold_candidates_incremental(range, new_text);
            }
"""),
    ("        if self.mode.is_folding() {\n            if let Some(edits) = single_run_edits {", """        if nrr_folds {
            self.update_fold_candidates();
        } else if self.mode.is_folding() {
            if let Some(edits) = single_run_edits {"""),
    ("""        for change in &replay.changes {
            let (raw_range, raw_text)""", """        let nrr_before = self.text.clone();
        let mut nrr_bulk =
            (replay.nrr_bulk || replay.changes.len() > self.nrr_max_single).then(nrr_bulk::Bulk::default);
        let nrr_folds = nrr_bulk.is_some();
        for change in &replay.changes {
            let (raw_range, raw_text)"""),
    ("""            let old_text = self.text.clone();
            self.text.replace(range.clone(), new_text);
            self.document_revision""", """            if let Some(bulk) = &mut nrr_bulk {
                bulk.note(&range, new_text, |at| self.text.byte_to_line_idx(at, ropey::LineType::LF));
            }
            let old_text = nrr_bulk.is_none().then(|| self.text.clone());
            self.text.replace(range.clone(), new_text);
            self.document_revision"""),
    ("""            let edit = super::mode::replacement_input_edit(&old_text, &self.text, &range, new_text);
            if emit_events {
                self.last_input_edits.push((edit, self.text.clone()));
            }
            if self.is_code_editor() {
                highlighter_edits.push((edit, self.text.clone()));
            }
            last_new_end""", """            if let Some(old_text) = old_text {
                let edit = super::mode::replacement_input_edit(&old_text, &self.text, &range, new_text);
                if emit_events {
                    self.last_input_edits.push((edit, self.text.clone()));
                }
                if self.is_code_editor() {
                    highlighter_edits.push((edit, self.text.clone()));
                }
            }
            last_new_end"""),
    ("""        if !highlighter_edits.is_empty() {
            self.mode
                .update_highlighter_batch""", """        if let Some(bulk) = nrr_bulk {
            let edit = self.nrr_report(&nrr_before, bulk);
            if self.is_code_editor() {
                highlighter_edits.push(edit);
            }
        }
        if !highlighter_edits.is_empty() {
            self.mode
                .update_highlighter_batch"""),
])
with (base / "state.rs").open("a") as out:
    out.write("""
#[path = "nrr_bulk.rs"]
mod nrr_bulk;
/// Report at most this many edits of one change one by one.
const NRR_MAX_SINGLE: usize = 1024;
""")
