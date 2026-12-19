use super::*;
use input::{Input, InputState, RopeExt};
use rspad::search::{Hit, Mode, Query};
use std::ops::Range;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

mod dialog;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TabKind {
    Find,
    Replace,
    Files,
    Mark,
}

const LIMIT: usize = 500;
#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Document,
    Page,
    Selection,
    Tabs,
    Folder,
}

#[derive(Clone)]
enum Target {
    Buffer(EntityId, u64, Option<(u64, bool)>),
    Paged(EntityId),
    Disk(PathBuf),
}

#[derive(Clone)]
struct Row {
    target: Target,
    label: String,
    hit: Hit,
}

pub(super) struct Panel {
    tab: TabKind,
    transparency: bool,
    always: bool,
    purge: bool,
    recursive: bool,
    filters: Entity<InputState>,
    backward: bool,
    wrap: bool,
    dot_all: bool,
    last_empty: Option<(EntityId, u64, usize)>,
    position: Option<Point<Pixels>>,
    drag: Option<Point<Pixels>>,
    collapsed: bool,
    needle: Entity<InputState>,
    replacement: Entity<InputState>,
    scope: Scope,
    mode: Mode,
    case: bool,
    word: bool,
    folder: Option<PathBuf>,
    job: Option<Arc<AtomicBool>>,
    rows: Vec<Row>,
    message: String,
    _subscriptions: Vec<Subscription>,
}

impl Panel {
    fn reset(&mut self) {
        if let Some(flag) = self.job.take() {
            flag.store(true, Ordering::Relaxed);
        }
        self.last_empty = None;
        self.rows.clear();
        self.message.clear();
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        self.reset();
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SearchAction {
    Step,
    ReplaceOne,
    Count,
    AllTabs,
    Find,
    Replace,
    Bookmark,
}

enum Output {
    Count(usize),
    Step(EntityId, u64, Range<usize>, Option<Range<usize>>),
    Bookmarks(EntityId, u64, Range<usize>, Vec<usize>),
    Results(Vec<Row>, bool),
    Edit(EntityId, u64, Range<usize>, String, usize),
}

impl Pad {
    pub(super) fn show_find(&mut self, tab: TabKind, w: &mut Window, cx: &mut Context<Self>) {
        self.dismiss_tools();
        self.library.close();
        if self.find.is_none() {
            let state = self.tabs[self.active].editor.read(cx);
            let selected = state.selected_range();
            let seed = if selected.len() <= 1024
                && !state.selected_text().to_string().contains(['\n', '\r'])
            {
                state.selected_text().to_string()
            } else {
                String::new()
            };
            let needle = cx.new(|cx| {
                InputState::new(w, cx)
                    .placeholder("Find")
                    .default_value(seed)
            });
            let replacement = cx.new(|cx| InputState::new(w, cx).placeholder("Replace with"));
            let filters = cx.new(|cx| InputState::new(w, cx).placeholder("*.*"));
            let subscriptions = [&needle, &filters, &replacement]
                .into_iter()
                .map(|field| {
                    cx.subscribe_in(field, w, |pad, _, event: &InputEvent, w, cx| match event {
                        InputEvent::PressEnter { .. } => pad.default_search(w, cx),
                        InputEvent::Change => {
                            if let Some(panel) = &mut pad.find {
                                panel.reset();
                                cx.notify();
                            }
                        }
                        _ => {}
                    })
                })
                .collect();
            self.find = Some(Panel {
                tab,
                transparency: false,
                always: false,
                purge: false,
                recursive: true,
                filters,
                backward: false,
                wrap: true,
                dot_all: false,
                last_empty: None,
                position: None,
                drag: None,
                collapsed: false,
                needle,
                replacement,
                scope: Scope::Document,
                mode: Mode::Literal,
                case: false,
                word: false,
                folder: None,
                job: None,
                rows: vec![],
                message: String::new(),
                _subscriptions: subscriptions,
            });
        }
        let panel = self.find.as_mut().unwrap();
        if panel.tab != tab {
            panel.reset();
        }
        panel.tab = tab;
        panel.collapsed = false;
        panel.scope = match (tab, panel.scope) {
            (TabKind::Files, _) => Scope::Folder,
            (_, Scope::Folder) => Scope::Document,
            (_, scope) => scope,
        };
        let field = &panel.needle;
        field.update(cx, |state, cx| {
            state.focus(w, cx);
            state.select_all(w, cx);
        });
        cx.notify();
    }

    fn default_search(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = &self.find else { return };
        let paged = self.tabs[self.active]
            .file
            .as_ref()
            .and_then(Source::page)
            .is_some();
        let action = match panel.tab {
            TabKind::Mark => SearchAction::Bookmark,
            TabKind::Files => SearchAction::Find,
            _ if panel.scope == Scope::Selection || (paged && panel.scope == Scope::Document) => {
                SearchAction::Find
            }
            _ => SearchAction::Step,
        };
        self.search(action, w, cx);
    }

    pub(super) fn hide_find(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.find = None;
        self.tabs[self.active].editor.focus_handle(cx).focus(w, cx);
        cx.notify();
    }

    fn folder_dialog(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Search Here".into()),
        });
        cx.spawn_in(w, async move |view, cx| {
            if let Ok(Ok(Some(paths))) = prompt.await
                && let Some(root) = paths.into_iter().next()
            {
                let _ = view.update_in(cx, |pad, _, cx| {
                    if let Some(panel) = &mut pad.find
                        && panel.tab == TabKind::Files
                    {
                        panel.reset();
                        panel.scope = Scope::Folder;
                        panel.folder = Some(root);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    fn search(&mut self, action: SearchAction, w: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = &mut self.find else { return };
        let last_empty = panel.last_empty;
        let backward = panel.backward;
        let wrap = panel.wrap;
        let dot_all = panel.dot_all;
        panel.reset();
        cx.notify();
        let needle = panel.needle.read(cx).value().to_string();
        let mut scope = if action == SearchAction::AllTabs {
            Scope::Tabs
        } else {
            panel.scope
        };
        if scope == Scope::Page
            && self.tabs[self.active]
                .file
                .as_ref()
                .and_then(Source::page)
                .is_none()
        {
            scope = Scope::Document;
            panel.scope = scope;
        }
        let mode = panel.mode;
        let case = panel.case;
        let word = panel.word;
        let folder = panel.folder.clone();
        let filters = panel.filters.read(cx).value().to_string();
        let recursive = panel.recursive;
        let purge = panel.purge;
        let replacement = panel.replacement.read(cx).value().to_string();
        let active = &self.tabs[self.active];
        let paged = active.file.as_ref().and_then(Source::page).is_some();
        let state = active.editor.read(cx);
        let selected = state.selected_range();
        let skip_empty =
            last_empty == Some((active.editor.entity_id(), active.revision, selected.start));
        if matches!(
            action,
            SearchAction::Replace | SearchAction::ReplaceOne | SearchAction::Bookmark
        ) && (paged
            || matches!(scope, Scope::Folder | Scope::Tabs)
            || state.selections().len() != 1)
        {
            panel.message = "Use one selection in an editable document".into();
            return;
        }
        if matches!(action, SearchAction::Step | SearchAction::ReplaceOne)
            && scope == Scope::Selection
        {
            panel.message = "Use Find All or Replace All in a selection".into();
            return;
        }
        if paged && scope == Scope::Document && action != SearchAction::Find {
            panel.message = "Use Find All to search all pages".into();
            return;
        }
        if needle.is_empty() {
            panel.message = "Enter a search term".into();
            return;
        }
        let original_marks =
            (action == SearchAction::Bookmark).then(|| self.tabs[self.active].marked_rows(cx));
        let mut buffers = vec![];
        if scope != Scope::Folder {
            for (i, t) in self.tabs.iter().enumerate() {
                if scope != Scope::Tabs && i != self.active {
                    continue;
                }
                let state = t.editor.read(cx);
                let range = if scope == Scope::Selection {
                    state.selected_range()
                } else {
                    0..state.text().len()
                };
                if scope == Scope::Selection && range.is_empty() {
                    panel.message = "Select text first".into();
                    return;
                }
                let page = t
                    .file
                    .as_ref()
                    .and_then(Source::page)
                    .map(|p| (p.index, p.extended));
                let stream = if page.is_some() && matches!(scope, Scope::Document | Scope::Tabs) {
                    t.file.clone()
                } else {
                    None
                };
                buffers.push((
                    t.editor.entity_id(),
                    t.revision,
                    page,
                    stream,
                    t.title.clone(),
                    state.text().clone(),
                    range,
                ));
            }
        }
        let stop = Arc::new(AtomicBool::new(false));
        panel.job = Some(stop.clone());
        panel.message = "Searching…".into();
        let check = stop.clone();
        let task = cx.background_spawn(async move {
            let needle = if mode == Mode::Regex && dot_all {
                format!("(?s:{needle})")
            } else {
                needle
            };
            let query = Query::new(&needle, mode, case, word)?;
            let mut rows = vec![];
            let mut limited = false;
            if scope == Scope::Folder {
                let root = folder.ok_or("Choose a folder")?;
                let found = query
                    .filtered_files(&root, &filters, recursive, || check.load(Ordering::Relaxed))?;
                limited = found.limited;
                for (path, hit) in found.rows {
                    let label = path
                        .strip_prefix(&root)
                        .unwrap_or(&path)
                        .display()
                        .to_string();
                    rows.push(Row {
                        target: Target::Disk(path),
                        label,
                        hit,
                    });
                }
            } else {
                for (id, revision, page, stream, label, rope, range) in buffers {
                    if check.load(Ordering::Relaxed) || rows.len() >= LIMIT {
                        break;
                    }
                    if let Some(source) = stream {
                        let found = query.paged(&source, LIMIT - rows.len(), || {
                            check.load(Ordering::Relaxed)
                        })?;
                        for hit in found {
                            rows.push(Row {
                                target: Target::Paged(id),
                                label: label.clone(),
                                hit,
                            });
                        }
                        continue;
                    }
                    let text = rope.to_string();
                    if action == SearchAction::Count {
                        return Ok(Output::Count(
                            query.count_matches(&text[range], || check.load(Ordering::Relaxed))?,
                        ));
                    }
                    if matches!(action, SearchAction::Step | SearchAction::ReplaceOne) {
                        if action == SearchAction::ReplaceOne
                            && (!selected.is_empty() || skip_empty)
                            && let Some(output) =
                                query.replacement_at(&text, selected.clone(), &replacement)?
                        {
                            return Ok(Output::Edit(id, revision, selected, output, 1));
                        }
                        let next = query.step(
                            &text,
                            selected.clone(),
                            backward,
                            wrap,
                            skip_empty,
                            || check.load(Ordering::Relaxed),
                        )?;
                        return Ok(Output::Step(id, revision, selected, next));
                    }
                    if action == SearchAction::Bookmark {
                        let found =
                            query.matching_rows(&text, range.clone(), bookmarks::LIMIT, || {
                                check.load(Ordering::Relaxed)
                            })?;
                        return Ok(Output::Bookmarks(id, revision, range, found));
                    }
                    if action == SearchAction::Replace {
                        let (output, count) = query.replace(&text[range.clone()], &replacement)?;
                        return Ok::<_, String>(Output::Edit(id, revision, range, output, count));
                    }
                    for hit in query.hits(&text, range, LIMIT - rows.len()) {
                        rows.push(Row {
                            target: Target::Buffer(id, revision, page),
                            label: label.clone(),
                            hit,
                        });
                    }
                }
            }
            Ok(Output::Results(rows, limited))
        });
        cx.spawn_in(w, async move |view, cx| {
            let outcome = task.await;
            let _ = view.update_in(cx, |pad, w, cx| {
                let Some(panel) = &mut pad.find else { return };
                if !panel
                    .job
                    .as_ref()
                    .is_some_and(|active| Arc::ptr_eq(active, &stop))
                {
                    return;
                }
                panel.job = None;
                let mut marks_changed = false;
                panel.message = match outcome {
                    Err(e) => e.lines().next_back().unwrap_or("Search failed").into(),
                    Ok(Output::Count(count)) => format!("Count: {count} matches"),
                    Ok(Output::Step(id, rev, previous, next)) => {
                        let tab = &pad.tabs[pad.active];
                        if tab.editor.entity_id() != id
                            || tab.revision != rev
                            || tab.editor.read(cx).selected_range() != previous
                        {
                            "Document or selection changed. Try again.".into()
                        } else if let Some(range) = next {
                            if range.is_empty() {
                                panel.last_empty = Some((id, rev, range.start));
                            }
                            let line =
                                tab.editor.read(cx).text().offset_to_point(range.start).row + 1;
                            tab.editor
                                .update(cx, |state, cx| state.set_selected_range(range, cx));
                            format!("Match on line {line}")
                        } else {
                            "No match found".into()
                        }
                    }
                    Ok(Output::Results(rows, limited)) => {
                        let count = rows.len();
                        panel.rows = rows;
                        panel.collapsed = count > 0;
                        if panel.collapsed {
                            pad.tabs[pad.active].editor.focus_handle(cx).focus(w, cx);
                        }
                        let unit = if scope == Scope::Folder {
                            "matching lines"
                        } else {
                            "matches"
                        };
                        format!(
                            "{count} {unit}{}",
                            if limited || count == LIMIT {
                                " · limit reached"
                            } else {
                                ""
                            }
                        )
                    }
                    Ok(Output::Bookmarks(id, rev, range, found)) => {
                        let t = &pad.tabs[pad.active];
                        let previous = t.marked_rows(cx);
                        if t.editor.entity_id() != id
                            || t.revision != rev
                            || pad.panes.comparing()
                            || t.file.as_ref().and_then(Source::page).is_some()
                            || original_marks.as_ref() != Some(&previous)
                            || (scope == Scope::Selection
                                && (t.editor.read(cx).selections().len() != 1
                                    || t.editor.read(cx).selected_range() != range))
                        {
                            "Document, selection or bookmarks changed. Try again.".into()
                        } else if found.is_empty() && !purge {
                            "No matching lines · bookmarks unchanged".into()
                        } else {
                            let count = found.len();
                            let old = if purge { 0 } else { previous.len() };
                            match bookmarks::merged(if purge { vec![] } else { previous }, found) {
                                Err(message) => message.into(),
                                Ok(rows) => {
                                    marks_changed = purge || rows.len() != old;
                                    if marks_changed {
                                        t.set_marks(&rows, cx);
                                    }
                                    format!(
                                        "Matching lines: {count} · Added: {} · Total bookmarks: {}",
                                        rows.len() - old,
                                        rows.len()
                                    )
                                }
                            }
                        }
                    }
                    Ok(Output::Edit(id, rev, range, output, count)) => {
                        let t = &pad.tabs[pad.active];
                        if t.editor.entity_id() != id
                            || t.revision != rev
                            || t.file.as_ref().and_then(Source::page).is_some()
                            || t.editor.read(cx).selections().len() != 1
                            || ((scope == Scope::Selection || action == SearchAction::ReplaceOne)
                                && t.editor.read(cx).selected_range() != range)
                        {
                            "Document or selection changed. Try again.".into()
                        } else {
                            if count > 0 {
                                let marks = t.marked_rows(cx);
                                let lines = t.editor.read(cx).text().lines_len();
                                t.editor.update(cx, |state, cx| {
                                    let start = range.start;
                                    state.set_selected_range(range, cx);
                                    state.replace(output, w, cx);
                                    if action == SearchAction::ReplaceOne && backward {
                                        state.set_selected_range(start..start, cx);
                                    }
                                });
                                if t.editor.read(cx).text().lines_len() == lines {
                                    t.set_marks(&marks, cx);
                                }
                            }
                            if count == 1 {
                                "1 replacement".into()
                            } else {
                                format!("{count} replacements")
                            }
                        }
                    }
                };
                if marks_changed {
                    pad.schedule(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn jump(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.find.as_ref().and_then(|s| s.rows.get(index)).cloned() else {
            return;
        };
        let destination = match row.target {
            Target::Paged(id) => {
                if let Some(i) = self.tabs.iter().position(|t| t.editor.entity_id() == id) {
                    self.select(i, w, cx);
                    self.load_page(None, Some(row.hit), w, cx);
                    return;
                }
                None
            }
            Target::Buffer(id, revision, page) => self.tabs.iter().position(|t| {
                t.editor.entity_id() == id
                    && t.revision == revision
                    && t.file
                        .as_ref()
                        .and_then(Source::page)
                        .map(|p| (p.index, p.extended))
                        == page
            }),
            Target::Disk(path) => {
                if let Some(i) = self
                    .tabs
                    .iter()
                    .position(|t| t.file.as_ref().is_some_and(|f| f.path() == path))
                {
                    Some(i)
                } else {
                    self.open_at(path, Some(row.hit), w, cx);
                    return;
                }
            }
        };
        if let Some(i) = destination {
            self.select(i, w, cx);
            self.highlight_hit(&row.hit, cx);
        } else {
            self.status = "Result changed. Run the search again.".into();
            cx.notify();
        }
    }

    pub(super) fn highlight_hit(&mut self, hit: &Hit, cx: &mut Context<Self>) {
        let t = &self.tabs[self.active];
        let text = t.editor.read(cx).text();
        if let Some(stamp) = &hit.stamp
            && (t.dirty() || t.file.as_ref().is_none_or(|file| file.stamp() != stamp))
        {
            self.status = "File changed. Search the open tab again.".into();
            cx.notify();
            return;
        }
        if hit.range.end <= text.len()
            && text.is_char_boundary(hit.range.start)
            && text.is_char_boundary(hit.range.end)
            && text.offset_to_position(hit.range.start).line as usize + 1 == hit.line
        {
            t.editor.update(cx, |state, cx| {
                state.set_selected_range(hit.range.clone(), cx)
            });
        } else {
            self.status = "Result moved or outside the current page".into();
        }
        cx.notify();
    }
}
