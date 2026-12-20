"""Connect the editor's optional virtual caret to GPUI's input and layout hooks.

Run by gpui-views.py against a fresh staged copy. Fail on changed upstream
anchors instead of silently publishing an engine missing one of the hooks.
"""
import shutil


def once(text, key, value):
    assert text.count(key) == 1, key
    return text.replace(key, value)


def enter(text, signature, code):
    assert text.count(signature) == 1, signature
    start = text.index(" {\n", text.index(signature)) + 3
    return text[:start] + "        " + code + "\n" + text[start:]


shutil.copyfile(virtual, base / "nrr_virtual.rs")
path = base / "state.rs"
text = path.read_text()
text = once(text, "struct PasteTarget {", "struct PasteTarget {\n    virtual_columns: usize,")
text = once(text, "        PasteTarget {\n", "        PasteTarget {\n            virtual_columns: self.nrr_virtual_columns(),\n")
text = once(text, "    nrr_crlf: bool,", """    nrr_virtual_enabled: bool,
    nrr_gap: nrr_virtual::Gap,
    nrr_crlf: bool,""")
text = once(text, "            nrr_crlf: false,", """            nrr_virtual_enabled: false,
            nrr_gap: Default::default(),
            nrr_crlf: false,""")
text = once(text, "    pub fn nrr_set_display(&mut self, width:u8, column:u16, cx:&mut Context<Self>) {", r"""
    pub(super) fn nrr_clear_gap(&mut self) { self.nrr_gap.place(0); }

    fn nrr_at_end(&self) -> bool {
        if !self.nrr_virtual_enabled || !self.is_editable() || !self.selections.is_single()
            || !self.active_selection().is_empty() || self.ime_marked_range.is_some() {
            return false;
        }
        let pos = self.cursor();
        pos == self.text.len() || (pos < self.text.len() && (self.text.byte(pos) == b'\n'
            || (self.text.byte(pos) == b'\r' && pos + 1 < self.text.len() && self.text.byte(pos+1) == b'\n')))
    }

    pub fn nrr_virtual_columns(&self) -> usize {
        if self.nrr_gap.columns() != 0 && self.nrr_at_end() { self.nrr_gap.columns() } else { 0 }
    }

    fn nrr_place(&mut self, columns: usize, cx: &mut Context<Self>) {
        if !self.nrr_at_end() { return; }
        self.nrr_gap.place(columns);
        self.last_selected_range = None;
        self.undo_manager.break_transaction_coalescing();
        self.pause_blink_cursor(cx);
        M::clear_inline_completion(self, cx);
        cx.notify();
    }

    pub(super) fn nrr_step(&mut self, forward: bool, cx: &mut Context<Self>) -> bool {
        if !self.nrr_at_end() || (!forward && self.nrr_gap.columns() == 0) { return false; }
        let next = if forward { self.nrr_gap.columns()+1 } else { self.nrr_gap.columns()-1 };
        self.nrr_place(next, cx);
        self.update_preferred_column();
        true
    }

    pub(super) fn nrr_restore_column(&mut self, cx: &mut Context<Self>) {
        if !self.nrr_at_end() { return; }
        if let (Some((goal,_)), Some((x,_)), Some(layout)) = (self.active_selection().column_anchor,
            self.preferred_column_for(self.cursor()), self.last_layout.as_ref()) {
            let count = nrr_virtual::Gap::from_pixels((goal-x).into(), layout.space_width.into());
            if count > 0 { self.nrr_place(count, cx); }
        }
    }

    pub fn nrr_set_display(&mut self, width:u8, column:u16, virtual_space:bool, cx:&mut Context<Self>) {
        if self.nrr_virtual_enabled != virtual_space {
            self.nrr_virtual_enabled = virtual_space;
            self.nrr_gap.place(0);
            self.update_preferred_column();
        }""")
for signature in [
    "pub fn set_value(", "pub fn set_readonly(", "pub(super) fn set_cursor_to(",
    "pub(super) fn set_selection(", "pub fn set_selected_range_with_direction(",
    "pub(crate) fn select_to_with_affinity(", "pub(crate) fn replace_text_in_ranges(",
    "fn replay_history(", "pub(super) fn enter(", "pub(super) fn on_mouse_down(",
    "    fn replace_and_mark_text_in_range(",
]:
    text = enter(text, signature, "self.nrr_gap.place(0);")
text = enter(text, "pub(super) fn backspace(", "if self.nrr_step(false, cx) { return; }")
text = enter(text, "pub(super) fn delete(", "if self.nrr_virtual_columns() > 0 { return; }")
text = once(text, """            self.move_to_with_affinity(offset, None, line_end_affinity, cx)
""", """            self.move_to_with_affinity(offset, None, line_end_affinity, cx);
            if columns_past_line_end > 0 && event.button == MouseButton::Left {
                self.nrr_place(columns_past_line_end, cx);
                self.update_preferred_column();
            }
""")
text = once(text, "        // Skip-over as a pure cursor move:", """        // Pad in the same edit as typing or paste. Undo removes both.
        let at_caret = !self.replaying_history && self.nrr_virtual_columns() != 0
            && range.is_empty() && range.start == self.cursor();
        let padded = self.nrr_gap.consume(at_caret, new_text);
        let new_text = padded.as_ref();

        // Skip-over as a pure cursor move:""")
path.write_text(text + '\n#[path = "nrr_virtual.rs"]\nmod nrr_virtual;\n')

path = base / "movement.rs"
text = path.read_text()
for method, forward in [("move_forward", "true"), ("move_backward", "false")]:
    text = enter(text, "fn " + method + "(", "if self.nrr_step(" + forward + ", cx) { return; }")
text = once(text, "        Some((pos.x, point.column))", """        let extra = if offset == self.cursor() { self.nrr_virtual_columns() } else { 0 };
        Some((pos.x + last_layout.space_width * extra as f32, point.column + extra))""")
text = once(text, "        self.selections.replace_all(new_selections);", """        self.nrr_clear_gap();
        self.selections.replace_all(new_selections);""")
text = once(text, """            Some(direction),
            window,
            cx,
        );
    }

    /// Whether Left""", """            Some(direction),
            window,
            cx,
        );
        self.nrr_restore_column(cx);
    }

    /// Whether Left""")
path.write_text(text)

path = base / "element.rs"
text = path.read_text()
text = once(text, "            let cursor_pos = caret_for(cursor_row, cursor, affinity);", """            let mut cursor_pos = caret_for(cursor_row, cursor, affinity);
            if is_active {
                cursor_pos.x += last_layout.space_width * state.nrr_virtual_columns() as f32;
            }""")
text = once(text, "        let mut scroll_size = size(\n", """        let longest_line_width = longest_line_width + last_layout.space_width * state.nrr_virtual_columns() as f32;
        let mut scroll_size = size(
""")
path.write_text(text)

path = base.parent / "editor/indent.rs"
text = once(path.read_text(), "        self.indent(false, window, cx);", """        if self.nrr_virtual_columns() > 0 {
            self.undo_manager.set_pending_intent(EditIntent::Atomic);
            self.replace_text_in_range_silent(None, &self.mode.tab_size().to_string(), window, cx);
            return;
        }
        self.indent(false, window, cx);""")
path.write_text(text)
