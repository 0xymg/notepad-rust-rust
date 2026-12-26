use super::*;
use gpui_kit::component::menu::{ContextMenuExt, PopupMenuItem};
use gpui_kit::component::{Icon, Theme, tooltip::Tooltip};
use rspad::recovery::preferences::Typeface;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Colors {
    pub bg: u32,
    pub ink: u32,
    pub line: u32,
    pub soft: u32,
    pub muted: u32,
}

fn first_line(chars: impl Iterator<Item = char>) -> Option<String> {
    let line = chars
        .take(64)
        .take_while(|c| !matches!(c, '\n' | '\r'))
        .collect::<String>();
    let title = line.trim();
    (!title.is_empty()).then(|| title.to_owned())
}

impl Tab {
    // The title is presentation only. Keep the stable untitled name for
    // Save As, session restoration and the document counter.
    pub(super) fn display_title(&self, enabled: bool, cx: &App) -> String {
        if enabled
            && self.file.is_none()
            && let Some(title) = first_line(self.editor.read(cx).text().chars())
        {
            return title;
        }
        self.title.clone()
    }
}

#[cfg(test)]
mod title_tests {
    use super::first_line;
    #[test]
    fn untitled_labels_are_bounded_and_do_not_scan_following_lines() {
        assert_eq!(
            first_line("  🦀 notes  \r\nnext".chars()).as_deref(),
            Some("🦀 notes")
        );
        assert_eq!(first_line("  \nnext".chars()), None);
        assert_eq!(
            first_line(std::iter::repeat('ç')).unwrap().chars().count(),
            64
        );
    }
}

impl Colors {
    pub fn current(cx: &App) -> Self {
        if Theme::global(cx).is_dark() {
            Self {
                bg: 0x101012,
                ink: 0xf4f4f5,
                line: 0x303034,
                soft: 0x1b1b1e,
                muted: 0xb0b0b8,
            }
        } else {
            Self {
                bg: 0xffffff,
                ink: 0x18181b,
                line: 0xdddddf,
                soft: 0xf5f5f6,
                muted: 0x606068,
            }
        }
    }
}

/// The size of the interface. A Linux window also holds its shadow.
pub(super) fn viewport(w: &Window) -> Size<Pixels> {
    let shadow = gpui_kit::component::window_paddings(w);
    let outer = w.viewport_size();
    size(
        outer.width - shadow.left - shadow.right,
        outer.height - shadow.top - shadow.bottom,
    )
}

/// The family for the text of documents.
pub(super) fn typeface(face: Typeface, cx: &App) -> SharedString {
    #[cfg(target_os = "linux")]
    return linux::typeface(face, cx);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = cx;
        face.name().into()
    }
}

/// Name a control as soon as the pointer reaches it. Rows of a list keep the
/// usual pause, because a tooltip would cover the next rows.
pub(super) trait Hint: StatefulInteractiveElement + Sized {
    fn hint(self, text: impl Into<SharedString>) -> Self {
        let text = text.into();
        self.tooltip_show_delay(Duration::ZERO)
            .tooltip(move |w, cx| Tooltip::new(text.clone()).build(w, cx))
    }
}
impl<E: StatefulInteractiveElement> Hint for E {}

fn icon(path: &'static str, size: f32) -> Icon {
    Icon::default().path(path).size(px(size))
}

impl Pad {
    pub(super) fn tab_strip(
        &self,
        colors: Colors,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        self.group_strip(None, colors, cx)
    }

    pub(super) fn view_strip(&self, side: usize, cx: &mut Context<Self>) -> AnyElement {
        let prefs = self.settings.prefs;
        if prefs.hide_tabs
            || self.views.options.focus
            || self.views.options.post_it
            || (prefs.hide_single && self.group_tabs(Some(side)).count() <= 1)
        {
            return div().into_any_element();
        }
        self.group_strip(Some(side), Colors::current(cx), cx)
            .into_any_element()
    }

    fn group_tabs(&self, side: Option<usize>) -> impl Iterator<Item = usize> + '_ {
        (0..self.tabs.len()).filter(move |&i| side.is_none_or(|s| self.tab_in_view(i, s)))
    }

    pub(super) fn reveal_current_tab(&self) {
        if self.panes.split() && self.panes.review.is_none() {
            if let Some(pair) = self.pane_indices() {
                for (side, i) in pair.into_iter().enumerate() {
                    if let Some(position) = self.group_tabs(Some(side)).position(|k| k == i) {
                        let scroll = if side == 0 {
                            &self.tab_scroll
                        } else {
                            &self.secondary_scroll
                        };
                        scroll.scroll_to_item(position);
                    }
                }
            }
        } else {
            self.tab_scroll.scroll_to_item(self.active);
        }
    }

    fn open_from_strip(
        &mut self,
        side: Option<usize>,
        i: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(side) = side {
            self.select_in_view(i, side, w, cx);
        } else {
            self.select(i, w, cx);
        }
    }

    fn add_from_strip(&mut self, side: Option<usize>, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(side) = side {
            self.new_in_view(side, w, cx);
        } else {
            self.insert(None, String::new(), w, cx);
        }
    }

    pub(super) fn vertical_tabs(&self) -> bool {
        !self.tabs.is_empty()
            && self.settings.prefs.tab_layout == rspad::recovery::preferences::TabLayout::Vertical
    }

    fn group_strip(
        &self,
        side: Option<usize>,
        colors: Colors,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let selected = side
            .and_then(|s| self.pane_indices().map(|pair| pair[s]))
            .unwrap_or(self.active);
        let tabs: Vec<_> = self.group_tabs(side).collect();
        let scroll = if side == Some(1) {
            &self.secondary_scroll
        } else {
            &self.tab_scroll
        };
        let index = tabs.iter().position(|&i| i == selected).unwrap_or_default();
        let count = tabs.len();
        let prev = tabs
            .get((index + count.saturating_sub(1)) % count.max(1))
            .copied();
        let next = tabs.get((index + 1) % count.max(1)).copied();
        let Colors {
            bg,
            ink,
            line,
            soft,
            muted,
        } = colors;
        let accent = if Theme::global(cx).is_dark() {
            0xff9562
        } else {
            0xd95117
        };
        let prefs = self.settings.prefs;
        let height = if prefs.compact_tabs { 26. } else { 32. };
        let vertical = self.vertical_tabs();
        let multi = prefs.tab_layout == rspad::recovery::preferences::TabLayout::MultiLine;
        let strip = div()
            .id(("tabs", side.unwrap_or(2)))
            .role(Role::TabList)
            .flex()
            .min_w_0()
            .flex_1()
            .when(!multi && !vertical, |s| s.overflow_x_scroll())
            .when(multi || vertical, |s| s.overflow_y_scroll().min_h_0())
            .when(vertical, |s| s.flex_col().w_full())
            .when(multi, |s| {
                s.flex_wrap().min_h(px(height)).max_h(px(height * 3.))
            })
            .track_scroll(scroll)
            .children(tabs.into_iter().map(|i| {
                let tab = &self.tabs[i];
                let active = i == selected;
                let focused = side.is_none_or(|s| self.active_side() == s);
                let pinned = tab.pinned;
                let selected_color = tab.tab_color;
                let swatch = selected_color.and_then(|c| {
                    [0xf06362, 0xf5a639, 0x3bb782, 0x5297f8, 0xaa81ec]
                        .get(c as usize)
                        .copied()
                });
                let tr = i18n::labels(prefs.turkish);
                let title = tab.display_title(prefs.first_line_title, cx);
                let id = tab.editor.entity_id();
                let layout = self.settings.extra.tabs.clone();
                let target = cx.weak_entity();
                let path = tab
                    .file
                    .as_ref()
                    .map(|f| f.path().display().to_string())
                    .unwrap_or_else(|| title.clone());
                div()
                    .id(("tab", i))
                    .role(Role::Tab)
                    .aria_label(title.clone())
                    .aria_selected(active)
                    .when(!prefs.lock_tabs, |d| {
                        d.on_drag(
                            DragTab(tab.editor.entity_id(), title.clone()),
                            |drag, _, _, cx| cx.new(|_| drag.clone()),
                        )
                        .drag_over::<DragTab>(move |s, _, _, _| s.bg(rgb(line)))
                        .on_drop(cx.listener(
                            move |p, drag: &DragTab, w, cx| {
                                if let Some(side) = side {
                                    p.drop_in_view(drag.0, side, w, cx);
                                }
                                p.drop_tab(drag.0, i, cx);
                            },
                        ))
                    })
                    .flex()
                    .items_center()
                    .h(px(height))
                    .when(vertical, |s| s.w_full())
                    .relative()
                    .border_t_2()
                    .border_color(rgb(if let Some(color) = swatch {
                        color
                    } else if active && focused && prefs.active_stripe {
                        accent
                    } else if active {
                        bg
                    } else {
                        soft
                    }))
                    .child(
                        div()
                            .absolute()
                            .right_0()
                            .top_0()
                            .bottom_0()
                            .w(px(1.))
                            .bg(rgb(line)),
                    )
                    .pl_3()
                    .pr_2()
                    .gap_2()
                    .flex_shrink_0()
                    .cursor_pointer()
                    .bg(rgb(if active { bg } else { soft }))
                    .text_color(rgb(if active { ink } else { muted }))
                    .when(active, |s| s.font_weight(FontWeight::MEDIUM))
                    .when(!active, |s| s.hover(move |s| s.bg(rgb(line))))
                    .on_click(cx.listener(move |p, ev: &ClickEvent, w, cx| {
                        p.open_from_strip(side, i, w, cx);
                        if !pinned && prefs.double_close && ev.click_count() == 2 {
                            p.close(w, cx);
                        }
                    }))
                    .child(
                        div()
                            .size(px(14.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(tab.dirty(), |s| {
                                s.child(div().size(px(7.)).rounded_full().bg(rgb(accent)))
                            })
                            .when(!tab.dirty(), |s| {
                                s.child(icon(
                                    if tab.editor.read(cx).language_name().as_ref()
                                        == languages::PLAIN
                                    {
                                        "icons/file-text.svg"
                                    } else {
                                        "icons/file-code.svg"
                                    },
                                    14.,
                                ))
                            }),
                    )
                    .child(
                        div()
                            .id(("filename", i))
                            .max_w(px(174.))
                            .when(vertical, |s| s.min_w_0().flex_1())
                            .truncate()
                            .tooltip_show_delay(Duration::ZERO)
                            .tooltip(switcher::peeker(tab, path, prefs.tab_preview))
                            .child(title.clone()),
                    )
                    .when(tab.external.is_some(), |s| {
                        s.child(
                            div()
                                .text_color(rgb(accent))
                                .font_weight(FontWeight::BOLD)
                                .child("!"),
                        )
                    })
                    .when(pinned, |s| s.child(icon("icons/bookmark.svg", 12.)))
                    .when(!pinned && self.settings.prefs.close_buttons, |s| {
                        s.child(
                            div()
                                .id(("close", i))
                                .role(Role::Button)
                                .aria_label(tr("Close tab"))
                                .size(px(18.))
                                .rounded_md()
                                .flex()
                                .items_center()
                                .justify_center()
                                .hover(move |s| {
                                    s.bg(rgb(if active { line } else { bg }))
                                        .text_color(rgb(ink))
                                })
                                .on_click(cx.listener(move |p, _, w, cx| {
                                    cx.stop_propagation();
                                    p.open_from_strip(side, i, w, cx);
                                    p.close(w, cx)
                                }))
                                .child(icon("icons/close.svg", 12.)),
                        )
                    })
                    .context_menu(move |menu, w, cx| {
                        let item = |title: &'static str| {
                            let target = target.clone();
                            PopupMenuItem::new(tr(title)).on_click(move |_, w, cx| {
                                let _ = target.update(cx, |p, cx| {
                                    let Some(index) =
                                        p.tabs.iter().position(|t| t.editor.entity_id() == id)
                                    else {
                                        return;
                                    };
                                    p.open_from_strip(side, index, w, cx);
                                    match title {
                                        "Pin Tab" | "Unpin Tab" => p.toggle_pin(cx),
                                        "Move Tab to New Window" => p.new_window(Some(id), cx),
                                        "Move Tab to Other Window…" => p.move_other(w, cx),
                                        "Clone to Other View" => p.clone_view(w, cx),
                                        "Move to Other View" => p.move_to_other_view(w, cx),
                                        _ => p.close(w, cx),
                                    }
                                });
                            })
                        };
                        use rspad::recovery::preferences::desktop::Item;
                        layout.iter().fold(menu, |menu, &command| {
                            if command != Item::Color {
                                let title = if command == Item::Pin && pinned {
                                    "Unpin Tab"
                                } else {
                                    settings::command_label(command)
                                };
                                return menu.item(item(title));
                            }
                            let color_target = target.clone();
                            menu.submenu(tr("Tab Color"), w, cx, move |menu, _, _| {
                                ["Red", "Orange", "Green", "Blue", "Purple", "No Color"]
                                    .into_iter()
                                    .enumerate()
                                    .fold(menu, |menu, (i, label)| {
                                        let color = (i < 5).then_some(i as u8);
                                        let target = color_target.clone();
                                        menu.item(
                                            PopupMenuItem::new(tr(label))
                                                .checked(selected_color == color)
                                                .on_click(move |_, _, cx| {
                                                    let _ = target.update(cx, |p, cx| {
                                                        if let Some(tab) = p
                                                            .tabs
                                                            .iter_mut()
                                                            .find(|t| t.editor.entity_id() == id)
                                                        {
                                                            tab.tab_color = color;
                                                            p.schedule(cx);
                                                            cx.notify();
                                                        }
                                                    });
                                                }),
                                        )
                                    })
                            })
                        })
                    })
            }))
            // This sibling only occupies unused space. Tab, close and navigation
            // clicks never bubble through it, including double-click-to-close.
            .child(
                div()
                    .id("new-text-tab")
                    .when(!prefs.lock_tabs, |d| {
                        d.on_drop(cx.listener(move |p, drag: &DragTab, w, cx| {
                            if let Some(side) = side {
                                p.drop_in_view(drag.0, side, w, cx);
                            }
                            p.drop_tab(drag.0, usize::MAX, cx)
                        }))
                    })
                    .flex_1()
                    .min_w_0()
                    .h(px(height))
                    .when(vertical, |s| s.w_full().min_h(px(height)))
                    .on_click(cx.listener(move |p, event: &ClickEvent, w, cx| {
                        if event.click_count() == 2 {
                            p.add_from_strip(side, w, cx);
                        }
                    })),
            );
        let control = |id: &'static str, path: &'static str| {
            let title = i18n::labels(prefs.turkish)(id);
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(title)
                .cursor_pointer()
                .flex_shrink_0()
                .size(px(25.))
                .rounded_md()
                .flex()
                .items_center()
                .justify_center()
                .hint(title)
                .hover(move |s| s.bg(rgb(line)))
                .child(icon(path, 15.))
        };
        div()
            .id(("tab-strip", side.unwrap_or(2)))
            .flex()
            .items_center()
            .when(vertical, |s| {
                s.flex_col()
                    .w(px(186.))
                    .max_w(relative(0.42))
                    .h_full()
                    .border_r_1()
            })
            .when(multi, |s| s.w_full().max_h(px(height * 3. + 1.)))
            .when(!multi && !vertical, |s| s.h(px(height + 1.)))
            .flex_shrink_0()
            .bg(rgb(soft))
            .border_b_1()
            .border_color(rgb(line))
            .child(
                div()
                    .relative()
                    .min_w_0()
                    .flex_1()
                    .flex()
                    .items_center()
                    .when(vertical, |s| s.min_h_0().w_full().flex_col())
                    .child(strip)
                    .when(!multi && !vertical, |s| {
                        s.child(gpui_kit::component::scroll::ScrollableMask::vertical_wheel(
                            scroll,
                        ))
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .px_1()
                    .when(count > 1, |s| {
                        s.child(control("Previous Tab", "icons/chevron-left.svg").on_click(
                            cx.listener(move |p, _, w, cx| {
                                if let Some(i) = prev {
                                    p.open_from_strip(side, i, w, cx);
                                }
                            }),
                        ))
                        .child(
                            control("Next Tab", "icons/chevron-right.svg").on_click(cx.listener(
                                move |p, _, w, cx| {
                                    if let Some(i) = next {
                                        p.open_from_strip(side, i, w, cx);
                                    }
                                },
                            )),
                        )
                    })
                    .child(
                        control("New Tab", "icons/plus.svg").on_click(
                            cx.listener(move |p, _, w, cx| p.add_from_strip(side, w, cx)),
                        ),
                    ),
            )
    }

    pub(super) fn toggle_wrap(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let tab = &mut self.tabs[self.active];
        tab.wrap = !tab.wrap;
        for editor in
            std::iter::once(&tab.editor).chain(self.panes.mirror_for(tab.editor.entity_id()))
        {
            editor.update(cx, |e, cx| e.set_soft_wrap(tab.wrap, w, cx));
        }
        self.schedule(cx);
        cx.notify();
    }

    // Position and messages on the left, the document and its format on the right.
    // A narrow window drops them from left to right, up to the language.
    pub(super) fn status_bar(
        &self,
        colors: Colors,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        use input::RopeExt;
        let Colors {
            ink,
            line,
            soft,
            muted,
            ..
        } = colors;
        let tab = &self.tabs[self.active];
        let state = tab.editor.read(cx);
        let text = state.text();
        let mut pos = state.cursor_position();
        pos.character = pos
            .character
            .saturating_add(state.nrr_virtual_columns() as u32);
        let page = tab.file.as_ref().and_then(Source::page);
        let locked = tab.read_only || tab.file.as_ref().is_some_and(Source::read_only_page);
        let prefs = self.settings.prefs;
        let tr = i18n::labels(prefs.turkish);
        let message = if tab.reading {
            tr("Reading file…")
        } else if tab.saving {
            tr("Saving…")
        } else if let Some(warning) = &self.recovery.warning {
            warning
        } else if !self.status.is_empty() {
            &self.status
        } else if self.recovery.ready() {
            ""
        } else {
            self.recovery.label()
        };
        let message = i18n::message(message, prefs.turkish).to_owned();
        let selected = state.selected_range();
        // What is left of the window after a message and wider labels.
        let width = viewport(w).width
            - px(if message.is_empty() { 0. } else { 130. })
            - px(if locked { 80. } else { 0. })
            - px(if selected.is_empty() { 0. } else { 84. })
            - px(if prefs.turkish { 40. } else { 0. })
            - px(if page.is_some() { 52. } else { 0. });
        let (row, column, first) = match (page, self.page_status.first) {
            (None, _) => ("Ln", "Col", 1),
            (Some(_), Some(first)) => ("Ln", "Page Col", first),
            (Some(_), None) => ("Page Ln", "Col", 1),
        };
        let mut cursor = format!(
            "{} {}, {} {}",
            tr(row),
            first + u64::from(pos.line),
            tr(column),
            pos.character + 1
        );
        if !selected.is_empty() {
            let count = text.byte_to_char_idx(selected.end) - text.byte_to_char_idx(selected.start);
            cursor.push_str(&format!("   {} {count}", tr("Sel")));
        }
        let cell = || {
            div()
                .flex_shrink_0()
                .px_2()
                .h(px(16.))
                .flex()
                .items_center()
        };
        let item = |name: &'static str| {
            cell()
                .id(name)
                .role(Role::Button)
                .aria_label(tr(name))
                .cursor_pointer()
                .hover(move |s| s.bg(rgb(line)).text_color(rgb(ink)))
        };
        div()
            .h(px(25.))
            .flex_shrink_0()
            .border_t_1()
            .border_color(rgb(line))
            .bg(rgb(soft))
            .flex()
            .items_center()
            .px_1()
            .text_size(px(11.))
            .text_color(rgb(muted))
            .overflow_hidden()
            .when(!self.panes.comparing(), |bar| {
                bar.child(
                    item("Go to line")
                        .min_w_0()
                        .flex_shrink(1.)
                        .child(div().truncate().child(cursor))
                        .hint(tr("Go to line  ⌘G"))
                        .on_click(cx.listener(|p, _, w, cx| p.go_line(w, cx))),
                )
                .when_some(page.filter(|_| width >= px(700.)), |s, page| {
                    s.child(cell().child(format!(
                        "{} {} / {}",
                        tr("Byte"),
                        page_status::disk_position(
                            text,
                            state.cursor(),
                            tab.encoding(),
                            page.start
                        ),
                        page.size
                    )))
                })
            })
            .child(
                div()
                    .id("status-message")
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .px_2()
                    .when(!message.is_empty(), |s| {
                        s.hint(message.clone()).child(message)
                    }),
            )
            .when(!self.panes.comparing(), |bar| {
                bar.when(width >= px(720.), |s| {
                    s.child(
                        item("Font size")
                            .child(format!("{} px", prefs.size))
                            .hint(tr("Font size"))
                            .on_click(cx.listener(|p, _, w, cx| {
                                p.open_settings(settings::Page::Style, w, cx)
                            })),
                    )
                })
                .when(width >= px(660.) && page.is_none(), |s| {
                    let (length, lines) = (text.len_chars(), text.lines_len());
                    let label = format!("{} {length}, {} {lines}", tr("Length"), tr("Lines"));
                    s.child(
                        item("Summary")
                            .aria_label(label.clone())
                            .gap_1()
                            .child(icon("icons/type.svg", 11.))
                            .child(length.to_string())
                            .child(icon("icons/text-align-start.svg", 11.).ml_1())
                            .child(lines.to_string())
                            .hint(label)
                            .on_click(cx.listener(|p, _, w, cx| p.summary(w, cx))),
                    )
                })
                .when(width >= px(520.), |s| {
                    let tabs = state.indent_tab_size();
                    s.child(
                        item("Indentation")
                            .child(format!(
                                "{} {}",
                                tr(if tabs.hard_tabs { "Tabs" } else { "Spaces" }),
                                tabs.tab_size
                            ))
                            .hint(tr("Indentation"))
                            .on_click(cx.listener(|p, _, w, cx| {
                                p.open_settings(settings::Page::Indentation, w, cx)
                            })),
                    )
                })
                .when(width >= px(440.), |s| {
                    s.child(
                        item("Word wrap")
                            .child(tr(if tab.wrap { "Wrap on" } else { "Wrap off" }))
                            .hint(tr("Word wrap  ⌥⌘W"))
                            .on_click(cx.listener(|p, _, w, cx| p.toggle_wrap(w, cx))),
                    )
                })
                .when(width >= px(330.), |s| {
                    s.child(
                        cell()
                            .id("eol")
                            .child(if tab.classic_mac {
                                "CR"
                            } else if text.lines_len() > 1 || page.is_some() {
                                first_ending(text)
                            } else if state.nrr_crlf() {
                                "CRLF"
                            } else {
                                "LF"
                            })
                            .hint(tr(
                                "Classic Mac output or first line ending in the loaded text",
                            )),
                    )
                })
                .when(width >= px(290.), |s| {
                    s.child(cell().child(tab.encoding().to_owned()))
                })
            })
            .when(tab.read_only, |bar| {
                bar.child(
                    item("Read only")
                        .child(tr("Read only"))
                        .hint(tr("Allow editing this document"))
                        .on_click(cx.listener(|p, _, _, cx| p.toggle_read_only(cx))),
                )
            })
            .when(locked && !tab.read_only, |bar| {
                bar.child(cell().child(tr("Read only")))
            })
            .when(!self.panes.comparing(), |bar| {
                bar.when(!locked && width >= px(370.), |s| {
                    s.child(cell().child("INS"))
                })
                .when(width >= px(240.), |s| {
                    s.child(syntax::language_button(
                        tab,
                        syntax::label(&state.language_name(), prefs.turkish),
                        width < px(760.),
                        cx,
                    ))
                })
            })
    }
}

// Use the rope index. Large buffers should never be flattened for status updates.
fn first_ending(text: &input::Rope) -> &'static str {
    use input::RopeExt;
    if text.lines_len() < 2 {
        return "—";
    }
    let next = text.line_start_offset(1);
    if next >= 2 && text.byte(next - 2) == b'\r' {
        "CRLF"
    } else {
        "LF"
    }
}

#[cfg(test)]
mod tests {
    use super::{
        first_ending,
        input::{Rope, RopeExt},
    };

    fn scanned_position(text: &Rope, offset: usize) -> (u32, u32) {
        let point = text.offset_to_point(offset);
        let line = text.slice_line(point.row);
        let offset = line.utf16_to_byte_idx(line.byte_to_utf16_idx(point.column));
        (
            point.row as u32,
            line.slice(..offset).chars().count() as u32,
        )
    }

    #[test]
    fn indexed_positions_preserve_unicode_crlf_and_partial_byte_offsets() {
        for value in ["", "a\r\nİğ🦀\n\n", "e\u{301}\t中\rtest\n👩‍💻"] {
            let text = Rope::from(value);
            for offset in 0..=value.len() + 2 {
                let pos = text.offset_to_position(offset);
                assert_eq!((pos.line, pos.character), scanned_position(&text, offset));
                assert_eq!(
                    text.position_to_offset(&pos),
                    value.floor_char_boundary(offset.min(value.len()))
                );
            }
        }
        let value = "İ🦀a".repeat(300_000);
        let text = Rope::from(value.as_str());
        for pos in [1024, 65_539, value.len() - 3, value.len()] {
            assert_eq!(
                text.offset_to_position(pos).character,
                scanned_position(&text, pos).1
            );
        }
    }

    #[test]
    #[ignore = "diagnostic microbenchmark"]
    fn benchmark_long_line_positions() {
        use std::{hint::black_box, time::Instant};
        let value = "İ🦀a".repeat(600_000);
        let text = Rope::from(value.as_str());
        let offsets: Vec<_> = (0..100).map(|i| value.len() - i * 7).collect();
        let start = Instant::now();
        let baseline: Vec<_> = offsets
            .iter()
            .map(|&i| scanned_position(black_box(&text), i))
            .collect();
        let scan = start.elapsed();
        let start = Instant::now();
        let indexed: Vec<_> = offsets
            .iter()
            .map(|&i| {
                let p = black_box(&text).offset_to_position(i);
                (p.line, p.character)
            })
            .collect();
        let elapsed = start.elapsed();
        assert_eq!(baseline, indexed);
        eprintln!(
            "{} position lookups on {} bytes: scan {scan:?}, indexed {elapsed:?}",
            offsets.len(),
            value.len()
        );
    }
    #[test]
    fn line_endings_follow_first_break() {
        for (text, expected) in [
            ("", "—"),
            ("a", "—"),
            ("\n", "LF"),
            ("\r\n", "CRLF"),
            ("İzmir 🦀\r\nnext\n", "CRLF"),
            ("a\nb\r\n", "LF"),
        ] {
            assert_eq!(first_ending(&Rope::from(text)), expected);
        }
    }
}
