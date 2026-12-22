//! Live folder roots are separate from a project's virtual groups. Only
//! expanded directories are read or watched, and only while the dock is open.
use super::{Pad, PathBuf, chrome::Colors, i18n};
use gpui_kit::assets::IconName as I;
use gpui_kit::component::{
    Icon,
    menu::{ContextMenuExt, PopupMenuItem},
    tooltip::Tooltip,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use std::{
    collections::HashSet,
    fs,
    path::Path,
    time::{Duration, SystemTime},
};

const LIMIT: usize = 20_000;
const TITLE: &str = "Folder as Workspace";

#[derive(Clone, PartialEq, Eq)]
struct Row {
    path: PathBuf,
    depth: usize,
    dir: bool,
    unavailable: bool,
}

#[derive(Default)]
pub(super) struct Folders {
    pub roots: Vec<PathBuf>,
    pub visible: bool,
    expanded: HashSet<PathBuf>,
    rows: Vec<Row>,
    selected: Option<PathBuf>,
    scroll: UniformListScrollHandle,
    task: Option<Task<()>>,
    limited: bool,
}

type Watch = Vec<(PathBuf, Option<SystemTime>)>;

fn stamp(path: &Path) -> Option<SystemTime> {
    fs::symlink_metadata(path)
        .ok()
        .filter(|m| m.is_dir())
        .and_then(|m| m.modified().ok())
}

struct Scan {
    expanded: HashSet<PathBuf>,
    rows: Vec<Row>,
    watch: Watch,
    limited: bool,
    all: bool,
}

impl Scan {
    fn read(roots: &[PathBuf], expanded: HashSet<PathBuf>, all: bool) -> Self {
        let mut scan = Self {
            rows: vec![],
            expanded,
            watch: vec![],
            limited: false,
            all,
        };
        for root in roots {
            scan.visit(root.clone(), true, 0);
        }
        scan
    }

    fn visit(&mut self, path: PathBuf, dir: bool, depth: usize) {
        if self.rows.len() >= LIMIT {
            self.limited = true;
            return;
        }
        let i = self.rows.len();
        self.rows.push(Row {
            path: path.clone(),
            dir,
            depth,
            unavailable: false,
        });
        if !dir || (!self.all && !self.expanded.contains(&path)) {
            return;
        }
        if depth >= 64 {
            self.limited = true;
            return;
        }
        self.expanded.insert(path.clone());
        let modified = stamp(&path);
        self.watch.push((path.clone(), modified));
        let Some(entries) = modified.and_then(|_| fs::read_dir(&path).ok()) else {
            self.rows[i].unavailable = true;
            return;
        };
        let mut children = vec![];
        for entry in entries.flatten() {
            if children.len() >= LIMIT - self.rows.len() {
                self.limited = true;
                break;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let name = entry.file_name();
            if name.as_encoded_bytes().starts_with(b".") || !(kind.is_dir() || kind.is_file()) {
                continue;
            }
            children.push((
                !kind.is_dir(),
                name.to_string_lossy().to_lowercase(),
                entry.path(),
            ));
        }
        children.sort_unstable();
        for (file, _, child) in children {
            if self.rows.len() >= LIMIT {
                self.limited = true;
                break;
            }
            self.visit(child, !file, depth + 1);
        }
    }
}

impl Folders {
    pub fn hide(&mut self) {
        self.visible = false;
        self.task = None;
    }
    fn add(&mut self, root: PathBuf) -> bool {
        if !root.is_absolute() || self.roots.contains(&root) {
            return false;
        }
        self.expanded.insert(root.clone());
        self.roots.push(root);
        true
    }
    fn reveal_root(&mut self, root: &Path) {
        if !self.add(root.to_owned()) {
            self.expanded.insert(root.to_owned());
        }
        self.selected = Some(root.to_owned());
    }
    fn locate(&mut self, path: &Path) -> bool {
        let Some(root) = self.roots.iter().find(|r| path.starts_with(r)) else {
            return false;
        };
        for dir in path.ancestors().skip(1).take_while(|p| p.starts_with(root)) {
            self.expanded.insert(dir.to_path_buf());
        }
        self.selected = Some(path.to_owned());
        true
    }
}

impl Pad {
    pub(super) fn open_workspace_folder(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        self.folders.reveal_root(&root);
        self.display_folders(Some(root), cx);
        self.schedule(cx);
    }

    pub(super) fn restore_folders(&mut self, roots: Vec<PathBuf>, cx: &mut Context<Self>) {
        for path in roots {
            self.folders.add(path);
        }
        if self.folders.visible {
            self.scan_folders(false, None, cx)
        }
    }
    pub(super) fn show_containing_folder(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let Some(parent) = path.parent() else {
            return;
        };
        if !self.folders.locate(&path) {
            self.folders.add(parent.to_owned());
            self.folders.locate(&path);
        }
        self.display_folders(Some(path), cx);
        self.schedule(cx);
    }
    pub(super) fn show_folders(&mut self, cx: &mut Context<Self>) {
        self.display_folders(None, cx);
    }

    fn display_folders(&mut self, locate: Option<PathBuf>, cx: &mut Context<Self>) {
        self.reveal_panels();
        self.frame.dirty = true;
        self.projects.hide();
        self.documents.visible = false;
        self.folders.visible = true;
        self.scan_folders(false, locate, cx);
    }

    pub(super) fn toggle_folders(&mut self, cx: &mut Context<Self>) {
        self.reveal_panels();
        if self.folders.visible {
            self.folders.hide();
            self.frame.dirty = true;
            cx.notify();
        } else {
            self.show_folders(cx)
        }
    }

    fn scan_folders(&mut self, all: bool, locate: Option<PathBuf>, cx: &mut Context<Self>) {
        let folders = &mut self.folders;
        folders.task = None;
        cx.notify();
        if folders.roots.is_empty() {
            folders.rows.clear();
            folders.limited = false;
            return;
        }
        if !folders.visible {
            return;
        }
        let roots = folders.roots.clone();
        let mut expanded = folders.expanded.clone();
        folders.task = Some(cx.spawn(async move |view, cx| {
            let mut first = true;
            let mut watch: Watch = vec![];
            loop {
                if !first {
                    cx.background_executor().timer(Duration::from_secs(2)).await;
                }
                let paths = roots.clone();

                let (previous, open, result) = cx
                    .background_spawn(async move {
                        let changed =
                            first || watch.iter().any(|(path, before)| stamp(path) != *before);
                        if changed {
                            let scan = Scan::read(&paths, expanded, first && all);
                            (watch, HashSet::new(), Some(scan))
                        } else {
                            (watch, expanded, None)
                        }
                    })
                    .await;
                watch = previous;
                let Some(scan) = result else {
                    expanded = open;
                    continue;
                };
                watch = scan.watch;
                expanded = scan.expanded;
                if view
                    .update(cx, |p, cx| {
                        let folders = &mut p.folders;
                        folders.rows = scan.rows;
                        folders.expanded = expanded.clone();
                        folders.limited = scan.limited;
                        if first && let Some(target) = &locate {
                            if let Some(i) = folders.rows.iter().position(|row| &row.path == target)
                            {
                                folders.scroll.scroll_to_item(i, ScrollStrategy::Center);
                            } else {
                                p.status = "File is hidden or unavailable in this folder".into();
                            }
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
                first = false;
            }
        }));
    }

    pub(super) fn choose_folders(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let dialog = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: Some("Open as Workspace".into()),
        });
        cx.spawn_in(w, async move |view, cx| {
            if let Ok(Ok(Some(paths))) = dialog.await {
                let _ = view.update_in(cx, |p, _, cx| {
                    for path in paths {
                        p.folders.add(path);
                    }
                    p.show_folders(cx);
                    p.schedule(cx);
                });
            }
        })
        .detach();
    }

    fn folder_action(
        &mut self,
        command: &str,
        path: Option<&Path>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match command {
            "Add" => self.choose_folders(w, cx),
            "Remove" | "Remove All" => {
                let f = &mut self.folders;
                f.roots
                    .retain(|p| command == "Remove" && Some(p.as_path()) != path);
                f.expanded
                    .retain(|p| f.roots.iter().any(|r| p.starts_with(r)));
                f.selected = None;
                self.scan_folders(false, None, cx);
                self.schedule(cx);
            }
            "Expand all folders" => self.scan_folders(true, None, cx),
            "Collapse all folders" => {
                self.folders.expanded.clear();
                self.scan_folders(false, None, cx);
            }
            "Locate current file" => {
                if let Some(path) = self
                    .tabs
                    .get(self.active)
                    .and_then(|t| t.file.as_ref())
                    .map(|f| f.path().to_owned())
                    && self.folders.locate(&path)
                {
                    self.scan_folders(false, Some(path), cx);
                } else {
                    self.status = "Current file is outside the workspace".into();
                }
            }
            "Refresh" => self.scan_folders(false, None, cx),
            _ => {
                if let Some(path) = path {
                    match command {
                        "Open" => self.open(path.to_path_buf(), w, cx),
                        "Reveal in Finder" => cx.reveal_path(path),
                        "Copy path" | "Copy file name" => {
                            let value = if command == "Copy path" {
                                path.as_os_str()
                            } else {
                                path.file_name().unwrap_or(path.as_os_str())
                            };
                            cx.write_to_clipboard(ClipboardItem::new_string(
                                value.to_string_lossy().to_string(),
                            ));
                        }
                        "Find in Files…" if !self.tabs.is_empty() => {
                            self.find_directory(path, w, cx)
                        }
                        "Toggle" => {
                            if !self.folders.expanded.remove(path) {
                                self.folders.expanded.insert(path.into());
                            }
                            self.scan_folders(false, None, cx);
                        }
                        _ => {}
                    }
                }
            }
        }
        cx.notify();
    }

    fn folder_row(&self, i: usize, colors: Colors, cx: &Context<Self>) -> AnyElement {
        let Some(row) = self.folders.rows.get(i) else {
            return div().into_any_element();
        };
        let path = row.path.clone();
        let target = path.clone();
        let tip = path.display().to_string();
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned();
        let selected = self.folders.selected.as_ref() == Some(&path);
        let expanded = self.folders.expanded.contains(&path);
        let root = row.depth == 0;
        let dir = row.dir;
        let has_document = !self.tabs.is_empty();
        let pad = cx.weak_entity();
        let icon = if !dir {
            I::FileText
        } else if expanded {
            I::FolderOpen
        } else {
            I::Folder
        };
        let fold_path = path.clone();
        div()
            .id(("folder-entry", i))
            .role(Role::Button)
            .aria_label(name.clone())
            .aria_selected(selected)
            .w_full()
            .h(px(23.))
            .pl(px(4. + (row.depth.min(9) * 13) as f32))
            .pr_1()
            .flex()
            .gap_1()
            .items_center()
            .cursor_pointer()
            .when(selected, |s| s.bg(rgb(colors.line)))
            .when(!selected, |s| s.hover(move |d| d.bg(rgb(colors.soft))))
            .child(
                div()
                    .id(("folder-toggle", i))
                    .size(px(15.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(dir, |d| {
                        d.child(
                            Icon::new(if expanded {
                                I::ChevronDown
                            } else {
                                I::ChevronRight
                            })
                            .size(px(13.)),
                        )
                        .on_click(cx.listener(move |p, _, w, cx| {
                            cx.stop_propagation();
                            p.folder_action("Toggle", Some(&fold_path), w, cx)
                        }))
                    }),
            )
            .child(Icon::new(icon).size(px(15.)).text_color(rgb(if dir {
                colors.ink
            } else {
                colors.muted
            })))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(root, |s| s.font_weight(FontWeight::MEDIUM))
                    .child(if row.unavailable {
                        format!("{name} · unavailable")
                    } else {
                        name
                    }),
            )
            .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
            .on_click(cx.listener(move |p, ev: &ClickEvent, w, cx| {
                p.folders.selected = Some(path.clone());
                if ev.click_count() >= 2 {
                    p.folder_action(if dir { "Toggle" } else { "Open" }, Some(&path), w, cx);
                }
                cx.notify();
            }))
            .context_menu(move |menu, _, _| {
                let item = |label: &'static str| {
                    let path = target.clone();
                    let pad = pad.clone();
                    PopupMenuItem::new(label).on_click(move |_, w, cx| {
                        let _ = pad.update(cx, |p, cx| p.folder_action(label, Some(&path), w, cx));
                    })
                };
                menu.when(root, |m| {
                    m.item(item("Add"))
                        .item(item("Remove"))
                        .item(item("Remove All"))
                        .separator()
                })
                .when(dir, |m| m.item(item("Refresh")))
                .when(dir && has_document, |m| m.item(item("Find in Files…")))
                .when(!dir, |m| m.item(item("Open")))
                .item(item("Reveal in Finder"))
                .separator()
                .item(item("Copy path"))
                .item(item("Copy file name"))
            })
            .into_any_element()
    }

    pub(super) fn folder_panel(
        &self,
        colors: Colors,
        w: &Window,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let tr = i18n::labels(self.settings.prefs.turkish);
        let f = &self.folders;
        if !f.visible {
            return None;
        }
        let Colors {
            soft,
            line,
            bg,
            muted,
            ..
        } = colors;
        let header = div()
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
                    .child(i18n::labels(self.settings.prefs.turkish)(TITLE)),
            )
            .child(
                div()
                    .id("close-folder-panel")
                    .role(Role::Button)
                    .aria_label(i18n::labels(self.settings.prefs.turkish)(
                        "Close folder panel",
                    ))
                    .cursor_pointer()
                    .px_1()
                    .rounded_sm()
                    .hover(move |d| d.bg(rgb(line)))
                    .child("×")
                    .on_click(cx.listener(|p, _, _, cx| p.toggle_folders(cx))),
            );
        let tools = div()
            .flex()
            .justify_end()
            .items_center()
            .h(px(29.))
            .px_1()
            .gap_1()
            .bg(rgb(soft))
            .border_b_1()
            .border_color(rgb(line))
            .children(
                [
                    ("Expand all folders", I::UnfoldVertical),
                    ("Collapse all folders", I::FoldVertical),
                    ("Locate current file", I::LocateFixed),
                ]
                .into_iter()
                .map(|(name, icon)| {
                    div()
                        .id(name)
                        .role(Role::Button)
                        .aria_label(tr(name))
                        .size(px(23.))
                        .rounded_sm()
                        .flex()
                        .justify_center()
                        .items_center()
                        .cursor_pointer()
                        .hover(move |d| d.bg(rgb(line)))
                        .tooltip(move |w, cx| Tooltip::new(tr(name)).build(w, cx))
                        .child(Icon::new(icon).size(px(15.)))
                        .on_click(
                            cx.listener(move |p, _, w, cx| p.folder_action(name, None, w, cx)),
                        )
                }),
            );
        let list = uniform_list(
            "folder-tree",
            f.rows.len(),
            cx.processor(move |p, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|i| p.folder_row(i, colors, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&f.scroll)
        .flex_1()
        .min_h_0()
        .w_full();
        Some(
            div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .w(px(242.).min(w.viewport_size().width * 0.42))
                .bg(rgb(bg))
                .border_r_1()
                .border_color(rgb(line))
                .child(header)
                .child(tools)
                .when(f.roots.is_empty(), |d| {
                    d.child(
                        div()
                            .id("add-folder")
                            .role(Role::Button)
                            .aria_label(i18n::labels(self.settings.prefs.turkish)(
                                "Open Folder as Workspace",
                            ))
                            .p_3()
                            .text_color(rgb(muted))
                            .cursor_pointer()
                            .child(i18n::labels(self.settings.prefs.turkish)("Add a folder…"))
                            .on_click(cx.listener(|p, _, w, cx| p.choose_folders(w, cx))),
                    )
                })
                .child(list)
                .when(f.limited, |d| {
                    d.child(div().p_1().text_color(rgb(muted)).child(i18n::labels(
                        self.settings.prefs.turkish,
                    )(
                        "Tree limit reached · collapse folders",
                    )))
                })
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Folders, Scan, stamp};
    use std::{fs, os::unix::fs::symlink, time::SystemTime};

    #[test]
    fn reopening_a_collapsed_workspace_reveals_it_without_duplicating_it() {
        let mut f = Folders::default();
        let root = std::path::Path::new("/tmp/a project");
        f.reveal_root(root);
        f.expanded.clear();
        f.selected = None;
        f.reveal_root(root);
        assert_eq!(f.roots, [root.to_owned()]);
        assert!(f.expanded.contains(root));
        assert_eq!(f.selected.as_deref(), Some(root));
    }

    #[test]
    fn locate_expands_only_ancestors_and_scan_tracks_real_children() {
        let id = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("nrr-folders-{}-{id}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let src = root.join("src");
        let file = src.join("ı.rs");
        fs::create_dir(&src).unwrap();
        fs::write(&file, "test").unwrap();
        fs::write(root.join(".private"), "hidden").unwrap();
        fs::write(root.join("a.txt"), "last").unwrap();
        symlink(&root, root.join("cycle")).unwrap();
        let mut f = Folders::default();
        assert!(f.add(root.clone()));
        assert!(!f.add(root.clone()));
        let initial = Scan::read(&f.roots, f.expanded.clone(), false);
        assert_eq!(initial.rows.len(), 3);
        assert_eq!(initial.rows[1].path, src);
        assert_eq!(initial.watch.len(), 1);
        assert!(!f.locate(&std::env::temp_dir()));
        assert!(f.locate(&file));
        let located = Scan::read(&f.roots, f.expanded.clone(), false);
        assert_eq!(located.rows.len(), 4);
        assert_eq!(located.rows[2].path, file);
        assert_eq!(located.watch.len(), 2);
        fs::remove_file(file).unwrap();
        fs::remove_dir(&src).unwrap();
        assert!(
            located
                .watch
                .iter()
                .any(|(path, before)| stamp(path) != *before)
        );
        assert_eq!(Scan::read(&f.roots, Default::default(), true).rows.len(), 2);
        fs::remove_dir_all(&root).unwrap();
        assert!(Scan::read(&f.roots, f.expanded, false).rows[0].unavailable);
    }
}
