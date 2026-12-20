use super::*;
use TabKind::{Files, Find, Incremental, Mark, Projects, Replace};
use chrome::Colors;
use controls::Transfer;
use extras::{CharacterSet, Extra};
use gpui_kit::component::slider::Slider;
use gpui_kit::component::tooltip::Tooltip;

impl TabKind {
    fn title(self) -> &'static str {
        match self {
            Find => "Find",
            Replace => "Replace",
            Files => "Find in Files",
            Projects => "Find in Projects",
            Mark => "Mark",
            Incremental => "Incremental Search",
            Self::CharacterRange => "Find Characters in Range",
            Self::Results => "Find in Search Results",
        }
    }
}

impl TabKind {
    fn fields(self) -> &'static [Field] {
        use Field::{Directory, Filters, Find as Needle, Replace as Replacement};
        match self {
            Replace | Self::CharacterRange => &[Needle, Replacement],
            Files => &[Needle, Replacement, Filters, Directory],
            Projects => &[Needle, Replacement, Filters],
            Find | Mark | Incremental | Self::Results => &[Needle],
        }
    }

    fn next_field(self, focused: Field, reverse: bool) -> Option<Field> {
        let fields = self.fields();
        let i = fields.iter().position(|f| *f == focused)?;
        let step = if reverse { fields.len() - 1 } else { 1 };
        (fields.len() > 1).then(|| fields[(i + step) % fields.len()])
    }
}

fn stack_fields(width: Pixels) -> bool {
    // At smaller widths a history menu and the directory buttons would
    // leave too little room for typing alongside the action column.
    width < px(584.)
}

impl Panel {
    fn bounds(&self, w: &Window) -> Bounds<Pixels> {
        let viewport = w.viewport_size();
        if self.tab == Incremental {
            let height = px(if viewport.width < px(670.) { 72. } else { 42. });
            return Bounds::new(
                point(px(8.), (viewport.height - height - px(31.)).max(px(8.))),
                size((viewport.width - px(16.)).max(px(0.)), height),
            );
        }
        if self.tab == TabKind::CharacterRange {
            let width = px(426.).min((viewport.width - px(16.)).max(px(0.)));
            let height = px(295.).min((viewport.height - px(16.)).max(px(0.)));
            return Bounds::new(
                point(
                    (viewport.width - width) / 2.,
                    (viewport.height - height) / 2.,
                ),
                size(width, height),
            );
        }
        let width = px(656.).min((viewport.width - px(16.)).max(px(0.)));
        let height = px(match self.tab {
            TabKind::Results => 326.,
            _ if stack_fields(width) => 568.,
            _ => 466.,
        })
        .min((viewport.height - px(16.)).max(px(0.)));
        let max_x = (viewport.width - width - px(8.)).max(px(8.));
        let max_y = (viewport.height - height - px(8.)).max(px(8.));
        let origin = self.position.unwrap_or(point(max_x - px(12.), px(114.)));
        Bounds::new(
            point(origin.x.clamp(px(8.), max_x), origin.y.clamp(px(8.), max_y)),
            size(width, height),
        )
    }
}

fn form_spacing(width: Pixels) -> Pixels {
    px(if width < px(500.) { 6. } else { 12. })
}

fn action_width(narrow: bool) -> Pixels {
    px(if narrow { 133. } else { 186. })
}
fn label_width(narrow: bool) -> Pixels {
    px(if narrow { 76. } else { 95. })
}

fn button(label: &'static str, primary: bool, colors: Colors) -> Stateful<Div> {
    let Colors {
        bg,
        ink,
        line,
        soft,
        ..
    } = colors;
    div()
        .id(label)
        .role(Role::Button)
        .aria_label(label)
        .flex()
        .justify_center()
        .items_center()
        .text_center()
        .min_w_0()
        .max_w_full()
        .min_h(px(27.))
        .px_2()
        .py_1()
        .rounded(px(5.))
        .border_1()
        .border_color(rgb(if primary { ink } else { line }))
        .bg(rgb(if primary { ink } else { bg }))
        .text_color(rgb(if primary { bg } else { ink }))
        .hover(move |s| {
            if primary {
                s.opacity(0.85)
            } else {
                s.bg(rgb(soft))
            }
        })
        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
        .cursor_pointer()
        .child(
            div()
                .min_w_0()
                .max_w_full()
                .whitespace_normal()
                .child(match label {
                    "Açık Belgelerde Tümünü Değiştir" => "Açık Belgelerde\nTümünü Değiştir",
                    "Açık Belgelerde Tümünü Bul" => "Açık Belgelerde\nTümünü Bul",
                    "Bu Belgede Tümünü Bul" => "Bu Belgede\nTümünü Bul",
                    "Replace All in All Opened Documents" => "Replace All in All\nOpened Documents",
                    "Find All in All Opened Documents" => "Find All in All\nOpened Documents",
                    "Find All in Current Document" => "Find All in\nCurrent Document",
                    _ => label,
                }),
        )
}

fn option(
    label: &'static str,
    checked: bool,
    radio: bool,
    colors: Colors,
    change: impl Fn(&mut Panel) + 'static,
    cx: &Context<Pad>,
) -> Stateful<Div> {
    let Colors {
        ink,
        bg,
        line,
        muted,
        ..
    } = colors;
    div()
        .id(label)
        .role(Role::Button)
        .aria_label(label)
        .aria_selected(checked)
        .flex()
        .items_center()
        .gap_2()
        .min_h(px(21.))
        .min_w_0()
        .max_w_full()
        .cursor_pointer()
        .hover(move |s| s.bg(rgb(line)))
        .child(
            div()
                .size(px(14.))
                .flex_shrink_0()
                .flex()
                .justify_center()
                .items_center()
                .border_1()
                .border_color(rgb(if checked { ink } else { muted }))
                .bg(rgb(bg))
                .rounded(px(if radio { 7. } else { 3. }))
                .when(checked && radio, |s| {
                    s.child(div().rounded_full().size(px(8.)).bg(rgb(ink)))
                })
                .when(checked && !radio, |s| {
                    s.bg(rgb(ink)).text_color(rgb(bg)).child("✓")
                }),
        )
        .child(div().min_w_0().whitespace_normal().child(label))
        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
        .on_click(cx.listener(move |pad, _, w, cx| {
            if let Some(panel) = &mut pad.find {
                panel.reset();
                change(panel);
                if panel.tab == Incremental {
                    pad.search_extra(None, w, cx);
                }
                cx.notify();
            }
        }))
}

// Compact, named checkboxes beside the action buttons, as in Notepad++.
fn action_check(
    label: &'static str,
    checked: bool,
    colors: Colors,
    change: impl Fn(&mut Panel) + 'static,
    cx: &Context<Pad>,
) -> Stateful<Div> {
    div()
        .id(label)
        .role(Role::Button)
        .aria_label(label)
        .aria_selected(checked)
        .tooltip(move |w, cx| Tooltip::new(label).build(w, cx))
        .size(px(15.))
        .flex_shrink_0()
        .flex()
        .justify_center()
        .items_center()
        .rounded(px(3.))
        .cursor_pointer()
        .border_1()
        .border_color(rgb(colors.muted))
        .hover(move |d| d.border_color(rgb(colors.ink)))
        .when(checked, |d| {
            d.bg(rgb(colors.ink)).text_color(rgb(colors.bg)).child("✓")
        })
        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
        .on_click(cx.listener(move |pad, _, _, cx| {
            if let Some(panel) = &mut pad.find {
                change(panel);
                cx.notify();
            }
        }))
}

fn field(label: &'static str, input: impl IntoElement, narrow: bool) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .min_h(px(31.))
        .child(
            div()
                .flex_shrink_0()
                .w(label_width(narrow))
                .whitespace_normal()
                .text_right()
                .child(label),
        )
        .child(div().flex_1().min_w_0().child(input))
}

impl Pad {
    fn cycle_find_field(&mut self, reverse: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = self.find.as_ref() else {
            return;
        };
        let Some(next) = panel
            .tab
            .fields()
            .iter()
            .find(|f| f.input(panel).focus_handle(cx).is_focused(w))
            .and_then(|field| panel.tab.next_field(*field, reverse))
        else {
            return;
        };
        next.input(panel).update(cx, |field, cx| {
            field.focus(w, cx);
            field.select_all(w, cx);
        });
        w.prevent_default();
        cx.stop_propagation();
    }

    fn extra_panel(
        &self,
        panel: &Panel,
        extra: &Extra,
        bounds: Bounds<Pixels>,
        colors: Colors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tr = i18n::labels(self.settings.prefs.turkish);
        let frame = div()
            .id("extra-search")
            .capture_action(
                cx.listener(|p, _: &input::IndentInline, w, cx| p.cycle_find_field(false, w, cx)),
            )
            .capture_action(
                cx.listener(|p, _: &input::OutdentInline, w, cx| p.cycle_find_field(true, w, cx)),
            )
            .track_focus(extra.focus())
            .role(Role::Dialog)
            .aria_label(tr(panel.tab.title()))
            .absolute()
            .left(bounds.origin.x)
            .top(bounds.origin.y)
            .w(bounds.size.width)
            .h(bounds.size.height)
            .occlude()
            .shadow_lg()
            .rounded_md()
            .border_1()
            .border_color(rgb(colors.line))
            .bg(rgb(colors.bg))
            .text_color(rgb(colors.ink));
        let close = |label| {
            button(tr(label), false, colors)
                .aria_label(tr("Close search"))
                .on_click(cx.listener(|pad, _, w, cx| pad.hide_find(w, cx)))
        };
        match extra {
            Extra::Incremental { all, .. } => frame
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .px_2()
                .py_1()
                .child(close("×"))
                .child(
                    div().w(px(178.)).max_w_full().child(
                        Input::new(&panel.needle)
                            .aria_label(tr("Find"))
                            .cleanable(true),
                    ),
                )
                .child(
                    button(tr("‹"), false, colors)
                        .aria_label(tr("Find previous"))
                        .on_click(cx.listener(|pad, _, w, cx| pad.search_extra(Some(true), w, cx))),
                )
                .child(
                    button(tr("›"), false, colors)
                        .aria_label(tr("Find next"))
                        .on_click(
                            cx.listener(|pad, _, w, cx| pad.search_extra(Some(false), w, cx)),
                        ),
                )
                .child(option(
                    tr("Highlight all"),
                    *all,
                    false,
                    colors,
                    |panel| {
                        if let Some(Extra::Incremental { all, .. }) = &mut panel.extra {
                            *all = !*all;
                        }
                    },
                    cx,
                ))
                .child(option(
                    tr("Match case"),
                    panel.case,
                    false,
                    colors,
                    |panel| panel.case = !panel.case,
                    cx,
                ))
                .child(
                    div()
                        .id("incremental-search-status")
                        .max_w_full()
                        .truncate()
                        .text_color(rgb(colors.muted))
                        .child(i18n::message(&panel.message, self.settings.prefs.turkish)),
                )
                .into_any_element(),
            Extra::Characters { set, .. } => {
                let mut modes = div().flex().flex_col();
                for (label, mode) in [
                    ("ASCII (0–127)", CharacterSet::Ascii),
                    ("Non-ASCII (128 and higher)", CharacterSet::NonAscii),
                    ("Custom decimal range", CharacterSet::Custom),
                ] {
                    modes = modes.child(option(
                        tr(label),
                        *set == mode,
                        true,
                        colors,
                        move |panel| {
                            if let Some(extra) = &mut panel.extra {
                                extra.set_character_kind(mode);
                            }
                        },
                        cx,
                    ));
                }
                frame
                    .flex()
                    .flex_col()
                    .p_3()
                    .gap_2()
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .child(tr(panel.tab.title())),
                    )
                    .child(modes)
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(div().flex_1().child(
                                Input::new(&panel.needle).aria_label(tr("First code point")),
                            ))
                            .child(div().flex_1().child(
                                Input::new(&panel.replacement).aria_label(tr("Last code point")),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_4()
                            .child(option(
                                tr("Down"),
                                !panel.backward,
                                true,
                                colors,
                                |panel| panel.backward = false,
                                cx,
                            ))
                            .child(option(
                                tr("Up"),
                                panel.backward,
                                true,
                                colors,
                                |panel| panel.backward = true,
                                cx,
                            ))
                            .child(option(
                                tr("Wrap around"),
                                panel.wrap,
                                false,
                                colors,
                                |panel| panel.wrap = !panel.wrap,
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .id("character-search-status")
                            .flex_1()
                            .text_color(rgb(colors.muted))
                            .child(i18n::message(&panel.message, self.settings.prefs.turkish)),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap_2()
                            .child(close("Close"))
                            .child(button(tr("Find"), true, colors).on_click(
                                cx.listener(|pad, _, w, cx| pad.search_extra(Some(false), w, cx)),
                            )),
                    )
                    .into_any_element()
            }
        }
    }

    pub(in crate::editor) fn find_contains(&self, pos: Point<Pixels>, w: &Window) -> bool {
        self.find
            .as_ref()
            .is_some_and(|s| !s.collapsed && s.bounds(w).contains(&pos))
    }

    pub(in crate::editor) fn find_panel(
        &self,
        colors: Colors,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let tr = i18n::labels(self.settings.prefs.turkish);
        let panel = self.find.as_ref().filter(|s| !s.collapsed)?;
        let bounds = panel.bounds(w);
        if let Some(extra) = &panel.extra {
            return Some(self.extra_panel(panel, extra, bounds, colors, cx));
        }
        let Colors {
            bg,
            ink,
            line,
            muted,
            soft,
        } = colors;
        let narrow = bounds.size.width
            < px(if self.settings.prefs.turkish {
                618.
            } else {
                560.
            });
        let paged = self.tabs[self.active]
            .file
            .as_ref()
            .and_then(Source::page)
            .is_some();
        let tab = panel.tab;
        let refining = tab == TabKind::Results;
        let selection = panel.scope == Scope::Selection;
        let can_step = !selection
            && ((!paged && matches!(tab, Find | Replace))
                || (tab == Find && panel.scope == Scope::Page));
        let title = div()
            .flex()
            .items_center()
            .bg(rgb(soft))
            .h(px(32.))
            .flex_shrink_0()
            .px_3()
            .border_b_1()
            .border_color(rgb(line))
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .font_weight(FontWeight::MEDIUM)
                    .child(tr(tab.title()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |p, ev: &MouseDownEvent, w, _| {
                            w.prevent_default();
                            if let Some(s) = &mut p.find {
                                s.drag = Some(ev.position - bounds.origin);
                            }
                        }),
                    ),
            )
            .child(
                div()
                    .id("close-find")
                    .role(Role::Button)
                    .aria_label(tr("Close search"))
                    .text_size(px(17.))
                    .cursor_pointer()
                    .px_1()
                    .rounded_sm()
                    .hover(move |s| s.bg(rgb(line)))
                    .child("×")
                    .on_click(cx.listener(|p, _, w, cx| p.hide_find(w, cx))),
            );
        let tabs = div()
            .id("find-tabs")
            .max_h(px(82.))
            .overflow_y_scroll()
            .role(Role::TabList)
            .flex()
            .flex_wrap()
            .items_end()
            .px_3()
            .pt_2()
            .bg(rgb(soft))
            .flex_shrink_0()
            .children(
                [Find, Replace, Files, Projects, Mark]
                    .into_iter()
                    .map(|kind| {
                        let active = tab == kind;
                        div()
                            .id(kind.title())
                            .role(Role::Tab)
                            .max_w_full()
                            .whitespace_normal()
                            .flex_shrink_0()
                            .aria_label(tr(kind.title()))
                            .aria_selected(active)
                            .px(px(if narrow { 6. } else { 12. }))
                            .py_1()
                            .rounded_t_md()
                            .cursor_pointer()
                            .text_color(rgb(if active { ink } else { muted }))
                            .when(active, |s| s.bg(rgb(bg)).font_weight(FontWeight::MEDIUM))
                            .when(!active, |s| {
                                s.hover(move |s| s.text_color(rgb(ink)).bg(rgb(line)))
                            })
                            .child(tr(kind.title()))
                            .on_click(cx.listener(move |p, _, w, cx| p.show_find(kind, w, cx)))
                    }),
            );
        let mut pair = div()
            .flex()
            .flex_col()
            .min_h(px(if refining { 36. } else { 74. }))
            .gap_1()
            .child(field(
                tr("Find what:"),
                Field::Find.combo(
                    Input::new(&panel.needle)
                        .when(self.settings.prefs.find_mono, |i| {
                            i.font_family(self.settings.prefs.font.name())
                        })
                        .aria_label(tr("Find what"))
                        .cleanable(true),
                    tr,
                    cx,
                ),
                narrow,
            ));
        if matches!(tab, Replace | Files | Projects) {
            pair = pair.child(field(
                tr("Replace with:"),
                Field::Replace.combo(
                    Input::new(&panel.replacement)
                        .when(self.settings.prefs.find_mono, |i| {
                            i.font_family(self.settings.prefs.font.name())
                        })
                        .aria_label(tr("Replace with"))
                        .cleanable(true),
                    tr,
                    cx,
                ),
                narrow,
            ));
        }
        let mut fields = div().flex().flex_col().flex_shrink_0().gap_1().child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(pair.min_w_0().flex_1())
                .when(matches!(tab, Replace | Files | Projects), |d| {
                    d.child(Transfer::buttons(tr, cx))
                }),
        );
        let disk = matches!(tab, Files | Projects);
        if disk {
            fields = fields.child(field(
                tr("Filters:"),
                Field::Filters.combo(Input::new(&panel.filters).aria_label(tr("Filters")), tr, cx),
                narrow,
            ));
        }
        if tab == Files {
            fields = fields.child(field(
                tr("Directory:"),
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(div().flex_1().min_w_0().child(Field::Directory.combo(
                        Input::new(&panel.folder).aria_label(tr("Directory")),
                        tr,
                        cx,
                    )))
                    .child(
                        button(tr("…"), false, colors)
                            .aria_label(tr("Browse for directory"))
                            .on_click(cx.listener(|p, _, w, cx| p.folder_dialog(w, cx))),
                    )
                    .child(
                        button(tr("≪"), false, colors)
                            .aria_label(tr("Use current document directory"))
                            .on_click(cx.listener(|p, _, w, cx| {
                                let parent = p.tabs[p.active]
                                    .file
                                    .as_ref()
                                    .and_then(|f| f.path().parent());
                                if let Some(panel) = &mut p.find {
                                    panel.reset();
                                    if let Some(path) = parent {
                                        panel.folder.update(cx, |field, cx| {
                                            field.set_value(path.display().to_string(), w, cx)
                                        });
                                    } else {
                                        panel.message =
                                            "Save or open a file to use its directory".into();
                                    }
                                    cx.notify();
                                }
                            })),
                    ),
                narrow,
            ));
        }
        if tab == Projects {
            let mut list = div().flex().flex_col().pl_1().gap_1().mt_1();
            for (i, slot) in self.projects.slots.iter().enumerate() {
                let name = if slot.workspace.source.is_some() {
                    slot.title()
                } else if let Some(rspad::recovery::projects::Item::Group { name, .. }) =
                    slot.workspace.items.first()
                {
                    name.clone()
                } else {
                    tr("Add files or folders…").into()
                };
                let extra = if slot.workspace.items.len() > 1 {
                    format!("{} {}", slot.workspace.items.len(), tr("projects"))
                } else {
                    String::new()
                };
                list = list.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .w(label_width(narrow))
                                .text_right()
                                .text_color(rgb(muted))
                                .child(format!("Panel {}:", i + 1)),
                        )
                        .child(
                            div()
                                .id(("project-source", i))
                                .role(Role::Button)
                                .aria_label(format!(
                                    "{} · {}",
                                    tr("Add to"),
                                    tr(projects::NAMES[i])
                                ))
                                .flex_1()
                                .min_w_0()
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap_1()
                                .px_1()
                                .rounded_sm()
                                .hover(move |d| d.bg(rgb(soft)))
                                .child(div().flex_1().truncate().child(name))
                                .child(extra)
                                .child("+")
                                .on_click(
                                    cx.listener(move |p, _, w, cx| p.add_to_project(i, w, cx)),
                                ),
                        ),
                );
            }
            fields = fields.child(list);
        }
        if disk {
            let mut encoding = div()
                .flex()
                .flex_wrap()
                .gap_2()
                .items_center()
                .pl_1()
                .mt_1()
                .child(tr("Fallback encoding"));
            for (name, value) in [
                (tr("None"), None),
                ("Windows-1254", Some(Encoding::Turkish)),
                ("Windows-1252", Some(Encoding::Western)),
            ] {
                encoding = encoding.child(option(
                    name,
                    panel.fallback == value,
                    true,
                    colors,
                    move |p| p.fallback = value,
                    cx,
                ));
            }
            fields = fields.child(encoding);
        }
        let mut options = div()
            .flex()
            .flex_col()
            .justify_end()
            .min_h(px(if disk { 44. } else { 92. }))
            .pl_1();
        if refining {
            options = options.child(option(
                tr("Search only in found lines"),
                panel.only_found,
                false,
                colors,
                |s| s.only_found = !s.only_found,
                cx,
            ));
        }
        if tab == Mark {
            options = options
                .child(option(
                    tr("Purge for each search"),
                    panel.purge,
                    false,
                    colors,
                    |s| s.purge = !s.purge,
                    cx,
                ))
                .child(option(
                    tr("Bookmark line"),
                    panel.bookmark_lines,
                    false,
                    colors,
                    |s| s.bookmark_lines = !s.bookmark_lines,
                    cx,
                ));
        }
        if can_step {
            options = options.child(option(
                tr("Backward direction"),
                panel.backward,
                false,
                colors,
                |s| s.backward = !s.backward,
                cx,
            ));
        }
        options = options
            .child(option(
                tr("Match whole word only"),
                panel.word,
                false,
                colors,
                |s| s.word = !s.word,
                cx,
            ))
            .child(option(
                tr("Match case"),
                panel.case,
                false,
                colors,
                |s| s.case = !s.case,
                cx,
            ));
        if can_step {
            options = options.child(option(
                tr("Wrap around"),
                panel.wrap,
                false,
                colors,
                |s| s.wrap = !s.wrap,
                cx,
            ));
        }
        let mut checks = div().flex().flex_col().gap_1();
        if tab == Files {
            checks = checks
                .child(option(
                    tr("In all sub-folders"),
                    panel.recursive,
                    false,
                    colors,
                    |s| s.recursive = !s.recursive,
                    cx,
                ))
                .child(option(
                    tr("In hidden folders"),
                    panel.hidden,
                    false,
                    colors,
                    |s| s.hidden = !s.hidden,
                    cx,
                ));
        }
        if tab == Projects {
            for (i, name) in projects::NAMES.into_iter().enumerate() {
                checks = checks.child(option(
                    tr(name),
                    panel.projects[i],
                    false,
                    colors,
                    move |s| s.projects[i] = !s.projects[i],
                    cx,
                ));
            }
        }
        if !disk && !refining {
            checks = checks.child(option(
                tr("In selection"),
                selection,
                false,
                colors,
                |s| {
                    s.scope = if s.scope == Scope::Selection {
                        Scope::Document
                    } else {
                        Scope::Selection
                    };
                },
                cx,
            ));
        }
        if tab == Find && paged {
            checks = checks.child(option(
                tr("Current page only"),
                panel.scope == Scope::Page,
                false,
                colors,
                |s| {
                    s.scope = if s.scope == Scope::Page {
                        Scope::Document
                    } else {
                        Scope::Page
                    };
                },
                cx,
            ));
        }
        let mut modes = div()
            .flex()
            .flex_col()
            .border_1()
            .rounded_md()
            .border_color(rgb(line))
            .px_2()
            .py_1()
            .mt_1()
            .child(
                div()
                    .text_color(rgb(muted))
                    .text_size(px(11.))
                    .child(tr("Search Mode")),
            );
        for (label, mode) in [
            ("Normal", Mode::Literal),
            (r"Extended (\n, \r, \t)", Mode::Escaped),
            ("Regular expression", Mode::Regex),
        ] {
            let choice = option(
                tr(label),
                panel.mode == mode,
                true,
                colors,
                move |s| s.mode = mode,
                cx,
            );
            if mode == Mode::Regex && panel.mode == mode {
                modes = modes.child(div().flex().flex_wrap().gap_x_3().child(choice).child(
                    option(
                        tr(". matches newline"),
                        panel.dot_all,
                        false,
                        colors,
                        |s| s.dot_all = !s.dot_all,
                        cx,
                    ),
                ));
            } else {
                modes = modes.child(choice);
            }
        }
        let mut checks = Some(checks);
        let side_checks = if disk { checks.take() } else { None };
        let stacked = stack_fields(bounds.size.width) && !refining;
        let mut fields = Some(fields);
        let left = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .children(if stacked { None } else { fields.take() })
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h(px(if disk { 46. } else { 97. }))
                    .items_end()
                    .justify_between()
                    .when(narrow, |s| s.flex_col().items_start())
                    .child(options)
                    .child(
                        div()
                            .when(!narrow && !disk, |s| s.self_start().pt_1())
                            .children(checks),
                    ),
            )
            .child(modes);
        let mut right = div()
            .flex()
            .flex_col()
            .w(action_width(narrow))
            .flex_shrink_0()
            .gap_1();
        let run = |label, primary, action| {
            button(tr(label), primary, colors)
                .on_click(cx.listener(move |p, _, w, cx| p.search(action, w, cx)))
        };
        if self.writing_files {
            right = right.child(tr("Saving files…"));
        } else if panel.job.is_some() {
            right = right.child(button(tr("Stop"), true, colors).on_click(cx.listener(
                |p, _, _, cx| {
                    if let Some(s) = &mut p.find {
                        s.reset();
                        cx.notify();
                    }
                },
            )));
        } else {
            if can_step {
                let find = if panel.two_buttons {
                    let step = |icon: &'static str, label: &'static str, backward: bool| {
                        button(icon, !backward, colors)
                            .aria_label(tr(label))
                            .tooltip(move |w, cx| Tooltip::new(tr(label)).build(w, cx))
                            .flex_1()
                            .on_click(cx.listener(move |p, _, w, cx| {
                                p.search_directed(SearchAction::Step, Some(backward), w, cx);
                            }))
                    };
                    div()
                        .flex()
                        .gap_1()
                        .flex_1()
                        .child(step("▲", "Find Previous", true))
                        .child(step("▼", "Find Next", false))
                        .into_any_element()
                } else {
                    run(
                        if panel.backward {
                            "Find Previous"
                        } else {
                            "Find Next"
                        },
                        true,
                        SearchAction::Step,
                    )
                    .flex_1()
                    .into_any_element()
                };
                right = right.child(div().flex().items_center().gap_1().child(find).child(
                    action_check(
                        tr("Two find buttons"),
                        panel.two_buttons,
                        colors,
                        |p| p.two_buttons = !p.two_buttons,
                        cx,
                    ),
                ));
            }
            match tab {
                TabKind::Results => {
                    right = right.child(run("Find All", true, SearchAction::Find));
                }
                Find => {
                    if !paged || panel.scope != Scope::Document {
                        right = right.child(run("Count", false, SearchAction::Count));
                    }
                    right = right
                        .child(run(
                            match panel.scope {
                                Scope::Selection => "Find All in Selection",
                                Scope::Page if paged => "Find All on Page",
                                _ if paged => "Find All in All Pages",
                                _ => "Find All in Current Document",
                            },
                            !can_step,
                            SearchAction::Find,
                        ))
                        .child(run(
                            "Find All in All Opened Documents",
                            false,
                            SearchAction::AllTabs,
                        ));
                }
                Replace if !paged => {
                    if can_step {
                        right = right.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(run("Replace", false, SearchAction::ReplaceOne).flex_1())
                                .child(action_check(
                                    tr("Replace and stop"),
                                    panel.replace_stop,
                                    colors,
                                    |p| p.replace_stop = !p.replace_stop,
                                    cx,
                                )),
                        );
                    }
                    right = right.child(run("Replace All", !can_step, SearchAction::Replace));
                    if !selection {
                        right = right.child(run(
                            "Replace All in All Opened Documents",
                            false,
                            SearchAction::ReplaceTabs,
                        ));
                    }
                }
                Files | Projects => {
                    right = right
                        .child(run("Find All", true, SearchAction::Find))
                        .child(run(
                            if tab == Files {
                                "Replace in Files"
                            } else {
                                "Replace in Projects"
                            },
                            false,
                            SearchAction::ReplaceDisk,
                        ))
                }
                Mark if !paged => {
                    right = right
                        .child(run("Mark All", true, SearchAction::Mark))
                        .child(
                            button(tr("Clear All Marks"), false, colors)
                                .on_click(cx.listener(|p, _, _, cx| p.clear_find_marks(cx))),
                        )
                        .child(
                            button(tr("Copy Marked Text"), false, colors)
                                .on_click(cx.listener(|p, _, _, cx| p.copy_find_marks(cx))),
                        );
                }
                _ => {
                    right = right.child(
                        div()
                            .text_color(rgb(muted))
                            .child(tr("Paged files are read-only.")),
                    )
                }
            }
        }
        let transparency = div()
            .flex()
            .flex_col()
            .border_1()
            .rounded_md()
            .border_color(rgb(line))
            .px_2()
            .py_1()
            .mt_1()
            .child(option(
                tr("Transparency"),
                panel.transparency,
                false,
                colors,
                |s| s.transparency = !s.transparency,
                cx,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .when(!panel.transparency, |s| s.opacity(0.55))
                    .child(option(
                        tr("On losing focus"),
                        !panel.always,
                        true,
                        colors,
                        |s| {
                            s.transparency = true;
                            s.always = false;
                        },
                        cx,
                    ))
                    .child(option(
                        tr("Always"),
                        panel.always,
                        true,
                        colors,
                        |s| {
                            s.transparency = true;
                            s.always = true;
                        },
                        cx,
                    )),
            )
            .child(
                div().px_2().py_1().child(
                    Slider::new(&panel.opacity)
                        .disabled(!panel.transparency)
                        .accessibility_label(tr("Opacity")),
                ),
            );
        right = right.child(div().flex_1()).children(side_checks).child(
            button(tr("Close"), false, colors)
                .on_click(cx.listener(|p, _, w, cx| p.hide_find(w, cx))),
        );
        if !refining {
            right = right.child(transparency);
        }
        let fade = panel.transparency
            && (panel.always || self.tabs[self.active].editor.focus_handle(cx).is_focused(w));
        let hint = match tab {
            Find => "Find text in the active document or all open tabs.",
            Replace => "Replace a selected match or find the next one.",
            Files => "Separate filters with semicolons. Disk replacement skips open files.",
            Projects => {
                "Add files or folders on the left. Check the panels to include on the right."
            }
            Mark => "Highlight matching text in the active document.",
            TabKind::Results if panel.only_found => "Search the full lines in these results.",
            TabKind::Results => "Search all text in the listed documents.",
            Incremental | TabKind::CharacterRange => unreachable!(),
        };
        let message = if panel.message.is_empty() {
            tr(hint).to_owned()
        } else {
            i18n::message(&panel.message, self.settings.prefs.turkish)
        };
        let content = div()
            .id("find-form")
            .overflow_x_scroll()
            .overflow_y_scroll()
            .min_h_0()
            .flex_1()
            .child(
                div()
                    .flex()
                    .w_full()
                    .min_w_0()
                    .min_h(px(if refining { 250. } else { 311. }))
                    .p(form_spacing(bounds.size.width))
                    .gap(form_spacing(bounds.size.width))
                    .flex_col()
                    .children(fields)
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .gap(form_spacing(bounds.size.width))
                            .child(left)
                            .child(right),
                    ),
            );
        Some(
            div()
                .id("search-dialog")
                .capture_action(
                    cx.listener(|p, _: &input::IndentInline, w, cx| {
                        p.cycle_find_field(false, w, cx)
                    }),
                )
                .capture_action(
                    cx.listener(|p, _: &input::OutdentInline, w, cx| {
                        p.cycle_find_field(true, w, cx)
                    }),
                )
                .when(fade, |s| {
                    s.opacity(panel.opacity.read(cx).value().start() / 100.)
                })
                .role(Role::Dialog)
                .aria_label(tr(tab.title()))
                .absolute()
                .left(bounds.origin.x)
                .top(bounds.origin.y)
                .w(bounds.size.width)
                .h(bounds.size.height)
                .occlude()
                .shadow_lg()
                .rounded_lg()
                .overflow_hidden()
                .border_1()
                .border_color(rgb(line))
                .bg(rgb(bg))
                .flex()
                .flex_col()
                .on_mouse_move(cx.listener(|p, ev: &MouseMoveEvent, _, cx| {
                    if let Some(s) = &mut p.find
                        && let Some(delta) = s.drag
                        && ev.dragging()
                    {
                        s.position = Some(ev.position - delta);
                        cx.notify();
                    }
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|p, _, _, _| {
                        if let Some(s) = &mut p.find {
                            s.drag = None;
                        }
                    }),
                )
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(|p, _, _, _| {
                        if let Some(s) = &mut p.find {
                            s.drag = None;
                        }
                    }),
                )
                .child(title)
                .when(!refining, |s| s.child(tabs))
                .child(content)
                .child(
                    div()
                        .flex_shrink_0()
                        .bg(rgb(soft))
                        .border_t_1()
                        .border_color(rgb(line))
                        .px_3()
                        .py_1()
                        .text_color(rgb(muted))
                        .truncate()
                        .id("find-status")
                        .aria_label(message.clone())
                        .child(message.clone())
                        .tooltip(move |w, cx| Tooltip::new(message.clone()).build(w, cx)),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod layout_tests {
    use super::{
        Field, TabKind, TabKind::*, action_width, form_spacing, label_width, px, stack_fields,
    };
    #[test]
    fn tab_order_only_visits_visible_search_inputs() {
        for kind in [
            Find,
            Replace,
            Files,
            Projects,
            Mark,
            Incremental,
            TabKind::CharacterRange,
            TabKind::Results,
        ] {
            let fields = kind.fields();
            for &field in fields {
                if fields.len() == 1 {
                    assert_eq!(kind.next_field(field, false), None);
                } else {
                    let next = kind.next_field(field, false).unwrap();
                    assert_ne!(next, field);
                    assert_eq!(kind.next_field(next, true), Some(field));
                }
            }
        }
        assert_eq!(
            Files.next_field(Field::Filters, false),
            Some(Field::Directory)
        );
        assert_eq!(Files.next_field(Field::Find, true), Some(Field::Directory));
        assert_eq!(
            Projects.next_field(Field::Filters, false),
            Some(Field::Find)
        );
        assert_eq!(Projects.next_field(Field::Directory, false), None);
        assert_eq!(Replace.next_field(Field::Find, false), Some(Field::Replace));
    }
    #[test]
    fn find_form_fits_minimum_and_regular_windows() {
        for window in (440..=1000).map(|v| v as f32) {
            let narrow = window - 16. < 560.;
            let width = px(656.).min(px(window - 16.));
            // Account for both insets, the column gap and the field's own controls.
            let input = width
                - form_spacing(width) * 2.
                - if stack_fields(width) {px(0.)} else {action_width(narrow)+form_spacing(width)}
                - label_width(narrow)
                - px(10.) // dialog borders and label gap
                - px(24.) // history menu
                - px(72.); // directory buttons and their gaps
            assert!(input >= px(160.));
        }
    }
}
