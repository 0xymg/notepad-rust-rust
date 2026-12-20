//! Draw a single macOS title and menu row while retaining the platform window.
use super::*;
use chrome::Colors;
use gpui_kit::component::{GlobalState, Icon, menu::AppMenuBar, tooltip::Tooltip};

pub(super) struct Frame {
    menus: Entity<AppMenuBar>,
    drag: bool,
    pub dirty: bool,
}

impl Frame {
    pub fn new(window: &Window, cx: &mut App) -> Self {
        window.set_native_titlebar_visibility(false);
        Self {
            menus: AppMenuBar::new(cx),
            drag: false,
            dirty: true,
        }
    }
}

impl Pad {
    pub(super) fn update_menus(&mut self, w: &mut Window, cx: &mut App) {
        if !std::mem::take(&mut self.frame.dirty) {
            return;
        }
        let selected = self
            .tabs
            .get(self.active)
            .and_then(|t| t.manual_language.as_deref())
            .unwrap_or(languages::AUTO);
        let checks = ViewChecks {
            symbols: self.settings.prefs,
            outline: self.outline.is_some(),
            folders: self.folders.visible,
            map: self.map.is_some(),
            documents: self.documents.visible,
            clipboard: self.panels.clipboard_visible(),
            characters: self.panels.characters_visible(),
            views: self.views.options,
        };
        let turkish = self.settings.prefs.turkish;
        let menus = || {
            let menus = if self.tabs.is_empty() {
                vec![
                    file_menu(false, false),
                    Menu::new("View").items([
                        MenuItem::action("Always on Top", AlwaysOnTop).checked(checks.views.top),
                        MenuItem::action("Folder as Workspace", ToggleFolders),
                    ]),
                    tools::menu(),
                    tools::run_menu(&self.commands),
                    settings_menu(),
                    help_menu(),
                ]
            } else {
                document_menus(
                    selected,
                    &self.tabs,
                    self.active,
                    &self.definitions,
                    checks,
                    &self.commands,
                    &self.library,
                )
            };
            i18n::menus(menus, turkish)
        };
        GlobalState::global_mut(cx).set_app_menus(menus().into_iter().map(Menu::owned).collect());
        self.frame.menus.update(cx, |bar, cx| bar.reload(cx));
        let menus = menus();
        w.on_next_frame(move |w, cx| {
            if w.is_window_active() {
                native_menus(menus, turkish, cx)
            }
        });
    }

    pub(super) fn post_it_grip(
        &self,
        colors: Colors,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .h(px(22.))
            .px_2()
            .bg(rgb(colors.soft))
            .text_color(rgb(colors.muted))
            .text_size(px(11.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(self.tabs[self.active].title.clone())
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_move()),
            )
            .child(
                div()
                    .id("exit-post-it")
                    .cursor_pointer()
                    .px_2()
                    .child(i18n::labels(self.settings.prefs.turkish)(
                        "Exit Post-It Mode  ·  Esc",
                    ))
                    .hover(move |s| s.text_color(rgb(colors.ink)))
                    .on_click(cx.listener(|p, _, w, cx| p.toggle_post_it(w, cx))),
            )
    }

    pub(super) fn title_row(
        &self,
        colors: Colors,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let Colors { bg, muted, .. } = colors;
        let fullscreen = w.is_fullscreen();
        let current = self.tabs.get(self.active);
        let dirty = current.is_some_and(Tab::dirty);
        let tr = i18n::labels(self.settings.prefs.turkish);
        let light = |label: &'static str, color: u32, glyph: &'static str, enabled: bool| {
            div()
                .id(label)
                .role(Role::Button)
                .aria_label(tr(label))
                .size(px(20.))
                .flex()
                .justify_center()
                .items_center()
                .on_mouse_down(MouseButton::Left, |_, w, cx| {
                    w.prevent_default();
                    cx.stop_propagation();
                })
                .tooltip(move |w, cx| Tooltip::new(tr(label)).build(w, cx))
                .child(
                    div()
                        .relative()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(12.))
                        .rounded_full()
                        .border_1()
                        .border_color(rgba(0x0000001a))
                        .bg(rgb(if enabled { color } else { colors.line }))
                        .when(enabled, |s| {
                            s.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .opacity(0.)
                                    .group_hover("traffic", |s| s.opacity(1.))
                                    .text_color(rgba(0x281007c0))
                                    .child(Icon::default().path(glyph).size(px(9.))),
                            )
                        })
                        .when(dirty && label == "Close window", |s| {
                            s.child(
                                div()
                                    .absolute()
                                    .size(px(4.))
                                    .rounded_full()
                                    .bg(rgba(0x3e0808be))
                                    .group_hover("traffic", |s| s.opacity(0.)),
                            )
                        }),
                )
        };
        let lights = div()
            .group("traffic")
            .flex()
            .items_center()
            .flex_shrink_0()
            .pl_2()
            .pr_2()
            .child(
                light("Close window", 0xff5f57, "icons/close.svg", true).on_click(cx.listener(
                    |p, _, w, cx| {
                        if p.confirm_close(w, cx) {
                            w.remove_window();
                        }
                    },
                )),
            )
            .child(
                light("Minimize", 0xffbd2e, "icons/minus.svg", !fullscreen)
                    .when(!fullscreen, |s| s.on_click(|_, w, _| w.minimize_window())),
            )
            .child(
                light(
                    if fullscreen {
                        "Exit full screen"
                    } else {
                        "Full screen · Option-click to zoom"
                    },
                    0x28c840,
                    if fullscreen {
                        "icons/minimize.svg"
                    } else {
                        "icons/maximize.svg"
                    },
                    true,
                )
                .on_click(|event, w, _| {
                    if event.modifiers().alt && !w.is_fullscreen() {
                        w.zoom_window();
                    } else {
                        w.toggle_fullscreen();
                    }
                }),
            );
        // Menu buttons and traffic lights consume their presses. Only a press
        // beginning on the unused title area may turn into a native drag.
        div()
            .id("window-title")
            .flex()
            .items_center()
            .flex_shrink_0()
            .h(px(34.))
            .bg(rgb(bg))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|p, event: &MouseDownEvent, w, _| {
                    p.frame.drag =
                        !w.default_prevented() && !w.is_fullscreen() && event.click_count == 1;
                    if event.click_count == 2 && !w.default_prevented() {
                        w.titlebar_double_click();
                    }
                }),
            )
            .on_mouse_down_out(cx.listener(|p, _, _, _| p.frame.drag = false))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|p, _, _, _| p.frame.drag = false),
            )
            .on_mouse_move(cx.listener(|p, event: &MouseMoveEvent, w, _| {
                if std::mem::take(&mut p.frame.drag) && event.dragging() {
                    w.start_window_move();
                }
            }))
            .child(lights)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .when(!self.views.options.focus, |s| {
                        s.child(self.frame.menus.clone())
                    })
                    .when(self.views.options.focus, |s| {
                        s.flex().items_center().justify_center().child(
                            div()
                                .id("exit-focus")
                                .cursor_pointer()
                                .text_color(rgb(muted))
                                .px_3()
                                .child(i18n::labels(self.settings.prefs.turkish)(
                                    "Exit Distraction Free Mode  ·  Esc",
                                ))
                                .on_click(cx.listener(|p, _, _, cx| p.toggle_focus_mode(cx))),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .flex_shrink_0()
                    .h_full()
                    .min_w(px(48.))
                    .pr_4()
                    .text_size(px(12.))
                    .text_color(rgb(muted))
                    .when_some(
                        current.filter(|_| w.viewport_size().width >= px(1000.)),
                        |s, tab| {
                            s.child(
                                div().max_w(px(166.)).truncate().child(
                                    tab.display_title(self.settings.prefs.first_line_title, cx),
                                ),
                            )
                            .child(div().px_2().opacity(0.6).child("—"))
                        },
                    )
                    .when(w.viewport_size().width >= px(820.), |s| {
                        s.child(PRODUCT.trim())
                    }),
            )
    }
}
