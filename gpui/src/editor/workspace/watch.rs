//! Poll metadata off the UI thread, then refresh changed buffers one at a
//! time. Never hold a second copy of every changed document in a workspace.
use super::*;

const CHANGED: &str = "File changed on disk";
const MISSING: &str = "File missing or inaccessible";

struct Watch {
    id: EntityId,
    file: Source,
    revision: u64,
    warning: Option<&'static str>,
    // The same contents under a new metadata stamp.
    refreshed: Option<Source>,
}

fn warning(file: &Source) -> Option<&'static str> {
    match file.changed() {
        Ok(false) => None,
        Ok(true) => Some(CHANGED),
        Err(_) => Some(MISSING),
    }
}

// Navigation between pages does not advance the editor revision. Include
// the visible page as well as the disk version when validating queued work.
fn same_snapshot(old: &Source, current: &Source, revision: u64, now: u64) -> bool {
    revision == now
        && old.path() == current.path()
        && old.stamp() == current.stamp()
        && old.encoding() == current.encoding()
        && old.editable_large_file() == current.editable_large_file()
        && old.editing_window() == current.editing_window()
        && old.page().map(|p| (p.start, p.extra_pages))
            == current.page().map(|p| (p.start, p.extra_pages))
}

fn read_changed(old: &Source, mode: Reload) -> Option<(Source, String)> {
    // Don't automatically follow a newly substituted symbolic link.
    if !old.path().symlink_metadata().ok()?.is_file() {
        return None;
    }
    let (mut file, mut text) = old.reload(old.legacy_hint()).ok()?;
    if file.stamp() == old.stamp() {
        return None;
    }
    if let Some(page) = file.page() {
        let last = page.count - 1;
        let index = if mode == Reload::ScrollToEnd {
            last
        } else {
            old.page().map_or(0, |p| p.index.min(last))
        };
        if index != page.index {
            (file, text) = file.read_page(index).ok()?;
        }
    }
    if !file.path().symlink_metadata().ok()?.is_file() || file.changed().ok()? {
        return None;
    }
    Some((file, text))
}

impl Watch {
    fn index(&self, pad: &Pad) -> Option<usize> {
        pad.tabs.iter().position(|tab| {
            tab.editor.entity_id() == self.id
                && !tab.saving
                && !tab.reading
                && tab.monitor.is_none()
                && tab.file.as_ref().is_some_and(|file| {
                    same_snapshot(&self.file, file, self.revision, tab.revision)
                })
        })
    }

    fn set_warning(&self, pad: &mut Pad, index: usize, cx: &mut Context<Pad>) {
        if pad.tabs[index].external != self.warning {
            pad.tabs[index].external = self.warning;
            cx.notify();
        }
    }
}

impl Pad {
    fn automatic_reload(&self, tab: &Tab, cx: &App) -> Option<Reload> {
        let prefs = self.settings.prefs;
        (prefs.auto_reload
            && !tab.dirty()
            && !tab.editor.read(cx).is_composing()
            && !self.panes.is_cloned(tab.editor.entity_id())
            && !self.panes.comparing()
            && !self.tape.recording()
            && !self.loading()
            && !self.replacing(cx))
        .then_some(if prefs.reload_tail {
            Reload::ScrollToEnd
        } else {
            Reload::PreserveView
        })
    }

    pub(in crate::editor) fn watch_file(w: &Window, cx: &mut Context<Self>) {
        cx.spawn_in(w, async move |view, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                let Ok(files) = view.read_with(cx, |p, _| {
                    p.tabs
                        .iter()
                        .filter(|t| t.monitor.is_none() && !t.saving && !t.reading)
                        .filter_map(|t| {
                            let file = t.file.as_ref().filter(|s| !s.stamp().is_empty())?.clone();
                            Some(Watch {
                                id: t.editor.entity_id(),
                                file,
                                revision: t.revision,
                                warning: t.external,
                                refreshed: None,
                            })
                        })
                        .collect::<Vec<_>>()
                }) else {
                    break;
                };
                if files.is_empty() {
                    continue;
                }
                let changes = cx
                    .background_spawn(async move {
                        files
                            .into_iter()
                            .filter_map(|mut entry| {
                                let mut current = warning(&entry.file);
                                if current == Some(CHANGED) {
                                    entry.refreshed = entry.file.metadata_only_change();
                                    if entry.refreshed.is_some() {
                                        entry.warning = None;
                                        return Some(entry);
                                    }
                                    // A write can finish between the two checks.
                                    current = warning(&entry.file);
                                }
                                if current == entry.warning && current != Some(CHANGED) {
                                    return None;
                                }
                                entry.warning = current;
                                Some(entry)
                            })
                            .collect::<Vec<_>>()
                    })
                    .await;
                if changes.is_empty() {
                    continue;
                }
                let Ok(reloads) = view.update_in(cx, |pad, _, cx| {
                    changes
                        .into_iter()
                        .filter_map(|mut entry| {
                            let i = entry.index(pad)?;
                            if let Some(source) = entry.refreshed.take() {
                                pad.tabs[i].file = Some(source);
                                entry.set_warning(pad, i, cx);
                                return None;
                            }
                            if entry.warning == Some(CHANGED) {
                                let tab = &pad.tabs[i];
                                if let Some(mode) = pad.automatic_reload(tab, cx) {
                                    return Some((entry, Some(mode), None));
                                }
                                // Check once per warning, off the UI thread. Never rebase a draft.
                                if tab.external != Some(CHANGED)
                                    && !tab.dirty()
                                    && !tab.editor.read(cx).is_composing()
                                {
                                    return Some((
                                        entry,
                                        None,
                                        Some(tab.editor.read(cx).text().clone()),
                                    ));
                                }
                            }
                            entry.set_warning(pad, i, cx);
                            None
                        })
                        .collect::<Vec<_>>()
                }) else {
                    break;
                };
                for (entry, mode, buffer) in reloads {
                    let (entry, loaded, refreshed) = cx
                        .background_spawn(async move {
                            let loaded = mode.and_then(|m| read_changed(&entry.file, m));
                            let refreshed = buffer.and_then(|text| {
                                entry.file.refreshed_metadata(|| text.to_string())
                            });
                            (entry, loaded, refreshed)
                        })
                        .await;
                    if view
                        .update_in(cx, |pad, w, cx| {
                            let Some(i) = entry.index(pad) else { return };
                            if let Some(source) = refreshed
                                && !pad.tabs[i].dirty()
                                && !pad.tabs[i].editor.read(cx).is_composing()
                            {
                                pad.tabs[i].file = Some(source);
                                pad.tabs[i].external = None;
                                cx.notify();
                            } else if let (Some(mode), Some((source, text))) = (mode, loaded)
                                && pad.automatic_reload(&pad.tabs[i], cx) == Some(mode)
                            {
                                pad.apply_reload(i, source, text, mode, w, cx);
                                pad.schedule(cx);
                                cx.notify();
                            } else {
                                entry.set_warning(pad, i, cx);
                            }
                        })
                        .is_err()
                    {
                        return;
                    }
                }
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{CHANGED, MISSING, Reload, Source, read_changed, same_snapshot, warning};
    use std::fs;

    #[test]
    fn revisions_disk_replacements_and_removals_invalidate_pending_reads() {
        let path = std::env::temp_dir().join(format!("nrr-reload-{}", std::process::id()));
        fs::write(&path, "original").unwrap();
        let (original, _) = Source::open_editor(&path).unwrap();
        assert_eq!(warning(&original), None);
        assert!(same_snapshot(&original, &original, 0, 0));
        assert!(!same_snapshot(&original, &original, 0, 1));
        assert!(read_changed(&original, Reload::PreserveView).is_none());
        fs::write(&path, "external change").unwrap();
        assert_eq!(warning(&original), Some(CHANGED));
        let (next, text) = read_changed(&original, Reload::PreserveView).unwrap();
        assert_eq!(text, "external change");
        assert!(!same_snapshot(&original, &next, 7, 7));
        assert_eq!(warning(&next), None);
        fs::remove_file(&path).unwrap();
        assert_eq!(warning(&next), Some(MISSING));
        assert!(read_changed(&next, Reload::ScrollToEnd).is_none());
        fs::write(&path, "recreated").unwrap();
        assert_eq!(warning(&next), Some(CHANGED));
        assert_eq!(
            read_changed(&next, Reload::ScrollToEnd).unwrap().1,
            "recreated"
        );
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn inaccessible_replacements_leave_the_current_buffer_alone() {
        let path = std::env::temp_dir().join(format!("nrr-reload-fail-{}", std::process::id()));
        fs::write(&path, "original").unwrap();
        let (original, _) = Source::open_editor(&path).unwrap();
        fs::write(&path, [0xff, 0xfd, 0x80]).unwrap();
        assert!(read_changed(&original, Reload::PreserveView).is_none());
        fs::remove_file(&path).unwrap();
        let linked = path.with_extension("other");
        fs::write(&linked, "unrelated text").unwrap();
        std::os::unix::fs::symlink(&linked, &path).unwrap();
        assert!(read_changed(&original, Reload::PreserveView).is_none());
        fs::remove_file(&path).unwrap();
        fs::remove_file(&linked).unwrap();
    }

    #[test]
    fn changed_pages_keep_position_or_follow_the_end() {
        let path = std::env::temp_dir().join(format!("nrr-watch-pages-{}", std::process::id()));
        let mut bytes = vec![b'a'; 400_000];
        fs::write(&path, &bytes).unwrap();
        let (first, _) = Source::open_editor(&path).unwrap();
        let (second, _) = first.read_page(1).unwrap();
        assert!(!same_snapshot(&first, &second, 0, 0));
        bytes.extend_from_slice(b"END");
        fs::write(&path, &bytes).unwrap();
        let (same_page, _) = read_changed(&second, Reload::PreserveView).unwrap();
        assert_eq!(same_page.page().unwrap().index, 1);
        let (last, text) = read_changed(&second, Reload::ScrollToEnd).unwrap();
        let page = last.page().unwrap();
        assert_eq!(page.index + 1, page.count);
        assert!(text.ends_with("END"));
        fs::write(&path, "short").unwrap();
        let (short, text) = read_changed(&last, Reload::PreserveView).unwrap();
        assert!(short.page().is_none());
        assert_eq!(text, "short");
        fs::remove_file(&path).unwrap();
    }
}
