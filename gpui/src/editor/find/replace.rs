use super::*;

pub(super) struct Edit {
    pub id: EntityId,
    pub revision: u64,
    pub edits: Vec<rspad::search::Edit>,
    pub count: usize,
}

// Use the same gate before taking a snapshot and after the review dialog.
pub(super) fn can_edit(read_only: bool, paged: bool, selections: usize) -> bool {
    !read_only && !paged && selections == 1
}

impl Edit {
    pub(super) fn prepare(
        id: EntityId,
        revision: u64,
        query: &Query,
        text: &Buffer,
        replacement: &str,
        bytes: &mut usize,
        cancelled: impl Fn() -> bool,
    ) -> Result<Option<Self>, String> {
        let (edits, count) = query.replacements(text, 0..text.0.len(), replacement, cancelled)?;
        if edits.is_empty() {
            return Ok(None);
        }
        *bytes += edits.iter().map(|(_, new)| new.len()).sum::<usize>();
        if *bytes > 64 * 1024 * 1024 {
            return Err("Over 64 MiB of output. Narrow your search.".into());
        }
        Ok(Some(Self {
            id,
            revision,
            edits,
            count,
        }))
    }
}

pub(super) fn open_paths(pad: &Pad, cx: &App) -> Vec<PathBuf> {
    let mut paths = local_paths(&pad.tabs, &pad.projects);
    for peer in pad.peers(cx) {
        let other = peer.read(cx);
        paths.extend(local_paths(&other.tabs, &other.projects));
    }
    paths.sort();
    paths
}

fn local_paths(tabs: &[Tab], projects: &projects::Projects) -> Vec<PathBuf> {
    tabs.iter()
        .filter_map(|t| t.file.as_ref())
        .chain(
            projects
                .slots
                .iter()
                .filter_map(|s| s.workspace.source.as_ref()),
        )
        .map(|s| s.path().to_owned())
        .collect()
}

fn quantity(n: usize, noun: &str) -> String {
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
}

impl Pad {
    fn finish_batch(&mut self, job: &Arc<AtomicBool>, message: String, cx: &mut Context<Self>) {
        if let Some(panel) = &mut self.find
            && panel.job.as_ref().is_some_and(|j| Arc::ptr_eq(j, job))
        {
            panel.job = None;
            panel.message = message;
        } else {
            self.status = message;
        }
        cx.notify();
    }

    pub(super) fn review_disk(
        &mut self,
        plan: ReplacementPlan,
        open: Vec<PathBuf>,
        job: Arc<AtomicBool>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let n = plan.paths().len();
        let skipped = plan.skipped;
        let summary = plan.scan_skips.summary();
        let files = quantity(n, "file");
        let protected = quantity(skipped, "open or protected file");
        let changes = quantity(plan.matches(), "replacement");
        if n == 0 {
            self.finish_batch(
                &job,
                format!("No files to change · {protected} skipped{summary}"),
                cx,
            );
            return;
        }
        let mut detail = format!(
            "{changes} in {files}. {protected} skipped{summary}. Changes on disk cannot be undone in the editor.\n"
        );
        for path in plan.paths().take(6) {
            detail.push_str(&format!("\n{}", path.display()));
        }
        if n > 6 {
            detail.push_str(&format!("\n… and {} more", n - 6));
        }
        let prompt = w.prompt(
            PromptLevel::Warning,
            "Replace and save files on disk?",
            Some(&detail),
            &["Cancel", "Replace"],
            cx,
        );
        cx.spawn_in(w, async move |view, cx| {
            let approved = matches!(prompt.await, Ok(1));
            let _ = view.update_in(cx, |pad, w, cx| {
                if job.load(Ordering::Relaxed) {
                    return;
                }
                if !approved {
                    pad.finish_batch(&job, "Cancelled · nothing written".into(), cx);
                    return;
                }
                if pad.writing_files
                    || pad.peer_busy(cx)
                    || open_paths(pad, cx) != open
                    || pad.projects.slots.iter().any(|slot| slot.busy)
                    || pad.tabs.iter().any(|t| t.saving || t.reading)
                {
                    pad.finish_batch(&job, "Open files changed. Try again.".into(), cx);
                    return;
                }
                pad.open_request += 1;
                pad.writing_files = true;
                if let Some(panel) = &mut pad.find {
                    panel.message = "Saving files…".into();
                }
                cx.notify();
                let save = cx.background_spawn(async move { plan.apply() });
                cx.spawn_in(w, async move |view, cx| {
                    let result = save.await;
                    let _ = view.update_in(cx, |p, _, cx| {
                        p.writing_files = false;
                        let message = match result {
                            Ok(()) => {
                                format!("{changes} · {files} saved · {protected} skipped{summary}")
                            }
                            Err(e) => e,
                        };
                        p.finish_batch(&job, message, cx);
                    });
                })
                .detach();
            });
        })
        .detach();
    }

    pub(super) fn review_tabs(
        &mut self,
        edits: Vec<Edit>,
        skipped: usize,
        job: Arc<AtomicBool>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let n = edits.len();
        let count: usize = edits.iter().map(|edit| edit.count).sum();
        if n == 0 {
            self.finish_batch(
                &job,
                format!("No documents to change · {skipped} skipped"),
                cx,
            );
            return;
        }
        let changes = quantity(count, "replacement");
        let documents = quantity(n, "document");
        let excluded = quantity(skipped, "read-only or multiple-selection tab");
        let detail = format!(
            "{changes} in {documents}. {excluded} skipped. Use Undo in each tab to revert. Files will stay unsaved."
        );
        let prompt = w.prompt(
            PromptLevel::Warning,
            "Replace in opened documents?",
            Some(&detail),
            &["Cancel", "Replace"],
            cx,
        );
        cx.spawn_in(w, async move |view, cx| {
            let approved = matches!(prompt.await, Ok(1));
            let _ = view.update_in(cx, |p, w, cx| {
                if job.load(Ordering::Relaxed) {
                    return;
                }
                if !approved {
                    p.finish_batch(&job, "Cancelled · no documents changed".into(), cx);
                    return;
                }
                let targets = edits
                    .iter()
                    .map(|edit| {
                        p.tabs.iter().find(|t| {
                            t.editor.entity_id() == edit.id
                                && t.revision == edit.revision
                                && !t.saving
                                && !t.reading
                                && can_edit(
                                    t.read_only,
                                    t.file.as_ref().and_then(Source::page).is_some(),
                                    t.editor.read(cx).selections().len(),
                                )
                        })
                    })
                    .collect::<Option<Vec<_>>>();
                let Some(targets) = targets.filter(|_| !p.panes.comparing()) else {
                    p.finish_batch(&job, "Documents changed. Try again.".into(), cx);
                    return;
                };
                for (tab, edit) in targets.into_iter().zip(edits) {
                    let marks = tab.marked_rows(cx);
                    let lines = tab.editor.read(cx).text().lines_len();
                    tab.editor.update(cx, |state, cx| {
                        state.nrr_replace_all(&edit.edits, state.text().len(), w, cx);
                    });
                    if tab.editor.read(cx).text().lines_len() == lines {
                        tab.set_marks(&marks, cx);
                    }
                }
                p.finish_batch(
                    &job,
                    format!("{changes} in {documents} · {skipped} skipped · unsaved"),
                    cx,
                );
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{Buffer, Edit, EntityId, Mode, Query, can_edit, input::Rope};
    #[test]
    fn open_tab_plans_keep_independent_revisions_and_reject_invalid_edits() {
        assert!(!can_edit(true, false, 1));
        assert!(!can_edit(false, true, 1));
        assert!(!can_edit(false, false, 2));
        assert!(can_edit(false, false, 1));
        let q = Query::new("(a)|(b)", Mode::Regex, true, false).unwrap();
        let mut bytes = 0;
        for (i, text, expected) in [(1u64, "ab", ["İ", "Y"]), (2, "ba", ["Y", "İ"])] {
            let text = &Buffer(Rope::from(text));
            let id = EntityId::from(i);
            let plan = Edit::prepare(id, i, &q, text, "(?1İ:Y)", &mut bytes, || false)
                .unwrap()
                .unwrap();
            assert_eq!((plan.id, plan.revision, plan.count), (id, i, 2));
            let expected = [(0..1, expected[0].into()), (1..2, expected[1].into())];
            assert_eq!(plan.edits, expected);
        }
        assert_eq!(bytes, 6);
        let id = EntityId::from(1u64);
        let a = &Buffer(Rope::from("a"));
        assert!(Edit::prepare(id, 1, &q, a, "(?1X:(?9X:Y))", &mut bytes, || false).is_err());
        assert!(Edit::prepare(id, 1, &q, a, "x", &mut bytes, || true).is_err());
        let same = Edit::prepare(id, 1, &q, a, "a", &mut bytes, || false);
        assert!(same.unwrap().is_none());
        assert_eq!(bytes, 6);
    }
}
