use super::*;
use chrome::Colors;

pub(super) const NAMES: [&str; 3] = ["Project Panel 1", "Project Panel 2", "Project Panel 3"];

#[derive(Default)]
pub(super) struct Projects {
    pub groups: [Vec<PathBuf>; 3],
    visible: Option<usize>,
}

impl Pad {
    pub(super) fn show_project(&mut self, slot: usize, cx: &mut Context<Self>) {
        self.projects.visible = Some(slot);
        cx.notify();
    }

    fn project_changed(&mut self, slot: usize, cx: &mut Context<Self>) {
        if let Some(panel) = &mut self.find {
            panel.project_changed(slot, !self.projects.groups[slot].is_empty());
        }
        self.schedule(cx);
        cx.notify();
    }

    pub(super) fn add_to_project(&mut self, slot: usize, w: &mut Window, cx: &mut Context<Self>) {
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: true,
            multiple: true,
            prompt: Some("Add to Project".into()),
        });
        cx.spawn_in(w, async move |view, cx| {
            if let Ok(Ok(Some(paths))) = prompt.await {
                let _ = view.update_in(cx, |p, _, cx| {
                    let group = &mut p.projects.groups[slot];
                    for path in paths {
                        if !group.contains(&path) {
                            group.push(path)
                        }
                    }
                    p.project_changed(slot, cx);
                    p.show_project(slot, cx);
                });
            }
        })
        .detach();
    }

    pub(super) fn project_panel(
        &self,
        colors: Colors,
        w: &Window,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let slot = self.projects.visible?;
        let group = &self.projects.groups[slot];
        let Colors {
            soft,
            ink,
            line,
            muted,
            ..
        } = colors;
        let action = |label: &'static str| {
            div()
                .id(label)
                .role(Role::Button)
                .aria_label(label)
                .cursor_pointer()
                .rounded_sm()
                .px_1()
                .py_1()
                .hover(move |s| s.bg(rgb(line)))
                .child(label)
        };
        let header = div()
            .flex()
            .items_center()
            .p_1()
            .border_b_1()
            .border_color(rgb(line))
            .child(
                div()
                    .flex_1()
                    .pl_1()
                    .font_weight(FontWeight::MEDIUM)
                    .child(NAMES[slot]),
            )
            .child(action("×").on_click(cx.listener(|p, _, _, cx| {
                p.projects.visible = None;
                cx.notify()
            })));
        let bar = div()
            .flex()
            .items_center()
            .p_1()
            .gap_1()
            .child(
                action("+ Add…")
                    .on_click(cx.listener(move |p, _, w, cx| p.add_to_project(slot, w, cx))),
            )
            .child(
                action("Find in Projects").on_click(cx.listener(move |p, _, w, cx| {
                    p.show_find(find::TabKind::Projects, w, cx);
                    if let Some(panel) = &mut p.find {
                        panel.select_project(slot);
                    }
                })),
            );
        let list = div()
            .id(("project-members", slot))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .when(group.is_empty(), |d| {
                d.child(
                    div()
                        .p_2()
                        .text_color(rgb(muted))
                        .child("Add files or folders to this workspace."),
                )
            })
            .children(group.iter().enumerate().map(|(i, path)| {
                let path = path.clone();
                let name = path
                    .file_name()
                    .unwrap_or(path.as_os_str())
                    .to_string_lossy()
                    .to_string();
                let full = path.display().to_string();
                div()
                    .flex()
                    .items_center()
                    .px_1()
                    .hover(move |s| s.bg(rgb(line)))
                    .child(
                        div()
                            .id(("member", i))
                            .role(Role::Button)
                            .aria_label(full.clone())
                            .flex_1()
                            .min_w_0()
                            .cursor_pointer()
                            .p_1()
                            .child(div().truncate().child(name))
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .text_color(rgb(muted))
                                    .truncate()
                                    .child(full),
                            )
                            .on_click(cx.listener(move |p, _, w, cx| {
                                if path.is_dir() {
                                    p.show_find(find::TabKind::Projects, w, cx);
                                    if let Some(panel) = &mut p.find {
                                        panel.select_project(slot);
                                    }
                                } else {
                                    p.open(path.clone(), w, cx)
                                }
                            })),
                    )
                    .child(
                        div()
                            .id(("remove-member", i))
                            .role(Role::Button)
                            .aria_label("Remove from project")
                            .cursor_pointer()
                            .p_1()
                            .child("−")
                            .on_click(cx.listener(move |p, _, _, cx| {
                                p.projects.groups[slot].remove(i);
                                p.project_changed(slot, cx);
                            })),
                    )
            }));
        let tabs = div()
            .flex()
            .gap_1()
            .p_1()
            .border_t_1()
            .border_color(rgb(line))
            .children(["1", "2", "3"].into_iter().enumerate().map(|(i, label)| {
                action(label)
                    .aria_label(NAMES[i])
                    .aria_selected(i == slot)
                    .px_3()
                    .when(i == slot, |d| d.bg(rgb(line)))
                    .on_click(cx.listener(move |p, _, _, cx| p.show_project(i, cx)))
            }));
        Some(
            div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .w(px(224.).min(w.viewport_size().width * 0.4))
                .bg(rgb(soft))
                .text_color(rgb(ink))
                .border_r_1()
                .border_color(rgb(line))
                .child(header)
                .child(bar)
                .child(list)
                .child(tabs)
                .into_any_element(),
        )
    }
}
