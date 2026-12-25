use super::*;
use gpui_kit::component::{
    diff::{Diff, DiffFile, DiffMode, DiffState},
    h_resizable, resizable_panel, v_resizable,
};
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
    live: Entity<EditorState>,
    mirror: Entity<EditorState>,
    active_side: usize,
    _focus: Subscription,
    marks: input::GutterDecorationCollection,
    highlights: find::Highlights,
    smart: smart::Layers,
}

use groups::Groups;
mod groups;

#[derive(Default)]
pub(super) struct Panes {
    clones: Vec<CloneView>,
    groups: Option<Groups<EntityId>>,
    pub review: Option<Entity<DiffState>>,
    pending: Option<Task<()>>,
}

impl CloneView {
    // When just one side of a clone is visible the live editor must occupy it.
    // Swap only the two viewports. The live document, undo manager, bookmarks
    // and subscription identities never move between buffers.
    fn show_live(&mut self, side: usize, cx: &mut App) {
        if self.active_side == side {
            return;
        }
        let position = |state: &EditorState| {
            (
                state.selections(),
                state.scroll_y_f64(),
                state.scroll_offset(),
            )
        };
        let (a, ay, axy) = position(self.live.read(cx));
        let (b, by, bxy) = position(self.mirror.read(cx));
        self.active_side = side;
        self.mirror.update(cx, |state, cx| {
            state.set_selections(a, cx);
            state.set_scroll_offset(axy, cx);
            state.set_scroll_y_f64(ay, cx);
        });
        self.live.update(cx, |state, cx| {
            state.set_selections(b, cx);
            state.set_scroll_offset(bxy, cx);
            state.set_scroll_y_f64(by, cx);
        });
    }
}
impl Panes {
    pub fn select(&mut self, _old: EntityId, next: EntityId) {
        self.review = None;
        self.pending = None;
        if let Some(groups) = &mut self.groups {
            groups.select(next);
        }
    }

    pub(super) fn sync_viewports(&mut self, cx: &mut App) {
        let Some(g) = &self.groups else { return };
        let pair = g.pair();
        for clone in &mut self.clones {
            if pair[g.focus] == clone.source {
                clone.show_live(g.focus, cx);
            } else if pair[1 - g.focus] == clone.source {
                clone.show_live(1 - g.focus, cx);
            }
        }
    }

    fn displayed_clone(&self) -> Option<&CloneView> {
        let [a, b] = self.groups.as_ref()?.pair();
        if a != b {
            return None;
        }
        self.clones.iter().find(|c| c.source == a)
    }
    pub(super) fn mirror_smart(&self) -> Option<&smart::Layers> {
        self.displayed_clone().map(|v| &v.smart)
    }
    pub(super) fn mirror(&self) -> Option<&Entity<EditorState>> {
        self.displayed_clone().map(|v| &v.mirror)
    }
    pub(super) fn mirror_for(&self, id: EntityId) -> Option<&Entity<EditorState>> {
        self.clones
            .iter()
            .find(|v| v.source == id)
            .map(|v| &v.mirror)
    }
    pub(super) fn mirrors(&self) -> impl Iterator<Item = &Entity<EditorState>> {
        self.clones.iter().map(|v| &v.mirror)
    }
    pub(super) fn is_cloned(&self, id: EntityId) -> bool {
        self.mirror_for(id).is_some()
    }

    pub fn end_clone(&mut self) {
        if let Some(g) = &self.groups {
            self.end_clone_for(g.pair()[g.focus]);
        }
    }
    pub(super) fn end_clone_for(&mut self, id: EntityId) {
        if let Some(i) = self.clones.iter().position(|v| v.source == id) {
            let removed = 1 - self.clones.swap_remove(i).active_side;
            self.remove_from(id, Some(removed));
        }
    }
    pub fn comparing(&self) -> bool {
        self.pending.is_some() || self.review.is_some()
    }

    pub fn split(&self) -> bool {
        self.groups.is_some()
    }

    fn remove_from(&mut self, id: EntityId, from: Option<usize>) -> Option<EntityId> {
        let g = self.groups.as_mut()?;
        if let Err(survivor) = g.remove(id, from) {
            self.groups = None;
            self.clones.clear();
            survivor
        } else {
            Some(g.pair()[g.focus])
        }
    }

    pub fn remove(&mut self, id: EntityId) -> Option<EntityId> {
        self.review = None;
        self.pending = None;
        self.clones.retain(|v| v.source != id);
        self.remove_from(id, None)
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
    fn open_groups(&mut self, pair: [EntityId; 2], focus: usize) {
        self.panes = Panes {
            groups: Some(Groups::new(
                self.tabs.iter().map(|t| t.editor.entity_id()),
                pair,
                focus,
                |id| {
                    self.tabs
                        .iter()
                        .any(|t| t.editor.entity_id() == id && t.session_view == Some(1))
                },
                false,
            )),
            ..Panes::default()
        };
    }

    pub(super) fn restore_groups(&mut self, right: &[EntityId], stacked: bool) {
        let Some(g) = self.panes.groups.as_mut() else {
            return;
        };
        if right.is_empty() {
            g.stacked = stacked;
        } else {
            *g = Groups::new(
                self.tabs.iter().map(|t| t.editor.entity_id()),
                g.pair(),
                g.focus,
                |id| right.contains(&id),
                stacked,
            );
        }
    }

    pub(super) fn restore_clones(
        &mut self,
        ids: &[EntityId],
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.panes.groups.is_none() {
            return;
        }
        for &id in ids {
            if self.panes.is_cloned(id) {
                continue;
            }
            if let Some(i) = self.tabs.iter().position(|t| t.editor.entity_id() == id) {
                let side = usize::from(self.tab_in_view(i, 1));
                if let Some(view) = self.make_clone(i, side, w, cx) {
                    self.panes.clones.push(view);
                    if let Some(g) = &mut self.panes.groups {
                        g.restore_peer(id);
                    }
                }
            }
        }
        self.panes.sync_viewports(cx);
    }

    pub(super) fn stacked_views(&self) -> bool {
        self.panes.groups.as_ref().is_some_and(|g| g.stacked)
    }

    pub(super) fn rotate_views(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.is_empty() || self.panes.comparing() {
            return;
        }
        if !self.panes.split() {
            self.split(w, cx);
        }
        if let Some(g) = &mut self.panes.groups {
            g.stacked = !g.stacked;
            self.reset_scroll_link();
            self.schedule(cx);
            cx.notify();
        }
    }

    pub(super) fn tab_in_view(&self, i: usize, side: usize) -> bool {
        self.tabs.get(i).is_some_and(|tab| {
            self.panes.groups.as_ref().map_or(side == 0, |g| {
                side < 2 && g.has(tab.editor.entity_id(), side)
            })
        })
    }

    pub(super) fn select_in_view(
        &mut self,
        i: usize,
        side: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.tab_in_view(i, side) {
            return;
        }
        if let Some(g) = &mut self.panes.groups {
            g.show(self.tabs[i].editor.entity_id(), side);
        }
        self.reset_scroll_link();
        self.select(i, w, cx);
    }

    pub(super) fn new_in_view(&mut self, side: usize, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(g) = &mut self.panes.groups {
            g.focus = side.min(1);
        }
        self.insert(None, String::new(), w, cx);
    }

    pub(super) fn drop_in_view(
        &mut self,
        id: EntityId,
        side: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if side > 1 || !self.panes.split() || self.panes.comparing() {
            return;
        }
        if let Some(i) = self.tabs.iter().position(|t| t.editor.entity_id() == id) {
            if !self.tab_in_view(i, side)
                && let Some(g) = &mut self.panes.groups
            {
                g.show(id, side);
                self.panes.remove_from(id, Some(1 - side));
            }
            if self.panes.split() {
                self.select_in_view(i, side, w, cx);
            } else {
                self.select(i, w, cx);
            }
        } else if let Some(pair) = self.pane_indices() {
            // Transfer from a second window is deferred. Focus the destination
            // now so the new editor joins that group when it arrives.
            self.select_in_view(pair[side], side, w, cx);
        }
    }

    pub(super) fn move_to_other_view(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.panes.comparing() || self.tabs.is_empty() {
            return;
        }
        if self.panes.split() {
            let id = self.tabs[self.active].editor.entity_id();
            if self.panes.is_cloned(id) {
                let other = 1 - self.active_side();
                self.select_in_view(self.active, other, w, cx);
                self.panes.end_clone_for(id);
                self.select(self.active, w, cx);
            } else {
                self.drop_in_view(id, 1 - self.active_side(), w, cx);
            }
        } else if self.tabs.len() >= 2 {
            let keep = self.active.checked_sub(1).unwrap_or(1);
            let pair = [keep, self.active].map(|i| self.tabs[i].editor.entity_id());
            self.open_groups(pair, 1);
            self.select(self.active, w, cx);
        } else {
            self.status =
                i18n::labels(self.settings.prefs.turkish)("Open two tabs to move a document")
                    .into();
            cx.notify();
        }
    }

    // Closing one viewport never prompts for unsaved changes while the
    // other still references the document. Batch close removes both.
    pub(super) fn close_clone(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.panes.comparing() {
            return false;
        }
        let Some(tab) = self.tabs.get(self.active) else {
            return false;
        };
        let id = tab.editor.entity_id();
        let Some(i) = self.panes.clones.iter().position(|v| v.source == id) else {
            return false;
        };
        let side = self.active_side();
        let mut clone = self.panes.clones.swap_remove(i);
        clone.show_live(1 - side, cx);
        let keep = self.panes.remove_from(id, Some(side));
        let next = self
            .tabs
            .iter()
            .position(|t| Some(t.editor.entity_id()) == keep)
            .unwrap_or(self.active);
        self.select(next, w, cx);
        true
    }

    pub(super) fn saved_layout(&self, cx: &App) -> Option<Layout> {
        if let Some(view) = self.panes.displayed_clone() {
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
                let id = active.editor.entity_id();
                if let Some(pair) = split_pair(left, right, id, restored) {
                    self.open_groups(pair, usize::from(pair[1] == id));
                }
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
                if let Some(g) = &mut self.panes.groups {
                    g.focus = usize::from(active_right);
                }
                if let Some(view) = self.panes.clones.last_mut() {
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
        if let Some(mirror) = self.panes.mirror_for(tab.editor.entity_id()) {
            mirror.update(cx, |state, cx| state.nrr_set_direction(rtl, cx));
        }
        self.frame.dirty = true;
        self.schedule(cx);
        cx.notify();
    }

    pub(super) fn clone_view(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let source = tab.editor.entity_id();
        let side = self.active_side();
        let existing = self.panes.is_cloned(source);
        if !existing {
            let Some(view) = self.make_clone(self.active, side, w, cx) else {
                self.status = i18n::labels(self.settings.prefs.turkish)(
                    "Clone View requires an editable document",
                )
                .into();
                cx.notify();
                return;
            };
            if !self.panes.split() {
                self.open_groups([source; 2], side);
            }
            self.panes.clones.push(view);
        }
        if let Some(g) = &mut self.panes.groups {
            g.show(source, 1 - side);
            g.show(source, side);
        }
        self.select_in_view(self.active, if existing { 1 - side } else { side }, w, cx);
    }

    fn make_clone(
        &self,
        index: usize,
        active_side: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<CloneView> {
        let tab = self.tabs.get(index)?;
        if tab.file.as_ref().and_then(Source::page).is_some() || tab.monitor.is_some() {
            return None;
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
                .tab_size(settings::tab_size(&self.settings.prefs, &lang))
                .wrapping_indent(self.settings.wrap_indent())
                .scroll_beyond_last_line((!self.settings.prefs.scroll_beyond).then_some(0))
                .line_number(self.settings.prefs.numbers)
                .show_whitespaces(self.settings.prefs.whitespace)
                .indent_guides(self.settings.prefs.indent_guides)
                .active_line_only_when_focused(self.settings.prefs.focused_line)
                .soft_wrap(tab.wrap)
                .default_value(value);
            state.nrr_set_palette(settings::styles::widget_colors);
            state.nrr_set_display(
                self.settings.prefs.caret_width,
                self.settings.prefs.edge_column,
                self.settings.prefs.virtual_space,
                cx,
            );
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
                    .displayed_clone()
                    .is_some_and(|v| v.mirror == *editor)
            {
                pad.focus_other(w, cx);
            }
        });
        let marks = mirror.update(cx, |e, cx| {
            e.nrr_change_marker(history::marker(&tab.history));
            e.create_gutter_decorations_collection(vec![], cx)
        });
        let highlights = mirror.update(cx, find::Highlights::new);
        let smart = mirror.update(cx, smart::Layers::new);
        Some(CloneView {
            source,
            live: tab.editor.clone(),
            mirror,
            active_side,
            _focus: focus,
            marks,
            highlights,
            smart,
        })
    }

    pub(super) fn sync_clone(&self, cx: &mut App) {
        let Some(view) = self.panes.displayed_clone() else {
            return;
        };
        let tab = &self.tabs[self.active];
        let lang = tab.editor.read(cx).language_name();
        if lang != view.mirror.read(cx).language_name() {
            view.mirror.update(cx, |s, cx| {
                #[cfg(feature = "syntax")]
                s.set_highlighter_factory(lexical::for_language(&self.definitions, &lang), cx);
                s.set_tab_size(settings::tab_size(&self.settings.prefs, &lang), cx);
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
        if !event.nrr_bulk()
            && event.edits().iter().any(|(edit, after)| {
                edit.start_byte == 0 && edit.old_end_byte != 0 && edit.new_end_byte == after.len()
            })
            && let Some(tab) = self.tabs.iter().find(|tab| tab.editor.entity_id() == id)
        {
            tab.highlights.clear_for_buffer_replacement(cx);
        }
        if let Some(view) = self.panes.clones.iter().find(|view| view.source == id) {
            view.mirror
                .update(cx, |mirror, cx| mirror.nrr_mirror(event, w, cx));
            if event.nrr_bulk() {
                // The other view saw one edit, so its ranges have to come from the first.
                view.highlights.outdate();
            }
        }
    }

    pub(super) fn pane_indices(&self) -> Option<[usize; 2]> {
        let [left, right] = self.panes.groups.as_ref()?.pair();
        let locate = |id| self.tabs.iter().position(|t| t.editor.entity_id() == id);
        Some([locate(left)?, locate(right)?])
    }

    pub(super) fn split(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.panes.split() {
            self.panes = Panes::default();
            self.select(self.active, w, cx);
            return;
        }
        if self.tabs.is_empty() {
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
        self.open_groups(
            pair.map(|i| self.tabs[i].editor.entity_id()),
            usize::from(pair[1] == self.active),
        );
        self.select(self.active, w, cx);
    }

    pub(super) fn active_side(&self) -> usize {
        self.panes.groups.as_ref().map_or(0, |g| g.focus)
    }

    pub(super) fn switch_macro_view(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(pair) = self.pane_indices() {
            self.navigate_macro_tab(
                pair[1 - self.active_side()],
                macros::Destination::OtherView,
                w,
                cx,
            );
        }
    }

    pub(super) fn focus_other(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(pair) = self.pane_indices() {
            let side = 1 - self.active_side();
            self.select_in_view(pair[side], side, w, cx);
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
        if self.panes.displayed_clone().is_some() {
            // A second document may only belong to the focused group. Keep
            // both clone tabs and replace the visible one on that side.
            let active = self.active;
            let focus = self.active_side();
            for side in [1 - focus, focus] {
                if let Some(i) =
                    (0..self.tabs.len()).find(|&i| i != active && self.tab_in_view(i, side))
                {
                    self.select_in_view(i, side, w, cx);
                    self.select_in_view(active, 1 - side, w, cx);
                    break;
                }
            }
        }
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
        _muted: u32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let inactive = |side: usize| {
            self.panes
                .displayed_clone()
                .filter(|v| v.active_side != side)
        };
        let editor = |i: usize, side: usize, cx: &App| {
            let tab = &self.tabs[i];
            let state = inactive(side).map_or(&tab.editor, |v| &v.mirror);
            let mut editor = Editor::new(state);
            if !self.settings.extra.editor.is_empty() {
                let layout = self.settings.extra.editor.clone();
                let tr = i18n::labels(self.settings.prefs.turkish);
                let read_only = tab.read_only
                    || inactive(side).is_some()
                    || tab.file.as_ref().is_some_and(Source::read_only_page);
                let state = state.downgrade();
                editor = editor.context_menu(move |menu, _, cx| {
                    let selected = state
                        .upgrade()
                        .is_some_and(|s| !s.read(cx).selected_range().is_empty());
                    layout.iter().fold(menu, |menu, &command| {
                        if let Some((action, disabled)) =
                            settings::editor_action(command, read_only, selected)
                        {
                            menu.menu_with_disabled(
                                tr(settings::command_label(command)),
                                disabled,
                                action,
                            )
                        } else {
                            menu
                        }
                    })
                });
            }
            self.settings
                .style_editor(editor, &tab.editor.read(cx).language_name())
                .readonly(
                    tab.read_only
                        || inactive(side).is_some()
                        || tab.file.as_ref().is_some_and(Source::read_only_page),
                )
                .bordered(false)
                .aria_label(if i == self.active && inactive(side).is_none() {
                    "Document text"
                } else {
                    "Other document"
                })
                .font_family(chrome::typeface(self.settings.prefs.font, cx))
                .text_size(px(self.views.sizes[side]
                    .unwrap_or(self.settings.prefs.size)
                    .into()))
                .flex_1()
        };
        let Some(pair) = self.pane_indices() else {
            return editor(self.active, 0, cx).into_any_element();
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
        let group = if self.stacked_views() {
            v_resizable("editor-rows")
        } else {
            h_resizable("editor-columns")
        };
        group
            .children(pair.into_iter().enumerate().map(|(side, i)| {
                resizable_panel().child(
                    div()
                        .id(("pane", side))
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .overflow_hidden()
                        .when(self.vertical_tabs(), |s| s.flex_row())
                        .child(self.view_strip(side, cx))
                        .child(editor(i, side, cx)),
                )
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
