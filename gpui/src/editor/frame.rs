//! Draw a single macOS title and menu row while retaining the platform window.
use super::*;
use chrome::Colors;
use gpui_kit::component::{GlobalState, menu::AppMenuBar};

pub(super) struct Frame {
    menus: Entity<AppMenuBar>,
    menu_widths: Vec<Pixels>,
    visible_menus: usize,
    title_space: Pixels,
    drag: bool,
    native_pending: bool,
    pub dirty: bool,
}

impl Frame {
    pub fn new(window: &Window, cx: &mut App) -> Self {
        #[cfg(target_os = "macos")]
        window.set_native_titlebar_visibility(false);
        #[cfg(not(target_os = "macos"))]
        let _ = window;
        Self {
            menus: AppMenuBar::new(cx),
            menu_widths: Vec::new(),
            visible_menus: 0,
            title_space: Pixels::ZERO,
            drag: false,
            native_pending: false,
            dirty: true,
        }
    }
}

// Fit whole buttons only. Keep the native macOS menus independent of this
// window's width and reserve space for dragging even at minimum width.
fn fit_menus(widths: &[Pixels], available: Pixels, overflow: Pixels) -> (usize, Pixels) {
    let total: Pixels = widths.iter().sum();
    if total <= available {
        return (widths.len(), total);
    }
    let mut used = overflow;
    for (index, width) in widths.iter().enumerate() {
        if used + *width > available {
            return (index, used);
        }
        used += *width;
    }
    (widths.len(), total)
}

fn window_menus(mut menus: Vec<Menu>, visible: usize) -> Vec<Menu> {
    if visible < menus.len() {
        let rest = menus.split_off(visible);
        menus.push(Menu::new("…").items(rest.into_iter().map(MenuItem::submenu)));
    }
    menus
}

impl Pad {
    fn build_menus(&self) -> Vec<Menu> {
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
    }

    pub(super) fn update_menus(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let dirty = std::mem::take(&mut self.frame.dirty);
        let rem = w.rem_size();
        #[cfg(not(target_os = "linux"))]
        let buttons = px(60.);
        #[cfg(target_os = "linux")]
        let buttons = linux::controls_width(w, cx);
        let available = chrome::viewport(w).width - buttons - rem;
        let layout = |widths: &[Pixels]| fit_menus(widths, available - px(48.), rem * 2.25);
        if !dirty {
            let (visible, used) = layout(&self.frame.menu_widths);
            self.frame.title_space = available - used;
            if visible == self.frame.visible_menus {
                return;
            }
        }
        let bar = self.build_menus();
        if dirty {
            // AppMenuBar uses small compact buttons (14 pt at 16 pt rem),
            // 0.75 rem horizontal padding and a 0.25 rem gap.
            let style = w.text_style();
            self.frame.menu_widths = bar
                .iter()
                .map(|menu| {
                    let text = w.text_system().shape_line(
                        menu.name.clone(),
                        rem * 0.875,
                        &[style.to_run(menu.name.len())],
                        None,
                    );
                    (text.width().ceil() + rem * 0.75).max(rem * 1.5) + rem * 0.25
                })
                .collect();
        }
        let (visible, used) = layout(&self.frame.menu_widths);
        self.frame.visible_menus = visible;
        self.frame.title_space = available - used;
        GlobalState::global_mut(cx).set_app_menus(
            window_menus(bar, visible)
                .into_iter()
                .map(Menu::owned)
                .collect(),
        );
        self.frame.menus.update(cx, |bar, cx| bar.reload(cx));
        if cfg!(not(target_os = "macos"))
            || !dirty
            || self.frame.native_pending
            || !w.is_window_active()
        {
            return;
        }
        // GPUI executes on_next_frame before drawing the next frame. Queue
        // AppKit work on the main executor instead of blocking that draw or
        // requesting an extra frame. Read the latest state once per burst.
        self.frame.native_pending = true;
        cx.spawn_in(w, async move |view, cx| {
            let _ = view.update_in(cx, |pad, w, cx| {
                pad.frame.native_pending = false;
                if w.is_window_active() {
                    native_menus(pad.build_menus(), pad.settings.prefs.turkish, cx);
                }
            });
        })
        .detach();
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

    #[cfg(not(target_os = "linux"))]
    fn traffic_lights(
        &self,
        colors: Colors,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        use chrome::Hint as _;
        use gpui_kit::component::Icon;
        let fullscreen = w.is_fullscreen();
        let dirty = self.tabs.get(self.active).is_some_and(Tab::dirty);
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
                .hint(tr(label))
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
        div()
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
            )
    }

    pub(super) fn title_row(
        &self,
        colors: Colors,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let Colors { bg, muted, .. } = colors;
        let current = self.tabs.get(self.active);
        // Keep a gap before the title, even when a long filename is truncated.
        let title_space = self.frame.title_space;
        let filename_width = (title_space - px(132.)).min(px(166.));
        #[cfg(not(target_os = "linux"))]
        let (left, right) = (self.traffic_lights(colors, w, cx), None::<AnyElement>);
        #[cfg(target_os = "linux")]
        let (left, right) = (
            self.window_controls(linux::Side::Left, colors, w, cx),
            Some(self.window_controls(linux::Side::Right, colors, w, cx)),
        );
        // Menu buttons and window buttons consume their presses. Only a press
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
                        #[cfg(not(target_os = "linux"))]
                        w.titlebar_double_click();
                        #[cfg(target_os = "linux")]
                        w.zoom_window();
                    }
                }),
            )
            .when(cfg!(target_os = "linux"), |s| {
                s.on_mouse_down(MouseButton::Right, |event, w, _| {
                    w.show_window_menu(event.position)
                })
            })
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
            .child(left)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .when(!self.views.options.focus, |s| {
                        let menus = self.frame.menus.clone();
                        if w.is_a11y_active() {
                            s.child(menus)
                        } else {
                            s.child(menus.cached(StyleRefinement::default().size_full()))
                        }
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
                    .when_some(current.filter(|_| filename_width >= px(72.)), |s, tab| {
                        s.child(
                            div()
                                .max_w(filename_width)
                                .truncate()
                                .child(tab.display_title(self.settings.prefs.first_line_title, cx)),
                        )
                        .child(div().px_2().opacity(0.6).child("—"))
                    })
                    .when(title_space >= px(108.), |s| s.child(PRODUCT.trim())),
            )
            .children(right)
    }
}

#[cfg(test)]
mod tests {
    use super::{Menu, MenuItem, fit_menus, px, window_menus};

    #[test]
    fn menu_overflow_keeps_whole_labels_and_restores_them_at_full_width() {
        let widths = [px(59.), px(73.), px(58.)];
        assert_eq!(fit_menus(&widths, px(190.), px(36.)), (3, px(190.)));
        assert_eq!(fit_menus(&widths, px(189.), px(36.)), (2, px(168.)));
        assert_eq!(fit_menus(&widths, px(167.), px(36.)), (1, px(95.)));
        assert_eq!(fit_menus(&widths, px(94.), px(36.)), (0, px(36.)));
        let menus = ["Dosya", "Pencere", "Yardım"].map(Menu::new);
        let bar = window_menus(menus.into(), 1);
        assert_eq!(bar.len(), 2);
        assert_eq!(bar[0].name.as_ref(), "Dosya");
        assert_eq!(bar[1].name.as_ref(), "…");
        assert_eq!(bar[1].items.len(), 2);
        for (item, expected) in bar[1].items.iter().zip(["Pencere", "Yardım"]) {
            let MenuItem::Submenu(menu) = item else {
                panic!()
            };
            assert_eq!(menu.name.as_ref(), expected);
        }
    }
}
