use super::*;
use input::{Input, InputState, RopeExt};
use rspad::search::{FileScope, Hit, Mode, Query, ReplacementPlan};
use std::ops::Range;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

mod buffer;
mod controls;
pub(super) use buffer::Buffer;
use controls::Field;
use gpui_kit::component::slider::{SliderEvent, SliderState};
mod dialog;
mod extras;
#[cfg(feature = "diagnostics")]
pub(super) mod probe;
mod replace;
mod results;
mod styles;
pub(super) use extras::{CharacterRange, IncrementalSearch};
pub(super) use results::Results;
pub(super) use styles::{
    ClearStyle, CopyStyle, Highlights, JumpToStyle, StyleAll, StyleOne, search_mark_menus,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TabKind {
    Find,
    Replace,
    Files,
    Projects,
    Mark,
    Incremental,
    CharacterRange,
    Results,
}

use rspad::recovery::macros::{SearchOperation, SearchStep};
#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Document,
    Page,
    Selection,
    Tabs,
    Folder,
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Target {
    Buffer(EntityId, u64, Option<(u64, u64)>),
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
    previous: Option<Box<Panel>>,
    only_found: bool,
    transparency: bool,
    opacity: Entity<SliderState>,
    two_buttons: bool,
    replace_stop: bool,
    always: bool,
    purge: bool,
    bookmark_lines: bool,
    recursive: bool,
    fallback: Option<Encoding>,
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
    extra: Option<extras::Extra>,
    job: Option<Arc<AtomicBool>>,
    message: String,
    _subscriptions: Vec<Subscription>,
}

impl Panel {
    pub(super) fn translate_inputs(&self, turkish: bool, w: &mut Window, cx: &mut Context<Pad>) {
        let tr = i18n::labels(turkish);
        for (field, key) in [
            (&self.needle, "Find"),
            (&self.replacement, "Replace with"),
            (&self.folder, "Choose a folder"),
        ] {
            field.update(cx, |field, cx| field.set_placeholder(tr(key), w, cx));
        }
    }

    pub(super) fn smart_options(&self) -> (bool, bool) {
        (self.case, self.word)
    }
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
    Mark,
}

enum Output {
    Count(usize),
    Disk(ReplacementPlan),
    Tabs(Vec<replace::Edit>, usize),
    Step(EntityId, u64, Range<usize>, Option<Range<usize>>),
    Marks(
        EntityId,
        u64,
        Range<usize>,
        Vec<Range<usize>>,
        Option<Vec<usize>>,
    ),
    Results(Vec<Row>, bool, String),
    Edit(
        EntityId,
        u64,
        Range<usize>,
        String,
        usize,
        Option<Range<usize>>,
    ),
}

// Compute the following match off the UI thread, against the new text.
// An empty match immediately after its own insertion must not loop forever.
fn after_replace(
    query: &Query,
    mut text: Buffer,
    selection: Range<usize>,
    output: &str,
    backward: bool,
    wrap: bool,
    cancelled: impl Fn() -> bool,
) -> Result<Option<Range<usize>>, String> {
    let cursor = selection.start + if backward { 0 } else { output.len() };
    let empty = selection.is_empty();
    text.0.replace(selection, output);
    query.step(&text, cursor..cursor, backward, wrap, empty, cancelled)
}

pub(super) fn seed_range(
    text: &input::Rope,
    selection: Range<usize>,
    cursor: usize,
    fill: bool,
    word: bool,
) -> Option<Range<usize>> {
    if !selection.is_empty() && fill {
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
    }
    .filter(|r| r.len() <= 1024 && !r.is_empty())
}

fn search_seed(
    text: &input::Rope,
    selection: Range<usize>,
    cursor: usize,
    fill: bool,
    word: bool,
) -> String {
    let Some(range) = seed_range(text, selection, cursor, fill, word) else {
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
    pub(super) fn set_selection_search(
        &mut self,
        needle: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> (bool, bool, bool) {
        self.restore_find_after_refine();
        if self.find.as_ref().is_some_and(|p| p.tab.is_extra()) {
            self.close_search(cx);
        }
        Field::Find.remember(needle);
        if let Some(panel) = self.find.as_mut() {
            panel.reset();
            panel.mode = Mode::Literal;
            panel
                .needle
                .update(cx, |field, cx| field.set_value(needle.to_owned(), w, cx));
            (panel.case, panel.word, panel.wrap)
        } else {
            self.selected_find = Some(needle.to_owned());
            (false, false, true)
        }
    }

    pub(super) fn show_find(&mut self, tab: TabKind, w: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.is_empty() {
            return;
        }
        if tab != TabKind::Results {
            self.restore_find_after_refine();
        }
        if self
            .find
            .as_ref()
            .is_some_and(|panel| panel.tab != tab && (panel.extra.is_some() || tab.is_extra()))
        {
            self.close_search(cx);
        }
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
            let seed = if tab.is_extra() || tab == TabKind::Results {
                seed
            } else {
                self.selected_find.take().unwrap_or(seed)
            };
            let tr = i18n::labels(prefs.turkish);
            let needle = cx.new(|cx| {
                InputState::new(w, cx)
                    .placeholder(tr("Find"))
                    .default_value(if tab == TabKind::CharacterRange {
                        "0".into()
                    } else if tab == TabKind::Results {
                        String::new()
                    } else {
                        seed
                    })
            });
            let replacement = cx.new(|cx| {
                let state = InputState::new(w, cx).placeholder(tr("Replace with"));
                if tab == TabKind::CharacterRange {
                    state.default_value("127")
                } else {
                    state
                }
            });
            let filters = cx.new(|cx| InputState::new(w, cx).placeholder("*.*"));
            let folder = cx.new(|cx| InputState::new(w, cx).placeholder(tr("Choose a folder")));
            let mut subscriptions: Vec<_> = [&needle, &filters, &replacement, &folder]
                .into_iter()
                .map(|field| {
                    cx.subscribe_in(field, w, |pad, _, event: &InputEvent, w, cx| match event {
                        InputEvent::PressEnter { .. } => pad.default_search(w, cx),
                        InputEvent::Change => {
                            if let Some(panel) = &mut pad.find {
                                panel.reset();
                                match panel.tab {
                                    TabKind::Incremental => pad.search_extra(None, w, cx),
                                    TabKind::CharacterRange => {
                                        if let Some(extra) = &mut panel.extra {
                                            extra.set_character_kind(extras::CharacterSet::Custom);
                                        }
                                    }
                                    _ => {}
                                }
                                cx.notify();
                            }
                        }
                        _ => {}
                    })
                })
                .collect();
            let opacity = cx.new(|_| {
                SliderState::new()
                    .min(20.)
                    .max(100.)
                    .step(5.)
                    .default_value(70.)
            });
            subscriptions.push(cx.subscribe(&opacity, |_, _, _: &SliderEvent, cx| cx.notify()));
            self.find = Some(Panel {
                tab,
                previous: None,
                only_found: true,
                transparency: false,
                opacity,
                two_buttons: false,
                replace_stop: false,
                always: false,
                purge: false,
                bookmark_lines: false,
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
                fallback: None,
                projects: std::array::from_fn(|i| !self.projects.slots[i].is_empty()),
                extra: extras::Extra::new(tab, &self.tabs[self.active], cx),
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
        if panel.tab.is_extra() {
            return self.search_extra(Some(false), w, cx);
        }
        let paged = self.tabs[self.active]
            .file
            .as_ref()
            .and_then(Source::page)
            .is_some();
        let action = match panel.tab {
            TabKind::Results => return self.refine_results(w, cx),
            TabKind::Mark => SearchAction::Mark,
            TabKind::Files | TabKind::Projects => SearchAction::Find,
            _ if panel.scope == Scope::Selection || (paged && panel.scope == Scope::Document) => {
                SearchAction::Find
            }
            _ => SearchAction::Step,
        };
        self.search(action, w, cx);
    }

    pub(super) fn hide_find(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.restore_find_after_refine() {
            if let Some(panel) = self.find.as_ref().filter(|p| !p.collapsed) {
                panel.needle.focus_handle(cx).focus(w, cx);
                cx.notify();
                return;
            }
            if self.results.visible {
                self.results_focus.focus(w, cx);
                cx.notify();
                return;
            }
        } else {
            if self.find.as_ref().is_some_and(|s| s.collapsed) {
                self.results.visible = false;
            }
            self.close_search(cx);
        }
        if let Some(tab) = self.tabs.get(self.active) {
            tab.editor.focus_handle(cx).focus(w, cx);
        }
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
        self.search_directed(action, None, w, cx);
    }

    fn search_directed(
        &mut self,
        action: SearchAction,
        direction: Option<bool>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .find
            .as_ref()
            .is_some_and(|p| p.tab == TabKind::Results)
        {
            return self.refine_results(w, cx);
        }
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
        let backward = direction.unwrap_or(panel.backward);
        let wrap = panel.wrap;
        let dot_all = panel.dot_all;
        let replace_stop = panel.replace_stop;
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
            fallback: panel.fallback,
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
        let bookmark_lines = panel.bookmark_lines;
        let replacement = panel.replacement.read(cx).value().to_string();
        let active = &self.tabs[self.active];
        let paged = active.file.as_ref().and_then(Source::page).is_some();
        let state = active.editor.read(cx);
        let selected = state.selected_range();
        let skip_empty =
            last_empty == Some((active.editor.entity_id(), active.revision, selected.start));
        if matches!(action, SearchAction::Replace | SearchAction::ReplaceOne) && active.read_only {
            panel.message = "The active document is read-only".into();
            return;
        }
        if matches!(
            action,
            SearchAction::Replace | SearchAction::ReplaceOne | SearchAction::Mark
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
            (action == SearchAction::Mark && bookmark_lines).then(|| active.marked_rows(cx));
        let mark_generation = active.highlights.generation(styles::FIND_MARK);
        let result_limit = self.settings.prefs.result_limit;
        let record = if self.tape.recording()
            && !paged
            && matches!(scope, Scope::Document | Scope::Selection)
        {
            let operation = match action {
                SearchAction::Step => Some(SearchOperation::FindNext),
                SearchAction::ReplaceOne => Some(SearchOperation::ReplaceOne),
                SearchAction::Replace => Some(SearchOperation::ReplaceAll),
                _ => None,
            };
            operation.map(|operation| SearchStep {
                operation,
                needle: needle.clone(),
                // A Find step must not save unrelated contents of the Replace field.
                replacement: if operation == SearchOperation::FindNext {
                    String::new()
                } else {
                    replacement.clone()
                },
                mode: mode.into(),
                case,
                word,
                dot_all,
                backward,
                wrap,
                in_selection: scope == Scope::Selection,
            })
        } else {
            None
        };
        let mut buffers = vec![];
        let mut skipped = 0;
        let mut open_buffers = std::collections::HashMap::new();
        if scope == Scope::Folder
            && action == SearchAction::Find
            && !self.settings.prefs.prefer_disk
        {
            for tab in &self.tabs {
                let Some(file) = &tab.file else { continue };
                // A paged tab only holds part of the file. Never shadow the full source with it.
                if file.page().is_none() && !tab.reading {
                    open_buffers.insert(
                        file.path().to_path_buf(),
                        (
                            Target::Buffer(tab.editor.entity_id(), tab.revision, None),
                            Buffer(tab.editor.read(cx).text().clone()),
                        ),
                    );
                }
            }
        }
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
                    .map(|p| (p.index, p.extra_pages));
                if action == SearchAction::ReplaceTabs
                    && !replace::can_edit(t.read_only, page.is_some(), state.selections().len())
                {
                    skipped += 1;
                    continue;
                }
                let stream = if page.is_some() && matches!(scope, Scope::Document | Scope::Tabs) {
                    if t.dirty() {
                        panel.message = "Save edited ranges before searching all pages".into();
                        return;
                    }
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
                    Buffer(state.text().clone()),
                    range,
                ));
            }
        }
        Field::Find.remember(&needle);
        if matches!(
            action,
            SearchAction::Replace
                | SearchAction::ReplaceOne
                | SearchAction::ReplaceTabs
                | SearchAction::ReplaceDisk
        ) {
            Field::Replace.remember(&replacement);
        }
        if scope == Scope::Folder {
            Field::Filters.remember(&files.filters);
            if !projects && let Some(path) = folder.to_str() {
                Field::Directory.remember(path);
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
                let found =
                    query.search_in_with_buffers(&files, result_limit, cancelled, |path| {
                        open_buffers.get(path).map(|(_, text)| text)
                    })?;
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
                        target: if hit.stamp.is_none() {
                            open_buffers
                                .get(&path)
                                .ok_or("Missing document snapshot")?
                                .0
                                .clone()
                        } else {
                            Target::Disk(path)
                        },
                        label,
                        hit,
                    });
                }
            } else {
                for (id, revision, page, stream, label, text, range) in buffers {
                    if check.load(Ordering::Relaxed) || rows.len() >= result_limit {
                        break;
                    }
                    if let Some(source) = stream {
                        let found = query.paged(&source, result_limit - rows.len(), || {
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
                    if action == SearchAction::ReplaceTabs {
                        if let Some(edit) = replace::Edit::prepare(
                            id,
                            revision,
                            &query,
                            &text.0.to_string(),
                            &replacement,
                            &mut bytes,
                            || check.load(Ordering::Relaxed),
                        )? {
                            edits.push(edit);
                        }
                        continue;
                    }
                    if action == SearchAction::Count {
                        return Ok(Output::Count(
                            query.count_matches(&text, range, || check.load(Ordering::Relaxed))?,
                        ));
                    }
                    if matches!(action, SearchAction::Step | SearchAction::ReplaceOne) {
                        if action == SearchAction::ReplaceOne
                            && (!selected.is_empty() || skip_empty)
                            && let Some(output) =
                                query.replacement_at(&text, selected.clone(), &replacement)?
                        {
                            let next = if replace_stop {
                                None
                            } else {
                                after_replace(
                                    &query,
                                    text,
                                    selected.clone(),
                                    &output,
                                    backward,
                                    wrap,
                                    || check.load(Ordering::Relaxed),
                                )?
                            };
                            return Ok(Output::Edit(id, revision, selected, output, 1, next));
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
                    if action == SearchAction::Mark {
                        let cancelled = || check.load(Ordering::Relaxed);
                        let found = query.matching_ranges(
                            &text,
                            range.clone(),
                            styles::LIMIT,
                            cancelled,
                        )?;
                        let lines = if bookmark_lines {
                            Some(query.matching_rows(
                                &text,
                                range.clone(),
                                bookmarks::LIMIT,
                                cancelled,
                            )?)
                        } else {
                            None
                        };
                        return Ok(Output::Marks(id, revision, range, found, lines));
                    }
                    if action == SearchAction::Replace {
                        let text = text.0.slice(range.clone()).to_string();
                        let (output, count) =
                            query.replace_cancelled(&text, &replacement, || {
                                check.load(Ordering::Relaxed)
                            })?;
                        return Ok::<_, String>(Output::Edit(
                            id, revision, range, output, count, None,
                        ));
                    }
                    for hit in query.try_hits(&text, range, result_limit - rows.len(), || {
                        check.load(Ordering::Relaxed)
                    })? {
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
                let reveal = matches!(&outcome, Ok(Output::Results(..)));
                let outcome = match outcome {
                    Ok(Output::Disk(plan)) => return pad.review_disk(plan, before, stop, w, cx),
                    Ok(Output::Tabs(edits, skipped)) => {
                        return pad.review_tabs(edits, skipped, stop, w, cx);
                    }
                    other => other,
                };
                panel.job = None;
                let mut marks_changed = false;
                let mut captured = None;
                let mut advanced = false;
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
                                .update(cx, |state, cx| state.nrr_select_found(range, false, cx));
                            captured = Some((tab.editor.clone(), false));
                            format!("Match on line {line}")
                        } else {
                            captured = Some((tab.editor.clone(), false));
                            "No match found".into()
                        }
                    }
                    Ok(Output::Results(rows, limited, scan_summary)) => {
                        let count = rows.len();
                        pad.results.start_search(
                            Results::new(
                                rows,
                                panel.needle.read(cx).value().to_string(),
                                limited || count == result_limit,
                                &scan_summary,
                                pad.settings.prefs.one_result_per_line,
                            ),
                            pad.settings.prefs.purge_results,
                        );
                        panel.collapsed = count > 0 && !pad.settings.prefs.find_stay_open;
                        if panel.collapsed {
                            pad.tabs[pad.active].editor.focus_handle(cx).focus(w, cx);
                        }
                        let unit = if count == 1 { "match" } else { "matches" };
                        format!(
                            "{count} {unit}{}{scan_summary}",
                            if limited || count == result_limit {
                                " · limit reached"
                            } else {
                                ""
                            }
                        )
                    }
                    Ok(Output::Marks(id, rev, range, found, lines)) => {
                        let t = &pad.tabs[pad.active];
                        if t.editor.entity_id() != id
                            || t.revision != rev
                            || pad.panes.comparing()
                            || t.file.as_ref().and_then(Source::page).is_some()
                            || t.highlights.generation(styles::FIND_MARK) != mark_generation
                            || original_marks
                                .as_ref()
                                .is_some_and(|rows| *rows != t.marked_rows(cx))
                            || (scope == Scope::Selection
                                && (t.editor.read(cx).selections().len() != 1
                                    || t.editor.read(cx).selected_range() != range))
                        {
                            "Document, selection or marks changed. Try again.".into()
                        } else {
                            let requested = found.len();
                            let rows = lines
                                .map(|rows| {
                                    let previous = if purge {
                                        vec![]
                                    } else {
                                        original_marks.clone().unwrap_or_default()
                                    };
                                    bookmarks::merged(previous, rows)
                                })
                                .transpose();
                            match rows.and_then(|rows| {
                                t.highlights.apply(styles::FIND_MARK, found, purge, cx)?;
                                Ok(rows)
                            }) {
                                Ok(Some(rows)) => {
                                    marks_changed = original_marks.as_ref() != Some(&rows);
                                    if marks_changed {
                                        t.set_marks(&rows, cx);
                                    }
                                    format!(
                                        "Matches marked: {requested} · Bookmarked lines: {}",
                                        rows.len()
                                    )
                                }
                                Ok(None) => format!("Matches marked: {requested}"),
                                Err(message) => message.into(),
                            }
                        }
                    }
                    Ok(Output::Edit(id, rev, range, output, count, next)) => {
                        let t = &pad.tabs[pad.active];
                        if t.editor.entity_id() != id
                            || t.revision != rev
                            || t.read_only
                            || t.file.as_ref().and_then(Source::page).is_some()
                            || t.editor.read(cx).selections().len() != 1
                            || ((scope == Scope::Selection || action == SearchAction::ReplaceOne)
                                && t.editor.read(cx).selected_range() != range)
                        {
                            "Document or selection changed. Try again.".into()
                        } else {
                            captured = Some((t.editor.clone(), count > 0));
                            if count > 0 {
                                let next_empty =
                                    next.as_ref().filter(|r| r.is_empty()).map(|r| r.start);
                                let marks = t.marked_rows(cx);
                                let lines = t.editor.read(cx).text().lines_len();
                                t.editor.update(cx, |state, cx| {
                                    let start = range.start;
                                    state.set_selected_range(range, cx);
                                    state.replace(output, w, cx);
                                    if let Some(range) = next {
                                        state.nrr_select_found(range, false, cx);
                                        advanced = true;
                                    } else if action == SearchAction::ReplaceOne && backward {
                                        state.set_selected_range(start..start, cx);
                                    }
                                });
                                if let Some(offset) = next_empty {
                                    // The Change subscriber increments the revision after this update.
                                    let needle = panel.needle.entity_id();
                                    cx.defer_in(w, move |p, _, _| {
                                        if let Some(panel) = &mut p.find
                                            && panel.needle.entity_id() == needle
                                            && let Some(tab) = p.tabs.get(p.active)
                                            && tab.editor.entity_id() == id
                                        {
                                            panel.last_empty = Some((id, tab.revision, offset));
                                        }
                                    });
                                }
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
                if reveal {
                    pad.reveal_panels();
                }
                if let (Some(step), Some((editor, edited))) = (record, captured) {
                    let follow = advanced.then(|| SearchStep {
                        operation: SearchOperation::FindNext,
                        replacement: String::new(),
                        ..step.clone()
                    });
                    for search in std::iter::once(step).chain(follow) {
                        pad.capture_command(
                            &editor,
                            rspad::recovery::macros::Step::Search { search },
                            edited,
                            cx,
                        );
                    }
                }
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
            Target::Paged(id) => self.tabs.iter().position(|t| t.editor.entity_id() == id),
            Target::Buffer(id, revision, page) => self.tabs.iter().position(|t| {
                t.editor.entity_id() == id
                    && t.revision == revision
                    && t.file
                        .as_ref()
                        .and_then(Source::page)
                        .map(|p| (p.index, p.extra_pages))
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
                    self.load_file(
                        path,
                        row.hit
                            .encoding_hint
                            .map(Encoding::label)
                            .unwrap_or_default()
                            .into(),
                        Some(row.hit),
                        w,
                        cx,
                    );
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
            && (t.dirty()
                || t.file.as_ref().is_none_or(|file| {
                    file.stamp() != stamp
                        || hit
                            .encoding_hint
                            .is_some_and(|e| file.encoding() != e.label())
                }))
        {
            self.status = "File changed. Search the open tab again.".into();
            cx.notify();
            return;
        }
        if hit.disk_offsets {
            let Some(source) = t.file.clone() else { return };
            if source.page().is_some() {
                self.load_page(None, Some(hit.clone()), w, cx);
            } else if !t.reading && !t.saving {
                let (editor, revision) = (t.editor.clone(), t.revision);
                let text = text.clone();
                let mut hit = hit.clone();
                self.tabs[self.active].reading = true;
                let task = cx.background_spawn({
                    let hit = hit.clone();
                    async move { source.editor_hit(&hit, text.chars()) }
                });
                cx.spawn_in(w, async move |view, cx| {
                    let result = task.await;
                    let _ = view.update_in(cx, |pad, _, cx| {
                        let Some(i) = pad.tabs.iter().position(|tab| tab.editor == editor) else {
                            return;
                        };
                        pad.tabs[i].reading = false;
                        if pad.active == i && pad.tabs[i].revision == revision {
                            match result {
                                Ok(range) => {
                                    hit.range = range;
                                    pad.select_hit_range(&hit, cx);
                                }
                                Err(error) => pad.status = error,
                            }
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
        } else {
            self.select_hit_range(hit, cx);
        }
    }

    fn select_hit_range(&mut self, hit: &Hit, cx: &mut Context<Self>) {
        let t = &self.tabs[self.active];
        let text = t.editor.read(cx).text();
        if hit.range.end <= text.len()
            && text.is_char_boundary(hit.range.start)
            && text.is_char_boundary(hit.range.end)
            && text.offset_to_position(hit.range.start).line as usize + 1 == hit.line
        {
            t.editor.update(cx, |state, cx| {
                state.nrr_select_found(hit.range.clone(), false, cx)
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
    fn replace_advance_respects_direction_wrap_and_zero_width_progress() {
        use super::{Buffer, Mode, Query, after_replace};
        let text = |text: &str| Buffer(Rope::from(text));
        let q = Query::new("x", Mode::Literal, true, false).unwrap();
        let find =
            |back, wrap| after_replace(&q, text("x x"), 0..1, "🦀", back, wrap, || false).unwrap();
        assert_eq!(find(false, false), Some(5..6));
        assert_eq!(find(true, false), None);
        assert_eq!(find(true, true), Some(5..6));
        let q = Query::new(r"(?=x)", Mode::Regex, true, false).unwrap();
        assert_eq!(
            after_replace(&q, text("xx"), 0..0, "a", false, false, || false).unwrap(),
            Some(2..2)
        );
    }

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
