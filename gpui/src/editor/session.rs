use super::*;
use input::RopeExt;
use rspad::recovery::{
    Record, Session, Store,
    portable::{SessionFile, ViewState},
};
use std::{
    cell::Cell,
    collections::HashMap,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

mod npp_xml;

/// Most sessions are read sooner than this.
const PATIENCE: Duration = Duration::from_millis(500);

fn checkpoint_delay(seconds: u8, elapsed: Duration) -> Duration {
    Duration::from_millis(750).min(Duration::from_secs(seconds.into()).saturating_sub(elapsed))
}

#[derive(Default)]
struct PortableViews {
    tabs: HashMap<usize, ViewState>,
    alternate: Option<ViewState>,
}

struct RestoreState {
    active: usize,
    layout: Option<rspad::recovery::Layout>,
    groups: rspad::recovery::TabGroups,
    untouched: bool,
    views: PortableViews,
}

fn capture_view(state: &EditorState, pane: usize) -> ViewState {
    let selection = state.selected_range();
    let selection = if state.cursor() == selection.start {
        (selection.end, selection.start)
    } else {
        (selection.start, selection.end)
    };
    let height = f64::from(f32::from(state.line_height().unwrap_or(px(18.)))).max(1.);
    ViewState {
        pane,
        selection,
        first_visible_line: (-state.scroll_y_f64() / height).floor().max(0.) as usize,
        horizontal_offset: (-f32::from(state.scroll_offset().x)).round().max(0.) as u32,
        folded_lines: state
            .fold_candidates()
            .iter()
            .filter_map(|fold| {
                state
                    .display_map()
                    .folded_ranges()
                    .contains(fold)
                    .then_some(fold.start_line)
            })
            .collect(),
    }
}

fn restore_view(
    state: &mut EditorState,
    view: ViewState,
    w: &mut Window,
    cx: &mut Context<EditorState>,
) {
    let (anchor, head) = view.selection;
    let len = state.text().len();
    state.set_selected_range_with_direction(
        anchor.min(head).min(len)..anchor.max(head).min(len),
        head < anchor,
        cx,
    );
    state.set_initial_folded_lines(view.folded_lines, cx);
    let scroll = move |state: &mut EditorState, cx: &mut Context<EditorState>| {
        let height = f32::from(state.line_height().unwrap_or(px(18.))).max(1.);
        let line = view.first_visible_line.min(1_000_000_000);
        state.set_scroll_offset(
            point(
                px(-(view.horizontal_offset as f32)),
                px(-(line as f32) * height),
            ),
            cx,
        );
    };
    if state.line_height().is_some() {
        scroll(state, cx);
    } else {
        cx.on_next_frame(w, move |state, _, cx| scroll(state, cx));
    }
}

#[derive(Default)]
struct Clock {
    enabled: Cell<bool>,
    generation: Cell<u64>,
    purge_pending: Cell<bool>,
    restoring: Cell<bool>,
}

struct Prepared {
    session: Session<endings::Builder>,
    records: Vec<(usize, Record<endings::Builder>, endings::Builder)>,
    skipped: usize,
}

#[derive(Default)]
pub(super) struct Recovery {
    pub(super) store: Option<Arc<Store>>,
    loading: Option<Instant>,
    clock: Rc<Clock>,
    first_edit: Option<Instant>,
    timer: Option<Task<()>>,
    pub(super) warning: Option<String>,
}

impl Recovery {
    pub(super) fn additional(&self) -> Self {
        Self {
            store: self.store.clone(),
            clock: self.clock.clone(),
            ..Self::default()
        }
    }
    fn advance(&self) -> u64 {
        let generation = self.clock.generation.get() + 1;
        self.clock.generation.set(generation);
        generation
    }

    // Whether reading the session takes long enough to say so.
    pub(super) fn slow(&self) -> bool {
        self.loading
            .is_some_and(|start| start.elapsed() >= PATIENCE)
    }

    // Nothing worth mentioning while drafts are kept as usual.
    pub(super) fn ready(&self) -> bool {
        self.loading.is_none() && !self.clock.restoring.get() && self.clock.enabled.get()
    }

    pub(super) fn label(&self) -> &str {
        if self.loading.is_some() || self.clock.restoring.get() {
            "Restoring session…"
        } else if !self.clock.enabled.get() {
            "Recovery off"
        } else if self.first_edit.is_some() {
            "Checkpoint pending…"
        } else {
            "Local recovery on"
        }
    }
}

impl Prepared {
    fn new(mut session: Session<endings::Builder>) -> Self {
        for (i, paths) in std::mem::take(&mut session.projects)
            .into_iter()
            .enumerate()
        {
            if !paths.is_empty() && session.workspaces[i].items.is_empty() {
                session.workspaces[i] = projects::migrate(paths);
            }
        }
        let mut records = vec![];
        let mut skipped = 0;
        for (index, mut tab) in std::mem::take(&mut session.tabs).into_iter().enumerate() {
            let mut text = endings::Builder::default();
            if tab.draft.is_none()
                && let Some(source) = &tab.file
            {
                match source.reload(source.legacy_hint()).map(|(file, text)| {
                    if let Some(position) = source.page()
                        && position.index != 0
                        && file.page().is_some()
                        && let Ok(saved_page) = file.read_page(position.index)
                    {
                        return saved_page;
                    }
                    (file, text)
                }) {
                    Ok((source, content)) => {
                        tab.file = Some(source);
                        text = content.into();
                    }
                    Err(_) => {
                        skipped += 1;
                        continue;
                    }
                }
            }
            records.push((index, tab, text));
        }
        // Older versions saved a placeholder after closing the last tab.
        if let [(_, tab, _)] = records.as_slice()
            && !tab.pinned
            && tab.file.is_none()
            && tab.draft.is_none()
            && tab
                .title
                .strip_prefix("Untitled ")
                .is_some_and(|s| s.parse::<u32>().is_ok())
            && tab.output_encoding.is_none()
            && !tab.wrap
            && tab.manual_language.is_none()
            && tab.bookmarks.is_empty()
        {
            records.clear();
        }
        Self {
            session,
            records,
            skipped,
        }
    }
}

struct StartupData {
    restored: rspad::recovery::Restored<endings::Builder>,
    primary: Prepared,
    windows: Vec<Prepared>,
    prefs: std::io::Result<rspad::recovery::preferences::Preferences>,
    shortcuts: std::io::Result<std::collections::BTreeMap<String, String>>,
    languages: std::io::Result<Vec<UserLanguage>>,
    commands: std::io::Result<tools::Commands>,
    extra: rspad::recovery::preferences::desktop::Options,
    caution: Option<String>,
    catalog: Result<definitions::Catalog, String>,
    ui_pack: std::io::Result<String>,
}

pub(crate) struct Startup(Task<Result<StartupData, String>>);

impl Startup {
    // The primary window owns the only Store. Start its disk work before
    // opening the window, but apply the result only once the Pad is attached.
    pub(crate) fn begin(executor: &BackgroundExecutor) -> Self {
        Self(executor.spawn(async {
            #[cfg(feature = "diagnostics")]
            let home = crate::test_dir().into_os_string();
            #[cfg(not(feature = "diagnostics"))]
            let home = std::env::var_os("HOME").ok_or("Home directory unavailable")?;
            let dir = PathBuf::from(home).join("Library/Application Support/me.ymg.notepadrr");
            let mut restored = Store::restore(dir).map_err(|e| e.to_string())?;
            let windows = std::mem::take(&mut restored.session.windows)
                .into_iter()
                .map(Prepared::new)
                .collect::<Vec<_>>();
            let primary = Prepared::new(std::mem::take(&mut restored.session));
            let mut caution = None;
            let mut extra = restored.store.desktop().unwrap_or_else(|e| {
                caution = Some(format!("Desktop preferences reset · {e}"));
                Default::default()
            });
            let mut prefs = restored.store.preferences();
            if let Some(path) = extra.cloud.as_ref() {
                match restored.store.read_portable(path) {
                    Ok(loaded) => {
                        if let Err(e) = restored.store.save_preferences(loaded) {
                            caution = Some(format!("Local copy unavailable · {e}"));
                        }
                        prefs = Ok(loaded);
                    }
                    Err(e) => {
                        caution = Some(format!("Using local settings · {e}"));
                        extra.cloud = None;
                    }
                }
            }
            Ok(StartupData {
                prefs,
                shortcuts: restored.store.shortcuts(),
                languages: restored.store.languages(),
                commands: restored.store.commands(),
                extra,
                caution,
                catalog: definitions::load(&restored.store),
                ui_pack: restored.store.ui_pack(),
                restored,
                primary,
                windows,
            })
        }))
    }
}

impl Pad {
    pub(super) fn restore(&mut self, startup: Startup, w: &Window, cx: &mut Context<Self>) {
        self.recovery.loading = Some(Instant::now());
        let wait = cx.background_executor().timer(PATIENCE);
        cx.spawn(async move |view, cx| {
            wait.await;
            let _ = view.update(cx, |pad, cx| {
                if pad.loading() {
                    cx.notify();
                }
            });
        })
        .detach();
        cx.spawn_in(w, async move |view, cx| {
            let result = startup.0.await;
            let _ = view.update_in(cx, |pad, w, cx| {
                pad.recovery.loading = None;
                let data = match result {
                    Ok(data) => data,
                    Err(e) => {
                        pad.recovery.warning = Some(format!("Recovery unavailable · {e}"));
                        pad.start_blank(w, cx);
                        pad.start_update_check(cx);
                        cx.notify();
                        return;
                    }
                };
                let StartupData {
                    restored,
                    primary,
                    windows,
                    ..
                } = data;
                pad.recovery.store = Some(Arc::new(restored.store));
                if let Ok(commands) = data.commands {
                    pad.commands = commands;
                    pad.frame.dirty = true;
                }
                pad.shortcuts.set_commands(&pad.commands);
                pad.shortcuts.restore(data.shortcuts, cx);
                pad.load_macro_library(cx);
                match data.catalog {
                    Ok(db) => definitions::install(db),
                    Err(e) => pad.status = format!("Language definitions unavailable · {e}"),
                };
                match data
                    .ui_pack
                    .map_err(|e| e.to_string())
                    .and_then(|s| i18n::install(&s))
                {
                    Ok(()) => {}
                    Err(e) => pad.status = format!("Language file unavailable · {e}"),
                }
                pad.settings.extra = data.extra;
                pad.start_update_check(cx);
                pad.restore_settings(data.prefs, w, cx);
                match data
                    .languages
                    .map_err(|e| e.to_string())
                    .and_then(udl::restore_all)
                {
                    Ok(defs) => pad.apply_definitions(defs, None, cx),
                    Err(e) => pad.language_error = Some(e),
                }
                pad.recovery.clock.restoring.set(!windows.is_empty());
                pad.install_session(primary, restored.fallback, w, cx);
                if let Some(warning) = data.caution {
                    pad.status = warning;
                }
                pad.recovery.clock.enabled.set(restored.enabled);
                if !windows.is_empty() {
                    pad.restore_windows(windows, w, cx);
                } else if pad.open_request != 0 {
                    pad.schedule(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn restore_windows(&mut self, windows: Vec<Prepared>, w: &Window, cx: &mut Context<Self>) {
        cx.spawn_in(w, async move |view, cx| {
            for prepared in windows {
                let Ok(task) = view.update(cx, |_, cx| Self::open_additional(cx.entity(), cx))
                else {
                    return;
                };
                let mut pending = Some(prepared);
                if let Ok((handle, peer)) = task.await {
                    let _ = cx.update(|_, cx| {
                        let _ = handle.update(cx, |_, w, cx| {
                            peer.update(cx, |pad, cx| {
                                pad.install_session(pending.take().unwrap(), false, w, cx)
                            })
                        });
                    });
                }
                if let Some(mut fallback) = pending {
                    // If the OS refuses another window, keep all recovered drafts accessible.
                    let _ = view.update_in(cx, |p, w, cx| {
                        for (extra, slot) in fallback
                            .session
                            .workspaces
                            .iter_mut()
                            .zip(&p.projects.slots)
                        {
                            if slot.workspace.source.is_some()
                                || !slot.workspace.items.is_empty()
                                || slot.workspace.dirty
                            {
                                let mut merged = slot.workspace.clone();
                                if !extra.items.is_empty() {
                                    merged.items.append(&mut extra.items);
                                    merged.dirty = true;
                                    merged.source = None;
                                }
                                *extra = merged;
                            }
                        }
                        p.install_session(fallback, false, w, cx);
                        p.status = "Could not open another window · tabs restored here".into();
                    });
                }
            }
            let _ = view.update_in(cx, |pad, w, cx| {
                pad.recovery.clock.restoring.set(false);
                w.activate_window();
                pad.schedule(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn install_session(
        &mut self,
        prepared: Prepared,
        fallback: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Prepared {
            session,
            records,
            skipped,
        } = prepared;
        for (i, workspace) in session.workspaces.into_iter().enumerate() {
            let slot = &mut self.projects.slots[i];
            slot.restore(workspace);
            if let Some(panel) = &mut self.find
                && !slot.is_empty()
            {
                panel.project_changed(i, true);
            }
        }
        self.restore_folders(session.folders, cx);
        for entry in session.recent {
            if self.workspace.recent.len() >= usize::from(self.settings.prefs.recent_limit) {
                break;
            }
            if entry.path.is_absolute()
                && !self.workspace.recent.iter().any(|r| r.path == entry.path)
            {
                self.workspace.recent.push(entry);
            }
        }
        let untouched = self.open_request == 0 && (self.tabs.is_empty() || self.blank());
        if untouched {
            self.tabs.clear();
        }
        let drafts = self.install_records(
            records,
            RestoreState {
                active: session.active,
                layout: session.layout,
                groups: session.groups,
                untouched,
                views: PortableViews::default(),
            },
            w,
            cx,
        );
        self.start_blank(w, cx);
        if fallback {
            self.status = "Recovered an earlier checkpoint".into();
        } else if skipped > 0 {
            self.status = format!("Could not reopen {skipped} file(s)");
        } else if drafts > 0 {
            self.status = format!("Restored {drafts} unsaved tab(s)");
        }
        if !untouched {
            self.schedule(cx);
        }

        cx.notify();
    }

    // Launching leads straight to typing. The welcome screen is for new windows
    // and for a window whose last tab was closed.
    fn start_blank(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.is_empty() && self.open_request == 0 {
            let status = std::mem::take(&mut self.status);
            self.insert(None, String::new(), w, cx);
            self.status = status;
        }
    }

    fn install_records<T: Into<endings::Builder>>(
        &mut self,
        records: Vec<(usize, Record<T>, T)>,
        restore: RestoreState,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> usize {
        // Keep a document opened during an asynchronous restore in front.

        let RestoreState {
            active,
            layout,
            groups,
            untouched,
            mut views,
        } = restore;
        let current = if untouched {
            None
        } else {
            self.tabs.get(self.active).map(|t| t.editor.entity_id())
        };
        let mut restored = Vec::with_capacity(records.len());
        let mut drafts = 0;
        for (index, tab, text) in records {
            let dirty = tab.draft.is_some();
            if !dirty
                && tab.file.as_ref().is_some_and(|s| {
                    self.tabs
                        .iter()
                        .any(|t| t.file.as_ref().is_some_and(|f| f.path() == s.path()))
                })
            {
                continue;
            }

            let previous_counter = self.counter;
            self.insert_with_mode(
                tab.file,
                tab.draft.unwrap_or(text).into(),
                tab.manual_language.as_deref(),
                w,
                cx,
            );
            let last = self.tabs.last_mut().unwrap();
            if last.file.is_none() {
                if let Some(n) = tab
                    .title
                    .strip_prefix("Untitled ")
                    .and_then(|n| n.strip_suffix(".txt").unwrap_or(n).parse::<u32>().ok())
                {
                    self.counter = previous_counter.max(n.min(u32::MAX / 2));
                }
                last.title = tab.title;
            }
            restored.resize(index + 1, None);
            restored[index] = Some(last.editor.entity_id());
            last.pinned = tab.pinned;
            last.read_only = tab.read_only;
            last.tab_color = tab.tab_color.filter(|color| *color < 5);
            last.output_encoding = tab.output_encoding;
            if dirty || last.file.is_none() {
                last.classic_mac |= tab.classic_mac;
                last.editor.update(cx, |state, cx| {
                    state.nrr_set_crlf(tab.crlf);
                    state.nrr_set_classic_mac(last.classic_mac, cx)
                });
            }
            last.rtl = tab.rtl;
            if last.rtl.is_some() {
                last.editor
                    .update(cx, |state, cx| state.nrr_set_direction(tab.rtl, cx));
            }
            if dirty {
                last.savepoint.unsaved(&mut last.revision);
                drafts += 1;
            }
            last.wrap = tab.wrap && last.file.as_ref().and_then(Source::page).is_none();
            if last.file.as_ref().and_then(Source::page).is_none() {
                last.set_marks(&tab.bookmarks, cx);
            }
            let view = views.tabs.remove(&index);
            last.session_view = view.as_ref().map(|view| view.pane);
            last.editor.update(cx, |state, cx| {
                if last.read_only {
                    state.set_readonly(true, cx);
                }
                if last.wrap {
                    state.set_soft_wrap(true, w, cx);
                }
                let line = tab
                    .cursor
                    .0
                    .min(state.text().lines_len().saturating_sub(1) as u32);
                state.set_cursor_position(input::Position::new(line, tab.cursor.1), w, cx);
                if let Some(y) = tab.scroll_y {
                    state.set_scroll_y_f64(y.clamp(-1e10, 0.), cx);
                }
                if last.file.as_ref().and_then(Source::page).is_none()
                    && let Some(view) = view
                {
                    restore_view(state, view, w, cx);
                }
            });
        }
        let saved = restored.get(active).copied().flatten();
        if !self.tabs.is_empty() {
            self.tabs.sort_by_key(|t| !t.pinned);
            let wanted = current
                .or(saved)
                .or_else(|| restored.iter().flatten().next().copied());
            let active = self
                .tabs
                .iter()
                .position(|t| Some(t.editor.entity_id()) == wanted)
                .unwrap_or(0);
            self.select(active, w, cx);
            if untouched
                && saved.is_some()
                && let Some(layout) = layout
            {
                self.restore_layout(layout, &restored, w, cx);
                if self.panes.split() {
                    let ids = |indices: Vec<usize>| {
                        indices
                            .into_iter()
                            .filter_map(|i| restored.get(i).copied().flatten())
                            .collect::<Vec<_>>()
                    };
                    self.restore_groups(&ids(groups.right), groups.stacked);
                    self.restore_clones(&ids(groups.shared), w, cx);
                    self.reveal_current_tab();
                }
                if let Some(view) = views.alternate
                    && let Some(mirror) = self.panes.mirror()
                {
                    mirror.update(cx, |state, cx| restore_view(state, view, w, cx));
                }
            }
        }

        drafts
    }

    fn snapshot(&self, cx: &App) -> Session<input::Rope> {
        let mut state = self.local_snapshot(cx);
        state.windows = self
            .peers(cx)
            .iter()
            .map(|p| p.read(cx).local_snapshot(cx))
            .collect();
        state
    }

    fn local_snapshot(&self, cx: &App) -> Session<input::Rope> {
        Session {
            windows: vec![],
            recent: self.workspace.recent.clone(),
            projects: Default::default(),
            folders: self.folders.roots.clone(),
            workspaces: std::array::from_fn(|i| self.projects.slots[i].workspace.clone()),
            active: self.active,
            layout: self.saved_layout(cx),
            groups: if self.panes.split() {
                let right: Vec<_> = (0..self.tabs.len())
                    .filter(|&i| self.tab_in_view(i, 1))
                    .collect();
                let shared = right
                    .iter()
                    .copied()
                    .filter(|&i| self.tab_in_view(i, 0))
                    .collect();
                rspad::recovery::TabGroups {
                    right,
                    shared,
                    stacked: self.stacked_views(),
                }
            } else {
                Default::default()
            },
            tabs: self
                .tabs
                .iter()
                .map(|tab| {
                    let state = tab.editor.read(cx);
                    let pos = state.cursor_position();
                    Record {
                        file: tab.file.clone(),
                        output_encoding: tab.output_encoding.clone(),
                        classic_mac: tab.classic_mac,
                        crlf: state.nrr_crlf(),
                        rtl: tab.rtl,
                        manual_language: tab.manual_language.as_deref().map(str::to_owned),
                        title: tab.title.clone(),
                        pinned: tab.pinned,
                        read_only: tab.read_only,
                        tab_color: tab.tab_color,
                        scroll_y: Some(state.scroll_y_f64()),
                        bookmarks: tab.marked_rows(cx),
                        cursor: (pos.line, pos.character),
                        wrap: tab.wrap,
                        draft: tab.dirty().then(|| state.text().clone()),
                    }
                })
                .collect(),
        }
    }

    pub(super) fn schedule(&mut self, cx: &mut Context<Self>) {
        if !self.recovery.clock.enabled.get() || self.loading() {
            return;
        }
        let start = *self.recovery.first_edit.get_or_insert_with(Instant::now);
        let delay = checkpoint_delay(self.settings.prefs.recovery_seconds, start.elapsed());
        // Even a zero delay runs after a cross-window transfer has finished.
        let timer = cx.background_executor().timer(delay);
        self.recovery.timer = Some(cx.spawn(async move |view, cx| {
            timer.await;
            let _ = view.update(cx, |pad, cx| pad.write_later(false, cx));
        }));
    }

    pub(super) fn write_later(&mut self, purge: bool, cx: &mut Context<Self>) {
        if !self.recovery.clock.enabled.get() || self.loading() {
            return;
        }
        // Preserve the request to drop old drafts even if quit or another
        // checkpoint overtakes this background job.
        if purge {
            self.recovery.timer = None;
            self.recovery.clock.purge_pending.set(true);
        }
        let purge = self.recovery.clock.purge_pending.get();
        self.recovery.first_edit = None;
        let generation = self.recovery.advance();
        let store = self.recovery.store.clone().unwrap();
        let state = self.snapshot(cx);
        let job = cx.background_spawn(async move { store.checkpoint(generation, state, purge) });
        cx.spawn(async move |view, cx| {
            let result = job.await;
            let _ = view.update(cx, |pad, cx| {
                if pad.recovery.clock.generation.get() == generation {
                    if result.is_ok() {
                        pad.recovery.clock.purge_pending.set(false);
                    }
                    pad.recovery.warning = result.err().map(|e| format!("Recovery failed · {e}"));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn flush(&mut self, cx: &App) -> bool {
        if !self.recovery.clock.enabled.get() || self.loading() {
            return false;
        }
        let generation = self.recovery.advance();
        let store = self.recovery.store.as_ref().unwrap();
        match store.checkpoint(
            generation,
            self.snapshot(cx),
            self.recovery.clock.purge_pending.get(),
        ) {
            Ok(()) => true,
            Err(e) => {
                self.recovery.warning = Some(format!("Recovery failed · {e}"));
                false
            }
        }
    }

    pub(super) fn loading(&self) -> bool {
        self.recovery.loading.is_some() || self.recovery.clock.restoring.get()
    }

    pub(super) fn toggle_recovery(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.loading() || self.recovery.store.is_none() {
            return;
        }
        let enable = !self.recovery.clock.enabled.get();
        let (question, detail) = if enable {
            (
                "Turn on local recovery?",
                "Unsaved tabs will be stored as plain text in your private application support folder.",
            )
        } else {
            (
                "Turn off local recovery?",
                "This removes the current and previous checkpoints. Open documents stay in the editor.",
            )
        };
        let tr = i18n::labels(self.settings.prefs.turkish);
        let prompt = w.prompt(
            PromptLevel::Warning,
            tr(question),
            Some(tr(detail)),
            &[tr("Cancel"), tr("Continue")],
            cx,
        );
        cx.spawn(async move |view, cx| {
            if let Ok(1) = prompt.await {
                let _ = view.update(cx, |pad, cx| {
                    pad.recovery.timer = None;
                    pad.recovery.first_edit = None;
                    let generation = pad.recovery.advance();
                    match pad
                        .recovery
                        .store
                        .as_ref()
                        .unwrap()
                        .set_enabled(generation, enable)
                    {
                        Ok(()) => {
                            pad.recovery.clock.enabled.set(enable);
                            for peer in pad.peers(cx) {
                                peer.update(cx, |p, cx| {
                                    p.recovery.timer = None;
                                    p.recovery.first_edit = None;
                                    p.recovery.warning = None;
                                    cx.notify();
                                });
                            }
                            pad.recovery.warning = None;
                            pad.status.clear();
                            if enable {
                                pad.write_later(true, cx);
                            }
                        }
                        Err(e) => {
                            pad.recovery.clock.enabled.set(false);
                            pad.recovery.warning = Some(format!("Recovery unavailable · {e}"));
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }
}

impl Pad {
    pub(super) fn save_session(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.save_session_as(false, w, cx);
    }

    pub(super) fn export_npp_session(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.save_session_as(true, w, cx);
    }

    fn save_session_as(&mut self, xml: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.loading() || self.busy() {
            self.status = "Wait for file operations to finish".into();
            cx.notify();
            return;
        }
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let folder = tab.output_folder();
        let mut snapshot = self.local_snapshot(cx);
        let mut alternate = None;
        let file = if xml {
            let views = self
                .tabs
                .iter()
                .zip(&mut snapshot.tabs)
                .enumerate()
                .map(|(i, (tab, record))| {
                    let state = tab.editor.read(cx);
                    if state.language_name() != languages::AUTO {
                        record.manual_language = Some(state.language_name().to_string());
                    }
                    let side = if self.panes.split() {
                        usize::from(!self.tab_in_view(i, 0))
                    } else {
                        tab.session_view.unwrap_or(0)
                    };
                    Some(capture_view(state, side))
                })
                .collect::<Vec<_>>();
            if let Some(mirror) = self.panes.mirror() {
                alternate = Some(capture_view(mirror.read(cx), 0));
            }
            SessionFile::capture_with_views(snapshot, views)
        } else {
            SessionFile::capture(snapshot)
        };
        let file = match file {
            Ok(file) => file,
            Err(error) => {
                self.status = error;
                cx.notify();
                return;
            }
        };
        let tr = i18n::labels(self.settings.prefs.turkish);
        let warn = self.tabs.iter().any(|t| t.file.is_none() || t.dirty()).then(|| {
            w.prompt(
                PromptLevel::Warning,
                tr("Save references to files on disk?"),
                Some(tr("This session excludes untitled tabs and unsaved edits. Your open documents stay unchanged.")),
                &[tr("Cancel"), tr("Save Session")],
                cx,
            )
        });
        cx.spawn_in(w, async move |view, cx| {
            if let Some(warn) = warn
                && !matches!(warn.await, Ok(1))
            {
                return;
            }
            let Ok(dialog) = view.update(cx, |_, cx| {
                let name = if xml {
                    "Session.xml"
                } else {
                    "Session.nrrsession"
                };
                cx.prompt_for_new_path(&folder, Some(name))
            }) else {
                return;
            };
            let Ok(Ok(Some(path))) = dialog.await else {
                return;
            };
            let result = cx
                .background_spawn(async move {
                    if xml {
                        npp_xml::save(&file, alternate.as_ref(), &path)
                    } else {
                        file.save(&path)
                    }
                })
                .await;
            let _ = view.update(cx, |pad, cx| {
                pad.status = match result {
                    Ok(()) => "Session saved".into(),
                    Err(e) => format!("Could not save session · {e}"),
                };
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn choose_session(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.pick_session(false, w, cx);
    }

    pub(super) fn pick_session(&mut self, relink: bool, w: &mut Window, cx: &mut Context<Self>) {
        let tr = i18n::labels(self.settings.prefs.turkish);
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(
                tr(if relink {
                    "Relink Session"
                } else {
                    "Load Session"
                })
                .into(),
            ),
        });
        cx.spawn_in(w, async move |view, cx| {
            if let Ok(Ok(Some(paths))) = prompt.await
                && let Some(path) = paths.into_iter().next()
            {
                if !relink {
                    let _ = view.update_in(cx, |p, w, cx| p.load_session(path, w, cx).detach());
                    return;
                }
                let result = cx
                    .background_spawn(async move {
                        let session = npp_xml::read(&path, true)?;
                        let folder = session.folders()?;
                        Ok::<_, String>((session, folder))
                    })
                    .await;
                let (session, folder) = match result {
                    Ok(data) => data,
                    Err(error) => {
                        let _ = view.update(cx, |p, cx| {
                            p.status = error;
                            cx.notify();
                        });
                        return;
                    }
                };
                let mut roots = Vec::new();
                let count = folder.len();
                for (i, (old, title)) in folder.into_iter().enumerate() {
                    let caption = format!("{} / {} · {}", i + 1, count, title);
                    let Ok(answer) = cx.update(|w, cx| {
                        w.prompt(
                            PromptLevel::Info,
                            tr("Choose a new location for this folder"),
                            Some(&caption),
                            &[tr("Cancel"), tr("Choose Folder…"), tr("Skip this folder")],
                            cx,
                        )
                    }) else {
                        return;
                    };
                    match answer.await {
                        Ok(1) => {}
                        Ok(2) => continue,
                        _ => return,
                    }
                    let Ok(picker) = cx.update(|_, cx| {
                        cx.prompt_for_paths(PathPromptOptions {
                            files: false,
                            directories: true,
                            multiple: false,
                            prompt: Some(tr("Relink Session").into()),
                        })
                    }) else {
                        return;
                    };
                    let Ok(Ok(Some(paths))) = picker.await else {
                        return;
                    };
                    let Some(new) = paths.into_iter().next() else {
                        return;
                    };
                    roots.push((old, new));
                }
                if !roots.is_empty() {
                    let _ = view.update_in(cx, |p, w, cx| {
                        p.load_session_source(
                            move |existing| session.mapped(existing, &roots),
                            w,
                            cx,
                        )
                        .detach()
                    });
                }
            }
        })
        .detach();
    }

    fn session_paths(&self, cx: &App) -> std::collections::HashSet<PathBuf> {
        let peers = self.peers(cx);
        std::iter::once(self)
            .chain(peers.iter().map(|p| p.read(cx)))
            .flat_map(|pad| {
                pad.tabs
                    .iter()
                    .filter_map(|t| t.file.as_ref().map(|f| f.path().to_owned()))
            })
            .collect()
    }

    pub(super) fn load_session(
        &mut self,
        path: PathBuf,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        self.load_session_source(
            move |existing| npp_xml::read(&path, false)?.open(existing, None),
            w,
            cx,
        )
    }

    fn load_session_source(
        &mut self,
        open: impl FnOnce(
            std::collections::HashSet<PathBuf>,
        )
            -> Result<(rspad::recovery::portable::Opened, Option<ViewState>), String>
        + Send
        + 'static,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        if self.loading() || self.replacing(cx) {
            self.status = "Wait for startup or replacement to finish".into();
            cx.notify();
            return Task::ready(());
        }
        let existing = self.session_paths(cx);
        let before = self
            .tabs
            .get(self.active)
            .map(|t| (t.editor.entity_id(), t.revision));
        let request = self.open_request;
        self.status = "Loading session…".into();
        cx.notify();
        let job = cx.background_spawn(async move { open(existing) });
        cx.spawn_in(w, async move |view, cx| {
            let result = job.await;
            let _ = view.update_in(cx, |pad, w, cx| {
                cx.notify();
                if pad.replacing(cx) {
                    pad.status = "Session cancelled during replacement".into();
                    return;
                }
                let (mut loaded, alternate) = match result {
                    Ok(data) => data,
                    Err(e) => {
                        pad.status = e;
                        return;
                    }
                };
                let existing = pad.session_paths(cx);
                let total = loaded.skipped + loaded.records.len();
                loaded.records.retain(|(_, tab, _)| {
                    tab.file
                        .as_ref()
                        .is_some_and(|file| !existing.contains(file.path()))
                });
                let count = loaded.records.len();
                if count > 0 {
                    let unchanged = pad.open_request == request
                        && before
                            == pad
                                .tabs
                                .get(pad.active)
                                .map(|t| (t.editor.entity_id(), t.revision));
                    if unchanged {
                        pad.panes = Default::default();
                        if pad.blank() {
                            pad.stop_recording();
                            pad.tabs.clear();
                        }
                    }
                    pad.install_records(
                        loaded.records,
                        RestoreState {
                            active: loaded.active,
                            layout: loaded.layout,
                            groups: loaded.groups,
                            untouched: unchanged,
                            views: PortableViews {
                                tabs: loaded.views,
                                alternate,
                            },
                        },
                        w,
                        cx,
                    );
                    pad.schedule(cx);
                }
                pad.status = if total == count {
                    format!("Loaded {count} session files")
                } else {
                    format!("Loaded {count} of {total} files · skipped open or unavailable files")
                };
            });
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Prepared, Record, Recovery, Session, endings};

    #[test]
    fn checkpoint_deadline_preserves_the_idle_delay() {
        use super::{Duration, checkpoint_delay};
        assert_eq!(
            checkpoint_delay(30, Duration::ZERO),
            Duration::from_millis(750)
        );
        assert_eq!(
            checkpoint_delay(1, Duration::from_millis(800)),
            Duration::from_millis(200)
        );
        assert_eq!(checkpoint_delay(5, Duration::from_secs(6)), Duration::ZERO);
    }

    #[test]
    fn windows_share_checkpoint_order_and_recovery_policy() {
        let first = Recovery::default();
        first.clock.enabled.set(true);
        let other = first.additional();
        assert_eq!(other.label(), "Local recovery on");
        assert_eq!(first.advance(), 1);
        assert_eq!(other.advance(), 2);
        first.clock.purge_pending.set(true);
        assert!(other.clock.purge_pending.get());
        other.clock.enabled.set(false);
        assert_eq!(first.label(), "Recovery off");
        drop(first);
        assert_eq!(other.advance(), 3);
    }

    #[test]
    fn independent_windows_preserve_empty_and_unicode_drafts() {
        let mut state: Session<endings::Builder> = serde_json::from_str(r#"{
            "active":0,"tabs":[{"title":"Untitled 1.txt","file":null,"wrap":false,"cursor":[0,0],"draft":""}],
            "windows":[{"active":0,"tabs":[{"title":"Untitled 2.txt","file":null,"wrap":true,"cursor":[1,0],"draft":"🦀\nİ","bookmarks":[1]}]}]
        }"#).unwrap();
        let mut other = Prepared::new(state.windows.pop().unwrap());
        let mut first = Prepared::new(state);
        let draft = |tab: &mut Record<endings::Builder>| {
            let text = tab.draft.take().map(|text| text.finish(false).0);
            text.map(|text| text.to_string())
        };
        assert_eq!(draft(&mut first.records[0].1).as_deref(), Some(""));
        let secondary = &mut other.records[0].1;
        assert_eq!(draft(secondary).as_deref(), Some("🦀\nİ"));
        assert_eq!(secondary.bookmarks, [1]);
        assert!(secondary.wrap);
        assert_eq!(secondary.cursor, (1, 0));
    }
}
