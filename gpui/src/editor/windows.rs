use super::*;
use gpui_kit::component::tooltip::Tooltip;
use std::cmp::Ordering;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Column {
    Name,
    Path,
    Type,
    Size,
    Modified,
}
use Column::*;

const COLUMNS: [(Column, &str, f32); 5] = [
    (Name, "Name", 185.),
    (Path, "Path", 215.),
    (Type, "Type", 105.),
    (Size, "Size", 90.),
    (Modified, "Modified (UTC)", 155.),
];

#[derive(Action, Clone, Copy, Debug, PartialEq)]
#[action(namespace=rspad, no_json)]
pub(super) struct Sort(pub Column, pub bool);

#[derive(Action, Clone, Debug, PartialEq)]
#[action(namespace=rspad, no_json)]
pub(super) struct Activate(pub EntityId);

#[derive(Action, Clone, Copy, Debug, PartialEq)]
#[action(namespace=rspad, no_json)]
pub(super) enum CloseGroup {
    All,
    Others,
    Unpinned,
    Left,
    Right,
    Unchanged,
}

impl CloseGroup {
    fn includes(self, index: usize, active: usize, pinned: bool, dirty: bool) -> bool {
        match self {
            Self::All => true,
            Self::Others => index != active,
            Self::Unpinned => !pinned,
            Self::Left => index < active,
            Self::Right => index > active,
            Self::Unchanged => !dirty,
        }
    }
}

pub(super) fn close_menu() -> MenuItem {
    use CloseGroup::*;
    MenuItem::submenu(Menu::new("Close Multiple Documents").items([
        MenuItem::action("Close All but Active Document", Others),
        MenuItem::action("Close All but Pinned Documents", Unpinned),
        MenuItem::action("Close All to the Left", Left),
        MenuItem::action("Close All to the Right", Right),
        MenuItem::action("Close All Unchanged", Unchanged),
    ]))
}

#[derive(Default)]
pub(super) struct Manager {
    selected: Vec<EntityId>,
    anchor: Option<EntityId>,
    cursor: Option<EntityId>,
    scroll: ScrollHandle,
    sort: Option<Sort>,
}

impl Manager {
    fn choose(&mut self, id: EntityId, order: &[EntityId], toggle: bool, range: bool) {
        self.cursor = Some(id);
        if range
            && let Some(anchor) = self.anchor
            && let Some(a) = order.iter().position(|&i| i == anchor)
            && let Some(b) = order.iter().position(|&i| i == id)
        {
            self.selected = order[a.min(b)..=a.max(b)].to_vec();
            return;
        }
        self.anchor = Some(id);
        if !toggle {
            self.selected.clear();
        }
        if let Some(i) = self.selected.iter().position(|&i| i == id) {
            self.selected.remove(i);
        } else {
            self.selected.push(id);
        }
    }
}

// A continuation belongs to one operation. Cancellation and errors drop it.
// Keep document identities and revisions across prompts, never tab indices.
#[derive(Default)]
pub(super) struct Batch {
    pending: std::collections::VecDeque<(EntityId, u64)>,
    pub close: bool,
    all: bool,
    restore: Option<EntityId>,
}

impl Batch {
    fn save_all(tabs: impl Iterator<Item = (EntityId, u64, bool, bool)>) -> Self {
        Self {
            pending: tabs
                .filter_map(|(id, revision, dirty, paged)| {
                    (dirty && !paged).then_some((id, revision))
                })
                .collect(),
            all: true,
            close: false,
            restore: None,
        }
    }

    pub fn closing() -> Self {
        Self {
            close: true,
            ..Default::default()
        }
    }
}

struct Row {
    index: usize,
    pinned: bool,
    name: String,
    path: String,
    kind: String,
    size: u64,
    modified: Option<(i64, u32)>,
}

fn compare(a: &Row, b: &Row, sort: Sort) -> Ordering {
    // Pin groups always precede regular tabs, including in descending order.
    if a.pinned != b.pinned {
        return b.pinned.cmp(&a.pinned);
    }
    let order = match sort.0 {
        Name => a.name.cmp(&b.name),
        Path => a.path.cmp(&b.path),
        Type => a.kind.cmp(&b.kind),
        Size => a.size.cmp(&b.size),
        Modified => a.modified.cmp(&b.modified),
    };
    if sort.1 { order.reverse() } else { order }
}

fn display_time(time: Option<(i64, u32)>) -> String {
    time.and_then(|(secs, _)| jiff::Timestamp::from_second(secs).ok())
        .map(|t| t.strftime("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|| "—".into())
}

pub(super) fn menu(tabs: &[Tab], active: usize) -> Menu {
    let sorts = [
        (Name, "Name A to Z", "Name Z to A"),
        (Path, "Path A to Z", "Path Z to A"),
        (Type, "Type A to Z", "Type Z to A"),
        (
            Size,
            "Content Length Ascending",
            "Content Length Descending",
        ),
        (
            Modified,
            "Modified Time Ascending",
            "Modified Time Descending",
        ),
    ];
    let mut items = vec![
        MenuItem::action("Move Tab to New Window", MoveNewWindow),
        MenuItem::action("Move Tab to Other Window…", MoveOtherWindow),
        MenuItem::separator(),
        MenuItem::submenu(Menu::new("Sort By").items(sorts.into_iter().flat_map(
            |(column, asc, desc)| {
                [
                    MenuItem::action(asc, Sort(column, false)),
                    MenuItem::action(desc, Sort(column, true)),
                ]
            },
        ))),
        MenuItem::action("Windows…", ShowWindows),
        MenuItem::Separator,
        MenuItem::action("First Tab", FirstTab),
        MenuItem::action("Last Tab", LastTab),
        MenuItem::action("Previous Tab", PreviousTab),
        MenuItem::action("Next Tab", NextTab),
        MenuItem::action("Move Tab Backward", MoveTabLeft),
        MenuItem::action("Move Tab Forward", MoveTabRight),
        MenuItem::Separator,
    ];
    items.extend(tabs.iter().enumerate().map(|(i, tab)| {
        MenuItem::action(
            format!("{}  {}", i + 1, tab.title),
            Activate(tab.editor.entity_id()),
        )
        .checked(i == active)
    }));
    Menu::new("Window").items(items)
}

impl Pad {
    fn window_rows(&self, sort: Option<Sort>, cx: &App) -> Vec<Row> {
        let mut rows: Vec<_> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(index, t)| {
                let state = t.editor.read(cx);
                let page = t.file.as_ref().and_then(Source::page);
                Row {
                    index,
                    pinned: t.pinned,
                    name: t.title.to_lowercase(),
                    path: t
                        .file
                        .as_ref()
                        .and_then(|f| f.path().parent())
                        .map(|p| p.display().to_string())
                        .unwrap_or_default(),
                    kind: syntax::label(&state.language_name(), self.settings.prefs.turkish)
                        .to_string(),
                    size: page.map_or_else(|| state.text().len() as u64, |p| p.size),
                    modified: t.file.as_ref().and_then(Source::modified_time),
                }
            })
            .collect();
        if let Some(sort) = sort {
            rows.sort_by(|a, b| compare(a, b, sort));
        }
        rows
    }

    pub(super) fn sort_tabs(&mut self, sort: Sort, cx: &mut Context<Self>) {
        let rows = self.window_rows(Some(sort), cx);
        let mut old: Vec<_> = std::mem::take(&mut self.tabs)
            .into_iter()
            .map(Some)
            .collect();
        let active = self.active;
        for row in rows {
            if row.index == active {
                self.active = self.tabs.len();
            }
            self.tabs.push(old[row.index].take().unwrap());
        }
        self.frame.dirty = true;
        self.reveal_current_tab();
        self.schedule(cx);
        cx.notify();
    }

    pub(super) fn show_windows(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.manager.is_some() {
            return self.close_tools(w, cx);
        }
        self.begin_dialog(w, cx);
        let id = self.tabs[self.active].editor.entity_id();
        let mut manager = Manager::default();
        manager.choose(id, &[], false, false);
        manager.scroll.scroll_to_item(self.active + 1);
        self.manager = Some(manager);
    }

    pub(super) fn manager_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = &self.manager else { return };
        let key = e.keystroke.key.as_str();
        let mods = &e.keystroke.modifiers;
        if key == "enter" && m.selected.len() == 1 {
            self.activate(m.selected[0], w, cx);
        } else if matches!(key, "up" | "down" | "home" | "end")
            || (mods.secondary(cx) && key == "a")
        {
            let order: Vec<_> = self
                .window_rows(m.sort, cx)
                .iter()
                .map(|r| self.tabs[r.index].editor.entity_id())
                .collect();
            let m = self.manager.as_mut().unwrap();
            let last = order.len() - 1;
            let index = order
                .iter()
                .position(|&id| Some(id) == m.cursor)
                .unwrap_or(0);
            if key == "a" {
                m.selected = order;
            } else {
                let next = match key {
                    "home" => 0,
                    "end" => last,
                    "up" => index.saturating_sub(1),
                    _ => (index + 1).min(last),
                };
                m.choose(order[next], &order, false, mods.shift);
                m.scroll.scroll_to_item(next + 1);
            }
            cx.notify();
        } else {
            return;
        }
        w.prevent_default();
        cx.stop_propagation();
    }

    pub(super) fn activate(&mut self, id: EntityId, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(i) = self
            .tabs
            .iter()
            .position(|tab| tab.editor.entity_id() == id)
        {
            self.select(i, w, cx);
        }
    }

    fn process_selected(&mut self, close: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(manager) = &self.manager else { return };
        let pending = self
            .window_rows(manager.sort, cx)
            .into_iter()
            .filter_map(|row| {
                let t = &self.tabs[row.index];
                let id = t.editor.entity_id();
                (manager.selected.contains(&id)
                    && (close || (!t.read_only && (t.dirty() || t.file.is_none()))))
                .then_some((id, t.revision))
            })
            .collect();
        self.close_tools(w, cx);
        self.run_batch(
            Batch {
                pending,
                close,
                all: false,
                restore: None,
            },
            w,
            cx,
        );
    }

    pub(super) fn close_group(
        &mut self,
        group: CloseGroup,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.loading() || self.busy() || self.replacing(cx) || self.panes.comparing() {
            self.status = "Finish file operations and close Compare first".into();
            cx.notify();
            return;
        }
        let mut batch = Batch::closing();
        for (index, tab) in self.tabs.iter().enumerate() {
            let id = tab.editor.entity_id();
            if group.includes(index, self.active, tab.pinned, tab.dirty()) {
                batch.pending.push_back((id, tab.revision));
            } else if index == self.active {
                batch.restore = Some(id);
            }
        }
        if batch.pending.is_empty() {
            self.status = "No matching tabs to close".into();
            cx.notify();
            return;
        }
        self.close_tools(w, cx);
        self.run_batch(batch, w, cx);
    }

    pub(super) fn save_all(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.loading() || self.replacing(cx) || self.tabs.iter().any(|t| t.saving || t.reading) {
            self.status = "Wait for file operations to finish".into();
            cx.notify();
            return;
        }
        let batch = Batch::save_all(self.tabs.iter().map(|t| {
            (
                t.editor.entity_id(),
                t.revision,
                t.dirty(),
                t.read_only || t.file.as_ref().is_some_and(Source::read_only_page),
            )
        }));
        if batch.pending.is_empty() {
            self.status = "No changes to save".into();
            cx.notify();
            return;
        }
        if self.settings.prefs.confirm_save_all {
            let tr = i18n::labels(self.settings.prefs.turkish);
            let answer = w.prompt(
                PromptLevel::Info,
                tr("Save all modified documents?"),
                Some(&format!("{} {}", batch.pending.len(), tr("documents"))),
                &[tr("Save All"), tr("Cancel")],
                cx,
            );
            cx.spawn_in(w, async move |view, cx| {
                if matches!(answer.await, Ok(0)) {
                    let _ = view.update_in(cx, |pad, w, cx| pad.run_batch(batch, w, cx));
                }
            })
            .detach();
        } else {
            self.run_batch(batch, w, cx);
        }
    }

    pub(super) fn run_batch(&mut self, mut batch: Batch, w: &mut Window, cx: &mut Context<Self>) {
        while let Some((id, revision)) = batch.pending.pop_front() {
            let Some(i) = self.tabs.iter().position(|t| t.editor.entity_id() == id) else {
                continue;
            };
            let t = &self.tabs[i];
            if t.saving || t.reading || t.revision != revision {
                self.status = format!("Stopped at {} because it changed or is busy", t.title);
                cx.notify();
                return;
            }
            if batch.close && !t.dirty() {
                self.remove(i, w, cx);
                continue;
            }
            // Save All must not replace either split pane or move focus.
            if !batch.all {
                self.select(i, w, cx);
            }
            if batch.close {
                self.close_then(batch, w, cx);
            } else {
                self.save_then(i, SaveMode::Save, Some(batch), w, cx);
            }
            return;
        }
        if let Some(id) = batch.restore
            && let Some(i) = self.tabs.iter().position(|t| t.editor.entity_id() == id)
            && i != self.active
        {
            self.select(i, w, cx);
        }
        if batch.all {
            self.status = if self.tabs.iter().any(Tab::dirty) {
                "Save All finished. New changes remain unsaved".into()
            } else {
                "All changes saved".into()
            };
            cx.notify();
        }
    }

    pub(super) fn windows_panel(
        &self,
        colors: chrome::Colors,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let manager = self.manager.as_ref()?;
        let chrome::Colors {
            bg,
            ink,
            soft,
            muted,
            line,
        } = colors;
        let tr = i18n::labels(self.settings.prefs.turkish);
        let sort = manager.sort;
        let count = manager.selected.len();
        let single = manager.selected.first().copied().filter(|_| count == 1);
        let row = || {
            div()
                .flex()
                .items_center()
                .h(px(30.))
                .flex_shrink_0()
                .w(px(750.))
        };
        let header = row()
            .bg(rgb(soft))
            .children(COLUMNS.map(|(column, label, width)| {
                let current = sort.filter(|s| s.0 == column);
                let next = Sort(column, current.is_some_and(|s| !s.1));
                div()
                    .id(label)
                    .role(Role::Button)
                    .aria_label(tr(label))
                    .cursor_pointer()
                    .px_2()
                    .w(px(width))
                    .font_weight(FontWeight::MEDIUM)
                    .child(format!(
                        "{} {}",
                        tr(label),
                        current.map_or("↕", |s| if s.1 { "↓" } else { "↑" })
                    ))
                    .on_click(cx.listener(move |p, _, _, cx| {
                        if let Some(m) = p.manager.as_mut() {
                            m.sort = Some(next);
                        }
                        cx.notify();
                    }))
            }));
        let rows = self.window_rows(sort, cx).into_iter().map(|r| {
            let t = &self.tabs[r.index];
            let id = t.editor.entity_id();
            let active = manager.selected.contains(&id);
            let fields = [
                format!("{}{}", if t.dirty() { "• " } else { "" }, t.title),
                r.path,
                r.kind,
                r.size.to_string(),
                display_time(r.modified),
            ];
            row()
                .id(("window-row", r.index))
                .role(Role::Button)
                .aria_label(t.title.clone())
                .cursor_pointer()
                .bg(rgb(if active { ink } else { bg }))
                .text_color(rgb(if active { bg } else { ink }))
                .when(!active, |s| s.hover(move |s| s.bg(rgb(soft))))
                .children(
                    fields
                        .into_iter()
                        .zip(COLUMNS)
                        .map(|(value, (_, label, width))| {
                            div()
                                .id(label)
                                .px_2()
                                .w(px(width))
                                .truncate()
                                .child(value.clone())
                                .tooltip(move |w, cx| Tooltip::new(value.clone()).build(w, cx))
                        }),
                )
                .on_click(cx.listener(move |p, ev: &ClickEvent, w, cx| {
                    if ev.click_count() >= 2 {
                        p.activate(id, w, cx);
                    } else {
                        let mods = ev.modifiers();
                        let order = if mods.shift {
                            p.window_rows(sort, cx)
                                .into_iter()
                                .map(|r| p.tabs[r.index].editor.entity_id())
                                .collect()
                        } else {
                            Vec::new()
                        };
                        if let Some(m) = p.manager.as_mut() {
                            m.choose(id, &order, mods.platform || mods.control, mods.shift);
                            cx.notify();
                        }
                    }
                }))
        });
        let button = |label: &'static str| {
            div()
                .id(label)
                .role(Role::Button)
                .aria_label(tr(label))
                .cursor_pointer()
                .rounded_md()
                .border_1()
                .border_color(rgb(line))
                .px_3()
                .py_1()
                .hover(move |s| s.bg(rgb(line)))
                .child(tr(label))
        };
        let card = div()
            .w_full()
            .max_w(px(938.))
            .h_full()
            .max_h(px(465.))
            .min_h_0()
            .flex()
            .flex_col()
            .p_4()
            .gap_3()
            .rounded_lg()
            .bg(rgb(bg))
            .shadow_lg()
            .border_1()
            .border_color(rgb(line))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(15.))
                            .child(tr("Windows")),
                    )
                    .child(div().text_color(rgb(muted)).child(format!(
                        "{count} {} · {} {}",
                        tr("selected"),
                        self.tabs.len(),
                        tr("open")
                    ))),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .gap_3()
                    .child(
                        div()
                            .id("window-table")
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .track_scroll(&manager.scroll)
                            .flex_1()
                            .min_h_0()
                            .overflow_scroll()
                            .border_1()
                            .border_color(rgb(line))
                            .rounded_md()
                            .child(header)
                            .children(rows),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .w(px(137.))
                            .flex_shrink_0()
                            .gap_2()
                            .text_center()
                            .child(
                                button("Activate")
                                    .when(single.is_none(), |s| s.opacity(0.45))
                                    .when_some(single, |s, id| {
                                        s.on_click(
                                            cx.listener(move |p, _, w, cx| p.activate(id, w, cx)),
                                        )
                                    }),
                            )
                            .child(button("Save").when(count == 0, |s| s.opacity(0.45)).when(
                                count > 0,
                                |s| {
                                    s.on_click(
                                        cx.listener(|p, _, w, cx| p.process_selected(false, w, cx)),
                                    )
                                },
                            ))
                            .child(
                                button(if count > 1 { "Close Tabs" } else { "Close Tab" })
                                    .when(count == 0, |s| s.opacity(0.45))
                                    .when(count > 0, |s| {
                                        s.on_click(cx.listener(|p, _, w, cx| {
                                            p.process_selected(true, w, cx)
                                        }))
                                    }),
                            )
                            .child(
                                button("Sort Tabs")
                                    .when(sort.is_none(), |s| s.opacity(0.45))
                                    .on_click(cx.listener(move |p, _, _, cx| {
                                        if let Some(sort) = sort {
                                            p.sort_tabs(sort, cx);
                                        }
                                    })),
                            )
                            .child(div().flex_1())
                            .child(
                                button("OK")
                                    .on_click(cx.listener(|p, _, w, cx| p.close_tools(w, cx))),
                            ),
                    ),
            );
        Some(self.dialog(card, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::{Column::*, Row, Sort, compare, display_time};
    #[test]
    fn save_all_keeps_tab_order_and_expected_revisions() {
        let [a, b, c, d] = [1u64, 2, 3, 4].map(super::EntityId::from);
        let batch = super::Batch::save_all(
            [
                (a, 4, true, false),
                (b, 0, false, false),
                (c, 2, true, true),
                (d, 6, true, false),
            ]
            .into_iter(),
        );
        assert_eq!(batch.pending, [(a, 4), (d, 6)]);
        assert!(batch.all && !batch.close);
    }

    #[test]
    fn range_follows_display_order_and_command_toggles() {
        let [a, b, c, d] = [1u64, 2, 3, 4].map(super::EntityId::from);
        let mut m = super::Manager::default();
        m.choose(c, &[], false, false);
        m.choose(a, &[a, d, c, b], false, true);
        assert_eq!(m.selected, [a, d, c]);
        m.choose(d, &[], true, false);
        assert_eq!(m.selected, [a, c]);
        m.choose(b, &[], true, false);
        assert_eq!(m.selected, [a, c, b]);
        m.choose(a, &[], false, false);
        assert_eq!(m.selected, [a]);
        m.choose(a, &[], true, false);
        assert!(m.selected.is_empty());
    }

    #[test]
    fn close_filters_use_the_original_tab_order_and_keep_dirty_tabs_when_unchanged() {
        use super::CloseGroup::*;
        for (group, expected) in [
            (All, vec![0, 1, 2, 3]),
            (Others, vec![0, 1, 3]),
            (Unpinned, vec![1, 2, 3]),
            (Left, vec![0, 1]),
            (Right, vec![3]),
            (Unchanged, vec![0, 2]),
        ] {
            let selected: Vec<_> = (0..4)
                .filter(|&i| group.includes(i, 2, i == 0, i % 2 == 1))
                .collect();
            assert_eq!(selected, expected);
        }
    }

    #[test]
    fn stable_window_sort_in_both_directions() {
        let row = |index, size, date| Row {
            index,
            pinned: false,
            name: "same".into(),
            path: format!("/{index}"),
            kind: "Rust".into(),
            size,
            modified: date,
        };
        let mut rows = [
            row(0, 100, None),
            row(1, 9, Some((4, 1))),
            row(2, 9, Some((4, 0))),
        ];
        for (sort, expected) in [
            (Sort(Size, false), [1, 2, 0]),
            (Sort(Name, true), [1, 2, 0]),
            (Sort(Type, false), [1, 2, 0]),
            (Sort(Size, true), [0, 1, 2]),
            (Sort(Modified, false), [0, 2, 1]),
            (Sort(Path, true), [2, 1, 0]),
        ] {
            rows.sort_by(|a, b| compare(a, b, sort));
            assert_eq!(rows.each_ref().map(|r| r.index), expected);
        }
        rows[1].pinned = true;
        for column in [Name, Path, Type, Size, Modified] {
            for reverse in [false, true] {
                rows.sort_by(|a, b| compare(a, b, Sort(column, reverse)));
                assert_eq!(rows.partition_point(|r| r.pinned), 1);
                assert_eq!(rows[0].index, 1);
            }
        }
        assert_eq!(display_time(None), "—");
        assert_eq!(display_time(Some((0, 0))), "1970-01-01 00:00");
    }
}
