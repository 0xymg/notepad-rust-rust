mod watch;
use super::*;
use input::{Input, InputState, RopeExt};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

#[derive(Clone)]
pub(super) struct DragTab(pub EntityId, pub String);

impl Render for DragTab {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .rounded_md()
            .px_3()
            .py_2()
            .bg(rgb(0x27272a))
            .text_color(rgb(0xfafafa))
            .text_sm()
            .shadow_md()
            .child(self.1.clone())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Reload {
    Manual,
    PreserveView,
    ScrollToEnd,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum JumpMode {
    Line,
    Offset,
    Page,
}
struct Jump {
    mode: JumpMode,
    field: Entity<InputState>,
    _subscription: Subscription,
    cancel: Arc<AtomicBool>,
    scanning: bool,
    message: String,
}
impl Drop for Jump {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub(super) struct Workspace {
    pub recent: Vec<Recent>,
    pub closed: Vec<Recent>,
    history: bool,
    jump: Option<Jump>,
}
impl Workspace {
    pub fn visible(&self) -> bool {
        self.history || self.jump.is_some()
    }
    fn remember(&mut self, entry: Recent, limit: u8) {
        self.closed.retain(|e| e.path != entry.path);
        self.recent.retain(|e| e.path != entry.path);
        self.recent.insert(0, entry);
        self.recent.truncate(usize::from(limit));
    }
}

impl Tab {
    pub fn encoding(&self) -> &str {
        self.output_encoding
            .as_deref()
            .unwrap_or_else(|| self.file.as_ref().map_or("UTF-8", Source::encoding))
    }
}

// Rotate only the affected range. The active document stays selected even
// when another tab crosses its position.
fn move_tab<T>(tabs: &mut [T], active: usize, from: usize, to: usize) -> usize {
    if from == to || from >= tabs.len() || to >= tabs.len() {
        return active;
    }
    if from < to {
        tabs[from..=to].rotate_left(1);
    } else {
        tabs[to..=from].rotate_right(1);
    }
    if active == from {
        to
    } else if from < active && active <= to {
        active - 1
    } else if to <= active && active < from {
        active + 1
    } else {
        active
    }
}

impl Pad {
    pub(super) fn set_encoding(&mut self, encoding: &str, cx: &mut Context<Self>) {
        let tab = &mut self.tabs[self.active];
        if tab.read_only
            || tab.file.as_ref().and_then(Source::page).is_some()
            || tab.saving
            || tab.reading
        {
            self.status = "Use an editable document after file operations finish".into();
        } else if tab.encoding() != encoding {
            self.frame.dirty = true;
            tab.output_encoding = Some(encoding.to_owned());
            tab.revision += 1;
            self.status = format!("Save to write {encoding}");
            self.schedule(cx);
        }
        cx.notify();
    }

    pub(super) fn toggle_pin(&mut self, cx: &mut Context<Self>) {
        let from = self.active;
        let boundary = self.tabs.partition_point(|t| t.pinned);
        let pinned = !self.tabs[from].pinned;
        let to = if pinned { boundary } else { boundary - 1 };
        self.tabs[from].pinned = pinned;
        self.active = move_tab(&mut self.tabs, from, from, to);
        self.frame.dirty = true;
        self.reveal_current_tab();
        self.schedule(cx);
        cx.notify();
    }

    pub(super) fn reorder(&mut self, id: EntityId, to: usize, cx: &mut Context<Self>) {
        let Some(from) = self.tabs.iter().position(|t| t.editor.entity_id() == id) else {
            return;
        };
        let boundary = self.tabs.partition_point(|t| t.pinned);
        let to = if self.tabs[from].pinned {
            to.min(boundary - 1)
        } else {
            to.max(boundary)
        };
        if from == to || to >= self.tabs.len() {
            return;
        }
        self.active = move_tab(&mut self.tabs, self.active, from, to);
        self.frame.dirty = true;
        self.reveal_current_tab();
        self.schedule(cx);
        cx.notify();
    }

    pub(super) fn remember_directory(&mut self, path: &std::path::Path, cx: &mut Context<Self>) {
        if self.settings.extra.directory == rspad::recovery::preferences::desktop::Directory::Last
            && self.settings.extra.last.as_deref() != path.parent()
        {
            self.change_desktop(cx, |opts| opts.remember_directory(path));
        }
    }

    pub(super) fn remember(&mut self, entry: Recent, cx: &mut Context<Self>) {
        self.remember_directory(&entry.path, cx);
        self.workspace
            .remember(entry, self.settings.prefs.recent_limit);
        self.schedule(cx);
    }
    pub(super) fn dismiss_tools(&mut self) {
        self.tool = None;
        self.shortcuts.cancel();
        self.manager = None;
        self.column = None;
        self.settings.visible = false;
        self.picker = None;
        self.designer = None;
        self.workspace.jump = None;
        self.workspace.history = false;
    }
    pub(super) fn close_tools(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.dismiss_tools();
        if let Some(tab) = self.tabs.get(self.active) {
            tab.editor.focus_handle(cx).focus(w, cx);
        } else {
            self.welcome_focus.focus(w, cx);
        }
        cx.notify();
    }
    pub(super) fn recent_panel(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.workspace.history {
            return self.close_tools(w, cx);
        }
        self.close_search(cx);
        self.library.close();
        self.close_tools(w, cx);
        self.workspace.history = true;
        cx.notify();
    }
    pub(super) fn reopen(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(item) = self.workspace.closed.pop() {
            self.close_tools(w, cx);
            self.load_file(item.path, item.hint, None, w, cx);
        } else {
            self.status = "No closed files to reopen".into();
            cx.notify();
        }
    }

    pub(super) fn go_page(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.go_line(w, cx);
        if let Some(jump) = &mut self.workspace.jump {
            jump.mode = JumpMode::Page;
        }
    }
    pub(super) fn go_line(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.pause_monitor(cx);
        self.close_search(cx);
        self.library.close();
        self.dismiss_tools();
        let field = cx.new(|cx| {
            InputState::new(w, cx).placeholder(i18n::labels(self.settings.prefs.turkish)("Number"))
        });
        let sub = cx.subscribe_in(&field, w, |pad, _, event: &InputEvent, w, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                pad.jump_to_line(w, cx);
            }
        });
        field.focus_handle(cx).focus(w, cx);
        self.workspace.jump = Some(Jump {
            mode: JumpMode::Line,
            field,
            _subscription: sub,
            cancel: Arc::default(),
            scanning: false,
            message: String::new(),
        });
        cx.notify();
    }
    fn jump_to_line(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(jump) = &mut self.workspace.jump else {
            return;
        };
        if jump.scanning {
            return;
        }
        let tab = &self.tabs[self.active];
        if tab.dirty()
            && jump.mode != JumpMode::Page
            && tab.file.as_ref().is_some_and(Source::editing_window)
        {
            jump.message = "Save before jumping to a disk position".into();
            cx.notify();
            return;
        }
        if let Some(page) = tab.file.as_ref().and_then(Source::page)
            && jump.mode != JumpMode::Line
        {
            let value = jump.field.read(cx).value().trim().parse::<u64>().ok();
            let direction = match (jump.mode, value) {
                (JumpMode::Page, Some(n)) if n > 0 && n <= page.count => Direction::Page(n - 1),
                (JumpMode::Offset, Some(n)) if n <= page.size => Direction::Offset(n),
                _ => {
                    jump.message = if jump.mode == JumpMode::Page {
                        format!("Enter a page from 1 to {}", page.count)
                    } else {
                        format!("Enter a byte offset from 0 to {}", page.size)
                    };
                    cx.notify();
                    return;
                }
            };
            if tab.reading {
                jump.message = "Wait for the current page".into();
                cx.notify();
                return;
            }
            self.close_tools(w, cx);
            self.navigate(direction, w, cx);
            return;
        }
        if jump.mode == JumpMode::Offset {
            let text = tab.editor.read(cx).text();
            let offset = jump.field.read(cx).value().trim().parse::<usize>().ok();
            let Some(pos) = offset.filter(|&n| {
                n <= text.len()
                    && text.is_char_boundary(n)
                    && !(n > 0
                        && n < text.len()
                        && text.char_at(n) == Some('\n')
                        && text.char_at(n - 1) == Some('\r'))
            }) else {
                jump.message = "Enter a valid UTF-8 byte offset outside a CRLF pair".into();
                cx.notify();
                return;
            };
            tab.editor
                .update(cx, |state, cx| state.set_selected_range(pos..pos, cx));
            self.close_tools(w, cx);
            self.schedule(cx);
            return;
        }
        let Some(line) = jump
            .field
            .read(cx)
            .value()
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|n| *n > 0)
        else {
            jump.message = "Enter a positive line number".into();
            cx.notify();
            return;
        };
        let tab = &self.tabs[self.active];
        if tab.reading {
            jump.message = "Wait for the current page".into();
            cx.notify();
            return;
        }
        if let Some(source) = tab.file.clone().filter(|s| s.page().is_some()) {
            jump.message = format!("Looking for line {line}…");
            jump.scanning = true;
            cx.notify();
            let cancel = jump.cancel.clone();
            let job = cx.background_spawn(async move {
                source.line_hit(line, || cancel.load(Ordering::Relaxed))
            });
            let field = jump.field.clone();
            cx.spawn_in(w, async move |view, cx| {
                let result = job.await;
                let _ = view.update_in(cx, |pad, w, cx| {
                    let Some(jump) = pad.workspace.jump.as_mut().filter(|j| j.field == field)
                    else {
                        return;
                    };
                    jump.scanning = false;
                    match result {
                        Ok(hit) => {
                            pad.close_tools(w, cx);
                            pad.load_page(None, Some(hit), w, cx);
                        }
                        Err(e) => {
                            jump.message = e;
                            cx.notify();
                        }
                    }
                });
            })
            .detach();
        } else {
            let count = tab.editor.read(cx).text().lines_len();
            if line > count {
                jump.message = format!("Enter a line from 1 to {count}");
                cx.notify();
                return;
            }
            tab.editor.update(cx, |s, cx| {
                s.set_cursor_position(input::Position::new((line - 1) as u32, 0), w, cx)
            });
            self.close_tools(w, cx);
            self.schedule(cx);
        }
    }

    pub(super) fn reload(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.reload_as(None, w, cx);
    }

    pub(super) fn reload_as(
        &mut self,
        encoding: Option<Encoding>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let t = &self.tabs[self.active];
        let Some(file) = t.file.clone() else {
            self.status = "Save this tab first".into();
            cx.notify();
            return;
        };
        if t.saving || t.reading {
            return;
        }
        if t.dirty() {
            self.status = "Save a copy or discard your edits before reloading".into();
            cx.notify();
            return;
        }
        self.pause_monitor(cx);
        self.dismiss_tools();
        self.stop_recording();
        let tab = &mut self.tabs[self.active];
        let editor = tab.editor.clone();
        let revision = tab.revision;
        tab.reading = true;
        cx.notify();
        let hint = encoding
            .map(Encoding::label)
            .unwrap_or_else(|| file.legacy_hint());
        let task = cx.background_spawn(async move { file.reload(hint) });
        cx.spawn_in(w, async move |view, cx| {
            let result = task.await;
            let _ = view.update_in(cx, |p, w, cx| {
                let Some(i) = p.tabs.iter().position(|t| t.editor == editor) else {
                    return;
                };
                let tab = &mut p.tabs[i];
                tab.reading = false;
                cx.notify();
                if tab.revision != revision || tab.saving || i != p.active || p.panes.comparing() {
                    if i == p.active {
                        p.status = "Reload cancelled because the tab changed".into();
                    }
                    return;
                }
                match result {
                    Ok((source, text)) => {
                        p.panes.end_clone_for(editor.entity_id());
                        let recent = Recent::from(&source);
                        p.apply_reload(i, source, text, Reload::Manual, w, cx);
                        p.status = format!("Reloaded as {}", p.tabs[i].encoding());
                        p.remember(recent, cx);
                    }
                    Err(e) => p.status = e,
                }
            });
        })
        .detach();
    }

    fn apply_reload(
        &mut self,
        i: usize,
        source: Source,
        text: String,
        mode: Reload,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tab = &mut self.tabs[i];
        let paged = source.page().is_some();
        let was_paged = tab.file.as_ref().and_then(Source::page).is_some();
        let (marks, wrap) = tab
            .monitor
            .take()
            .map(|m| m.previous())
            .unwrap_or_else(|| (tab.marked_rows(cx), tab.wrap));
        self.frame.dirty = true;
        let (text, classic) = endings::for_editor(text, paged);
        tab.classic_mac = classic;
        tab.wrap = wrap && !paged;
        tab.selection_anchor = None;
        tab.occurrence_session = None;
        tab.highlights.clear_for_buffer_replacement(cx);
        tab.editor.update(cx, |state, cx| {
            let cursor = state.cursor_position();
            let scroll = state.scroll_offset();
            let y = state.scroll_y_f64();
            state.nrr_set_classic_mac(classic, cx);
            state.set_value(text, w, cx);
            state.nrr_line_base(0, cx);
            state.set_readonly(paged || tab.read_only, cx);
            state.nrr_set_crlf(false);
            state.set_scroll_beyond_last_line(
                (!self.settings.prefs.scroll_beyond).then_some(0),
                w,
                cx,
            );
            state.set_soft_wrap(tab.wrap, w, cx);
            let row = cursor
                .line
                .min(state.text().lines_len().saturating_sub(1) as u32);
            let position = input::Position::new(row, cursor.character);
            // set_cursor_position focuses the editor. Automatic refreshes must
            // leave focus and the active tab alone, including during search.
            match mode {
                Reload::ScrollToEnd => {
                    let end = state.text().len();
                    state.set_selected_range(end..end, cx);
                    state.set_scroll_y_f64(-f64::from(i32::MAX), cx);
                }
                Reload::PreserveView => {
                    if was_paged == paged {
                        let offset = state.text().position_to_offset(&position);
                        state.set_selected_range(offset..offset, cx);
                        state.set_scroll_offset(scroll, cx);
                        state.set_scroll_y_f64(y, cx);
                    }
                }
                Reload::Manual => state.set_cursor_position(
                    if paged {
                        input::Position::new(0, 0)
                    } else {
                        position
                    },
                    w,
                    cx,
                ),
            }
        });
        tab.set_marks(if paged { &[] } else { &marks }, cx);
        *tab.history.borrow_mut() = Default::default();
        tab.output_encoding = None;
        tab.file = Some(source);
        tab.refresh_language(&self.definitions, self.settings.prefs, true, cx);
        tab.external = None;
        tab.revision += 1;
        tab.saved = tab.revision;
    }

    pub(super) fn external_banner(
        &self,
        soft: u32,
        line: u32,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let tab = &self.tabs[self.active];
        let tr = i18n::labels(self.settings.prefs.turkish);
        let warning = tr(tab.external?);
        let editable = tab.file.as_ref().and_then(Source::page).is_none();
        let mut bar = div()
            .flex()
            .items_center()
            .gap_3()
            .bg(rgb(soft))
            .border_b_1()
            .border_color(rgb(line))
            .px_3()
            .py_2()
            .child(div().flex_1().truncate().child(if tab.dirty() {
                format!("{warning} · {}", tr("Your edits are still here"))
            } else {
                warning.to_owned()
            }));
        if !tab.dirty() {
            bar = bar.child(
                div()
                    .id("reload")
                    .cursor_pointer()
                    .hover(|s| s.underline())
                    .child(tr("Reload"))
                    .on_click(cx.listener(|p, _, w, cx| p.reload(w, cx))),
            );
        }
        if editable {
            bar = bar.child(
                div()
                    .id("save-copy")
                    .cursor_pointer()
                    .hover(|s| s.underline())
                    .child(tr("Save As…"))
                    .on_click(cx.listener(|p, _, w, cx| p.save(SaveMode::As, w, cx))),
            );
        }
        Some(bar)
    }

    pub(super) fn workspace_panel(
        &self,
        soft: u32,
        line: u32,
        ink: u32,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.workspace.visible() {
            return None;
        }
        let tr = i18n::labels(self.settings.prefs.turkish);
        let button = |title: &'static str| {
            div()
                .id(title)
                .role(Role::Button)
                .aria_label(tr(title))
                .border_1()
                .border_color(rgb(line))
                .text_center()
                .px_2()
                .py_1()
                .cursor_pointer()
                .rounded_md()
                .hover(move |s| s.bg(rgb(line)))
                .child(tr(title))
        };
        let mut row = div().flex().items_center().gap_2();
        let mut panel = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .bg(rgb(soft))
            .border_b_1()
            .border_color(rgb(line))
            .p_2()
            .gap_1();
        if let Some(jump) = &self.workspace.jump {
            let t = &self.tabs[self.active];
            let state = t.editor.read(cx);
            let page = t.file.as_ref().and_then(Source::page);
            let (here, limit) = match (jump.mode, page) {
                (JumpMode::Page, Some(p)) => ((p.index + 1).to_string(), p.count.to_string()),
                (JumpMode::Offset, Some(p)) => (
                    page_status::disk_position(state.text(), state.cursor(), t.encoding(), p.start)
                        .to_string(),
                    p.size.to_string(),
                ),
                (JumpMode::Offset, None) => {
                    (state.cursor().to_string(), state.text().len().to_string())
                }
                (_, Some(_)) => (
                    tr("Paged file").to_owned(),
                    tr("Scanned on demand").to_owned(),
                ),
                (_, None) => (
                    (state.cursor_position().line + 1).to_string(),
                    state.text().lines_len().to_string(),
                ),
            };
            let choice = |label: &'static str, value: JumpMode| {
                div()
                    .id(label)
                    .role(Role::Button)
                    .aria_label(tr(label))
                    .aria_selected(value == jump.mode)
                    .flex_1()
                    .min_w_0()
                    .cursor_pointer()
                    .child(format!(
                        "{}  {}",
                        if jump.mode == value { "◉" } else { "○" },
                        tr(label)
                    ))
                    .on_click(cx.listener(move |p, _, w, cx| {
                        if let Some(j) = &mut p.workspace.jump {
                            if j.scanning {
                                return;
                            }
                            j.mode = value;
                            j.message.clear();
                            j.field.update(cx, |s, cx| {
                                s.focus(w, cx);
                                s.select_all(w, cx);
                            });
                            cx.notify();
                        }
                    }))
            };
            let label = |s: &'static str| {
                div()
                    .w(px(128.))
                    .flex_shrink_0()
                    .whitespace_normal()
                    .child(tr(s))
            };
            let row = || div().flex().items_center().min_h(px(29.)).gap_2();
            let body =
                div()
                    .flex()
                    .flex_col()
                    .p_3()
                    .gap_1()
                    .child(
                        row()
                            .child(choice("Line", JumpMode::Line))
                            .child(choice("Offset", JumpMode::Offset))
                            .when(page.is_some(), |s| s.child(choice("Page", JumpMode::Page))),
                    )
                    .child(row().child(label("You are here:")).child(here))
                    .child(
                        row()
                            .child(label("You want to go to:"))
                            .child(div().flex_1().min_w_0().child(
                                Input::new(&jump.field).aria_label(tr(match jump.mode {
                                    JumpMode::Line => "Line number",
                                    JumpMode::Offset => "Byte offset",
                                    JumpMode::Page => "Page number",
                                })),
                            ))
                            .child(
                                button("Go")
                                    .w(px(114.))
                                    .flex_shrink_0()
                                    .bg(rgb(ink))
                                    .text_color(rgb(soft))
                                    .hover(move |s| s.bg(rgb(ink)).opacity(0.85))
                                    .on_click(cx.listener(|p, _, w, cx| p.jump_to_line(w, cx))),
                            ),
                    )
                    .child(
                        row()
                            .child(label("You can’t go further than:"))
                            .child(div().flex_1().truncate().child(limit))
                            .child(
                                button("I'm going nowhere")
                                    .w(px(114.))
                                    .flex_shrink_0()
                                    .on_click(cx.listener(|p, _, w, cx| p.close_tools(w, cx))),
                            ),
                    )
                    .when(!jump.message.is_empty(), |s| {
                        s.child(i18n::message(&jump.message, self.settings.prefs.turkish))
                    });
            return Some(self.tool_card("Go To…", 495., body, cx));
        } else {
            row = row
                .child(
                    div()
                        .flex_1()
                        .child(tr(if self.workspace.recent.is_empty() {
                            "No recent files"
                        } else {
                            "Recent files"
                        })),
                )
                .child(button("Clear history").on_click(cx.listener(|p, _, _, cx| {
                    p.workspace.recent.clear();
                    p.workspace.closed.clear();
                    p.write_later(true, cx);
                    cx.notify();
                })));
        }
        panel = panel.child(
            row.child(button("Close").on_click(cx.listener(|p, _, w, cx| p.close_tools(w, cx)))),
        );
        if self.workspace.history {
            panel = panel.child(
                div()
                    .id("recent-list")
                    .max_h(px(210.))
                    .overflow_y_scroll()
                    .children(self.workspace.recent.iter().enumerate().map(|(i, item)| {
                        let entry = item.clone();
                        div()
                            .id(("recent", i))
                            .flex()
                            .items_center()
                            .gap_3()
                            .cursor_pointer()
                            .rounded_md()
                            .px_2()
                            .py_1()
                            .hover(move |s| s.bg(rgb(line)))
                            .child(
                                div()
                                    .when(!self.settings.prefs.recent_name_only, |d| {
                                        d.max_w(px(280.))
                                    })
                                    .truncate()
                                    .child(
                                        item.path
                                            .file_name()
                                            .unwrap_or_default()
                                            .to_string_lossy()
                                            .into_owned(),
                                    ),
                            )
                            .when(!self.settings.prefs.recent_name_only, |d| {
                                d.child(
                                    div()
                                        .flex_1()
                                        .truncate()
                                        .opacity(0.67)
                                        .child(item.path.display().to_string()),
                                )
                            })
                            .on_click(cx.listener(move |p, _, w, cx| {
                                p.close_tools(w, cx);
                                p.load_file(entry.path.clone(), entry.hint.clone(), None, w, cx);
                            }))
                    })),
            );
        }
        Some(self.tool_card("Recent Files", 640., panel, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::{Recent, Workspace};
    #[test]
    fn every_drag_preserves_the_active_document() {
        for from in 0..5 {
            for to in 0..5 {
                for active in 0..5 {
                    let mut tabs = [0, 1, 2, 3, 4];
                    let next = super::move_tab(&mut tabs, active, from, to);
                    assert_eq!(tabs[next], active);
                    assert_eq!(tabs[to], from);
                    let mut rest = tabs.into_iter().filter(|id| *id != from);
                    assert!(rest.by_ref().eq((0..5).filter(|id| *id != from)));
                }
            }
        }
    }

    #[test]
    fn history_is_bounded_and_unique() {
        let mut ws = Workspace::default();
        for n in 0..30 {
            ws.remember(
                Recent {
                    path: format!("/{n}").into(),
                    hint: String::new(),
                },
                20,
            );
        }
        let entry = ws.recent[8].clone();
        ws.closed.push(entry.clone());
        ws.remember(entry.clone(), 20);
        assert_eq!(ws.recent.len(), 20);
        assert_eq!(ws.recent[0], entry);
        assert!(ws.closed.is_empty());
        ws.remember(entry, 0);
        assert!(ws.recent.is_empty());
    }
}
