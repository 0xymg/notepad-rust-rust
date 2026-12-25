//! Window-local document switching. Keep the editor focused until Control
//! is released so a preview does not move the selection or replace a pane.
use super::*;
use gpui_kit::component::tooltip::Tooltip;
use input::{Rope, RopeExt};
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct State {
    recent: Vec<EntityId>,
    visual: Option<Vec<EntityId>>,
    selected: Option<usize>,
    keys: Option<Subscription>,
}

impl State {
    fn cancel(&mut self) {
        self.visual = None;
        self.selected = None;
        self.keys = None;
    }

    fn track(&mut self, current: EntityId, ids: impl Iterator<Item = EntityId> + Clone) {
        self.cancel();
        let mut open: HashSet<_> = ids.clone().collect();
        open.remove(&current);
        self.recent.retain(|id| open.remove(id));
        self.recent.insert(0, current);
        // Unvisited documents from a restored session use display order.
        if !open.is_empty() {
            self.recent.extend(ids.filter(|id| open.remove(id)));
        }
    }

    fn use_visual_order(&mut self, mut ids: Vec<EntityId>, active: usize) {
        ids.rotate_left(active);
        self.visual = Some(ids);
    }

    fn order(&self) -> &[EntityId] {
        self.visual.as_deref().unwrap_or(&self.recent)
    }

    fn cycle(&mut self, reverse: bool) {
        let n = self.order().len();
        if n < 2 {
            self.cancel();
            return;
        }
        let current = self.selected.unwrap_or(0);
        self.selected = Some((current + if reverse { n - 1 } else { 1 }) % n);
    }

    fn choice(&self) -> Option<EntityId> {
        self.order().get(self.selected?).copied()
    }
}

impl Pad {
    pub(super) fn track_switcher(&mut self, w: &Window) {
        if !w.is_window_active() || !self.settings.prefs.switcher {
            self.switcher.cancel();
        }
        let Some(active) = self.tabs.get(self.active) else {
            self.switcher = State::default();
            return;
        };
        let current = active.editor.entity_id();
        if self.switcher.recent.first() == Some(&current)
            && self.switcher.recent.len() == self.tabs.len()
        {
            return;
        }
        self.update_recent_tabs(current);
    }

    fn update_recent_tabs(&mut self, current: EntityId) {
        self.switcher
            .track(current, self.tabs.iter().map(|t| t.editor.entity_id()));
    }

    pub(super) fn switch_tab(&mut self, reverse: bool, w: &mut Window, cx: &mut Context<Self>) {
        let n = self.tabs.len();
        if n < 2 {
            return;
        }
        // Clicks in the Window menu and non-Control shortcut overrides keep
        // using the visual order. Shortcut Mapper still controls dispatch.
        if !w.modifiers().control || !self.settings.prefs.switcher {
            self.switcher.cancel();
            let switch = if reverse {
                macros::Destination::PreviousTab
            } else {
                macros::Destination::NextTab
            };
            self.navigate_macro_tab(
                (self.active + if reverse { n - 1 } else { 1 }) % n,
                switch,
                w,
                cx,
            );
            return;
        }
        if self.switcher.selected.is_none() {
            self.update_recent_tabs(self.tabs[self.active].editor.entity_id());
            if !self.settings.prefs.switcher_mru {
                self.switcher.use_visual_order(
                    self.tabs.iter().map(|t| t.editor.entity_id()).collect(),
                    self.active,
                );
            }
            let target = cx.weak_entity();
            let window = self.handle;
            self.switcher.keys = Some(cx.intercept_keystrokes(move |ev, w, cx| {
                if w.window_handle() != window {
                    return;
                }
                let key = ev.keystroke.key.as_str();
                if !matches!(key, "escape" | "enter" | "up" | "down") {
                    return;
                }
                let _ = target.update(cx, |p, cx| {
                    if p.switcher.selected.is_none() {
                        return;
                    }
                    w.prevent_default();
                    cx.stop_propagation();
                    match key {
                        "escape" => p.switcher.cancel(),
                        "enter" => p.commit_switch(w, cx),
                        _ => p.switcher.cycle(key == "up"),
                    }
                    cx.notify();
                });
            }));
        }
        self.switcher.cycle(reverse);
        cx.notify();
    }

    pub(super) fn switcher_modifiers(
        &mut self,
        event: &ModifiersChangedEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !event.control && self.switcher.selected.is_some() {
            self.commit_switch(w, cx);
        }
    }

    fn commit_switch(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let choice = self.switcher.choice();
        self.switcher.cancel();
        if w.is_window_active()
            && let Some(id) = choice
            && Some(id) != self.tabs.get(self.active).map(|t| t.editor.entity_id())
        {
            self.choose_switcher_tab(id, w, cx);
        }
        cx.notify();
    }

    pub(super) fn switcher_panel(
        &self,
        colors: chrome::Colors,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let choice = self.switcher.selected?;
        let tr = i18n::labels(self.settings.prefs.turkish);
        let chrome::Colors {
            bg,
            ink,
            soft,
            muted,
            line,
        } = colors;
        let size = chrome::viewport(w);
        let order = self.switcher.order();
        let n = order.len();
        let capacity = (((f32::from(size.height) - 128.) / 34.) as usize)
            .clamp(1, 11)
            .min(n);
        let start = choice.saturating_sub(capacity / 2).min(n - capacity);
        let rows = order[start..start + capacity]
            .iter()
            .enumerate()
            .filter_map(|(offset, &id)| {
                let tab = self.tabs.iter().find(|t| t.editor.entity_id() == id)?;
                let index = start + offset;
                let selected = choice == index;
                let folder = tab
                    .file
                    .as_ref()
                    .and_then(|f| f.path().parent())
                    .map(|p| p.display().to_string());
                Some(
                    div()
                        .id(("switch-document", index))
                        .role(Role::Button)
                        .aria_label(tab.display_title(self.settings.prefs.first_line_title, cx))
                        .aria_selected(selected)
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_2()
                        .h(px(34.))
                        .rounded_md()
                        .cursor_pointer()
                        .when(selected, |row| row.bg(rgb(line)))
                        .when(!selected, |row| row.hover(move |s| s.bg(rgb(soft))))
                        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                        .on_click(cx.listener(move |p, _, w, cx| {
                            p.switcher.cancel();
                            p.choose_switcher_tab(id, w, cx);
                            cx.notify();
                        }))
                        .child(
                            div()
                                .w(px(6.))
                                .h(px(6.))
                                .rounded_full()
                                .when(tab.dirty(), |s| s.bg(rgb(0xf27837))),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .font_weight(FontWeight::MEDIUM)
                                .child(tab.display_title(self.settings.prefs.first_line_title, cx)),
                        )
                        .children(folder.map(|path| {
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(11.))
                                .text_color(rgb(muted))
                                .child(path)
                        })),
                )
            });
        let card = div()
            .id("document-switcher")
            .role(Role::Dialog)
            .aria_label(tr("Document Switcher"))
            .flex()
            .flex_col()
            .rounded_lg()
            .shadow_lg()
            .border_1()
            .border_color(rgb(line))
            .bg(rgb(bg))
            .text_color(rgb(ink))
            .p_2()
            .w((size.width - px(32.)).clamp(px(1.), px(520.)))
            .on_mouse_down_out(cx.listener(|p, _, _, cx| {
                p.switcher.cancel();
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .px_2()
                    .py_2()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(tr("Document Switcher")),
                    )
                    .child(
                        div()
                            .text_color(rgb(muted))
                            .child(format!("{} / {}", choice + 1, n)),
                    ),
            )
            .children(rows)
            .child(
                div()
                    .px_2()
                    .py_2()
                    .truncate()
                    .text_size(px(11.))
                    .text_color(rgb(muted))
                    .child(tr("Release Control to switch · Esc to cancel")),
            );
        Some(
            div()
                .absolute()
                .inset_0()
                .size_full()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x00000030))
                .child(card)
                .into_any_element(),
        )
    }
}

const PREVIEW_ROWS: usize = 9;
const PREVIEW_COLUMNS: usize = 90;

// Read only the loaded document or page. A single minified line may be
// megabytes long, so limit the iterator before allocating a String.
fn preview(text: &Rope, caret: usize) -> Vec<(usize, bool, String)> {
    if text.len() == 0 {
        return Vec::new();
    }
    let row = text.offset_to_point(caret).row;
    let end = (row.saturating_sub(3) + PREVIEW_ROWS).min(text.lines_len());
    (end.saturating_sub(PREVIEW_ROWS)..end)
        .map(|i| {
            let line = text.slice_line(i);
            let mut chars = line.chars();
            let mut sample: String = chars
                .by_ref()
                .take(PREVIEW_COLUMNS)
                .map(|ch| {
                    if ch.is_control() || matches!(ch, '\u{2028}' | '\u{2029}') {
                        ' '
                    } else {
                        ch
                    }
                })
                .collect();
            if chars.next().is_some() {
                sample.push('…');
            }
            (i + 1, i == row, sample)
        })
        .collect()
}

pub(super) fn peeker(
    tab: &Tab,
    path: String,
    enabled: bool,
) -> impl Fn(&mut Window, &mut App) -> AnyView + use<> {
    let source = tab.editor.downgrade();
    move |w, cx| {
        let Some(editor) = source.upgrade().filter(|_| enabled) else {
            return Tooltip::new(path.clone()).build(w, cx);
        };
        let state = editor.read(cx);
        let lines = preview(state.text(), state.cursor());
        if lines.is_empty() {
            return Tooltip::new(path.clone()).build(w, cx);
        }
        let path = path.clone();
        Tooltip::element(move |w, cx| {
            let colors = chrome::Colors::current(cx);
            div()
                .flex()
                .flex_col()
                .gap_1()
                .py_1()
                .w((chrome::viewport(w).width - px(54.)).clamp(px(1.), px(395.)))
                .child(
                    div()
                        .truncate()
                        .text_size(px(11.))
                        .text_color(rgb(colors.muted))
                        .child(path.clone()),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .font_family(chrome::typeface(Default::default(), cx))
                        .text_size(px(11.))
                        .children(lines.iter().map(|(number, active, sample)| {
                            div()
                                .flex()
                                .items_center()
                                .h(px(17.))
                                .gap_2()
                                .rounded_sm()
                                .when(*active, |s| s.bg(rgb(colors.line)))
                                .child(
                                    div()
                                        .w(px(48.))
                                        .text_right()
                                        .text_color(rgb(colors.muted))
                                        .child(number.to_string()),
                                )
                                .child(
                                    div()
                                        .min_w_0()
                                        .flex_1()
                                        .truncate()
                                        .text_color(rgb(colors.ink))
                                        .child(sample.clone()),
                                )
                        })),
                )
        })
        .build(w, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::{EntityId, PREVIEW_COLUMNS, PREVIEW_ROWS, Rope, State, preview};
    #[test]
    fn switch_choice_wraps_and_cancel_preserves_order() {
        let [a, b, c] = [1u64, 2, 3].map(EntityId::from);
        let mut s = State::default();
        s.track(a, [a, b, c].into_iter());
        s.cycle(false);
        assert_eq!(s.choice(), Some(b));
        s.cycle(true);
        assert_eq!(s.choice(), Some(a));
        s.cycle(true);
        assert_eq!(s.choice(), Some(c));
        s.cancel();
        assert_eq!(s.choice(), None);
        assert_eq!(s.recent, [a, b, c]);
        s.track(c, [a, b, c].into_iter());
        assert_eq!(s.recent, [c, a, b]);
        s.track(b, [c, b].into_iter());
        assert_eq!(s.recent, [b, c]);
        s.track(c, [c].into_iter());
        s.cycle(true);
        assert_eq!(s.choice(), None);
    }
    #[test]
    fn cancelling_visual_switch_preserves_real_visit_order() {
        let [a, b, c] = [1u64, 2, 3].map(EntityId::from);
        let mut s = State::default();
        s.track(b, [a, b, c].into_iter());
        s.use_visual_order(vec![a, b, c], 1);
        s.cycle(false);
        assert_eq!(s.choice(), Some(c));
        s.cancel();
        s.cycle(false);
        assert_eq!(s.choice(), Some(a));
        s.cancel();
        s.use_visual_order(vec![a, b, c], 1);
        s.cycle(true);
        assert_eq!(s.choice(), Some(a));
        s.track(a, [a, b, c].into_iter());
        assert_eq!(s.order(), [a, b, c]);
    }
    #[test]
    fn peek_is_caret_relative_and_bounded_for_long_utf8_lines() {
        let text = Rope::from("a\r\nb\nc\nd\ne\nf\ng\nh\ni\nj\nk\n");
        let p = preview(&text, text.len());
        assert_eq!(p.len(), PREVIEW_ROWS);
        assert_eq!(p.last(), Some(&(12, true, String::new())));
        assert!(p.iter().all(|(_, _, text)| !text.contains('\r')));
        let huge = "🦀".repeat(300_000);
        let peek = preview(&Rope::from(huge.as_str()), 0);
        assert_eq!(peek[0].2, format!("{}…", "🦀".repeat(PREVIEW_COLUMNS)));
        assert!(preview(&Rope::from(""), 0).is_empty());
    }
}
