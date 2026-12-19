use super::*;
use input::{Input, InputState, RopeExt};
use rspad::search::{FileScope, Hit, Mode, Query, ReplacementPlan};
use std::ops::Range;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

mod dialog;
mod replace;
mod results;
pub(super) use results::Results;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TabKind {
    Find,
    Replace,
    Files,
    Projects,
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

#[derive(Clone, PartialEq, Eq)]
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
    folder: Entity<InputState>,
    hidden: bool,
    projects: [bool; 3],
    job: Option<Arc<AtomicBool>>,
    message: String,
    _subscriptions: Vec<Subscription>,
}

impl Panel {
    pub(super) fn project_changed(&mut self, slot: usize, checked: bool) {
        if self.tab == TabKind::Projects {
            self.reset();
        }
        self.projects[slot] = checked;
    }
    pub(super) fn select_project(&mut self, slot: usize) {
        self.reset();
        self.projects = std::array::from_fn(|i| i == slot);
    }
    fn reset(&mut self) {
        if let Some(flag) = self.job.take() {
            flag.store(true, Ordering::Relaxed);
        }
        self.last_empty = None;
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
    ReplaceTabs,
    ReplaceDisk,
    Find,
    Replace,
    Bookmark,
}

enum Output {
    Count(usize),
    Disk(ReplacementPlan),
    Tabs(Vec<replace::Edit>, usize),
    Step(EntityId, u64, Range<usize>, Option<Range<usize>>),
    Bookmarks(EntityId, u64, Range<usize>, Vec<usize>),
    Results(Vec<Row>, bool, String),
    Edit(EntityId, u64, Range<usize>, String, usize),
}

fn search_seed(
    text: &input::Rope,
    selection: Range<usize>,
    cursor: usize,
    fill: bool,
    word: bool,
) -> String {
    let range = if !selection.is_empty() && fill {
        Some(selection)
    } else if selection.is_empty() && word {
        // Bound the walk even for a single token in a multi-megabyte line.
        let ident = |c: &char| c.is_alphanumeric() || *c == '_';
        let left = text
            .chars_at(cursor)
            .reversed()
            .take_while(ident)
            .take(1025)
            .map(char::len_utf8)
            .sum::<usize>();
        let right = text
            .chars_at(cursor)
            .take_while(ident)
            .take(1025)
            .map(char::len_utf8)
            .sum::<usize>();
        Some(cursor - left..cursor + right)
    } else {
        None
    };
    let Some(range) = range.filter(|r| r.len() <= 1024) else {
        return String::new();
    };
    let seed = text.slice(range).to_string();
    if seed.contains(['\n', '\r']) {
        String::new()
    } else {
        seed
    }
}

impl Pad {
    pub(super) fn show_find(&mut self, tab: TabKind, w: &mut Window, cx: &mut Context<Self>) {
        self.pause_monitor(cx);
        self.dismiss_tools();
        self.library.close();
        if self.find.is_none() {
            let state = self.tabs[self.active].editor.read(cx);
            let prefs = self.settings.prefs;
            let seed = search_seed(
                state.text(),
                state.selected_range(),
                state.cursor(),
                prefs.find_selection,
                prefs.find_word,
            );
            let needle = cx.new(|cx| {
                InputState::new(w, cx)
                    .placeholder("Find")
                    .default_value(seed)
            });
            let replacement = cx.new(|cx| InputState::new(w, cx).placeholder("Replace with"));
            let filters = cx.new(|cx| InputState::new(w, cx).placeholder("*.*"));
            let folder = cx.new(|cx| InputState::new(w, cx).placeholder("Choose a folder"));
            let subscriptions = [&needle, &filters, &replacement, &folder]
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
                folder,
                hidden: false,
                projects: std::array::from_fn(|i| !self.projects.slots[i].is_empty()),
                job: None,
                message: String::new(),
                _subscriptions: subscriptions,
            });
        }
        let panel = self.find.as_mut().unwrap();
        if panel.tab != tab {
            panel.reset();
        }
        if tab == TabKind::Files
            && self.settings.prefs.find_directory
            && panel.folder.read(cx).value().is_empty()
            && let Some(parent) = self.tabs[self.active]
                .file
                .as_ref()
                .and_then(|f| f.path().parent())
        {
            panel.folder.update(cx, |field, cx| {
                field.set_value(parent.display().to_string(), w, cx)
            });
        }
        panel.tab = tab;
        panel.collapsed = false;
        panel.scope = match (tab, panel.scope) {
            (TabKind::Files | TabKind::Projects, _) => Scope::Folder,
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
            TabKind::Files | TabKind::Projects => SearchAction::Find,
            _ if panel.scope == Scope::Selection || (paged && panel.scope == Scope::Document) => {
                SearchAction::Find
            }
            _ => SearchAction::Step,
        };
        self.search(action, w, cx);
    }

    pub(super) fn hide_find(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.find.as_ref().is_some_and(|s| s.collapsed) {
            self.results.visible = false;
        }
        self.find = None;
        self.tabs[self.active].editor.focus_handle(cx).focus(w, cx);
        cx.notify();
    }

    pub(super) fn find_directory(
        &mut self,
        dir: &std::path::Path,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_find(TabKind::Files, w, cx);
        if let Some(panel) = &mut self.find {
            panel.reset();
            panel.folder.update(cx, |field, cx| {
                field.set_value(dir.display().to_string(), w, cx)
            });
        }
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
                let _ = view.update_in(cx, |pad, w, cx| {
                    if let Some(panel) = &mut pad.find
                        && panel.tab == TabKind::Files
                    {
                        panel.reset();
                        panel.scope = Scope::Folder;
                        panel.folder.update(cx, |field, cx| {
                            field.set_value(root.display().to_string(), w, cx)
                        });
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    fn search(&mut self, action: SearchAction, w: &mut Window, cx: &mut Context<Self>) {
        let loading = self.loading();
        let open = if action == SearchAction::ReplaceDisk {
            replace::open_paths(self, cx)
        } else {
            Vec::new()
        };
        let replacing =
            self.writing_files || (action == SearchAction::ReplaceDisk && self.peer_busy(cx));
        let Some(panel) = &mut self.find else { return };
        let last_empty = panel.last_empty;
        let backward = panel.backward;
        let wrap = panel.wrap;
        let dot_all = panel.dot_all;
        panel.reset();
        cx.notify();
        let needle = panel.needle.read(cx).value().to_string();
        let mut scope = if matches!(action, SearchAction::AllTabs | SearchAction::ReplaceTabs) {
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
        let projects = panel.tab == TabKind::Projects;
        let folder = PathBuf::from(panel.folder.read(cx).value().as_ref());
        let mut linked = Vec::new();
        let paths = if projects {
            let mut paths = Vec::new();
            for (i, selected) in panel.projects.iter().enumerate() {
                if *selected {
                    if self.projects.slots[i].is_empty() {
                        panel.message =
                            format!("Add files or folders to {} first", projects::NAMES[i]);
                        return;
                    }
                    paths.extend(self.projects.slots[i].files.iter().cloned());
                    linked.extend(self.projects.slots[i].directories.iter().cloned());
                }
            }
            paths
        } else {
            vec![folder.clone()]
        };
        let mut files = FileScope {
            paths,
            filters: panel.filters.read(cx).value().to_string(),
            recursive: projects || panel.recursive,
            hidden: !projects && panel.hidden,
        };
        if matches!(
            action,
            SearchAction::ReplaceTabs | SearchAction::ReplaceDisk
        ) && (replacing
            || loading
            || self.projects.slots.iter().any(|slot| slot.busy)
            || self.tabs.iter().any(|t| t.saving || t.reading)
            || self.panes.comparing())
        {
            panel.message = "Finish file operations and close Compare before replacing".into();
            return;
        }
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
        let mut skipped = 0;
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
                if action == SearchAction::ReplaceTabs
                    && (page.is_some() || state.selections().len() != 1)
                {
                    skipped += 1;
                    continue;
                }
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
        let before = open.clone();
        let task = cx.background_spawn(async move {
            let needle = if mode == Mode::Regex && dot_all {
                format!("(?s:{needle})")
            } else {
                needle
            };
            let query = Query::new(&needle, mode, case, word)?;
            let mut rows = vec![];
            let mut limited = false;
            let mut scan_summary = String::new();
            let mut edits = Vec::new();
            let mut bytes = 0;
            if scope == Scope::Folder {
                if !projects && (!folder.is_absolute() || !folder.is_dir()) {
                    return Err("Choose an absolute directory path".into());
                }
                let cancelled = || check.load(Ordering::Relaxed);
                if projects {
                    // A File node must never turn into a recursive directory search.
                    for path in &files.paths {
                        if cancelled() {
                            return Err("Cancelled".into());
                        }
                        if !path.is_absolute()
                            || path.to_string_lossy().starts_with("//")
                            || !path.is_file()
                        {
                            return Err(format!(
                                "Relink the missing project file: {}",
                                path.display()
                            ));
                        }
                    }
                    files.paths.extend(linked);
                }
                if action == SearchAction::ReplaceDisk {
                    return query
                        .plan_replacement(&files, &replacement, &open, cancelled)
                        .map(Output::Disk);
                }
                let found = query.search_in(&files, cancelled)?;
                limited = found.limited;
                scan_summary = found.skipped.summary();
                for (path, hit) in found.rows {
                    let label = if projects {
                        path.display().to_string()
                    } else {
                        path.strip_prefix(&folder)
                            .unwrap_or(&path)
                            .display()
                            .to_string()
                    };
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
                    if action == SearchAction::ReplaceTabs {
                        let (output, count) = query.replace(&text, &replacement)?;
                        if text != output {
                            bytes += output.len();
                            if bytes > 64 * 1024 * 1024 {
                                return Err("Over 64 MiB of output. Narrow your search.".into());
                            }
                            edits.push(replace::Edit {
                                id,
                                revision,
                                output,
                                count,
                            });
                        }
                        continue;
                    }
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
            if action == SearchAction::ReplaceTabs {
                return Ok(Output::Tabs(edits, skipped));
            }
            Ok(Output::Results(rows, limited, scan_summary))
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
                let outcome = match outcome {
                    Ok(Output::Disk(plan)) => return pad.review_disk(plan, before, stop, w, cx),
                    Ok(Output::Tabs(edits, skipped)) => {
                        return pad.review_tabs(edits, skipped, stop, w, cx);
                    }
                    other => other,
                };
                panel.job = None;
                let mut marks_changed = false;
                panel.message = match outcome {
                    Ok(Output::Disk(_) | Output::Tabs(..)) => unreachable!(),
                    Err(e) => e.lines().next_back().unwrap_or("Search failed").into(),
                    Ok(Output::Count(count)) => format!("Matches: {count}"),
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
                    Ok(Output::Results(rows, limited, scan_summary)) => {
                        let count = rows.len();
                        pad.results = Results::new(
                            rows,
                            panel.needle.read(cx).value().to_string(),
                            limited || count == LIMIT,
                            &scan_summary,
                        );
                        panel.collapsed = count > 0 && !pad.settings.prefs.find_stay_open;
                        if panel.collapsed {
                            pad.tabs[pad.active].editor.focus_handle(cx).focus(w, cx);
                        }
                        let unit = match (scope, count) {
                            (Scope::Folder, 1) => "matching line",
                            (Scope::Folder, _) => "matching lines",
                            (_, 1) => "match",
                            _ => "matches",
                        };
                        format!(
                            "{count} {unit}{}{scan_summary}",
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
        let Some(row) = self.results.select(index) else {
            return;
        };
        cx.notify();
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
            self.highlight_hit(&row.hit, w, cx);
        } else {
            self.status = "Result changed. Run the search again.".into();
            cx.notify();
        }
    }

    pub(super) fn highlight_hit(&mut self, hit: &Hit, w: &Window, cx: &mut Context<Self>) {
        let t = &self.tabs[self.active];
        let text = t.editor.read(cx).text();
        if let Some(stamp) = &hit.stamp
            && (t.dirty() || t.file.as_ref().is_none_or(|file| file.stamp() != stamp))
        {
            self.status = "File changed. Search the open tab again.".into();
            cx.notify();
            return;
        }
        // Disk results are absolute. Page-only results have no stamp and
        // their ranges already refer to the current editor buffer.
        if hit.stamp.is_some() && t.file.as_ref().and_then(Source::page).is_some() {
            self.load_page(None, Some(hit.clone()), w, cx);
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

#[cfg(test)]
mod tests {
    use super::{input::Rope, search_seed};
    #[test]
    fn seed_uses_unicode_word_or_single_line_selection() {
        let t = Rope::from("İzmir hello\nword");
        assert_eq!(search_seed(&t, 2..2, 2, true, true), "İzmir");
        assert_eq!(
            search_seed(&t, t.len()..t.len(), t.len(), true, true),
            "word"
        );
        assert_eq!(
            search_seed(&Rope::from("a".repeat(8192)), 4096..4096, 4096, true, true),
            ""
        );
        assert_eq!(search_seed(&t, 0..6, 6, true, false), "İzmir");
        assert_eq!(search_seed(&t, 0..6, 6, false, true), "");
        assert_eq!(search_seed(&t, 0..t.len(), 0, true, true), "");
        assert_eq!(
            search_seed(&Rope::from("x".repeat(1025)), 0..1025, 0, true, true),
            ""
        );
    }
}
