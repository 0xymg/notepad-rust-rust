use super::*;
use input::RopeExt;
use rspad::recovery::{Record, Session, Store};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Recovery {
    pub(super) store: Option<Arc<Store>>,
    loading: bool,
    enabled: bool,
    generation: u64,
    first_edit: Option<Instant>,
    timer: Option<Task<()>>,
    pub(super) warning: Option<String>,
    purge_pending: bool,
}

impl Recovery {
    pub(super) fn label(&self) -> &str {
        if self.loading {
            "Restoring session…"
        } else if !self.enabled {
            "Recovery off"
        } else if self.first_edit.is_some() {
            "Checkpoint pending…"
        } else {
            "Local recovery on"
        }
    }
}

impl Pad {
    pub(super) fn restore(&mut self, w: &Window, cx: &mut Context<Self>) {
        self.recovery.loading = true;
        let initial = self.tabs[0].editor.clone();
        let load = cx.background_spawn(async {
            #[cfg(feature = "diagnostics")]
            let home = crate::test_dir().into_os_string();
            #[cfg(not(feature = "diagnostics"))]
            let home = std::env::var_os("HOME").ok_or("Home directory unavailable")?;
            let dir = PathBuf::from(home).join("Library/Application Support/sh.312.rspad.gpui");
            let mut restored = Store::open(dir).map_err(|e| e.to_string())?;
            for (i, paths) in std::mem::take(&mut restored.session.projects)
                .into_iter()
                .enumerate()
            {
                if !paths.is_empty() && restored.session.workspaces[i].items.is_empty() {
                    restored.session.workspaces[i] = projects::migrate(paths);
                }
            }
            let mut records = vec![];
            let mut skipped = 0;
            for (index, mut tab) in std::mem::take(&mut restored.session.tabs)
                .into_iter()
                .enumerate()
            {
                let mut text = String::new();
                if tab.draft.is_none()
                    && let Some(source) = &tab.file
                {
                    match Source::open_with_hint(source.path(), source.legacy_hint()).map(
                        |(file, text)| {
                            if let Some(position) = source.page()
                                && position.index != 0
                                && file.page().is_some()
                                && let Ok(saved_page) = source.read_page(position.index)
                            {
                                return saved_page;
                            }
                            (file, text)
                        },
                    ) {
                        Ok((source, content)) => {
                            tab.file = Some(source);
                            text = content;
                        }
                        Err(_) => {
                            skipped += 1;
                            continue;
                        }
                    }
                }
                records.push((index, tab, text));
            }
            // The initial editor already represents the default empty session.
            if let [(_, tab, _)] = records.as_slice()
                && tab.file.is_none()
                && tab.draft.is_none()
                && tab.title == "Untitled 1"
                && !tab.wrap
                && tab.manual_language.is_none()
                && tab.bookmarks.is_empty()
            {
                records.clear();
            }
            let settings = (
                restored.store.preferences(),
                restored.store.shortcuts(),
                restored.store.languages(),
            );
            Ok::<_, String>((restored, records, skipped, settings))
        });
        cx.spawn_in(w, async move |view, cx| {
            let result = load.await;
            let _ = view.update_in(cx, |pad, w, cx| {
                pad.recovery.loading = false;
                let (restored, records, skipped, settings) = match result {
                    Ok(data) => data,
                    Err(e) => {
                        pad.recovery.warning = Some(format!("Recovery unavailable · {e}"));
                        cx.notify();
                        return;
                    }
                };
                pad.recovery.store = Some(Arc::new(restored.store));
                pad.shortcuts.restore(settings.1, cx);
                pad.restore_settings(settings.0, w, cx);
                match settings
                    .2
                    .map_err(|e| e.to_string())
                    .and_then(udl::validate_all)
                {
                    Ok(defs) => pad.apply_definitions(defs, None, cx),
                    Err(e) => pad.language_error = Some(e),
                }
                for (i, workspace) in restored.session.workspaces.into_iter().enumerate() {
                    let slot = &mut pad.projects.slots[i];
                    slot.restore(workspace);
                    if let Some(panel) = &mut pad.find
                        && !slot.is_empty()
                    {
                        panel.project_changed(i, true);
                    }
                }
                pad.restore_folders(restored.session.folders, cx);
                for entry in restored.session.recent {
                    if pad.workspace.recent.len() >= usize::from(pad.settings.prefs.recent_limit) {
                        break;
                    }
                    if entry.path.is_absolute()
                        && !pad.workspace.recent.iter().any(|r| r.path == entry.path)
                    {
                        pad.workspace.recent.push(entry);
                    }
                }
                // A keypress or new tab during startup must survive a slow restore.
                let untouched = pad.tabs.len() == 1
                    && pad.tabs[0].editor == initial
                    && pad.tabs[0].revision == 0
                    && pad.tabs[0].manual_language.is_none()
                    && !pad.tabs[0].saving
                    && pad.tabs[0].file.is_none()
                    && pad.open_request == 0;
                let mut active = pad.active;
                if untouched && records.is_empty() {
                    pad.apply_blank_defaults(w, cx);
                }
                if untouched && !records.is_empty() {
                    pad.stop_recording();
                    pad.tabs.clear();
                    pad.counter = 0;
                }
                let mut drafts = 0;
                for (index, tab, text) in records {
                    let dirty = tab.draft.is_some();
                    if !dirty
                        && tab.file.as_ref().is_some_and(|s| {
                            pad.tabs
                                .iter()
                                .any(|t| t.file.as_ref().is_some_and(|f| f.path() == s.path()))
                        })
                    {
                        continue;
                    }
                    if untouched && index == restored.session.active {
                        active = pad.tabs.len();
                    }
                    let previous_counter = pad.counter;
                    pad.insert_with_mode(
                        tab.file,
                        tab.draft.unwrap_or(text),
                        tab.manual_language.as_deref(),
                        w,
                        cx,
                    );
                    let last = pad.tabs.last_mut().unwrap();
                    if last.file.is_none() {
                        if let Some(n) = tab
                            .title
                            .strip_prefix("Untitled ")
                            .and_then(|n| n.parse::<u32>().ok())
                        {
                            pad.counter = previous_counter.max(n.min(u32::MAX / 2));
                        }
                        last.title = tab.title;
                    }
                    last.output_encoding = tab.output_encoding;
                    if dirty {
                        last.revision = 1;
                        drafts += 1;
                    }
                    last.wrap = tab.wrap && last.file.as_ref().and_then(Source::page).is_none();
                    if last.file.as_ref().and_then(Source::page).is_none() {
                        last.set_marks(&tab.bookmarks, cx);
                    }
                    last.editor.update(cx, |state, cx| {
                        if last.wrap {
                            state.set_soft_wrap(true, w, cx);
                        }
                        let line = tab
                            .cursor
                            .0
                            .min(state.text().lines_len().saturating_sub(1) as u32);
                        state.set_cursor_position(input::Position::new(line, tab.cursor.1), w, cx);
                    });
                }
                if pad.active != active {
                    pad.select(active, w, cx);
                } else if pad.tabs[active].file.is_none() && pad.tabs[active].editor != initial {
                    w.set_window_title(&format!("{} — {}", pad.tabs[active].title, PRODUCT.trim()));
                }
                pad.recovery.enabled = restored.enabled;
                if restored.fallback {
                    pad.status = "Recovered an earlier checkpoint".into();
                } else if skipped > 0 {
                    pad.status = format!("Could not reopen {skipped} file(s)");
                } else if drafts > 0 {
                    pad.status = format!("Restored {drafts} unsaved tab(s)");
                }
                if !untouched {
                    pad.schedule(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn snapshot(&self, cx: &App) -> Session<input::Rope> {
        Session {
            recent: self.workspace.recent.clone(),
            projects: Default::default(),
            folders: self.folders.roots.clone(),
            workspaces: std::array::from_fn(|i| self.projects.slots[i].workspace.clone()),
            active: self.active,
            tabs: self
                .tabs
                .iter()
                .map(|tab| {
                    let state = tab.editor.read(cx);
                    let pos = state.cursor_position();
                    Record {
                        file: tab.file.clone(),
                        output_encoding: tab.output_encoding.clone(),
                        manual_language: tab.manual_language.as_deref().map(str::to_owned),
                        title: tab.title.clone(),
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
        if !self.recovery.enabled {
            return;
        }
        let start = *self.recovery.first_edit.get_or_insert_with(Instant::now);
        let delay =
            Duration::from_millis(750).min(Duration::from_secs(5).saturating_sub(start.elapsed()));
        if delay.is_zero() {
            self.recovery.timer = None;
            self.write_later(false, cx);
            return;
        }
        let timer = cx.background_executor().timer(delay);
        self.recovery.timer = Some(cx.spawn(async move |view, cx| {
            timer.await;
            let _ = view.update(cx, |pad, cx| pad.write_later(false, cx));
        }));
    }

    pub(super) fn write_later(&mut self, purge: bool, cx: &mut Context<Self>) {
        if !self.recovery.enabled {
            return;
        }
        // Preserve the request to drop old drafts even if quit or another
        // checkpoint overtakes this background job.
        if purge {
            self.recovery.timer = None;
            self.recovery.purge_pending = true;
        }
        let purge = self.recovery.purge_pending;
        self.recovery.first_edit = None;
        self.recovery.generation += 1;
        let generation = self.recovery.generation;
        let store = self.recovery.store.clone().unwrap();
        let state = self.snapshot(cx);
        let job = cx.background_spawn(async move { store.checkpoint(generation, state, purge) });
        cx.spawn(async move |view, cx| {
            let result = job.await;
            let _ = view.update(cx, |pad, cx| {
                if pad.recovery.generation == generation {
                    if result.is_ok() {
                        pad.recovery.purge_pending = false;
                    }
                    pad.recovery.warning = result.err().map(|e| format!("Recovery failed · {e}"));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn flush(&mut self, cx: &App) -> bool {
        if !self.recovery.enabled {
            return false;
        }
        self.recovery.generation += 1;
        let store = self.recovery.store.as_ref().unwrap();
        match store.checkpoint(
            self.recovery.generation,
            self.snapshot(cx),
            self.recovery.purge_pending,
        ) {
            Ok(()) => true,
            Err(e) => {
                self.recovery.warning = Some(format!("Recovery failed · {e}"));
                false
            }
        }
    }

    pub(super) fn loading(&self) -> bool {
        self.recovery.loading
    }

    pub(super) fn toggle_recovery(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.recovery.store.is_none() {
            return;
        }
        let enable = !self.recovery.enabled;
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
        let prompt = w.prompt(
            PromptLevel::Warning,
            question,
            Some(detail),
            &["Cancel", "Continue"],
            cx,
        );
        cx.spawn(async move |view, cx| {
            if let Ok(1) = prompt.await {
                let _ = view.update(cx, |pad, cx| {
                    pad.recovery.timer = None;
                    pad.recovery.first_edit = None;
                    pad.recovery.generation += 1;
                    match pad
                        .recovery
                        .store
                        .as_ref()
                        .unwrap()
                        .set_enabled(pad.recovery.generation, enable)
                    {
                        Ok(()) => {
                            pad.recovery.enabled = enable;
                            pad.recovery.warning = None;
                            pad.status.clear();
                            if enable {
                                pad.write_later(true, cx);
                            }
                        }
                        Err(e) => {
                            pad.recovery.enabled = false;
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
