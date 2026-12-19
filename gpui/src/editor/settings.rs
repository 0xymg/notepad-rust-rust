use super::*;
use gpui_kit::component::{Theme, ThemeMode};
use rspad::recovery::preferences::{Appearance, Preferences, Typeface};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Page {
    #[default]
    General,
    Toolbar,
    TabBar,
    Editing,
    DarkMode,
    Margins,
    Indentation,
    Language,
    Recent,
    Backup,
    Style,
    Shortcuts,
}
const PAGES: &[(Page, &str)] = &[
    (Page::General, "General"),
    (Page::Toolbar, "Tool Bar"),
    (Page::TabBar, "Tab Bar"),
    (Page::Editing, "Editing"),
    (Page::DarkMode, "Dark Mode"),
    (Page::Margins, "Margins / Border"),
    (Page::Language, "Language"),
    (Page::Indentation, "Indentation"),
    (Page::Recent, "Recent Files History"),
    (Page::Backup, "Backup"),
    (Page::Style, "Style Configurator"),
    (Page::Shortcuts, "Shortcut Mapper"),
];

#[derive(Default)]
pub(super) struct Settings {
    pub prefs: Preferences,
    pub visible: bool,
    pub page: Page,
    pending: Vec<Change>,
}

#[derive(Clone, Copy)]
pub(super) enum Change {
    Theme(Appearance),
    Font(Typeface),
    Zoom(i8),
    ResetSize,
    Indent(u8),
    Tabs(bool),
    Numbers(bool),
    Whitespace(bool),
    Toolbar(bool),
    Large(bool),
    Status(bool),
    HideSingle(bool),
    CloseButtons(bool),
    Completion(bool),
    Minimum(u8),
    Reset,
}

impl Change {
    fn apply(self, prefs: &mut Preferences) {
        match self {
            Self::Theme(v) => prefs.appearance = v,
            Self::Font(v) => prefs.font = v,
            Self::Zoom(step) => prefs.zoom(step),
            Self::ResetSize => prefs.size = Preferences::default().size,
            Self::Indent(v) => prefs.indent = v,
            Self::Tabs(v) => prefs.hard_tabs = v,
            Self::Numbers(v) => prefs.numbers = v,
            Self::Whitespace(v) => prefs.whitespace = v,
            Self::Toolbar(v) => prefs.toolbar = v,
            Self::Large(v) => prefs.large_icons = v,
            Self::Status(v) => prefs.status_bar = v,
            Self::HideSingle(v) => prefs.hide_single = v,
            Self::CloseButtons(v) => prefs.close_buttons = v,
            Self::Completion(v) => prefs.auto_complete = v,
            Self::Minimum(v) => prefs.completion_min = v,
            Self::Reset => *prefs = Preferences::default(),
        }
    }
}

impl Settings {
    pub fn tab_size(&self) -> TabSize {
        TabSize {
            tab_size: self.prefs.indent.into(),
            hard_tabs: self.prefs.hard_tabs,
        }
    }

    pub fn sync_theme(&self, w: &mut Window, cx: &mut App) {
        let system = matches!(
            w.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        );
        let dark = self.prefs.appearance.dark(system);
        if dark != Theme::global(cx).is_dark() {
            Theme::change(
                if dark {
                    ThemeMode::Dark
                } else {
                    ThemeMode::Light
                },
                Some(w),
                cx,
            );
        }
    }

    // Replay early input against the saved values if opening the session took a while.
    fn loaded(&mut self, mut prefs: Preferences) -> Preferences {
        for change in self.pending.drain(..) {
            change.apply(&mut prefs);
        }
        prefs
    }
}

impl Pad {
    pub(super) fn restore_settings(
        &mut self,
        result: std::io::Result<Preferences>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let prefs = result.unwrap_or_else(|_| {
            self.status = "Could not read settings · using defaults".into();
            Preferences::default()
        });
        let save = !self.settings.pending.is_empty();
        let prefs = self.settings.loaded(prefs);
        self.apply_settings(prefs, w, cx);
        if save {
            self.save_settings();
        }
    }

    fn save_settings(&mut self) {
        if let Some(store) = &self.recovery.store {
            if let Err(e) = store.save_preferences(self.settings.prefs) {
                self.status = format!("Could not save settings · {e}");
            }
        } else {
            self.status = "Settings apply to this window only".into();
        }
    }

    fn apply_settings(&mut self, prefs: Preferences, w: &mut Window, cx: &mut Context<Self>) {
        let old = std::mem::replace(&mut self.settings.prefs, prefs);
        if old.appearance != prefs.appearance {
            self.settings.sync_theme(w, cx);
        }
        if old.auto_complete != prefs.auto_complete || old.completion_min != prefs.completion_min {
            for tab in &self.tabs {
                let paged = tab.file.as_ref().and_then(Source::page).is_some();
                tab.editor.update(cx, |state, cx| {
                    state.dismiss_lsp_overlays(cx);
                    completion::configure(
                        state,
                        &state.language_name(),
                        &self.definitions,
                        prefs,
                        paged,
                    );
                });
            }
        }
        let indent_changed = old.indent != prefs.indent || old.hard_tabs != prefs.hard_tabs;
        if indent_changed || old.numbers != prefs.numbers || old.whitespace != prefs.whitespace {
            for tab in &self.tabs {
                tab.editor.update(cx, |state, cx| {
                    if indent_changed {
                        state.set_tab_size(self.settings.tab_size(), cx);
                    }
                    if old.numbers != prefs.numbers {
                        state.set_line_number(prefs.numbers, w, cx);
                    }
                    if old.whitespace != prefs.whitespace {
                        state.set_show_whitespaces(prefs.whitespace, w, cx);
                    }
                });
            }
        }
        cx.notify();
    }

    pub(super) fn change_settings(
        &mut self,
        change: Change,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut next = self.settings.prefs;
        change.apply(&mut next);
        if self.loading() {
            self.settings.pending.push(change);
        }
        if next != self.settings.prefs {
            self.apply_settings(next, w, cx);
            if !self.loading() {
                self.save_settings();
            }
        }
    }

    pub(super) fn begin_dialog(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.panes.comparing() {
            self.exit_review(w, cx);
        }
        self.library.close();
        self.find = None;
        self.dismiss_tools();
        self.dialog_focus.focus(w, cx);
        cx.notify();
    }

    pub(super) fn tool_card(
        &self,
        title: &'static str,
        width: f32,
        body: impl IntoElement,
        cx: &Context<Self>,
    ) -> AnyElement {
        let chrome::Colors { bg, soft, line, .. } = chrome::Colors::current(cx);
        let card = div()
            .w(px(width))
            .max_w_full()
            .max_h_full()
            .flex()
            .flex_col()
            .min_h_0()
            .rounded_lg()
            .shadow_lg()
            .overflow_hidden()
            .border_1()
            .border_color(rgb(line))
            .bg(rgb(bg))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .h(px(32.))
                    .flex_shrink_0()
                    .bg(rgb(soft))
                    .border_b_1()
                    .border_color(rgb(line))
                    .font_weight(FontWeight::MEDIUM)
                    .child(title)
                    .child(
                        div()
                            .id("close-tool")
                            .role(Role::Button)
                            .aria_label("Close dialog")
                            .cursor_pointer()
                            .px_1()
                            .rounded_sm()
                            .hover(move |s| s.bg(rgb(line)))
                            .text_size(px(17.))
                            .child("×")
                            .on_click(cx.listener(|p, _, w, cx| {
                                if p.library.visible() {
                                    p.toggle_library(w, cx)
                                } else {
                                    p.close_tools(w, cx)
                                }
                            })),
                    ),
            )
            .child(
                div()
                    .id("tool-body")
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(body),
            );
        self.dialog(card, cx)
    }

    pub(super) fn dialog(&self, card: impl IntoElement, cx: &Context<Self>) -> AnyElement {
        div()
            .id("editor-dialog")
            .absolute()
            .inset_0()
            .size_full()
            .occlude()
            .track_focus(&self.dialog_focus)
            .role(Role::Dialog)
            .bg(rgba(0x00000055))
            .flex()
            .items_center()
            .justify_center()
            .p_3()
            .on_key_down(cx.listener(|p, event: &KeyDownEvent, w, cx| {
                if event.keystroke.key == "escape" {
                    if p.library.visible() {
                        p.toggle_library(w, cx);
                    } else {
                        p.close_tools(w, cx);
                    }
                    cx.stop_propagation();
                } else {
                    p.manager_key(event, w, cx);
                }
            }))
            .child(card)
            .into_any_element()
    }

    pub(super) fn open_settings(&mut self, page: Page, w: &mut Window, cx: &mut Context<Self>) {
        self.begin_dialog(w, cx);
        self.settings.visible = true;
        self.settings.page = page;
    }

    pub(super) fn toggle_settings(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.settings.visible {
            self.close_tools(w, cx);
        } else {
            let page = match self.settings.page {
                Page::Shortcuts | Page::Style => Page::General,
                other => other,
            };
            self.open_settings(page, w, cx);
        }
    }

    pub(super) fn settings_panel(
        &self,
        colors: chrome::Colors,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.settings.visible {
            return None;
        }
        let chrome::Colors {
            bg,
            ink,
            line,
            soft,
            muted,
        } = colors;
        let prefs = self.settings.prefs;
        let page = self.settings.page;
        let button = |label: &'static str| {
            div()
                .id(label)
                .role(Role::Button)
                .aria_label(label)
                .cursor_pointer()
                .rounded_md()
                .px_3()
                .py_1()
                .border_1()
                .border_color(rgb(line))
                .bg(rgb(bg))
                .hover(move |s| s.bg(rgb(line)))
                .child(label)
        };
        let option = |label: &'static str, active: bool, action: Change| {
            div()
                .id(label)
                .role(Role::Button)
                .aria_label(label)
                .cursor_pointer()
                .rounded_md()
                .h(px(27.))
                .px_3()
                .flex()
                .items_center()
                .border_1()
                .border_color(rgb(if active { ink } else { line }))
                .text_color(rgb(if active { bg } else { ink }))
                .when(active, |s| s.bg(rgb(ink)))
                .when(!active, |s| s.hover(move |s| s.bg(rgb(soft))))
                .child(label)
                .on_click(cx.listener(move |p, _, w, cx| p.change_settings(action, w, cx)))
        };
        let row = || div().flex().flex_wrap().gap_1().items_center();
        let group = |title: &'static str| {
            div()
                .flex()
                .flex_col()
                .gap_2()
                .flex_shrink_0()
                .child(div().text_color(rgb(muted)).child(title))
        };
        let check = |label: &'static str, active: bool, change: Change| {
            div()
                .id(label)
                .role(Role::Button)
                .aria_label(label)
                .flex()
                .items_center()
                .gap_2()
                .cursor_pointer()
                .py_1()
                .child(
                    div()
                        .size(px(15.))
                        .rounded_sm()
                        .flex()
                        .justify_center()
                        .items_center()
                        .border_1()
                        .border_color(rgb(if active { ink } else { muted }))
                        .when(active, |s| s.bg(rgb(ink)).text_color(rgb(bg)).child("✓")),
                )
                .child(label)
                .on_click(cx.listener(move |p, _, w, cx| p.change_settings(change, w, cx)))
        };
        let fonts = || {
            group("Font").child(
                row().children(
                    [Typeface::Menlo, Typeface::Monaco, Typeface::Courier]
                        .map(|font| option(font.name(), prefs.font == font, Change::Font(font))),
                ),
            )
        };
        let size = || {
            group("Size").child(
                row()
                    .child(option("−", false, Change::Zoom(-1)))
                    .child(div().px_2().child(format!("{} px", prefs.size)))
                    .child(option("+", false, Change::Zoom(1)))
                    .child(option("Reset size", false, Change::ResetSize)),
            )
        };
        let themes = || {
            group("Appearance").child(
                row().children(
                    [
                        ("System", Appearance::System),
                        ("Light", Appearance::Light),
                        ("Dark", Appearance::Dark),
                    ]
                    .map(|(label, t)| option(label, prefs.appearance == t, Change::Theme(t))),
                ),
            )
        };
        let panel = div().flex().flex_col().gap_4();
        let panel = match page {
            Page::General => panel.child(group("Menu and status bar")
                .child(check("Show status bar",prefs.status_bar,Change::Status(!prefs.status_bar)))
                .child(check("Show toolbar",prefs.toolbar,Change::Toolbar(!prefs.toolbar))))
                .child(themes()),
            Page::Toolbar => panel.child(check("Show toolbar",prefs.toolbar,Change::Toolbar(!prefs.toolbar)))
                .child(group("Icon size").child(row()
                    .child(option("Small",!prefs.large_icons,Change::Large(false)))
                    .child(option("Large",prefs.large_icons,Change::Large(true))))),
            Page::TabBar => panel
                .child(check("Hide when only one tab is open",prefs.hide_single,Change::HideSingle(!prefs.hide_single)))
                .child(check("Show close button on each tab",prefs.close_buttons,Change::CloseButtons(!prefs.close_buttons))),
            Page::Editing => panel.child(fonts()).child(size())
                .child(check("Show spaces and tabs",prefs.whitespace,Change::Whitespace(!prefs.whitespace)))
                .child(button(if self.tabs[self.active].wrap {"Disable wrap for current tab"} else {"Enable wrap for current tab"})
                    .on_click(cx.listener(|p,_,w,cx| p.toggle_wrap(w,cx)))),
            Page::DarkMode => panel.child(themes()),
            Page::Margins => panel.child(check("Display line numbers",prefs.numbers,Change::Numbers(!prefs.numbers))),
            Page::Indentation => panel.child(group("Indent using").child(row()
                .child(option("Spaces",!prefs.hard_tabs,Change::Tabs(false)))
                .child(option("Tabs",prefs.hard_tabs,Change::Tabs(true)))))
                .child(group("Tab size").child(row().children([("2",2),("4",4),("8",8)].map(|(name,n)| option(name,prefs.indent==n,Change::Indent(n)))))),
            Page::Recent => panel.child(format!("{} recent files",self.workspace.recent.len()))
                .child(row().child(button("Recent files…").on_click(cx.listener(|p,_,w,cx| p.recent_panel(w,cx))))
                    .child(button("Clear history").on_click(cx.listener(|p,_,_,cx| {
                        p.workspace.recent.clear(); p.workspace.closed.clear(); p.write_later(true,cx); cx.notify();
                    })))),
            Page::Language => {
                let t = &self.tabs[self.active];
                let label = syntax::label(&t.editor.read(cx).language_name());
                panel.child(group("Current document").child(row().child(syntax::language_button(t,label,&self.definitions,cx))))
                    .child(check("Show suggestions while typing",prefs.auto_complete,Change::Completion(!prefs.auto_complete)))
                    .child(group("Start after this many characters").child(row().children([("1",1),("2",2),("3",3),("4",4),("5",5)].map(|(label,n)|option(label,prefs.completion_min==n,Change::Minimum(n))))))
                    .child("Use Control-Space to request suggestions at any time.")
                    .when(cfg!(feature="syntax"), |p|p.child(row().child(button("Define your language…").on_click(cx.listener(|p,_,w,cx|p.design_language(w,cx))))))
            }
            Page::Backup => panel.child(group("Session snapshot and periodic backup")
                .child(self.recovery.label().to_owned())
                .child(row().child(button("Toggle local recovery…").on_click(cx.listener(|p,_,w,cx| p.toggle_recovery(w,cx))))))
                .child("Recovery stores unsaved text locally. Turning it off removes the saved session."),
            Page::Style => panel.child(themes()).child(row().items_start()
                .child(div().min_w(px(155.)).flex_1().flex().flex_col().gap_3().border_1().rounded_md().border_color(rgb(line)).p_3()
                    .child(group("Language").child("Global Styles"))
                    .child(group("Style").child(div().px_2().py_1().bg(rgb(soft)).child("Default Style"))))
                .child(div().flex().flex_col().gap_3().flex_1().min_w(px(250.))
                    .child(fonts()).child(size())
                    .child(group("Preview").child(div().bg(rgb(soft)).rounded_md().px_3().py_2()
                        .font_family(prefs.font.name()).text_size(px(prefs.size.into())).child("let city = \"İzmir\";"))))),
            Page::Shortcuts => panel.child(self.shortcut_panel(colors,cx)),
        };
        let title = PAGES.iter().find(|(id, _)| *id == page).unwrap().1;
        if matches!(page, Page::Style | Page::Shortcuts) {
            let body = div().flex().flex_col().gap_3().p_3().child(panel).child(
                div().flex().justify_end().child(
                    button("Close").on_click(cx.listener(|p, _, w, cx| p.close_tools(w, cx))),
                ),
            );
            return Some(self.tool_card(title, 780., body, cx));
        }
        let sidebar = div()
            .id("preferences-sections")
            .w(px(160.))
            .flex_shrink_0()
            .overflow_y_scroll()
            .bg(rgb(soft))
            .border_r_1()
            .border_color(rgb(line))
            .child(
                div().flex().flex_col().p_2().gap_1().children(
                    PAGES
                        .iter()
                        .filter(|(id, _)| !matches!(id, Page::Style | Page::Shortcuts))
                        .map(|&(id, label)| {
                            div()
                                .id(label)
                                .role(Role::Button)
                                .aria_label(label)
                                .cursor_pointer()
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .when(page == id, |s| s.bg(rgb(ink)).text_color(rgb(bg)))
                                .when(page != id, |s| s.hover(move |s| s.bg(rgb(line))))
                                .child(label)
                                .on_click(cx.listener(move |p, _, _, cx| {
                                    p.settings.page = id;
                                    p.shortcuts.cancel();
                                    cx.notify();
                                }))
                        }),
                ),
            );
        let card = div()
            .w_full()
            .h_full()
            .max_w(px(874.))
            .max_h(px(440.))
            .min_h_0()
            .flex()
            .flex_col()
            .rounded_lg()
            .overflow_hidden()
            .bg(rgb(bg))
            .border_1()
            .border_color(rgb(line))
            .shadow_lg()
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(px(44.))
                    .flex_shrink_0()
                    .px_4()
                    .border_b_1()
                    .border_color(rgb(line))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(14.))
                    .child("Preferences"),
            )
            .child(
                div().flex().flex_1().min_h_0().child(sidebar).child(
                    div()
                        .id(("settings-page", page as usize))
                        .flex_1()
                        .min_w_0()
                        .overflow_y_scroll()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .p_5()
                                .gap_4()
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_size(px(15.))
                                        .child(title),
                                )
                                .child(panel),
                        ),
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_between()
                    .px_4()
                    .h(px(46.))
                    .border_t_1()
                    .border_color(rgb(line))
                    .child(div().w(px(160.)).child(option(
                        "Reset preferences",
                        false,
                        Change::Reset,
                    )))
                    .child(
                        button("Close").on_click(cx.listener(|p, _, w, cx| p.close_tools(w, cx))),
                    )
                    .child(div().w(px(60.))),
            );
        Some(self.dialog(card, cx))
    }
}
#[cfg(test)]
mod tests {
    use super::{Change, Preferences, Settings, Typeface};
    #[test]
    fn early_zoom_merges_with_disk_settings() {
        let mut settings = Settings::default();
        settings
            .pending
            .extend([Change::Zoom(1), Change::Zoom(1), Change::Numbers(false)]);
        let saved = Preferences {
            size: 15,
            font: Typeface::Courier,
            ..Default::default()
        };
        let merged = settings.loaded(saved);
        assert_eq!(merged.size, 17);
        assert_eq!(merged.font, Typeface::Courier);
        assert!(!merged.numbers);
        assert_eq!(settings.loaded(saved), saved);
    }

    #[test]
    fn size_reset_keeps_other_settings() {
        let mut prefs = Preferences::default();
        Change::Indent(8).apply(&mut prefs);
        Change::Tabs(true).apply(&mut prefs);
        Change::Zoom(4).apply(&mut prefs);
        Change::ResetSize.apply(&mut prefs);
        assert_eq!(prefs.size, Preferences::default().size);
        assert!(prefs.hard_tabs && prefs.indent == 8);
        Change::Reset.apply(&mut prefs);
        assert_eq!(prefs, Preferences::default());
    }
}
