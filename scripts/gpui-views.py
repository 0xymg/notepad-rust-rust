"""Add window rebinding and incremental secondary views to the staged input engine."""
import os
from pathlib import Path
import shutil
import subprocess

stage = Path(__file__).resolve().parents[1] / "target/gpui-compat"
registry = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")) / "registry/src"
source = next(registry.glob("index.crates.io-*/gpui-base-1.0.0"), None)
if source is None:
    raise SystemExit("Fetch gpui-base 1.0.0 before running the offline build.")
dest = stage / "gpui-base"
marker = dest / ".ready"
symbols = stage.parent.parent / "gpui/src/editor/symbols"
virtual = symbols.parent / "virtual_space.rs"
virtual_patch = Path(__file__).with_name("gpui-virtual.py")
bulk = symbols.parent / "bulk_edit.rs"
edits_patch = Path(__file__).with_name("gpui-edits.py")
cursor_patch = (Path(__file__).with_name("patches") / "gpui-base-input.patch").read_bytes()
signature = (cursor_patch + Path(__file__).read_bytes() + virtual.read_bytes() + virtual_patch.read_bytes() + bulk.read_bytes() + edits_patch.read_bytes() + (symbols / "markers.rs").read_bytes()
             + (symbols / "paint.rs").read_bytes())

if not marker.exists() or marker.read_bytes() != signature:
    marker.unlink(missing_ok=True)
    shutil.copytree(source, dest, dirs_exist_ok=True)
    # offset_to_point already clips partial UTF-8 bytes. The column is a
    # byte offset into this line, so query the rope's scalar index directly.
    rope = dest / "src/input/base/rope_ext.rs"
    text = rope.read_text()
    old = """        let offset = line.utf16_to_byte_idx(line.byte_to_utf16_idx(point.column));
        let character = line.slice(..offset).chars().count();"""
    assert text.count(old) == 1, "unexpected GPUI position conversion"
    rope.write_text(text.replace(old, "        let character = line.byte_to_char_idx(point.column);"))
    path = dest / "src/input/base/state.rs"
    text = path.read_text()
    start = text.index("    /// Build the engine.")
    subscriptions = text[text.index("        let _subscriptions = vec![", start):
                         text.index("        let text_style = window.text_style();", start)]
    # Reuse the exact input hooks installed by new_in_mode. Keep the same
    # entity, history, decoration handles and selection when changing windows.
    methods = """
    pub fn nrr_boundary(text: &Rope, offset: usize, word: bool, forward: bool) -> usize {
        match (word, forward) {
            (false, false) => previous_grapheme_boundary(text, offset),
            (false, true) => next_grapheme_boundary(text, offset),
            (true, false) => previous_word_start(text, offset),
            (true, true) => next_word_end(text, offset),
        }
    }

    // Names the current contents within this buffer's undo history. Returning
    // to the same entry yields the same value. None while an edit is open.
    pub fn nrr_content_state(&self) -> Option<(u64, u64)> {
        self.undo_manager.nrr_content_state()
    }

    // Name the contents being saved and start a new undo step after them, so
    // later typing cannot merge into an entry that spans the saved version.
    pub fn nrr_savepoint(&mut self) -> Option<(u64, u64)> {
        self.undo_manager.nrr_savepoint()
    }

    // set_value for a document already held in a rope. The string route keeps
    // up to three whole copies of the text alive while it builds the rope.
    pub fn nrr_set_text(&mut self, text: Rope, window: &mut Window, cx: &mut Context<Self>) {
        self.set_value("", window, cx);
        let empty = std::mem::replace(&mut self.text, text);
        self.document_revision = self.document_revision.wrapping_add(1);
        self.undo_manager.nrr_unrecorded_edit();
        self.adopt_gutter_wrap_width(&empty, window);
        let edit = [(0..0, self.text.len())];
        self.display_map.on_text_changed_batch(&empty, &self.text, &edit, cx);
        if let Some(diagnostics) = self.mode.diagnostics_mut() {
            diagnostics.reset(&self.text)
        }
        self.reset_highlighter(cx);
        self.reset_lsp_state();
        self.update_search(cx);
    }

    pub fn nrr_line_base(&mut self, base: usize, cx:&mut Context<Self>) {
        if self.nrr_line_base!=base { self.nrr_line_base=base; cx.notify(); }
    }

    pub fn nrr_change_marker(&mut self, f:impl Fn(usize)->Option<bool>+'static) {
        self.nrr_change_marker=Some(std::rc::Rc::new(f));
    }

    // Override only pairing. Enter and indentation still use the language's
    // original structural rules. Reuse this config for skip-over and deletion.
    pub fn nrr_set_pairs(
        &mut self,
        pairs: Option<Vec<crate::input::AutoClosingPair>>,
        closer: Option<fn(&ropey::Rope, usize) -> Option<String>>,
    ) {
        self.nrr_pairs = pairs.map(|v| crate::input::LanguageConfig::default().auto_closing_pairs(v));
        self.nrr_closer = closer;
    }

    pub fn nrr_runs(&self, range:std::ops::Range<usize>, theme:&dyn crate::input::HighlightStyleResolver) -> Vec<(std::ops::Range<usize>,gpui::HighlightStyle)> {
        let Some(cell)=self.mode.highlighter() else{return vec![]};
        let guard=cell.borrow();
        guard.as_ref().map(|h|{h.nrr_finish();h.styles(&range,theme)}).unwrap_or_default()
    }

    pub fn nrr_set_palette(&mut self, read: fn() -> [Option<u32>; 9]) {
        self.nrr_palette = Some(read);
    }

    // Selects a match of a search. It has its own colors until the selection
    // changes, and shows them while a search field has the focus.
    pub fn nrr_select_found(&mut self, range: std::ops::Range<usize>, reversed: bool, cx: &mut Context<Self>) {
        self.set_selected_range_with_direction(range, reversed, cx);
        self.nrr_found = Some(self.selected_range()).filter(|range| !range.is_empty());
    }

    pub fn nrr_found(&self) -> Option<std::ops::Range<usize>> {
        self.nrr_found.clone().filter(|found| self.selections.is_single() && self.selected_range() == *found)
    }

    pub fn nrr_set_display(&mut self, width:u8, column:u16, cx:&mut Context<Self>) {
        self.nrr_caret_width = width.clamp(1,4);
        self.nrr_edge = column;
        cx.notify();
    }

    pub fn nrr_set_crlf(&mut self, value:bool) {
        self.nrr_crlf = value;
    }

    pub fn nrr_crlf(&self)->bool {
        if self.nrr_classic_mac { return false; }
        if self.text.lines_len() < 2 { return self.nrr_crlf; }
        let next = self.text.line_start_offset(1);
        next >= 2 && self.text.byte(next - 2) == b'\\r'
    }

    pub fn nrr_set_symbols(&mut self, mask: u8, classic: bool, cx: &mut Context<Self>) {
        self.nrr_classic_mac = classic;
        self.nrr_set_symbol_mask(mask, cx);
    }

    pub fn nrr_set_symbol_mask(&mut self, mask: u8, cx: &mut Context<Self>) {
        self.nrr_symbols = mask;
        cx.notify();
    }

    pub fn nrr_set_classic_mac(&mut self, classic: bool, cx: &mut Context<Self>) {
        self.nrr_classic_mac = classic;
        cx.notify();
    }

    pub fn nrr_set_direction(&mut self, rtl: Option<bool>, cx: &mut Context<Self>) {
        self.nrr_rtl = rtl;
        self.text_align = if rtl == Some(true) { TextAlign::Right } else { TextAlign::Left };
        self.longest_line_width.set(None);
        cx.notify();
    }

    // Keep multi-range replacements in one native undo transaction.
    pub fn nrr_replace_ranges(&mut self, edits: &[(Range<usize>, String)], window: &mut Window, cx: &mut Context<Self>) {
        self.replace_text_in_ranges(edits, window, cx);
    }

    pub fn nrr_hide_lines(&mut self, range: crate::input::FoldRange, cx: &mut Context<Self>) {
        if self.mode.is_folding() && range.end_line < self.text.lines_len() {
            self.display_map.nrr_hide_lines(range);
            cx.notify();
        }
    }

    pub fn nrr_move_to_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_mouse_gesture(cx);
        let focus_handle = self.focus_handle.clone();
        let blink_cursor = self.blink_cursor.clone();
""" + subscriptions + """
        self._subscriptions = _subscriptions;
        cx.notify();
    }

    pub fn nrr_mirror(&mut self, event: &InputEditsEvent, window: &mut Window, cx: &mut Context<Self>) {
        let mut selections = self.selections();
        let y = self.scroll_y_f64();
        self.with_edits_allowed(|this| {
            this.undo_manager.set_ignoring(true);
            this.emit_events = false;
            for (edit, after) in event.edits() {
                let (a, b, c) = (edit.start_byte, edit.old_end_byte, edit.new_end_byte);
                // Resynchronize after a silent buffer replacement or an IME commit.
                if b > this.text.len() || this.text.len() - b != after.len() - c {
                    this.replace_text_in_range_silent(Some(0..this.text.len_utf16()), &after.to_string(), window, cx);
                    continue;
                }
                let utf16 = this.range_to_utf16(&(a..b));
                let inserted = after.slice(a..c).to_string();
                this.replace_text_in_range_silent(Some(utf16), &inserted, window, cx);
                let shift = |p: usize| if p < a { p } else { c + p.saturating_sub(b) };
                for (range, _) in &mut selections {
                    *range = shift(range.start)..shift(range.end);
                }
            }
            this.emit_events = true;
            this.undo_manager.set_ignoring(false);
        });
        self.set_selections(selections, cx);
        self.set_scroll_y_f64(y, cx);
    }

"""
    text = text[:start] + methods + text[start:]
    # Respect the document's first break (or the blank tab's preference).
    # All three Enter paths still participate in the native undo transaction.
    a = text.index("    pub(super) fn enter(")
    b = text.index("        cx.emit(InputEvent::PressEnter", a)
    enter = text[a:b]
    for old, new, count in [
        ("if insert_newline {", 'if insert_newline {\n            let eol = if self.is_code_editor() && self.nrr_crlf() { "\\r\\n" } else { "\\n" };', 1),
        ('format!("\\n{}", indent)', 'format!("{eol}{indent}")', 2),
        ('format!("\\n{inner}\\n{indent}")', 'format!("{eol}{inner}{eol}{indent}")', 1),
        ("off + 1 + inner.len()", "off + eol.len() + inner.len()", 1),
    ]:
        assert enter.count(old) == count, old
        enter = enter.replace(old, new)
    text = text[:a] + enter + text[b:]
    # Keep the native single-caret / IME / silent-replay guards, undo
    # transaction, and caret placement for generated markup too.
    start = text.index("    fn auto_close_target(")
    end = text.index("    pub(super) fn delete(", start)
    section = text[start:end]
    key = "        let rules = self.mode.language_config()?;"
    assert section.count(key) == 2
    section = section.replace(key, """
        if text == ">" {
            if let Some(closer) = self.nrr_closer {
                return closer(&self.text, range.start).map(|s| (1, s.into()));
            }
        }
""" + key, 1)
    section = section.replace(key, key + """
        let rules = self.nrr_pairs.as_ref().unwrap_or(&rules);""")
    key = "let deletion = self.mode.language_config().and_then(|rules| {"
    assert section.count(key) == 1
    section = section.replace(key, key + """
                let rules = self.nrr_pairs.as_ref().unwrap_or(&rules);""")
    text = text[:start] + section + text[end:]
    text = text.replace('pub(crate) text_align: TextAlign,', """
    nrr_crlf: bool,
    pub(super) nrr_line_base: usize,
    pub(super) nrr_change_marker: Option<std::rc::Rc<dyn Fn(usize)->Option<bool>>>,
    pub(super) nrr_caret_width: u8,
    pub(super) nrr_palette: Option<fn() -> [Option<u32>; 9]>,
    pub(super) nrr_edge: u16,
    pub(super) nrr_found: Option<std::ops::Range<usize>>,
    nrr_pairs: Option<crate::input::LanguageConfig>,
    nrr_closer: Option<fn(&ropey::Rope, usize) -> Option<String>>,
    pub(crate) text_align: TextAlign,""")
    text = text.replace("text_align: TextAlign::Left,", """
            nrr_crlf: false,
            nrr_line_base: 0,
            nrr_change_marker: None,
            nrr_caret_width: 1,
            nrr_palette: None,
            nrr_edge: 0,
            nrr_found: None,
            nrr_pairs: None,
            nrr_closer: None,
            text_align: TextAlign::Left,""")
    text = text.replace('pub(crate) text_align: TextAlign,', 'pub(crate) nrr_symbols: u8,\n    pub(crate) nrr_classic_mac: bool,\n    pub(crate) nrr_rtl: Option<bool>,\n    pub(crate) text_align: TextAlign,')
    setter = "pub fn set_editor_style(&mut self, style: InputEditorStyle) {"
    assert setter in text
    text = text.replace(setter, """pub fn set_editor_style(&mut self, mut style: InputEditorStyle) {
        if let Some(read) = self.nrr_palette {
            let colors = read();
            if let Some(v) = colors[0] { style.caret = gpui::rgb(v).into(); }
            if let Some(v) = colors[1] { style.selection = gpui::rgb(v).into(); }
            if let Some(v) = colors[2] { style.editor_active_line = Some(gpui::rgb(v).into()); }
            if let Some(v) = colors[3] { style.editor_invisible = Some(gpui::rgb(v).into()); }
            if let Some(v) = colors[4] { style.muted_foreground = gpui::rgb(v).into(); }
            if let Some(v) = colors[5] { style.editor_gutter_background = Some(gpui::rgb(v).into()); }
        }""")
    # A wrapped line hands out its rows by value.
    old = "line.wrapped_lines.get(wrap_point.local_row)"
    assert text.count(old) == 2, old
    text = text.replace(old, "line.row(wrap_point.local_row)")
    # Edits outside history rename every retained state. Replaying an entry
    # restores known contents, so it keeps the names.
    for old, new in [
        ("        if self.undo_manager.is_ignoring() {\n            return false;",
         "        if self.undo_manager.is_ignoring() {\n            self.undo_manager.nrr_unrecorded_edit();\n            return false;"),
    ]:
        assert text.count(old) == 1, old
        text = text.replace(old, new)
    path.write_text(text.replace('text_align: TextAlign::Left,', 'nrr_symbols: 0,\n            nrr_classic_mac: false,\n            nrr_rtl: None,\n            text_align: TextAlign::Left,'))
    undo = dest / "src/input/base/undo_manager.rs"
    text = undo.read_text()
    for old, new in [
        ("struct UndoTransaction {\n", "struct UndoTransaction {\n    /// The contents after this entry. Coalescing assigns a new name.\n    nrr_state: u64,\n"),
        ("pub(crate) struct UndoManager {\n", "pub(crate) struct UndoManager {\n    nrr_next: u64,\n    nrr_base: u64,\n    nrr_epoch: u64,\n"),
        ("            undo_transactions: Vec::new(),\n", "            nrr_next: 0,\n            nrr_base: 0,\n            nrr_epoch: 0,\n            undo_transactions: Vec::new(),\n"),
        ("        self.redo_transactions.clear();\n        let group_interval_elapsed", "        self.redo_transactions.clear();\n        self.nrr_next += 1;\n        let group_interval_elapsed"),
        ("            previous.last_batch_len = changes.len();\n", "            previous.nrr_state = self.nrr_next;\n            previous.last_batch_len = changes.len();\n"),
        ("            self.undo_transactions.remove(0);\n", "            self.nrr_base = self.undo_transactions.remove(0).nrr_state;\n"),
        ("        self.undo_transactions.push(UndoTransaction {\n", "        self.undo_transactions.push(UndoTransaction {\n            nrr_state: self.nrr_next,\n"),
        # Discarding history leaves the text alone, so keep its name.
        ("    pub(super) fn clear(&mut self) {\n", """    pub(super) fn clear(&mut self) {
        match self.nrr_content_state() {
            Some((_, state)) => self.nrr_base = state,
            None => self.nrr_unrecorded_edit(),
        }
"""),
        ("    #[cfg(test)]\n    pub(super) fn has_undos", """    pub(super) fn nrr_content_state(&self) -> Option<(u64, u64)> {
        if self.pending.as_ref().is_some_and(|p| !p.changes.is_empty()) {
            return None;
        }
        let state = self.undo_transactions.last().map_or(self.nrr_base, |t| t.nrr_state);
        Some((self.nrr_epoch, state))
    }

    pub(super) fn nrr_savepoint(&mut self) -> Option<(u64, u64)> {
        let state = self.nrr_content_state()?;
        self.coalescing_boundary = true;
        Some(state)
    }

    pub(super) fn nrr_unrecorded_edit(&mut self) {
        self.nrr_epoch += 1;
    }

    #[cfg(test)]
    pub(super) fn has_undos"""),
    ]:
        assert text.count(old) == 1, old
        text = text.replace(old, new)
    undo.write_text(text)
    element = dest / "src/input/base/element.rs"
    text = element.read_text()
    start = text.index('    fn layout_lines(')
    body = text.index('        let is_single_line = state.is_single_line();', start)
    end = text.index('\n    }', body)
    text = (text[:body] + '        gpui::nrr_with_direction(state.nrr_rtl, || {\n'
            + text[body:end] + '\n        })' + text[end:])
    for name in ['paint', 'markers']:
        shutil.copyfile(symbols / f"{name}.rs", element.with_name(f"nrr_{name}.rs"))
    for old, new in [
        ("line_number_len(text.lines_len())","line_number_len(text.lines_len()).max(text.lines_len().saturating_add(state.nrr_line_base).max(1).ilog10() as usize + 1)"),
        ("displayed_line_number(buffer_line + 1)", "displayed_line_number(buffer_line + 1).saturating_add(state.nrr_line_base)"),
        ("                let x = line_number_x(&prepaint.last_layout, folding, line_no.width);", """
                if let Some(saved) = self.state.read(cx).nrr_change_marker.as_ref().and_then(|f| f(buffer_line)) {
                    window.paint_quad(fill(
                        Bounds::new(point(gutter_bounds.origin.x + px(1.),y), size(px(3.),height)),
                        gpui::rgb(self.state.read(cx).nrr_palette.and_then(|get| get()[if saved {6} else {7}]).unwrap_or(if saved {0x22b574} else {0xe79b27})),
                    ));
                }
                let x = line_number_x(&prepaint.last_layout, folding, line_no.width);"""),
        # A wrapped line hands out its rows by value.
        ("in line_item.wrapped_lines.iter().enumerate() {", "in line_item.rows().enumerate() {"),
        ("row + 1 == line_item.wrapped_lines.len()", "row + 1 == line_item.lines_len()"),
        ("InputLine::from(shape(range, window))", "InputLine::from(shape(&range, window))"),
        ("line_item.indent > 0", "line_item.indent() > 0"),
        ("line_item.indent as usize", "line_item.indent() as usize"),
        ("line_item.wrapped_lines.len() != 1", "line_item.lines_len() != 1"),
        ("""                        .wrapped_lines
                        .clone()
""", """                        .rows()
                        .collect::<SmallVec<[Range<usize>; 1]>>()
"""),
        ("map_or(0, |line| line.indent)", "map_or(0, |line| line.indent())"),
        ("size(CURSOR_WIDTH, cursor_height)", "size(px(state.nrr_caret_width as f32), cursor_height)"),
        ("bounds.right() - CURSOR_WIDTH", "bounds.right() - px(state.nrr_caret_width as f32)"),
        ("            // Paint indent guides\n", """
            let edge = self.state.read(cx).nrr_edge;
            if edge > 0 {
                let x = origin.x + prepaint.last_layout.text_origin_x + scroll_offset
                    + prepaint.last_layout.space_width * (edge as f32);
                window.paint_quad(fill(
                    Bounds::new(point(x, bounds.top()), size(px(1.), bounds.size.height)),
                    self.state.read(cx).nrr_palette.and_then(|get| get()[8]).map(|v| gpui::Hsla::from(gpui::rgb(v))).unwrap_or_else(|| editor_style.muted_foreground.opacity(0.35)),
                ));
            }
            // Paint indent guides
"""),
        # The match a search selected: dark text on yellow in every theme.
        ("        let state = self.state.read(cx);\n        let text = &state.text;\n        let is_multi_line = state.is_multi_line();\n\n        let (mut highlighter, diagnostics)", """
        let state = self.state.read(cx);
        let nrr_found: Vec<_> = (state.nrr_found().into_iter())
            .map(|range| crate::input::TextDecoration::new(range, HighlightStyle {
                color: Some(gpui::rgb(0x1c1c1e).into()),
                ..Default::default()
            }))
            .collect();
        let text = &state.text;
        let is_multi_line = state.is_multi_line();

        let (mut highlighter, diagnostics)"""),
        ("                        Vec::new(),\n                        state.extras.decoration_layers().into_iter(),",
         "                        Vec::new(),\n                        std::iter::once(&nrr_found[..]).chain(state.extras.decoration_layers()),"),
        ("                styles,\n                state.extras.decoration_layers().into_iter(),",
         "                styles,\n                std::iter::once(&nrr_found[..]).chain(state.extras.decoration_layers()),"),
        ("        if !state.has_selection_focus(window, cx) {\n            return vec![];",
         "        if !state.has_selection_focus(window, cx) && state.nrr_found().is_none() {\n            return vec![];"),
        ("            state.prepaint_caret_geometry = caret_geometry;\n",
         "            state.prepaint_caret_geometry = caret_geometry;\n            state.nrr_found = state.nrr_found();\n"),
        ("            // Paint selections\n", """
            if self.state.read(cx).nrr_found().is_some() {
                for path in prepaint.selection_paths.drain(..) {
                    window.paint_path(path, gpui::rgb(0xffd60a));
                }
            }
            // Paint selections
"""),
        ("text_width - RIGHT_MARGIN)\n    }",
         "text_width - nrr_paint::margin(state.nrr_symbols))\n    }"),
        ("longest_line_width + reserved_width + RIGHT_MARGIN > bounds.size.width",
         "longest_line_width + reserved_width + nrr_paint::margin(state.nrr_symbols) > bounds.size.width"),
        ("longest_line_width + reserved_width + RIGHT_MARGIN\n",
         "longest_line_width + reserved_width + nrr_paint::margin(state.nrr_symbols)\n"),
        ("        // Paint multi line text\n", """
        let mut nrr_symbols = {
            let state = self.state.read(cx);
            (state.nrr_symbols != 0 && !state.masked && state.text.len() != 0).then(|| {
                let color = editor_style.editor_invisible.unwrap_or(editor_style.muted_foreground);
                nrr_paint::Painter::new(state.nrr_symbols, state.nrr_classic_mac, state.text.lines_len(), color)
            })
        };
        // Paint multi line text
"""),
        ("                if Some(row) == prepaint.current_row {", """
                if let Some(painter) = &mut nrr_symbols {
                    painter.paint(line, row, p, line_height, prepaint.last_layout.content_width, window, cx);
                }
                if Some(row) == prepaint.current_row {"""),
    ]:
        assert text.count(old) == 1, old
        text = text.replace(old, new)
    element.write_text('#[path = "nrr_paint.rs"]\nmod nrr_paint;\n' + text)
    movement = dest / "src/input/base/movement.rs"
    text = movement.read_text()
    key = '    pub(super) fn arrows_mirrored(&self, cx: &App) -> bool {'
    assert text.count(key) == 1
    movement.write_text(text.replace(key, key + """
        if let Some(rtl) = self.nrr_rtl {
            return rtl && self.line_is_rtl_at(self.active_selection().cursor_offset());
        }"""))
    # Printing reads the colors once, so they cannot follow in a later frame.
    trait = dest / "src/input/editor/highlighting.rs"
    text = trait.read_text()
    old = "    fn fold_ranges(&self, text: &Rope) -> Vec<FoldRange>;\n"
    assert text.count(old) == 1, old
    trait.write_text(text.replace(old, "    fn nrr_finish(&self) {}\n\n" + old))
    # Every letter asks for suggestions. Without any there is no menu to draw.
    completions = dest / "src/input/editor/lsp/completions.rs"
    text = completions.read_text()
    for old, new in [
        ("                    editor.extras.context_menu_content.completion.open = !completions.is_empty();\n",
         """                    let nrr_menu = editor.is_context_menu_open(cx) || !completions.is_empty();
                    editor.extras.context_menu_content.completion.open = !completions.is_empty();
"""),
        ("                    editor.extras.context_menu_content.completion.bump();\n                    cx.notify();\n",
         """                    editor.extras.context_menu_content.completion.bump();
                    if nrr_menu {
                        cx.notify();
                    }
"""),
    ]:
        assert text.count(old) == 1, old
        text = text.replace(old, new)
    completions.write_text(text)
    # Keep manually hidden ranges independent of syntax candidates. Both
    # sets follow the input engine's existing single and batch edit rules.
    display = dest / "src/input/editor/display_map"
    # Replacing a whole document goes through this branch. Feed rows straight
    # into the tree: a staging Vec of every row stays resident after it is freed.
    wrapper = display / "text_wrapper.rs"
    text = wrapper.read_text()
    old = """                let mut new_lines =
                    Vec::with_capacity(new_end_row.saturating_sub(new_start_row) + 1);
                let mut lines = LinesFrom::new(changed_text, new_start_row);
                for _ in new_start_row..=new_end_row {
                    let (line_start, line_str) = lines
                        .next()
                        .unwrap_or((changed_text.len(), Cow::Borrowed("")));
                    new_lines.push(Self::wrap_line_item(
                        wrap_width,
                        wrapping_indent,
                        &line_str,
                        line_start,
                        wrap_line,
                    ));
                }
                new_tree.extend(new_lines, &());
"""
    new = """                let mut lines = LinesFrom::new(changed_text, new_start_row);
                let new_lines = (new_start_row..=new_end_row).map(|_| {
                    let (line_start, line_str) = lines
                        .next()
                        .unwrap_or((changed_text.len(), Cow::Borrowed("")));
                    Self::wrap_line_item(
                        wrap_width,
                        wrapping_indent,
                        &line_str,
                        line_start,
                        wrap_line,
                    )
                });
                new_tree.extend(new_lines, &());
"""
    assert text.count(old) == 1, "unexpected GPUI row splice"
    text = text.replace(old, new)
    # A record and its summary are kept for every line of the document. Store
    # rows only for lines that have several, and leave out the unused byte sum.
    for old, new in [
        ("""    len: usize,
    /// Number of leading characters of the line reserved as indentation for continuation wrapped
    /// lines, when [`WrappingIndent::Same`] is used.
    ///
    /// Zero when [`WrappingIndent::None`] is used or the line is not wrapped.
    pub(crate) indent: u32,
    /// The soft wrapped lines relative byte range (0..len) of this line (Include first line).
    ///
    /// Not contains the line end `\\n`.
    pub(crate) wrapped_lines: SmallVec<[Range<usize>; 1]>,
    /// Width-only reuse is valid only while every measured fit decision stays unchanged.
    valid_widths: WidthRange,
}
""", """    len: usize,
    /// Width-only reuse is valid only while every measured fit decision stays unchanged.
    valid_widths: WidthRange,
    /// Only for a line that takes several rows.
    wraps: Option<Box<LineWraps>>,
}

#[derive(Debug, Clone)]
struct LineWraps {
    /// Byte offsets in the line where the second and later rows start.
    starts: Vec<usize>,
    /// Number of leading characters of the line reserved as indentation for continuation wrapped
    /// lines, when [`WrappingIndent::Same`] is used. Zero when [`WrappingIndent::None`] is used.
    indent: u32,
}
"""),
        ("""    pub(crate) fn lines_len(&self) -> usize {
        self.wrapped_lines.len()
    }
""", """    pub(crate) fn lines_len(&self) -> usize {
        self.starts().len() + 1
    }

    fn starts(&self) -> &[usize] {
        self.wraps.as_ref().map_or(&[], |wraps| &wraps.starts)
    }

    /// Byte range of a soft wrapped row in the line, without the line end `\\n`.
    pub(crate) fn row(&self, ix: usize) -> Option<Range<usize>> {
        let starts = self.starts();
        let start = match ix.checked_sub(1) {
            Some(previous) => *starts.get(previous)?,
            None => 0,
        };
        Some(start..starts.get(ix).copied().unwrap_or(self.len))
    }

    /// Byte ranges of every row, including the first.
    pub(crate) fn rows(&self) -> impl Iterator<Item = Range<usize>> {
        (0..self.lines_len()).map(|ix| self.row(ix).expect("row within the line"))
    }

    /// Characters of indentation repeated on continuation rows.
    pub(crate) fn indent(&self) -> u32 {
        self.wraps.as_ref().map_or(0, |wraps| wraps.indent)
    }
"""),
        ("""    /// Number of buffer lines.
    buffer_rows: usize,
    /// Number of wrap rows (sum of each line's `lines_len()`).
    wrap_rows: usize,
    /// Sum of byte lengths of the buffer lines (without the trailing `\\n`).
    bytes: usize,
    /// Byte length of the longest line in this subtree.
    max_line_len: usize,
    /// Buffer row (relative to this subtree) of the first line achieving `max_line_len`.
    longest_row: usize,
""", """    /// Number of buffer lines. Memory runs out long before these counts reach their limit.
    buffer_rows: u32,
    /// Number of wrap rows (sum of each line's `lines_len()`).
    wrap_rows: u32,
    /// Byte length of the longest line in this subtree.
    max_line_len: u32,
    /// Buffer row (relative to this subtree) of the first line achieving `max_line_len`.
    longest_row: u32,
"""),
        ("            wrap_rows: 0,\n            bytes: 0,\n", "            wrap_rows: 0,\n"),
        ("        self.bytes += other.bytes;\n", ""),
        ("""            wrap_rows: self.lines_len(),
            bytes: self.len(),
            max_line_len: self.len(),
""", """            wrap_rows: self.lines_len() as u32,
            max_line_len: u32::try_from(self.len()).unwrap_or(u32::MAX),
"""),
        ("        self.0 += summary.buffer_rows;", "        self.0 += summary.buffer_rows as usize;"),
        ("        self.0 += summary.wrap_rows;", "        self.0 += summary.wrap_rows as usize;"),
        ("        self.lines.summary().wrap_rows\n", "        self.lines.summary().wrap_rows as usize\n"),
        ("        self.lines.summary().buffer_rows\n", "        self.lines.summary().buffer_rows as usize\n"),
        ("        self.lines.summary().longest_row\n", "        self.lines.summary().longest_row as usize\n"),
        ("        let mut wrapped_lines = SmallVec::<[Range<usize>; 1]>::new();\n"
         "        let mut prev_boundary_ix = 0;\n", "        let mut starts = Vec::new();\n"),
        ("""                        wrapped_lines.push(prev_boundary_ix..boundary.ix);
                        prev_boundary_ix = boundary.ix;
                        indent_chars""", """                        starts.push(boundary.ix);
                        indent_chars"""),
        ("""                        wrapped_lines.push(prev_boundary_ix..first_ix);
                        prev_boundary_ix = first_ix;
""", """                        starts.push(first_ix);
"""),
        ("""                            let ix = first_ix + boundary.ix;
                            wrapped_lines.push(prev_boundary_ix..ix);
                            prev_boundary_ix = ix;
""", """                            starts.push(first_ix + boundary.ix);
"""),
        ("""        // Rest of the line
        if prev_boundary_ix < line_str.len() || prev_boundary_ix == 0 {
            wrapped_lines.push(prev_boundary_ix..line_str.len());
        }

        LineItem {
            len: line_str.len(),
            indent: indent_chars,
            wrapped_lines,
            valid_widths,
        }
""", """        // A break at the end of the line does not open another row.
        if !line_str.is_empty() && starts.last() == Some(&line_str.len()) {
            starts.pop();
        }

        LineItem {
            len: line_str.len(),
            valid_widths,
            wraps: (!starts.is_empty()).then(|| {
                starts.shrink_to_fit();
                Box::new(LineWraps {
                    starts,
                    indent: indent_chars,
                })
            }),
        }
"""),
        ("        for (ix, range) in line.wrapped_lines.iter().enumerate() {\n"
         "            // With affinity", "        for (ix, range) in line.rows().enumerate() {\n            // With affinity"),
        ("""        let last_range = line.wrapped_lines.last().unwrap_or(&(0..0));
        let ix = line.lines_len().saturating_sub(1);
        return WrapDisplayPoint::new(wrapped_row + ix, ix, last_range.len());
""", """        let ix = line.lines_len() - 1;
        let last_len = line.row(ix).map_or(0, |range| range.len());
        return WrapDisplayPoint::new(wrapped_row + ix, ix, last_len);
"""),
        ("        if let Some(range) = line.wrapped_lines.get(local_row) {", "        if let Some(range) = line.row(local_row) {"),
    ]:
        assert text.count(old) == 1, old
        text = text.replace(old, new)
    wrapper.write_text(text)
    for file, anchor, method in [
        ("fold_map.rs", "    /// Set a fold at the given start_line", """
    pub(super) fn nrr_hide_lines(&mut self, range: FoldRange) {
        self.nrr_hidden.push(range);
        self.nrr_hidden.sort_by_key(|r| r.start_line);
        self.folded.push(range);
        self.folded.sort_by_key(|r| r.start_line);
        self.needs_rebuild = true;
        self.version = self.version.wrapping_add(1);
    }

"""),
        ("display_map.rs", "    /// Set a fold at the given start_line", """
    pub fn nrr_hide_lines(&mut self, range: FoldRange) {
        self.fold_map.nrr_hide_lines(range);
        self.rebuild_fold_projection();
    }

"""),
    ]:
        path = display / file
        text = path.read_text()
        if file == "fold_map.rs":
            # Use explicit anchors so an upstream change fails at staging time.
            for old, new in [
                ("    folded: Vec<FoldRange>,", "    folded: Vec<FoldRange>,\n    nrr_hidden: Vec<FoldRange>,"),
                ("            folded: Vec::new(),", "            folded: Vec::new(),\n            nrr_hidden: Vec::new(),"),
                ("self.folded.retain(|fold| {\n            self.candidates",
                 "self.folded.retain(|fold| {\n            self.nrr_hidden.binary_search_by_key(&fold.start_line, |r| r.start_line).is_ok() || self.candidates"),
                ("if self.folded.len() != folded {\n            self.version",
                 "if self.folded.len() != folded {\n            self.needs_rebuild = true;\n            self.version"),
                ("self.folded.clear();", "self.nrr_hidden.clear();\n            self.needs_rebuild = true;\n            self.folded.clear();"),
                ("self.folded.retain(|f| f.start_line != start_line);",
                 "self.nrr_hidden.retain(|f| f.start_line != start_line);\n            self.folded.retain(|f| f.start_line != start_line);"),
                ("adjust_sorted(&mut self.folded);", "adjust_sorted(&mut self.folded);\n            adjust_sorted(&mut self.nrr_hidden);"),
            ]:
                assert text.count(old) == 1, old
                text = text.replace(old, new)
            # Apply exactly the same shifts and invalidation on a single edit.
            a = text.index("            self.folded.retain(", text.index("    pub(super) fn adjust_folds_for_edit("))
            b = text.index("\n        }\n\n        // Adjust candidates", a)
            updates = text[a:b].replace("self.folded.retain", "ranges.retain").replace("&mut self.folded", "ranges.iter_mut()")
            text = (text[:a] + "            for ranges in [&mut self.folded, &mut self.nrr_hidden] {\n"
                    + updates + "\n            }" + text[b:])
        start = text.index(anchor)
        path.write_text(text[:start] + method + text[start:])
    with (dest / "Cargo.toml").open("a") as out:
        out.write("""
[lints.rust]
unexpected_cfgs = { level = "warn", check-cfg = ['cfg(target_os, values("qnx"))'] }
""")
    import runpy
    runpy.run_path(str(virtual_patch), init_globals={"base": dest / "src/input/base", "virtual": virtual})
    subprocess.run(["/usr/bin/patch", "-f", "-s", "-F0", "-p2"], cwd=dest,
                   input=cursor_patch, check=True)
    runpy.run_path(str(edits_patch), init_globals={"base": dest / "src/input/base", "bulk": bulk})
    marker.write_bytes(signature)
with (stage / os.environ.get("NRR_PATCH_CONFIG", "config.toml")).open("a") as config:
    config.write(f'gpui-base = {{ path = "{dest}" }}\n')
