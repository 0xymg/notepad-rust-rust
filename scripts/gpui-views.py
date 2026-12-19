"""Add window rebinding and incremental secondary views to the staged input engine."""
import os
from pathlib import Path
import shutil

stage = Path(__file__).resolve().parents[1] / "target/gpui-compat"
registry = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")) / "registry/src"
source = next(registry.glob("index.crates.io-*/gpui-base-1.0.0"), None)
if source is None:
    raise SystemExit("Fetch gpui-base 1.0.0 before running the offline build.")
dest = stage / "gpui-base"
marker = dest / ".ready"
signature = Path(__file__).read_bytes()

if not marker.exists() or marker.read_bytes() != signature:
    marker.unlink(missing_ok=True)
    shutil.copytree(source, dest, dirs_exist_ok=True)
    path = dest / "src/input/base/state.rs"
    text = path.read_text()
    start = text.index("    /// Build the engine.")
    subscriptions = text[text.index("        let _subscriptions = vec![", start):
                         text.index("        let text_style = window.text_style();", start)]
    # Reuse the exact input hooks installed by new_in_mode. Keep the same
    # entity, history, decoration handles and selection when changing windows.
    methods = """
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
    text = text.replace('pub(crate) text_align: TextAlign,', 'pub(crate) nrr_rtl: Option<bool>,\n    pub(crate) text_align: TextAlign,')
    path.write_text(text.replace('text_align: TextAlign::Left,', 'nrr_rtl: None,\n            text_align: TextAlign::Left,'))
    element = dest / "src/input/base/element.rs"
    text = element.read_text()
    start = text.index('    fn layout_lines(')
    body = text.index('        let is_single_line = state.is_single_line();', start)
    end = text.index('\n    }', body)
    element.write_text(text[:body] + '        gpui::nrr_with_direction(state.nrr_rtl, || {\n'
                       + text[body:end] + '\n        })' + text[end:])
    movement = dest / "src/input/base/movement.rs"
    text = movement.read_text()
    key = '    pub(super) fn arrows_mirrored(&self, cx: &App) -> bool {'
    assert text.count(key) == 1
    movement.write_text(text.replace(key, key + """
        if let Some(rtl) = self.nrr_rtl {
            return rtl && self.line_is_rtl_at(self.active_selection().cursor_offset());
        }"""))
    # Manual folds are transient. Do not modify the language's fold candidates.
    display = dest / "src/input/editor/display_map"
    for file, anchor, method in [
        ("fold_map.rs", "    /// Set a fold at the given start_line", """
    pub(super) fn nrr_hide_lines(&mut self, range: FoldRange) {
        self.folded.push(range);
        self.folded.sort_by_key(|r| r.start_line);
        self.needs_rebuild = true;
        self.version = self.version.wrapping_add(1);
    }

"""),
        ("display_map.rs", "    /// Set a fold at the given start_line", """
    pub(crate) fn nrr_hide_lines(&mut self, range: FoldRange) {
        self.fold_map.nrr_hide_lines(range);
        self.rebuild_fold_projection();
    }

"""),
    ]:
        path = display / file
        text = path.read_text()
        start = text.index(anchor)
        path.write_text(text[:start] + method + text[start:])
    with (dest / "Cargo.toml").open("a") as out:
        out.write("""
[lints.rust]
unexpected_cfgs = { level = "warn", check-cfg = ['cfg(target_os, values("qnx"))'] }
""")
    marker.write_bytes(signature)
with (stage / "config.toml").open("a") as config:
    config.write(f'gpui-base = {{ path = "{dest}" }}\n')
