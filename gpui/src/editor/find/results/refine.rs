//! Re-search the listed sources, never the truncated preview strings.
//! Reuse the normal result list so navigation keeps all revision checks.
use super::*;
use std::collections::HashSet;

pub(super) enum Contents {
    Buffer(input::Rope),
    Window(input::Rope, Source),
    Paged(Source),
    Disk,
}

pub(super) fn snapshot(row: &Row, tabs: &[Tab], cx: &App) -> Result<Contents, String> {
    let changed = "Results changed. Run the original search again.";
    Ok(match &row.target {
        Target::Buffer(id, revision, page) => {
            let tab = tabs
                .iter()
                .find(|t| t.editor.entity_id() == *id)
                .ok_or(changed)?;
            if tab.revision != *revision
                || tab
                    .file
                    .as_ref()
                    .and_then(Source::page)
                    .map(|p| (p.index, p.extra_pages))
                    != *page
            {
                return Err(changed.into());
            }
            let text = tab.editor.read(cx).text().clone();
            match tab.file.as_ref().filter(|_| page.is_some()) {
                Some(file) => Contents::Window(text, file.clone()),
                None => Contents::Buffer(text),
            }
        }
        Target::Paged(id) => {
            let file = tabs
                .iter()
                .find(|t| t.editor.entity_id() == *id)
                .and_then(|t| t.file.as_ref())
                .ok_or(changed)?;
            if Some(file.stamp()) != row.hit.stamp.as_deref() || file.page().is_none() {
                return Err(changed.into());
            }
            Contents::Paged(file.clone())
        }
        Target::Disk(_) => Contents::Disk,
    })
}

struct Document {
    target: Target,
    label: String,
    stamp: Option<String>,
    encoding_hint: Option<Encoding>,
    lines: HashSet<usize>,
    contents: Contents,
}

impl Document {
    fn hits(
        self,
        query: &Query,
        only_found: bool,
        limit: usize,
        cancelled: &impl Fn() -> bool,
    ) -> Result<Vec<Row>, String> {
        let include = |n| !only_found || self.lines.contains(&n);
        let found = match self.contents {
            Contents::Buffer(rope) | Contents::Window(rope, _) => {
                let text = Buffer(rope);
                query.try_hits_where(&text, 0..text.0.len(), limit, include, cancelled)?
            }
            Contents::Paged(source) => query.paged_where(&source, limit, include, cancelled)?,
            Contents::Disk => {
                let Target::Disk(path) = &self.target else {
                    unreachable!()
                };
                let (source, text) = Source::open_with_hint(
                    path,
                    self.encoding_hint.map(Encoding::label).unwrap_or_default(),
                )?;
                if Some(source.stamp()) != self.stamp.as_deref() {
                    return Err("File changed. Run the original search again.".into());
                }
                if source.page().is_some() {
                    query.paged_where(&source, limit, include, cancelled)?
                } else {
                    query.try_hits_where(text.as_str(), 0..text.len(), limit, include, cancelled)?
                }
            }
        };
        Ok(found
            .into_iter()
            .map(|mut hit| {
                hit.stamp.clone_from(&self.stamp);
                hit.encoding_hint = self.encoding_hint;
                Row {
                    target: self.target.clone(),
                    label: self.label.clone(),
                    hit,
                }
            })
            .collect())
    }
}

impl Results {
    fn documents(&self, tabs: &[Tab], cx: &App) -> Result<Vec<Document>, String> {
        let mut docs = Vec::new();
        for group in &self.groups {
            let rows = &self.rows[group.range.clone()];
            let row = &rows[0];
            let stamp = row.hit.stamp.clone();
            let contents = snapshot(row, tabs, cx)?;
            docs.push(Document {
                target: row.target.clone(),
                label: row.label.clone(),
                stamp,
                encoding_hint: row.hit.encoding_hint,
                lines: rows.iter().map(|row| row.hit.line).collect(),
                contents,
            });
        }
        Ok(docs)
    }

    pub(in crate::editor::find) fn start_search(&mut self, next: Results, purge: bool) {
        if purge {
            *self = next
        } else {
            self.push_search(next)
        }
    }

    pub(in crate::editor::find) fn push_search(&mut self, mut next: Results) {
        if self.summary.is_empty() {
            *self = next;
            return;
        }
        self.next = None;
        next.previous = Some(Box::new(std::mem::take(self)));
        // Keep at most eight previous result sets, each already limited by
        // Preferences. Preserve fold, cursor and scroll state when going back.
        let mut tail = &mut next;
        for _ in 0..8 {
            let Some(parent) = tail.previous.as_deref_mut() else {
                *self = next;
                return;
            };
            tail = parent;
        }
        tail.previous = None;
        *self = next;
    }
}

impl Pad {
    pub(in crate::editor) fn find_in_results(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let tr = i18n::labels(self.settings.prefs.turkish);
        if self.results.rows.is_empty() || self.tabs.is_empty() {
            self.status = tr("No search results").into();
            cx.notify();
            return;
        }
        if self
            .find
            .as_ref()
            .is_some_and(|p| p.tab == TabKind::Results)
        {
            self.show_find(TabKind::Results, w, cx);
            return;
        }
        self.close_incremental_search(cx);
        let mut previous = self.find.take();
        if let Some(panel) = &mut previous {
            panel.reset();
        }
        self.reveal_panels();
        self.results.visible = true;
        self.show_find(TabKind::Results, w, cx);
        if let Some(panel) = &mut self.find {
            panel.previous = previous.map(Box::new);
        }
    }

    pub(in crate::editor::find) fn restore_find_after_refine(&mut self) -> bool {
        if let Some(panel) = self.find.as_mut()
            && panel.tab == TabKind::Results
        {
            self.find = panel.previous.take().map(|p| *p);
            true
        } else {
            false
        }
    }

    pub(super) fn previous_results(&mut self, cx: &mut Context<Self>) {
        self.restore_find_after_refine();
        self.results.history(true);
        cx.notify();
    }

    pub(in crate::editor::find) fn refine_results(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(panel) = &mut self.find else {
            return;
        };
        let tr = i18n::labels(self.settings.prefs.turkish);
        panel.reset();
        cx.notify();
        let needle = panel.needle.read(cx).value().to_string();
        if needle.is_empty() {
            panel.message = tr("Enter a search term").to_owned();
            return;
        }
        let docs = match self.results.documents(&self.tabs, cx) {
            Ok(docs) => docs,
            Err(e) => {
                panel.message = i18n::display(e.into(), self.settings.prefs.turkish).to_string();
                return;
            }
        };
        Field::Find.remember(&needle);
        let limit = self.settings.prefs.result_limit;
        let (mode, case, word, dot, only) = (
            panel.mode,
            panel.case,
            panel.word,
            panel.dot_all,
            panel.only_found,
        );
        let pattern = if mode == Mode::Regex && dot {
            format!("(?s:{needle})")
        } else {
            needle.clone()
        };
        let stop = Arc::new(AtomicBool::new(false));
        panel.job = Some(stop.clone());
        panel.message = tr("Searching…").to_owned();
        let check = stop.clone();
        let task = cx.background_spawn(async move {
            let query = Query::new(&pattern, mode, case, word)?;
            let cancelled = || check.load(Ordering::Relaxed);
            let mut rows = Vec::new();
            for doc in docs {
                if cancelled() {
                    return Err("Cancelled".into());
                }
                rows.extend(doc.hits(&query, only, limit + 1 - rows.len(), &cancelled)?);
                if rows.len() > limit {
                    break;
                }
            }
            Ok::<_, String>(rows)
        });
        cx.spawn_in(w, async move |view, cx| {
            let outcome = task.await;
            let _ = view.update_in(cx, |pad, w, cx| {
                let Some(panel) = &mut pad.find else {
                    return;
                };
                if !panel
                    .job
                    .as_ref()
                    .is_some_and(|flag| Arc::ptr_eq(flag, &stop))
                {
                    return;
                }
                panel.job = None;
                cx.notify();
                match outcome {
                    Err(e) => {
                        panel.message = i18n::display(
                            e.lines()
                                .next_back()
                                .unwrap_or("Search failed")
                                .to_owned()
                                .into(),
                            pad.settings.prefs.turkish,
                        )
                        .to_string()
                    }
                    Ok(rows) if rows.is_empty() => panel.message = tr("No match found").to_owned(),
                    Ok(mut rows) => {
                        let limited = rows.len() > limit;
                        rows.truncate(limit);
                        let suffix = if pad.results.limited {
                            tr(" · previous results limited")
                        } else {
                            ""
                        };
                        let mut next = Results::new(
                            rows,
                            needle,
                            limited,
                            suffix,
                            pad.settings.prefs.one_result_per_line,
                        );
                        next.limited |= pad.results.limited;
                        pad.results
                            .start_search(next, pad.settings.prefs.purge_results);
                        pad.restore_find_after_refine();
                        if let Some(tab) = pad.tabs.get(pad.active) {
                            tab.editor.focus_handle(cx).focus(w, cx);
                        }
                    }
                }
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{Contents, Document, Mode, Query, Results, Row, Target};
    use rspad::document::Source;

    #[test]
    fn search_whole_sources_or_only_prior_lines_and_keep_new_ranges() {
        let dir = std::env::temp_dir().join(format!("nrr-filter-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("filter.txt");
        let body = format!("key\nkey🦀 {} NEEDLE key key\nkey\n", "x".repeat(300));
        std::fs::write(&path, &body).unwrap();
        let (source, _) = Source::open_editor(&path).unwrap();
        let doc = || Document {
            target: Target::Disk(path.clone()),
            label: "a".into(),
            stamp: Some(source.stamp().into()),
            encoding_hint: None,
            lines: [2].into(),
            contents: Contents::Disk,
        };
        let q = Query::new("key", Mode::Literal, true, true).unwrap();
        let found = doc().hits(&q, true, 10, &|| false).unwrap();
        assert_eq!(found.len(), 3);
        assert!(found.iter().all(|r| r.hit.line == 2
            && &body[r.hit.range.clone()] == "key"
            && r.hit.stamp.as_deref() == Some(source.stamp())));
        assert_eq!(doc().hits(&q, false, 10, &|| false).unwrap().len(), 5);
        let query = Query::new(r"NEEDLE\s+key", Mode::Regex, true, false).unwrap();
        let rows = doc().hits(&query, true, 1, &|| false).unwrap();
        assert_eq!(&body[rows[0].hit.range.clone()], "NEEDLE key");
        std::fs::write(&path, "changed").unwrap();
        assert!(doc().hits(&q, true, 10, &|| false).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn bounded_nested_results_keep_the_parent_navigation() {
        let make = |i: usize| Results::new(Vec::<Row>::new(), i.to_string(), false, "", true);
        let mut r = make(0);
        for i in 1..=12 {
            r.current = Some(i);
            r.push_search(make(i));
        }
        for i in (5..=12).rev() {
            r = *r.previous.take().unwrap();
            assert_eq!(r.current, Some(i));
        }
        assert!(r.previous.is_none());
    }
}
