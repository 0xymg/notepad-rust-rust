use super::{InputEvent, Pad, PathBuf, Source, chrome, find, input};
use Command::*;
use ProjectWorkspace as Workspace;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use input::{Input, InputState};
use rspad::recovery::projects::{Item, Workspace as ProjectWorkspace};
use std::collections::HashSet;

mod tree;
pub(super) use tree::migrate;
mod panel;
mod xml;

pub(super) const NAMES: [&str; 3] = ["Project Panel 1", "Project Panel 2", "Project Panel 3"];
type Route = Vec<usize>;

#[derive(Default)]
pub(super) struct Projects {
    pub slots: [Slot; 3],
    visible: Option<usize>,
    rename: Option<Rename>,
}

#[derive(Default)]
pub(super) struct Slot {
    pub workspace: Workspace,
    selected: Route,
    folded: HashSet<Route>,
    rows: Vec<Route>,
    pub files: Vec<PathBuf>,
    pub directories: Vec<PathBuf>,
    pub busy: bool,
    pub(super) revision: u64,
}

impl Projects {
    pub(super) fn hide(&mut self) {
        self.visible = None;
        self.rename = None;
    }
}

impl Slot {
    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && self.directories.is_empty()
    }
    pub fn title(&self) -> String {
        self.workspace
            .source
            .as_ref()
            .map(|s| tree::label(s.path()))
            .unwrap_or_else(|| "Workspace".into())
    }
    pub fn restore(&mut self, workspace: Workspace) {
        self.workspace = workspace;
        self.selected.clear();
        self.rebuild();
    }
    fn rebuild(&mut self) {
        self.revision += 1;
        self.folded.clear();
        self.files.clear();
        self.directories.clear();
        tree::collect(
            &self.workspace.items,
            &mut self.files,
            &mut self.directories,
        );
        self.flatten();
    }
    fn flatten(&mut self) {
        fn walk(items: &[Item], route: &mut Route, folded: &HashSet<Route>, rows: &mut Vec<Route>) {
            if folded.contains(route) {
                return;
            }
            for (i, item) in items.iter().enumerate() {
                route.push(i);
                rows.push(route.clone());
                if let Item::Group { items, .. } = item {
                    walk(items, route, folded, rows);
                }
                route.pop();
            }
        }
        self.rows.clear();
        self.rows.push(vec![]);
        walk(
            &self.workspace.items,
            &mut vec![],
            &self.folded,
            &mut self.rows,
        );
    }
    fn toggle(&mut self, route: &[usize]) {
        if !self.folded.remove(route) {
            self.folded.insert(route.to_vec());
        }
        self.flatten();
    }
}

struct Rename {
    field: Entity<InputState>,
    command: Command,
    route: Route,
    _sub: Subscription,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Command {
    New,
    Open,
    Reload,
    Save,
    SaveAs,
    CopyAs,
    AddProject,
    Search,
    Up,
    Down,
    RenameItem,
    AddFolder,
    AddFiles,
    ImportDir,
    Relink,
    Remove,
    ExpandDirectory,
}

impl Pad {
    pub(super) fn show_project(&mut self, index: usize, cx: &mut Context<Self>) {
        self.reveal_panels();
        self.folders.hide();
        self.documents.visible = false;
        self.frame.dirty = true;
        self.projects.visible = Some(index);
        self.projects.rename = None;
        let slot = &mut self.projects.slots[index];
        if slot.rows.is_empty() {
            slot.flatten()
        }
        cx.notify();
    }

    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(super) fn relink_renamed_file(
        &mut self,
        old: &std::path::Path,
        file: &Source,
        cx: &mut Context<Self>,
    ) {
        for index in 0..self.projects.slots.len() {
            let workspace = &mut self.projects.slots[index].workspace;
            if workspace.source.as_ref().is_some_and(|s| s.path() == old) {
                workspace.source = Some(file.clone());
            }
            if tree::relink(&mut workspace.items, old, file.path()) {
                self.project_changed(index, cx);
            }
        }
    }

    fn project_changed(&mut self, index: usize, cx: &mut Context<Self>) {
        let slot = &mut self.projects.slots[index];
        slot.workspace.dirty = true;
        slot.rebuild();
        self.project_updated(index, cx);
    }

    fn project_updated(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(panel) = &mut self.find {
            panel.project_changed(index, !self.projects.slots[index].is_empty());
        }
        self.schedule(cx);
        cx.notify();
    }

    fn project_command(
        &mut self,
        index: usize,
        route: Route,
        cmd: Command,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.loading() || self.projects.slots[index].busy || self.replacing(cx) {
            return;
        }
        self.projects.rename = None;
        let slot = &mut self.projects.slots[index];
        slot.selected = route.clone();
        let item = tree::get(&slot.workspace.items, &route);
        match cmd {
            Search => {
                self.show_find(find::TabKind::Projects, w, cx);
                if let Some(panel) = &mut self.find {
                    panel.select_project(index);
                }
            }
            AddProject | RenameItem | AddFolder => {
                let name = match cmd {
                    AddProject => "Project Name".to_string(),
                    AddFolder => "Folder Name".to_string(),
                    _ => match item {
                        Some(Item::Group { name, .. }) => name.clone(),
                        _ => return,
                    },
                };
                let field = cx.new(|cx| InputState::new(w, cx).default_value(name));
                let sub = cx.subscribe_in(&field, w, |pad, _, event: &InputEvent, w, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        pad.commit_project_name(w, cx);
                    }
                });
                field.update(cx, |field, cx| {
                    field.focus(w, cx);
                    field.select_all(w, cx);
                });
                self.projects.rename = Some(Rename {
                    field,
                    command: cmd,
                    route,
                    _sub: sub,
                });
            }
            Up | Down => {
                if tree::move_item(&mut slot.workspace.items, &mut slot.selected, cmd == Down) {
                    self.project_changed(index, cx)
                }
            }
            Remove => {
                let prompt = w.prompt(
                    PromptLevel::Warning,
                    "Remove this item from the workspace?",
                    Some("Nested items will also leave the project. Files on disk stay in place."),
                    &["Cancel", "Remove"],
                    cx,
                );
                let revision = slot.revision;
                cx.spawn_in(w, async move |view, cx| {
                    if let Ok(1) = prompt.await {
                        let _ = view.update_in(cx, |p, _, cx| {
                            let slot = &mut p.projects.slots[index];
                            if slot.busy || slot.revision != revision {
                                return;
                            }
                            if let Some((&i, parent)) = route.split_last()
                                && let Some(items) =
                                    tree::children(&mut slot.workspace.items, parent)
                                && i < items.len()
                            {
                                items.remove(i);
                                slot.selected = parent.to_vec();
                                p.project_changed(index, cx);
                            }
                        });
                    }
                })
                .detach();
            }
            New | Open | Reload => self.load_workspace(index, cmd, w, cx),
            Save | SaveAs | CopyAs => self.save_workspace(index, cmd, w, cx),
            AddFiles | ImportDir | Relink | ExpandDirectory => {
                self.choose_members(index, route, cmd, w, cx)
            }
        }
        cx.notify();
    }

    pub(super) fn cancel_project_name(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.projects.rename.take().is_none() {
            return false;
        }
        self.tabs[self.active].editor.focus_handle(cx).focus(w, cx);
        cx.notify();
        true
    }

    fn commit_project_name(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let (Some(index), Some(edit)) = (self.projects.visible, self.projects.rename.as_ref())
        else {
            return;
        };
        let slot = &mut self.projects.slots[index];
        let name = edit.field.read(cx).value().trim().to_owned();
        if name.is_empty() || name.len() > 512 || name.chars().any(char::is_control) {
            self.status = "Choose a name of 1–512 bytes".into();
            cx.notify();
            return;
        }
        let mut route = edit.route.clone();
        if edit.command == RenameItem {
            let Some(i) = route.pop() else { return };
            let Some(Item::Group { name: old, .. }) =
                tree::children(&mut slot.workspace.items, &route)
                    .and_then(|items| items.get_mut(i))
            else {
                return;
            };
            *old = name;
            route.push(i);
        } else {
            if edit.command == AddProject {
                route.clear()
            }
            if route.len() >= tree::MAX_DEPTH
                || tree::count(&slot.workspace.items) >= tree::MAX_ITEMS
            {
                self.status = "Workspace limit reached".into();
                cx.notify();
                return;
            }
            let Some(items) = tree::children(&mut slot.workspace.items, &route) else {
                return;
            };
            route.push(items.len());
            items.push(tree::group(&name, vec![]));
        }
        slot.selected = route;
        self.cancel_project_name(w, cx);
        self.project_changed(index, cx);
    }

    pub(super) fn add_to_project(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.show_project(index, cx);
        self.choose_members(index, vec![], AddFiles, w, cx);
    }

    fn choose_members(
        &mut self,
        index: usize,
        mut route: Route,
        cmd: Command,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.loading() || self.projects.slots[index].busy {
            return;
        }
        let slot = &mut self.projects.slots[index];
        let quick = route.is_empty();
        let linked = if cmd == ExpandDirectory {
            let Some(Item::Directory(path)) = tree::get(&slot.workspace.items, &route) else {
                return;
            };
            Some(vec![path.clone()])
        } else {
            None
        };
        let dialog = linked.is_none().then(|| {
            cx.prompt_for_paths(PathPromptOptions {
                files: cmd != ImportDir,
                directories: quick || cmd == ImportDir,
                multiple: cmd != Relink,
                prompt: Some(
                    if cmd == Relink {
                        "Choose File"
                    } else {
                        "Add to Project"
                    }
                    .into(),
                ),
            })
        });
        let replace = matches!(cmd, Relink | ExpandDirectory);
        let budget = tree::MAX_ITEMS.saturating_sub(
            tree::count(&slot.workspace.items)
                + usize::from(quick && slot.workspace.items.is_empty()),
        ) + usize::from(replace);
        let depth = if quick {
            2
        } else {
            route.len() + usize::from(!replace)
        };
        slot.busy = true;
        cx.notify();
        cx.spawn_in(w, async move |view, cx| {
            let paths = match dialog {
                Some(d) => d.await.ok().and_then(Result::ok).flatten(),
                None => linked,
            };
            let result = cx
                .background_spawn(
                    async move { paths.map(|paths| tree::import(paths, depth, budget)) },
                )
                .await;
            let _ =
                view.update_in(cx, |p, _, cx| {
                    let slot = &mut p.projects.slots[index];
                    slot.busy = false;
                    cx.notify();
                    let mut added = match result {
                        None => return,
                        Some(Err(e)) => {
                            p.status = e;
                            return;
                        }
                        Some(Ok(items)) => items,
                    };
                    if added.is_empty() {
                        return;
                    }
                    if quick {
                        if slot.workspace.items.is_empty() {
                            slot.workspace.items.push(tree::group("Project", vec![]));
                        }
                        route.push(0);
                    }
                    let at = if replace { route.pop() } else { None };
                    let Some(items) = tree::children(&mut slot.workspace.items, &route) else {
                        return;
                    };
                    if let Some(i) = at {
                        items[i] = added.remove(0);
                        route.push(i);
                    } else {
                        let start = items.len();
                        let mut known = items
                            .iter()
                            .filter_map(|item| {
                                if let Item::File(p) = item {
                                    Some(p.clone())
                                } else {
                                    None
                                }
                            })
                            .collect::<HashSet<_>>();
                        items.extend(added.into_iter().filter(
                            |item| !matches!(item,Item::File(p) if !known.insert(p.clone())),
                        ));
                        if start == items.len() {
                            return;
                        }
                        route.push(start);
                    }
                    slot.selected = route;
                    p.project_changed(index, cx);
                });
        })
        .detach();
    }
}

impl Pad {
    fn load_workspace(
        &mut self,
        index: usize,
        cmd: Command,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let slot = &mut self.projects.slots[index];
        let path = slot.workspace.source.as_ref().map(|s| s.path().to_owned());
        if cmd == Reload && path.is_none() {
            return;
        }
        let confirm = slot.workspace.dirty.then(|| {
            w.prompt(
                PromptLevel::Warning,
                "Discard changes to this workspace?",
                Some("Cancel to save the workspace first. Files on disk stay in place."),
                &["Cancel", "Discard"],
                cx,
            )
        });
        slot.busy = true;
        cx.spawn_in(w, async move |view, cx| {
            let proceed = match confirm {
                Some(prompt) => matches!(prompt.await, Ok(1)),
                None => true,
            };
            let result = if !proceed {
                None
            } else if cmd == New {
                Some(Ok(Workspace::default()))
            } else {
                let target = if cmd == Open {
                    let prompt = cx.update(|_, cx| {
                        cx.prompt_for_paths(PathPromptOptions {
                            files: true,
                            directories: false,
                            multiple: false,
                            prompt: Some("Open Workspace".into()),
                        })
                    });
                    match prompt {
                        Ok(d) => d
                            .await
                            .ok()
                            .and_then(Result::ok)
                            .flatten()
                            .and_then(|paths| paths.into_iter().next()),
                        _ => None,
                    }
                } else {
                    path
                };
                cx.background_spawn(async move { target.map(xml::load) })
                    .await
            };
            let _ = view.update_in(cx, |p, _, cx| {
                let slot = &mut p.projects.slots[index];
                slot.busy = false;
                match result {
                    Some(Ok(workspace)) => {
                        slot.restore(workspace);
                        p.status = "Workspace ready".into();
                        p.project_updated(index, cx);
                    }
                    Some(Err(e)) => p.status = e,
                    None => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn save_workspace(
        &mut self,
        index: usize,
        cmd: Command,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let slot = &mut self.projects.slots[index];
        let existing = slot.workspace.source.clone().filter(|_| cmd == Save);
        if existing.as_ref().is_some_and(|s| {
            self.tabs
                .iter()
                .any(|t| t.file.as_ref().is_some_and(|f| f.path() == s.path()))
        }) {
            self.status = "Close the workspace XML tab before saving or choose Save As".into();
            return;
        }
        let dialog = existing.is_none().then(|| {
            let path = slot
                .workspace
                .source
                .as_ref()
                .and_then(|s| s.path().parent())
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
                .unwrap_or_default();
            cx.prompt_for_new_path(&path, Some("workspace.xml"))
        });
        let items = slot.workspace.items.clone();
        slot.busy = true;
        cx.spawn_in(w, async move |view, cx| {
            let target = match dialog {
                Some(d) => match d.await {
                    Ok(Ok(path)) => path.map(|p| Source::new_utf8(&p)),
                    _ => Some(Err("Workspace save dialog unavailable".into())),
                },
                None => existing.map(Ok),
            };
            let result = cx
                .background_spawn(async move {
                    target.map(|source| source.and_then(|source| xml::save(source, &items)))
                })
                .await;
            let _ = view.update_in(cx, |p, _, cx| {
                let slot = &mut p.projects.slots[index];
                slot.busy = false;
                match result {
                    Some(Ok(source)) => {
                        p.status = format!("Saved {}", source.path().display());
                        if cmd != CopyAs {
                            slot.workspace.source = Some(source);
                            slot.workspace.dirty = false;
                            p.schedule(cx);
                        }
                    }
                    Some(Err(e)) => p.status = e,
                    None => {}
                }
                cx.notify();
            });
        })
        .detach();
    }
}
