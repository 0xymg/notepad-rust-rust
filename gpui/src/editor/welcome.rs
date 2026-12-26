//! Home is the empty editor window, never a document in the session. A window
//! that comes up at launch gets a blank document instead.
use super::*;
use chrome::Colors;
use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, WindowExt as _, tooltip::Tooltip};

pub(super) const CRAB: &str = "NotepadRR-crab.svg";

impl Pad {
    pub(super) fn show_welcome(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.follow = None;
        self.active = 0;
        self.frame.dirty = true;
        self.status.clear();
        self.close_search(cx);
        self.results = Default::default();
        self.library.close();
        self.outline = None;
        self.map = None;
        self.dismiss_tools();
        w.set_window_edited(false);
        w.set_document_path(None);
        w.set_window_title(PRODUCT.trim());
        self.welcome_focus.focus(w, cx);
        // The window keeps the input that had the focus until it is asked for it, and with it
        // the whole text of a closed document.
        w.defer(cx, |w, cx| {
            w.has_focused_input(cx);
        });
        cx.notify();
    }

    // The window is open before its session is read. Leave it plain rather than
    // show buttons that disappear at once, and explain only a noticeable wait.
    pub(super) fn restoring(&self, colors: Colors) -> impl IntoElement + use<> {
        div()
            .flex()
            .flex_1()
            .justify_center()
            .items_center()
            .text_color(rgb(colors.muted))
            .text_size(px(13.))
            .when(self.recovery.slow(), |s| {
                s.child(i18n::labels(self.settings.prefs.turkish)(
                    "Restoring session…",
                ))
            })
    }

    pub(super) fn welcome(
        &self,
        colors: Colors,
        w: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let Colors {
            line, soft, muted, ..
        } = colors;
        let tr = i18n::labels(self.settings.prefs.turkish);
        let action = |name: &'static str, icon: IconName, shortcut: &'static str| {
            div()
                .id(name)
                .role(Role::Button)
                .aria_label(tr(name))
                .cursor_pointer()
                .flex()
                .items_center()
                .h(px(42.))
                .gap_3()
                .px_3()
                .rounded_lg()
                .bg(rgb(soft))
                .border_1()
                .border_color(rgb(line))
                .hover(move |s| s.bg(rgb(line)))
                .child(Icon::new(icon).size(px(17.)))
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .font_weight(FontWeight::MEDIUM)
                        .child(tr(name)),
                )
                .child(div().text_color(rgb(muted)).child(tr(shortcut)))
        };
        let mut content = div()
            .w_full()
            .max_w(px(400.))
            .min_w_0()
            .flex()
            .flex_col()
            .gap_2()
            .text_size(px(14.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_2()
                    .mb_4()
                    .child(img(CRAB).w(px(95.)).h(px(84.)).flex_shrink_0())
                    .child(
                        div()
                            .text_size(px(26.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(PRODUCT.trim()),
                    ),
            )
            .child(
                action("New File", IconName::FilePlus, "⌘N")
                    .on_click(cx.listener(|p, _, w, cx| p.insert(None, String::new(), w, cx))),
            )
            .child(
                action("Open File…", IconName::FolderOpen, "⌘O")
                    .on_click(cx.listener(|p, _, w, cx| p.choose("", w, cx))),
            )
            .child(
                action("Load Session…", IconName::Package, "")
                    .on_click(cx.listener(|p, _, w, cx| p.choose_session(w, cx))),
            )
            .child(
                action("Open Folder…", IconName::FolderTree, "")
                    .on_click(cx.listener(|p, _, w, cx| p.choose_folders(w, cx))),
            );
        if !self.workspace.closed.is_empty() {
            content = content.child(
                action("Reopen Closed Tab", IconName::FileCode, "⇧⌘T")
                    .on_click(cx.listener(|p, _, w, cx| p.reopen(w, cx))),
            );
        }
        if !self.workspace.recent.is_empty() {
            let recent =
                div()
                    .flex()
                    .flex_col()
                    .text_size(px(13.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .mt_4()
                            .mb_1()
                            .pl_2()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(tr("Recent Files")),
                            )
                            .child(
                                div()
                                    .id("welcome-history")
                                    .role(Role::Button)
                                    .aria_label(i18n::labels(self.settings.prefs.turkish)(
                                        "Show all recent files",
                                    ))
                                    .text_size(px(12.))
                                    .text_color(rgb(muted))
                                    .cursor_pointer()
                                    .rounded_md()
                                    .px_2()
                                    .py_1()
                                    .hover(move |s| s.bg(rgb(soft)))
                                    .child(tr("Show All  ⇧⌘O"))
                                    .on_click(cx.listener(|p, _, w, cx| p.recent_panel(w, cx))),
                            ),
                    )
                    .children(self.workspace.recent.iter().take(5).enumerate().map(
                        |(i, entry)| {
                            let entry = entry.clone();
                            let name = entry
                                .path
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .into_owned();
                            let parent = entry
                                .path
                                .parent()
                                .unwrap_or(&entry.path)
                                .display()
                                .to_string();
                            let path = entry.path.display().to_string();
                            div()
                                .id(("welcome-file", i))
                                .role(Role::Button)
                                .aria_label(name.clone())
                                .flex()
                                .items_center()
                                .gap_2()
                                .rounded_md()
                                .px_2()
                                .h(px(32.))
                                .cursor_pointer()
                                .hover(move |s| s.bg(rgb(soft)))
                                .tooltip(move |w, cx| Tooltip::new(path.clone()).build(w, cx))
                                .child(
                                    Icon::new(IconName::FileCode)
                                        .size(px(15.))
                                        .text_color(rgb(muted)),
                                )
                                .child(div().min_w_0().truncate().child(name))
                                .when(!self.settings.prefs.recent_name_only, |s| {
                                    s.child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_right()
                                            .truncate()
                                            .text_size(px(12.))
                                            .text_color(rgb(muted))
                                            .child(parent),
                                    )
                                })
                                .on_click(cx.listener(move |p, _, w, cx| {
                                    p.load_file(entry.path.clone(), entry.hint.clone(), None, w, cx)
                                }))
                        },
                    ));
            content = content.child(recent);
        }
        for message in [self.recovery.warning.as_deref(), Some(self.status.as_str())]
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty())
        {
            content = content.child(
                div()
                    .mt_2()
                    .text_center()
                    .text_color(rgb(muted))
                    .text_size(px(13.))
                    .child(i18n::message(message, self.settings.prefs.turkish)),
            );
        }
        div()
            .flex()
            .flex_1()
            .min_h_0()
            .border_t_1()
            .border_color(rgb(line))
            .children(self.folder_panel(colors, w, cx))
            .child(
                div()
                    .id("welcome-scroll")
                    .flex_1()
                    .min_w_0()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .min_h_full()
                            .flex()
                            .flex_col()
                            .justify_center()
                            .items_center()
                            .p_5()
                            .child(content),
                    ),
            )
    }
}
