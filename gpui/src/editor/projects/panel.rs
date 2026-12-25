use super::*;
use crate::editor::i18n;
use chrome::Colors;
use gpui_kit::assets::IconName as I;
use gpui_kit::component::{
    Icon, Sizable,
    button::{Button, ButtonVariants},
    menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem},
    tooltip::Tooltip,
};

#[derive(Clone)]
struct BranchDrag {
    index: usize,
    revision: u64,
    from: Route,
    label: String,
}

impl Render for BranchDrag {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::current(cx);
        div()
            .rounded_md()
            .py_1()
            .px_2()
            .shadow_md()
            .border_1()
            .border_color(rgb(c.line))
            .bg(rgb(c.soft))
            .text_color(rgb(c.ink))
            .text_sm()
            .child(self.label.clone())
    }
}

#[derive(Clone)]
struct MenuTarget {
    pad: WeakEntity<Pad>,
    index: usize,
    revision: u64,
    route: Route,
}

impl MenuTarget {
    fn item(&self, label: &'static str, cmd: Command, enabled: bool) -> PopupMenuItem {
        let target = self.clone();
        PopupMenuItem::new(label)
            .disabled(!enabled)
            .on_click(move |_, w, cx| {
                let route = target.route.clone();
                let _ = target.pad.update(cx, |p, cx| {
                    if p.projects.visible == Some(target.index)
                        && p.projects.slots[target.index].revision == target.revision
                    {
                        p.project_command(target.index, route, cmd, w, cx);
                    }
                });
            })
    }

    fn menu(&self, menu: PopupMenu, workspace: bool, cx: &App) -> PopupMenu {
        let Some(pad) = self.pad.upgrade() else {
            return menu;
        };
        let slot = &pad.read(cx).projects.slots[self.index];
        let menu = menu.min_w(px(206.));
        if workspace {
            return menu
                .item(self.item("New Workspace", New, true))
                .item(self.item("Open Workspace…", Open, true))
                .item(self.item("Reload Workspace", Reload, slot.workspace.source.is_some()))
                .separator()
                .item(self.item("Save", Save, true))
                .item(self.item("Save As…", SaveAs, true))
                .item(self.item("Save a Copy As…", CopyAs, true))
                .separator()
                .item(self.item("Add New Project", AddProject, true))
                .separator()
                .item(self.item("Find in Projects…", Search, !slot.is_empty()));
        }
        let Some((&i, parent)) = self.route.split_last() else {
            return menu.item(self.item("Add New Project", AddProject, true));
        };
        let siblings = match tree::get(&slot.workspace.items, parent) {
            Some(Item::Group { items, .. }) => items,
            _ => &slot.workspace.items,
        };
        let menu = menu
            .item(self.item("Move Up", Up, i > 0))
            .item(self.item("Move Down", Down, i + 1 < siblings.len()))
            .separator();
        let menu = match siblings.get(i) {
            Some(Item::Group { .. }) => menu
                .item(self.item("Rename", RenameItem, true))
                .item(self.item("Add Folder", AddFolder, true))
                .item(self.item("Add Files…", AddFiles, true))
                .item(self.item("Add Files from Directory…", ImportDir, true)),
            Some(Item::File(_)) => menu.item(self.item("Modify File Path…", Relink, true)),
            Some(Item::Directory(_)) => {
                menu.item(self.item("Import Folder Contents", ExpandDirectory, true))
            }
            None => return menu,
        };
        menu.item(self.item("Remove", Remove, true))
    }
}

impl Pad {
    fn project_row(
        &self,
        index: usize,
        row: usize,
        colors: Colors,
        cx: &Context<Self>,
    ) -> AnyElement {
        let slot = &self.projects.slots[index];
        let Some(route) = slot.rows.get(row).cloned() else {
            return div().into_any_element();
        };
        let item = tree::get(&slot.workspace.items, &route);
        let folded = slot.folded.contains(&route);
        let (name, icon, branch, tip) = match item {
            None => {
                let name = slot.title();
                let tip = slot
                    .workspace
                    .source
                    .as_ref()
                    .map(|s| s.path().display().to_string())
                    .unwrap_or_else(|| name.clone());
                let name = if slot.workspace.dirty {
                    format!("* {name}")
                } else {
                    name
                };
                (name, I::FolderTree, !slot.workspace.items.is_empty(), tip)
            }
            Some(Item::Group { name, items }) => {
                let icon = if route.len() == 1 {
                    I::Package
                } else if folded || items.is_empty() {
                    I::Folder
                } else {
                    I::FolderOpen
                };
                (name.clone(), icon, !items.is_empty(), name.clone())
            }
            Some(Item::File(path)) => (
                tree::label(path),
                I::FileText,
                false,
                path.display().to_string(),
            ),
            Some(Item::Directory(path)) => (
                format!("{} ↗", tree::label(path)),
                I::Folder,
                false,
                format!("Live folder · {}", path.display()),
            ),
        };
        let target = MenuTarget {
            pad: cx.weak_entity(),
            index,
            revision: slot.revision,
            route: route.clone(),
        };
        let selected = slot.selected == route;
        let action_route = route.clone();
        let drop_route = route.clone();
        let accept = route.clone();
        let revision = slot.revision;
        let indent = (route.len() as f32 * 14.).min(118.);
        let disclosure = div()
            .id(("project-fold", row))
            .flex_shrink_0()
            .size(px(16.))
            .flex()
            .items_center()
            .justify_center()
            .when(branch, |d| {
                d.role(Role::Button)
                    .aria_label(if folded { "Expand" } else { "Collapse" })
                    .cursor_pointer()
                    .child(
                        Icon::new(if folded {
                            I::ChevronRight
                        } else {
                            I::ChevronDown
                        })
                        .size(px(13.)),
                    )
                    .on_click(cx.listener(move |p, _, _, cx| {
                        cx.stop_propagation();
                        let slot = &mut p.projects.slots[index];
                        slot.selected = action_route.clone();
                        slot.toggle(&action_route);
                        cx.notify();
                    }))
            });
        div()
            .id(("project-entry", row))
            .role(Role::Button)
            .aria_label(name.clone())
            .aria_selected(selected)
            .w_full()
            .when(route.len() > 1 && !slot.busy, |d| {
                d.on_drag(
                    BranchDrag {
                        index,
                        revision,
                        from: route.clone(),
                        label: name.clone(),
                    },
                    |drag, _, _, cx| cx.new(|_| drag.clone()),
                )
            })
            .when(
                matches!(item, Some(Item::Group { .. })) && !slot.busy,
                |d| {
                    d.can_drop(move |value, _, _| {
                        value.downcast_ref::<BranchDrag>().is_some_and(|drag| {
                            drag.index == index
                                && drag.revision == revision
                                && !accept.starts_with(&drag.from)
                        })
                    })
                    .drag_over::<BranchDrag>(move |d, _, _, _| {
                        d.bg(rgb(colors.line))
                            .border_1()
                            .border_color(rgb(colors.muted))
                    })
                    .on_drop(cx.listener(
                        move |p, drag: &BranchDrag, _, cx| {
                            let slot = &mut p.projects.slots[index];
                            if slot.busy || drag.index != index || slot.revision != drag.revision {
                                return;
                            }
                            match tree::relocate(&mut slot.workspace.items, &drag.from, &drop_route)
                            {
                                Ok(route) => {
                                    slot.selected = route;
                                    p.projects.rename = None;
                                    p.status = format!("Moved {} in workspace", drag.label);
                                    p.project_changed(index, cx);
                                }
                                Err(e) => {
                                    p.status = e.into();
                                    cx.notify();
                                }
                            }
                        },
                    ))
                },
            )
            .h(px(23.))
            .pl(px(3. + indent))
            .pr_1()
            .flex()
            .items_center()
            .gap_1()
            .cursor_pointer()
            .when(selected, |s| s.bg(rgb(colors.line)))
            .when(!selected, |s| s.hover(move |d| d.bg(rgb(colors.soft))))
            .child(disclosure)
            .child(Icon::new(icon).size(px(15.)).text_color(rgb(
                if item.is_some() && route.len() > 1 {
                    colors.muted
                } else {
                    colors.ink
                },
            )))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .when(route.len() <= 1, |s| s.font_weight(FontWeight::MEDIUM))
                    .child(name),
            )
            .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
            .on_click(cx.listener(move |p, ev: &ClickEvent, w, cx| {
                let slot = &mut p.projects.slots[index];
                slot.selected = route.clone();
                if ev.click_count() >= 2 {
                    if branch {
                        slot.toggle(&route)
                    } else if let Some(Item::File(path)) = tree::get(&slot.workspace.items, &route)
                    {
                        if path.is_absolute() && !path.to_string_lossy().starts_with("//") {
                            let path = path.clone();
                            p.open(path, w, cx)
                        } else {
                            p.status =
                                "Choose Edit → Modify File Path to link this file on Mac".into()
                        }
                    } else if matches!(
                        tree::get(&slot.workspace.items, &route),
                        Some(Item::Directory(_))
                    ) {
                        p.project_command(index, route.clone(), Search, w, cx);
                    }
                }
                cx.notify();
            }))
            .context_menu(move |menu, _, cx| target.menu(menu, target.route.is_empty(), cx))
            .into_any_element()
    }

    pub(in crate::editor) fn project_panel(
        &self,
        colors: Colors,
        w: &Window,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let tr = i18n::labels(self.settings.prefs.turkish);
        let index = self.projects.visible?;
        let slot = &self.projects.slots[index];
        let Colors {
            soft,
            ink,
            line,
            bg,
            ..
        } = colors;
        let header = div()
            .flex()
            .items_center()
            .h(px(29.))
            .px_2()
            .bg(rgb(soft))
            .border_b_1()
            .border_color(rgb(line))
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::MEDIUM)
                    .truncate()
                    .child(tr(NAMES[index])),
            )
            .child(
                div()
                    .id("close-project")
                    .role(Role::Button)
                    .aria_label(i18n::labels(self.settings.prefs.turkish)(
                        "Close project panel",
                    ))
                    .cursor_pointer()
                    .px_1()
                    .rounded_sm()
                    .hover(move |d| d.bg(rgb(line)))
                    .child("×")
                    .on_click(cx.listener(|p, _, w, cx| {
                        p.cancel_project_name(w, cx);
                        p.projects.visible = None;
                        cx.notify()
                    })),
            );
        let bar = div()
            .flex()
            .items_center()
            .h(px(29.))
            .px_1()
            .gap_1()
            .border_b_1()
            .border_color(rgb(line))
            .bg(rgb(soft))
            .children([("Workspace", true), ("Edit", false)].into_iter().map(
                |(label, workspace)| {
                    let target = MenuTarget {
                        pad: cx.weak_entity(),
                        index,
                        revision: slot.revision,
                        route: slot.selected.clone(),
                    };
                    Button::new(("project-menu", usize::from(workspace)))
                        .ghost()
                        .xsmall()
                        .compact()
                        .label(label)
                        .dropdown_menu(move |menu, _, cx| target.menu(menu, workspace, cx))
                },
            ))
            .when(slot.busy, |s| s.child("…"));
        let rename = self.projects.rename.as_ref().map(|edit| {
            div()
                .flex()
                .items_center()
                .p_1()
                .gap_1()
                .border_b_1()
                .border_color(rgb(line))
                .child(
                    div().min_w_0().flex_1().child(
                        Input::new(&edit.field)
                            .aria_label(i18n::labels(self.settings.prefs.turkish)(
                                "Project or folder name",
                            ))
                            .small(),
                    ),
                )
                .child(
                    div()
                        .id("commit-name")
                        .role(Role::Button)
                        .aria_label(i18n::labels(self.settings.prefs.turkish)("Confirm name"))
                        .cursor_pointer()
                        .px_1()
                        .child("✓")
                        .on_click(cx.listener(|p, _, w, cx| p.commit_project_name(w, cx))),
                )
        });
        let list = uniform_list(
            ("project-tree", index),
            slot.rows.len(),
            cx.processor(move |p, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|row| p.project_row(index, row, colors, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .flex_1()
        .min_h_0()
        .w_full();
        let tabs = div()
            .flex()
            .items_center()
            .h(px(27.))
            .bg(rgb(soft))
            .border_t_1()
            .border_color(rgb(line))
            .children(NAMES.into_iter().enumerate().map(|(i, name)| {
                div()
                    .id(("project-tab", i))
                    .role(Role::Tab)
                    .aria_label(tr(name))
                    .aria_selected(i == index)
                    .px_2()
                    .h_full()
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .when(i == index, |d| {
                        d.bg(rgb(bg)).font_weight(FontWeight::MEDIUM)
                    })
                    .when(i != index, |d| d.hover(move |s| s.bg(rgb(line))))
                    .child(if i == index {
                        tr(name).to_owned()
                    } else {
                        (i + 1).to_string()
                    })
                    .on_click(cx.listener(move |p, _, _, cx| p.show_project(i, cx)))
            }));
        Some(
            div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .w(px(242.).min(chrome::viewport(w).width * 0.42))
                .bg(rgb(bg))
                .text_color(rgb(ink))
                .border_r_1()
                .border_color(rgb(line))
                .child(header)
                .child(bar)
                .children(rename)
                .child(list)
                .child(tabs)
                .into_any_element(),
        )
    }
}
