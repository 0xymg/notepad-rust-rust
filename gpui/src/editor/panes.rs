use super::*;
use gpui_kit::component::diff::{Diff, DiffFile, DiffMode, DiffState};
use input::RopeExt;
use rspad::recovery::Layout;
use similar::TextDiff;
use std::time::Duration;

const MAX_BYTES: usize = 2 * 1024 * 1024;
const MAX_LINES: usize = 50_000;

// The live editor always owns the undo stack and all file operations. Only
// viewport state changes places when the user enters the other pane.
struct CloneView {
    source: EntityId,
    mirror: Entity<EditorState>,
    active_side: usize,
    _focus: Subscription,
    marks: input::GutterDecorationCollection,
    highlights: find::Highlights,
    smart: smart::Layers,
}

#[derive(Default)]
pub(super) struct Panes {
    cloned: Option<CloneView>,
    pair: Option<[EntityId; 2]>,
    pub review: Option<Entity<DiffState>>,
    pending: Option<Task<()>>,
}

impl Panes {
    pub fn select(&mut self, old: EntityId, next: EntityId) {
        self.review = None;
        self.pending = None;
        if self.cloned.as_ref().is_some_and(|v| v.source != next) {
            self.cloned = None;
        }
        if let Some(pair) = &mut self.pair
            && !pair.contains(&next)
        {
            let slot = usize::from(pair[1] == old);
            pair[slot] = next;
        }
    }

    pub(super) fn mirror_smart(&self) -> Option<&smart::Layers> {
        self.cloned.as_ref().map(|v| &v.smart)
    }

    pub(super) fn mirror(&self) -> Option<&Entity<EditorState>> {
        self.cloned.as_ref().map(|v| &v.mirror)
    }

    pub fn end_clone(&mut self) {
        self.cloned = None;
    }
    pub fn comparing(&self) -> bool {
        self.pending.is_some() || self.review.is_some()
    }

    pub fn split(&self) -> bool {
        self.pair.is_some() || self.cloned.is_some()
    }

    pub fn remove(&mut self, id: EntityId) -> Option<EntityId> {
        self.review = None;
        self.pending = None;
        if self.cloned.as_ref().is_some_and(|v| v.source == id) {
            self.cloned = None;
        }
        let [left, right] = self.pair?;
        if left != id && right != id {
            return None;
        }
        self.pair = None;
        Some(if left == id { right } else { left })
    }
}

fn differences(left: &str, right: &str) -> Result<Vec<DiffFile>, String> {
    if left == right {
        return Ok(Vec::new());
    }
    if [left, right]
        .iter()
        .any(|text| text.len() > MAX_BYTES || text.lines().take(MAX_LINES + 1).count() > MAX_LINES)
    {
        return Err("Comparison is limited to 2 MiB and 50,000 lines per tab.".into());
    }
    // Unified patch writers normalize CRLF. Make carriage returns visible,
    // escaping literal markers as well, so line-ending changes survive.
    let visible = |s: &str| s.replace('␛', "␛␛").replace('␍', "␛␍").replace('\r', "␍");
    let (left, right) = (visible(left), visible(right));
    let diff = TextDiff::configure()
        .timeout(Duration::from_secs(2))
        .diff_lines(&left, &right);
    // Keep user-provided filenames out of patch syntax, show them in the toolbar.
    let patch = diff
        .unified_diff()
        .context_radius(3)
        .header("a/document", "b/document")
        .to_string();
    DiffFile::parse(&patch).map_err(|e| e.to_string())
}

// Use original record indices. Missing files must never shift another
// document into one of the user's saved panes.
fn split_pair<T: Copy + Eq>(
    left: usize,
    right: usize,
    active: T,
    restored: &[Option<T>],
) -> Option<[T; 2]> {
    let pair = [(*restored.get(left)?)?, (*restored.get(right)?)?];
    (pair[0] != pair[1] && pair.contains(&active)).then_some(pair)
}

impl Pad {
    pub(super) fn saved_layout(&self, cx: &App) -> Option<Layout> {
        if let Some(view) = &self.panes.cloned {
            let mirror = view.mirror.read(cx);
            let pos = mirror.cursor_position();
            Some(Layout::Clone {
                active_right: view.active_side == 1,
                cursor: (pos.line, pos.character),
                scroll_y: mirror.scroll_y_f64(),
            })
        } else {
            self.pane_indices()
                .map(|[left, right]| Layout::Split { left, right })
        }
    }

    pub(super) fn restore_layout(
        &mut self,
        layout: Layout,
        restored: &[Option<EntityId>],
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(active) = self.tabs.get(self.active) else {
            return;
        };
        match layout {
            Layout::Split { left, right } => {
                self.panes.pair = split_pair(left, right, active.editor.entity_id(), restored);
            }
            Layout::Clone {
                active_right,
                cursor,
                scroll_y,
            } => {
                if active.file.as_ref().and_then(Source::page).is_some() {
                    return;
                }
                self.clone_view(w, cx);
                if let Some(view) = &mut self.panes.cloned {
                    view.active_side = usize::from(active_right);
                    view.mirror.update(cx, |mirror, cx| {
                        // Setting the cursor with focus would swap the two panes.
                        let line = cursor
                            .0
                            .min(mirror.text().lines_len().saturating_sub(1) as u32);
                        let offset = mirror
                            .text()
                            .position_to_offset(&input::Position::new(line, cursor.1));
                        mirror.set_selected_range(offset..offset, cx);
                        mirror.set_scroll_y_f64(scroll_y.clamp(-1e10, 0.), cx);
                    });
                }
            }
        }
        cx.notify();
    }

    pub(super) fn set_direction(&mut self, rtl: Option<bool>, cx: &mut Context<Self>) {
        if self.panes.comparing() {
            return;
        }
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        tab.rtl = rtl;
        tab.editor
            .update(cx, |state, cx| state.nrr_set_direction(rtl, cx));
        if let Some(clone) = &self.panes.cloned
            && clone.source == tab.editor.entity_id()
        {
            clone
                .mirror
                .update(cx, |state, cx| state.nrr_set_direction(rtl, cx));
        }
        self.frame.dirty = true;
        self.schedule(cx);
        cx.notify();
    }

    pub(super) fn clone_view(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.panes.cloned.is_some() {
            self.split(w, cx);
            return;
        }
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        if tab.file.as_ref().and_then(Source::page).is_some() {
            self.status = "Clone View requires an editable document".into();
            cx.notify();
            return;
        }
        let source = tab.editor.entity_id();
        let state = tab.editor.read(cx);
        let lang = state.language_name();
        let value = state.text().to_string();
        let selection = state.selections();
        let y = state.scroll_y_f64();
        let mirror = cx.new(|cx| {
            let mut state = EditorState::new(w, cx)
                .language(lang.clone())
                .tab_size(self.settings.tab_size())
                .line_number(self.settings.prefs.numbers)
                .show_whitespaces(self.settings.prefs.whitespace)
                .indent_guides(self.settings.prefs.indent_guides)
                .active_line_only_when_focused(self.settings.prefs.focused_line)
                .soft_wrap(tab.wrap)
                .default_value(value);
            state.nrr_set_symbols(self.settings.prefs.symbols, tab.classic_mac, cx);
            #[cfg(feature = "syntax")]
            state.set_highlighter_factory(lexical::for_language(&self.definitions, &lang), cx);
            state.nrr_set_direction(tab.rtl, cx);
            state.set_readonly(true, cx);
            state.set_selections(selection, cx);
            state.set_scroll_y_f64(y, cx);
            state
        });
        let focus = cx.subscribe_in(&mirror, w, |pad, editor, event: &InputEvent, w, cx| {
            if matches!(event, InputEvent::Focus)
                && editor.focus_handle(cx).is_focused(w)
                && pad
                    .panes
                    .cloned
                    .as_ref()
                    .is_some_and(|v| v.mirror == *editor)
            {
                pad.focus_other(w, cx);
            }
        });
        let marks = mirror.update(cx, |e, cx| {
            e.create_gutter_decorations_collection(vec![], cx)
        });
        let highlights = mirror.update(cx, find::Highlights::new);
        let smart = mirror.update(cx, smart::Layers::new);
        self.panes = Panes {
            cloned: Some(CloneView {
                source,
                mirror,
                active_side: 0,
                _focus: focus,
                marks,
                highlights,
                smart,
            }),
            ..Panes::default()
        };
        self.select(self.active, w, cx);
    }

    pub(super) fn sync_clone(&self, cx: &mut App) {
        let Some(view) = &self.panes.cloned else {
            return;
        };
        let tab = &self.tabs[self.active];
        let lang = tab.editor.read(cx).language_name();
        if lang != view.mirror.read(cx).language_name() {
            view.mirror.update(cx, |s, cx| {
                #[cfg(feature = "syntax")]
                s.set_highlighter_factory(lexical::for_language(&self.definitions, &lang), cx);
                s.set_highlighter(lang, cx);
            });
        }
        let marks = tab.marks.get_ranges(cx);
        if marks != view.marks.get_ranges(cx) {
            view.marks.set(
                marks
                    .into_iter()
                    .map(input::GutterDecoration::new)
                    .collect(),
                cx,
            );
        }
        tab.highlights.sync_to(&view.highlights, cx);
    }

    pub(super) fn mirror_edits(
        &self,
        id: EntityId,
        event: &input::InputEditsEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A full replacement stretches every intersecting range to the entire new buffer.
        if event.edits().iter().any(|(edit, after)| {
            edit.start_byte == 0 && edit.old_end_byte != 0 && edit.new_end_byte == after.len()
        }) && let Some(tab) = self.tabs.iter().find(|tab| tab.editor.entity_id() == id)
        {
            tab.highlights.clear_for_buffer_replacement(cx);
        }
        if let Some(view) = &self.panes.cloned
            && view.source == id
        {
            view.mirror
                .update(cx, |mirror, cx| mirror.nrr_mirror(event, w, cx));
        }
    }

    pub(super) fn pane_indices(&self) -> Option<[usize; 2]> {
        if self.panes.cloned.is_some() {
            return Some([self.active; 2]);
        }
        let [left, right] = self.panes.pair?;
        let locate = |id| self.tabs.iter().position(|t| t.editor.entity_id() == id);
        Some([locate(left)?, locate(right)?])
    }

    pub(super) fn split(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.panes.split() {
            self.panes = Panes::default();
            self.select(self.active, w, cx);
            return;
        }
        if self.tabs.len() == 1 {
            self.insert(None, String::new(), w, cx);
        }
        let other = self.active.checked_sub(1).unwrap_or(1);
        let pair = if self.active == 0 {
            [0, other]
        } else {
            [other, self.active]
        };
        self.panes.pair = Some(pair.map(|i| self.tabs[i].editor.entity_id()));
        self.select(self.active, w, cx);
    }

    pub(super) fn active_side(&self) -> usize {
        self.panes
            .cloned
            .as_ref()
            .map(|view| view.active_side)
            .unwrap_or_else(|| {
                usize::from(
                    self.pane_indices()
                        .is_some_and(|pair| pair[1] == self.active),
                )
            })
    }

    pub(super) fn focus_other(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.reset_scroll_link();
        if let Some(view) = &mut self.panes.cloned {
            let editor = &self.tabs[self.active].editor;
            let position = |state: &EditorState| {
                (
                    state.selections(),
                    state.scroll_y_f64(),
                    state.scroll_offset(),
                )
            };
            let (a, ay, axy) = position(editor.read(cx));
            let (b, by, bxy) = position(view.mirror.read(cx));
            view.active_side = 1 - view.active_side;
            view.mirror.update(cx, |state, cx| {
                state.set_selections(a, cx);
                state.set_scroll_offset(axy, cx);
                state.set_scroll_y_f64(ay, cx);
            });
            editor.update(cx, |state, cx| {
                state.set_selections(b, cx);
                state.set_scroll_offset(bxy, cx);
                state.set_scroll_y_f64(by, cx);
            });
            editor.focus_handle(cx).focus(w, cx);
            self.schedule(cx);
            cx.notify();
        } else if let Some([a, b]) = self.pane_indices() {
            self.select(if self.active == a { b } else { a }, w, cx);
        }
    }

    pub(super) fn exit_review(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.select(self.active, w, cx);
    }

    pub(super) fn compare(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.dismiss_tools();
        self.library.close();
        if self.panes.comparing() {
            self.exit_review(w, cx);
            return;
        }
        if self.tabs.len() < 2 {
            self.status = "Open two tabs to compare".into();
            cx.notify();
            return;
        }
        self.panes.end_clone();
        if !self.panes.split() {
            self.split(w, cx);
        }
        let Some(pair) = self.pane_indices() else {
            return;
        };
        if pair
            .iter()
            .any(|&i| self.tabs[i].file.as_ref().and_then(Source::page).is_some())
        {
            self.status = "Comparison requires two editable tabs".into();
            cx.notify();
            return;
        }
        if self.map.take().is_some() {
            self.frame.dirty = true;
        }
        self.stop_recording();
        self.close_search(cx);
        let revisions = pair.map(|i| self.tabs[i].revision);
        let [left, right] = pair.map(|i| self.tabs[i].editor.read(cx).text().clone());
        self.status = "Comparing…".into();
        let task = cx.background_spawn(async move {
            if left.len() > MAX_BYTES || right.len() > MAX_BYTES {
                return Err("Comparison is limited to 2 MiB per tab.".into());
            }
            differences(&left.to_string(), &right.to_string())
        });
        self.panes.pending = Some(cx.spawn_in(w, async move |view, cx| {
            let result = task.await;
            let _ = view.update_in(cx, |p, w, cx| {
                p.panes.pending = None;
                if p.pane_indices() != Some(pair) || pair.map(|i| p.tabs[i].revision) != revisions {
                    p.status = "Tabs changed. Compare again.".into();
                } else {
                    p.status = match result {
                        Err(e) => e,
                        Ok(files) if files.is_empty() => "No text differences".into(),
                        Ok(files) => {
                            let summary = format!(
                                "+{}   −{}    Read only",
                                files[0].additions(),
                                files[0].deletions()
                            );
                            let state =
                                cx.new(|cx| DiffState::new(files, cx).with_mode(DiffMode::Split));
                            state.focus_handle(cx).focus(w, cx);
                            p.panes.review = Some(state);
                            summary
                        }
                    };
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn content(
        &self,
        line: u32,
        soft: u32,
        muted: u32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let inactive = |side: usize| self.panes.cloned.as_ref().filter(|v| v.active_side != side);
        let editor = |i: usize, side: usize| {
            let tab = &self.tabs[i];
            let editor = Editor::new(inactive(side).map_or(&tab.editor, |v| &v.mirror));
            self.settings
                .style_editor(editor, &tab.editor.read(cx).language_name())
                .readonly(
                    tab.read_only
                        || inactive(side).is_some()
                        || tab.file.as_ref().and_then(Source::page).is_some(),
                )
                .bordered(false)
                .aria_label(if i == self.active && inactive(side).is_none() {
                    "Document text"
                } else {
                    "Other document"
                })
                .font_family(self.settings.prefs.font.name())
                .text_size(px(self.views.sizes[side]
                    .unwrap_or(self.settings.prefs.size)
                    .into()))
                .flex_1()
        };
        let Some(pair) = self.pane_indices() else {
            return editor(self.active, 0).into_any_element();
        };
        if let Some(state) = &self.panes.review {
            let split = state.read(cx).mode() == DiffMode::Split;
            let tr = i18n::labels(self.settings.prefs.turkish);
            let button = |id: &'static str| {
                div()
                    .id(id)
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(move |style| style.bg(rgb(line)))
                    .child(tr(id))
            };
            let name = |i: usize| self.tabs[i].title.as_str();
            return div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .px_2()
                        .h(px(32.))
                        .gap_1()
                        .bg(rgb(soft))
                        .child(div().flex_1().truncate().child(format!(
                            "{}    →    {}",
                            name(pair[0]),
                            name(pair[1])
                        )))
                        .child(button("Previous").on_click(cx.listener(|p, _, _, cx| {
                            if let Some(diff) = &p.panes.review {
                                diff.update(cx, |d, cx| d.previous_change(cx));
                            }
                        })))
                        .child(button("Next").on_click(cx.listener(|p, _, _, cx| {
                            if let Some(diff) = &p.panes.review {
                                diff.update(cx, |d, cx| d.next_change(cx));
                            }
                        })))
                        .child(
                            button(if split { "Unified" } else { "Side by side" }).on_click(
                                cx.listener(move |p, _, _, cx| {
                                    if let Some(diff) = &p.panes.review {
                                        diff.update(cx, |d, cx| {
                                            d.set_mode(
                                                if split {
                                                    DiffMode::Unified
                                                } else {
                                                    DiffMode::Split
                                                },
                                                cx,
                                            )
                                        });
                                    }
                                    cx.notify();
                                }),
                            ),
                        )
                        .child(
                            button("Done")
                                .on_click(cx.listener(|p, _, w, cx| p.exit_review(w, cx))),
                        ),
                )
                .child(
                    Diff::new(state)
                        .header_visible(false)
                        .syntax_highlight(false)
                        .flex_1()
                        .min_h_0(),
                )
                .into_any_element();
        }
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .children(pair.into_iter().enumerate().map(|(side, i)| {
                let tab = &self.tabs[i];
                let title = format!(
                    "{}{}{}",
                    if tab.dirty() { "●  " } else { "" },
                    tab.title,
                    if tab.file.as_ref().and_then(Source::page).is_some() {
                        "  ·  Read only"
                    } else if self.panes.cloned.is_some() {
                        "  ·  Clone"
                    } else {
                        ""
                    }
                );
                let mut pane = div()
                    .id(("pane", side))
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden();
                if side == 1 {
                    pane = pane.border_l_1().border_color(rgb(line));
                }
                let other = inactive(side).is_some();
                let mut label = div()
                    .id(("pane-title", side))
                    .flex()
                    .items_center()
                    .h(px(27.))
                    .px_3()
                    .border_b_1()
                    .border_color(rgb(line))
                    .cursor_pointer()
                    .on_click(cx.listener(move |p, _, w, cx| {
                        if other {
                            p.focus_other(w, cx)
                        } else {
                            p.select(i, w, cx)
                        }
                    }));
                if i != self.active || other {
                    label = label.text_color(rgb(muted)).bg(rgb(soft));
                }
                pane.child(label.child(div().truncate().child(title)))
                    .child(editor(i, side))
            }))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn split_references_survive_skips_and_reordering() {
        let ids = [None, Some(91), Some(14), Some(28)];
        assert_eq!(super::split_pair(3, 1, 91, &ids), Some([28, 91]));
        for (l, r) in [(0, 1), (3, 3), (3, 2), (1, usize::MAX)] {
            assert_eq!(super::split_pair(l, r, 91, &ids), None);
        }
    }

    use super::differences;
    #[test]
    fn identical_and_empty() {
        assert!(differences("a", "a").unwrap().is_empty());
        let patch = differences("", "new").unwrap();
        assert_eq!((patch[0].additions(), patch[0].deletions()), (1, 0));
    }
    #[test]
    fn line_endings_and_patch_headers() {
        for (a, b) in [
            ("ab\r\n", "ab\n"),
            ("ab␍\n", "ab\r\n"),
            ("-- before\n", "++ after\n"),
            ("end", "end\n"),
        ] {
            let patch = differences(a, b).unwrap();
            assert_eq!(patch.len(), 1);
            assert_eq!((patch[0].additions(), patch[0].deletions()), (1, 1));
        }
    }

    #[test]
    fn unicode_and_multiple_changes() {
        let patch = differences("İzmir\na\nb\n🦀\n", "東京\na\nb\n!\n").unwrap();
        assert_eq!((patch[0].additions(), patch[0].deletions()), (2, 2));
        assert!(differences(&"x\n".repeat(50001), "a").is_err());
    }
}

#[cfg(test)]
mod direction_tests {
    use gpui_kit::{nrr_rtl, nrr_with_direction};

    #[test]
    fn text_direction_is_scoped_to_the_current_layout() {
        assert_eq!(nrr_rtl(), None);
        nrr_with_direction(Some(true), || {
            assert_eq!(nrr_rtl(), Some(true));
            nrr_with_direction(Some(false), || assert_eq!(nrr_rtl(), Some(false)));
            nrr_with_direction(None, || assert_eq!(nrr_rtl(), None));
            assert_eq!(nrr_rtl(), Some(true));
        });
        assert_eq!(nrr_rtl(), None);
    }
}
