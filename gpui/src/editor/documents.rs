//! The document list is a view of open tabs. Sorting here never reorders tabs.
use super::*;
use gpui_kit::component::{
    menu::{ContextMenuExt, PopupMenuItem},
    tooltip::Tooltip,
};
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Column {
    Name,
    Extension,
    Path,
}

#[derive(Default)]
pub(super) struct Documents {
    pub visible: bool,
    sort: Option<(Column, bool)>,
    scroll: UniformListScrollHandle,
    last: Option<(EntityId, usize)>,
}

impl Documents {
    fn cycle(&mut self, column: Column) {
        self.sort = match self.sort {
            Some((c, false)) if c == column => Some((c, true)),
            Some((c, true)) if c == column => None,
            _ => Some((column, false)),
        };
        self.last = None;
    }
}

fn parts(title: &str, ext: bool) -> (&str, &str) {
    if ext && let Some(suffix) = Path::new(title).extension().and_then(|v| v.to_str()) {
        title.split_at(title.len() - suffix.len() - 1)
    } else {
        (title, "")
    }
}

fn directory(t: &Tab) -> &str {
    t.file
        .as_ref()
        .and_then(|s| s.path().parent())
        .and_then(Path::to_str)
        .unwrap_or("")
}

impl Pad {
    pub(super) fn toggle_documents(&mut self, cx: &mut Context<Self>) {
        self.reveal_panels();
        self.documents.visible = !self.documents.visible;
        self.documents.last = None;
        if self.documents.visible {
            self.folders.hide();
            self.projects.hide();
        }
        self.frame.dirty = true;
        cx.notify();
    }

    fn document_item(
        &self,
        index: usize,
        colors: chrome::Colors,
        cx: &Context<Self>,
    ) -> AnyElement {
        let t = &self.tabs[index];
        let id = t.editor.entity_id();
        let active = index == self.active;
        let prefs = self.settings.prefs;
        let (name, ext) = parts(&t.title, prefs.list_ext);
        let full = t
            .file
            .as_ref()
            .map(|s| s.path().display().to_string())
            .unwrap_or_else(|| t.title.clone());
        let target = cx.weak_entity();
        let saved = t.file.is_some();
        let hint = full.clone();
        div()
            .id(("document", index))
            .role(Role::Button)
            .aria_selected(active)
            .aria_label(full)
            .w_full()
            .h(px(23.))
            .flex()
            .items_center()
            .cursor_pointer()
            .when(active, |s| s.bg(rgb(colors.line)))
            .when(!active, |s| s.hover(move |s| s.bg(rgb(colors.soft))))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .gap_1()
                    .px_1()
                    .items_center()
                    .child(
                        div()
                            .w(px(12.))
                            .flex_shrink_0()
                            .text_center()
                            .text_color(rgb(if t.dirty() { 0xe4783d } else { colors.muted }))
                            .child(if t.dirty() {
                                "●"
                            } else if t.file.as_ref().and_then(Source::page).is_some() {
                                "◇"
                            } else {
                                "□"
                            }),
                    )
                    .child(div().flex_1().truncate().child(name.to_owned())),
            )
            .when(prefs.list_ext, |s| {
                s.child(div().w(px(53.)).px_1().truncate().child(ext.to_owned()))
            })
            .when(prefs.list_path, |s| {
                s.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .px_1()
                        .truncate()
                        .text_color(rgb(colors.muted))
                        .child(directory(t).to_owned()),
                )
            })
            .tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
            .on_click(cx.listener(move |p, _, w, cx| {
                cx.stop_propagation();
                p.activate(id, w, cx)
            }))
            .context_menu(move |menu, _, _| {
                let item = |title: &'static str| {
                    let target = target.clone();
                    PopupMenuItem::new(title).on_click(move |_, w, cx| {
                        let _ = target.update(cx, |p, cx| {
                            let Some(i) = p.tabs.iter().position(|t| t.editor.entity_id() == id)
                            else {
                                return;
                            };
                            match title {
                                "Close" => {
                                    p.select(i, w, cx);
                                    p.close(w, cx);
                                }
                                "Rename…" => {
                                    p.select(i, w, cx);
                                    p.rename_file(w, cx);
                                }
                                "Save a Copy As…" => {
                                    p.select(i, w, cx);
                                    p.save(super::SaveMode::Copy, w, cx);
                                }
                                "Save" => {
                                    p.select(i, w, cx);
                                    p.save(super::SaveMode::Save, w, cx);
                                }
                                _ => {
                                    if let Some(source) = &p.tabs[i].file {
                                        if title == "Copy Full File Path" {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                source.path().display().to_string(),
                                            ));
                                        } else {
                                            cx.reveal_path(source.path());
                                        }
                                    }
                                }
                            }
                        });
                    })
                };
                menu.item(item("Save"))
                    .item(item("Save a Copy As…"))
                    .item(item("Close"))
                    .when(saved, |m| {
                        m.separator()
                            .item(item("Rename…"))
                            .item(item("Copy Full File Path"))
                            .item(item("Reveal in Finder"))
                    })
            })
            .into_any_element()
    }

    pub(super) fn document_list(
        &mut self,
        colors: chrome::Colors,
        w: &Window,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        if !self.documents.visible {
            return None;
        }
        let chrome::Colors { bg, line, soft, .. } = colors;
        let prefs = self.settings.prefs;
        let mut order = (0..self.tabs.len()).collect::<Vec<_>>();
        let mut sort = self.documents.sort;
        if matches!(sort, Some((Column::Extension, _))) && !prefs.list_ext
            || matches!(sort, Some((Column::Path, _))) && !prefs.list_path
        {
            sort = None;
            self.documents.sort = None;
        }
        if let Some((col, descending)) = sort {
            order.sort_by_cached_key(|&i| {
                let t = &self.tabs[i];
                let key = match col {
                    Column::Name => parts(&t.title, prefs.list_ext).0,
                    Column::Extension => parts(&t.title, true).1,
                    Column::Path => directory(t),
                };
                key.to_lowercase()
            });
            if descending {
                order.reverse();
            }
        }
        if let Some(pos) = order.iter().position(|i| *i == self.active) {
            let next = Some((self.tabs[self.active].editor.entity_id(), pos));
            if self.documents.last != next {
                self.documents
                    .scroll
                    .scroll_to_item(pos, ScrollStrategy::Nearest);
                self.documents.last = next;
            }
        }
        let title = div()
            .flex()
            .items_center()
            .px_2()
            .h(px(29.))
            .bg(rgb(soft))
            .border_b_1()
            .border_color(rgb(line))
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(i18n::labels(self.settings.prefs.turkish)("Document List")),
            )
            .child(
                div()
                    .id("close-document-list")
                    .role(Role::Button)
                    .aria_label(i18n::labels(self.settings.prefs.turkish)(
                        "Close Document List",
                    ))
                    .cursor_pointer()
                    .px_1()
                    .rounded_sm()
                    .hover(move |s| s.bg(rgb(line)))
                    .child("×")
                    .on_click(cx.listener(|p, _, _, cx| p.toggle_documents(cx))),
            );
        let tr = i18n::labels(prefs.turkish);
        let column = |name: &'static str, col: Column| {
            let suffix = match sort {
                Some((c, d)) if c == col => {
                    if d {
                        " ↓"
                    } else {
                        " ↑"
                    }
                }
                _ => "",
            };
            div()
                .id(name)
                .role(Role::Button)
                .aria_label(format!("{} · {}", tr("Sort By"), tr(name)))
                .cursor_pointer()
                .when(col == Column::Extension, |s| s.w(px(53.)))
                .when(col != Column::Extension, |s| s.flex_1().min_w_0())
                .px_1()
                .h_full()
                .border_r_1()
                .border_color(rgb(line))
                .flex()
                .items_center()
                .hover(move |s| s.bg(rgb(line)))
                .child(div().truncate().child(format!("{}{suffix}", tr(name))))
                .on_click(cx.listener(move |p, _, _, cx| {
                    p.documents.cycle(col);
                    cx.notify();
                }))
        };
        let weak = cx.weak_entity();
        let header = div()
            .id("document-columns")
            .w_full()
            .h(px(25.))
            .flex()
            .items_center()
            .bg(rgb(soft))
            .border_b_1()
            .border_color(rgb(line))
            .child(column("Name", Column::Name))
            .when(prefs.list_ext, |d| {
                d.child(column("Ext.", Column::Extension))
            })
            .when(prefs.list_path, |d| d.child(column("Path", Column::Path)))
            .context_menu(move |menu, _, _| {
                let item = |label: &'static str, value: bool, action: Change| {
                    let weak = weak.clone();
                    PopupMenuItem::new(tr(label))
                        .checked(value)
                        .on_click(move |_, w, cx| {
                            let _ = weak.update(cx, |p, cx| p.change_settings(action, w, cx));
                        })
                };
                menu.item(item(
                    "Ext.",
                    prefs.list_ext,
                    Change::ListExt(!prefs.list_ext),
                ))
                .item(item(
                    "Path",
                    prefs.list_path,
                    Change::ListPath(!prefs.list_path),
                ))
            });
        let rows = uniform_list(
            "document-rows",
            order.len(),
            cx.processor(move |p, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|pos| p.document_item(order[pos], colors, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.documents.scroll)
        .size_full();
        Some(
            div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .w(px(if prefs.list_path { 332. } else { 242. })
                    .min(chrome::viewport(w).width * 0.42))
                .border_r_1()
                .border_color(rgb(line))
                .bg(rgb(bg))
                .child(title)
                .child(header)
                .child(
                    div()
                        .id("document-body")
                        .flex_1()
                        .min_h_0()
                        .child(rows)
                        .on_click(cx.listener(|p, ev: &ClickEvent, w, cx| {
                            if ev.click_count() == 2 {
                                p.insert(None, String::new(), w, cx);
                            }
                        })),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Column, Documents, parts};

    #[test]
    fn splits_only_the_last_extension_and_keeps_dotfiles() {
        assert_eq!(parts("İzmir.app.rs", true), ("İzmir.app", ".rs"));
        assert_eq!(parts(".env", true), (".env", ""));
        assert_eq!(parts("a.txt", false), ("a.txt", ""));
        assert_eq!(parts("Untitled 1", true), ("Untitled 1", ""));
    }
    #[test]
    fn third_click_restores_tab_order() {
        let mut d = Documents::default();
        d.cycle(Column::Name);
        assert_eq!(d.sort, Some((Column::Name, false)));
        d.cycle(Column::Name);
        assert_eq!(d.sort, Some((Column::Name, true)));
        d.cycle(Column::Path);
        assert_eq!(d.sort, Some((Column::Path, false)));
        d.cycle(Column::Path);
        d.cycle(Column::Path);
        assert_eq!(d.sort, None);
    }
}
