use super::*;

actions!(rspad, [IncrementalSearch, CharacterRange]);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CharacterSet {
    Ascii,
    NonAscii,
    Custom,
}

pub(super) enum Extra {
    Incremental {
        anchor: usize,
        all: bool,
        preview: styles::HighlightPreview,
        focus: FocusHandle,
    },
    Characters {
        set: CharacterSet,
        focus: FocusHandle,
    },
}

impl TabKind {
    pub(super) fn is_extra(self) -> bool {
        matches!(self, Self::Incremental | Self::CharacterRange)
    }
}

impl Extra {
    pub(super) fn new(kind: TabKind, tab: &Tab, cx: &App) -> Option<Self> {
        match kind {
            TabKind::Incremental => Some(Self::Incremental {
                anchor: tab.editor.read(cx).selected_range().start,
                all: false,
                preview: tab.highlights.incremental.clone(),
                focus: cx.focus_handle(),
            }),
            TabKind::CharacterRange => Some(Self::Characters {
                set: CharacterSet::Ascii,
                focus: cx.focus_handle(),
            }),
            _ => None,
        }
    }

    pub(super) fn focus(&self) -> &FocusHandle {
        match self {
            Self::Incremental { focus, .. } | Self::Characters { focus, .. } => focus,
        }
    }

    pub(super) fn set_character_kind(&mut self, kind: CharacterSet) {
        if let Self::Characters { set, .. } = self {
            *set = kind;
        }
    }
}

fn code_points(set: CharacterSet, start: &str, end: &str) -> Result<(u32, u32), &'static str> {
    match set {
        CharacterSet::Ascii => Ok((0, 127)),
        CharacterSet::NonAscii => Ok((128, 0x10ffff)),
        CharacterSet::Custom => {
            let parse = |value: &str| value.trim().parse::<u32>().ok();
            match (parse(start), parse(end)) {
                (Some(start), Some(end)) if start <= end && end <= 0x10ffff => Ok((start, end)),
                _ => Err("Enter decimal code points in order, from 0 to 1114111."),
            }
        }
    }
}

fn character_step(
    text: &str,
    selection: Range<usize>,
    (low, high): (u32, u32),
    backward: bool,
    wrap: bool,
    cancelled: impl Fn() -> bool,
) -> Option<Range<usize>> {
    let find = |chars: &mut dyn Iterator<Item = (usize, char)>, base| {
        chars.take_while(|_| !cancelled()).find_map(|(offset, ch)| {
            (low..=high)
                .contains(&(ch as u32))
                .then(|| base + offset..base + offset + ch.len_utf8())
        })
    };
    if backward {
        find(&mut text[..selection.start].char_indices().rev(), 0).or_else(|| {
            wrap.then(|| {
                find(
                    &mut text[selection.start..].char_indices().rev(),
                    selection.start,
                )
            })
            .flatten()
        })
    } else {
        find(&mut text[selection.end..].char_indices(), selection.end).or_else(|| {
            wrap.then(|| find(&mut text[..selection.end].char_indices(), 0))
                .flatten()
        })
    }
}

impl Pad {
    pub(in crate::editor) fn close_search(&mut self, cx: &mut Context<Self>) {
        if let Some(Panel {
            extra: Some(Extra::Incremental { preview, .. }),
            ..
        }) = &self.find
        {
            preview.clear(cx);
        }
        self.find = None;
    }

    pub(in crate::editor) fn close_incremental_search(&mut self, cx: &mut Context<Self>) {
        if self.find.as_ref().is_some_and(|panel| panel.tab.is_extra()) {
            self.close_search(cx);
        }
    }

    pub(in crate::editor) fn incremental_search(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.show_find(TabKind::Incremental, w, cx);
        self.search_extra(None, w, cx);
    }

    pub(in crate::editor) fn character_range(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.show_find(TabKind::CharacterRange, w, cx);
    }

    pub(super) fn search_extra(
        &mut self,
        step: Option<bool>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let Some(panel) = &mut self.find else { return };
        panel.reset();
        let state = tab.editor.read(cx);
        let selected = state.selected_range();
        let text = state.text().clone();
        let needle = panel.needle.read(cx).value().to_string();
        let (search, origin, backward, wrap) = match &panel.extra {
            Some(Extra::Incremental {
                anchor,
                all,
                preview,
                ..
            }) => {
                preview.clear(cx);
                if needle.is_empty() {
                    let anchor = *anchor;
                    tab.editor.update(cx, |state, cx| {
                        state.set_selected_range(anchor..anchor, cx);
                    });
                    cx.notify();
                    return;
                }
                let anchor = (*anchor).min(text.len());
                let origin = if step.is_some() {
                    selected.clone()
                } else {
                    anchor..anchor
                };
                (
                    ExtraQuery::Incremental(needle, panel.case, *all),
                    origin,
                    step.unwrap_or(false),
                    true,
                )
            }
            Some(Extra::Characters { set, .. }) => {
                let end = panel.replacement.read(cx).value();
                let points = match code_points(*set, &needle, end.as_ref()) {
                    Ok(points) => points,
                    Err(message) => {
                        panel.message = message.into();
                        cx.notify();
                        return;
                    }
                };
                (
                    ExtraQuery::Character(points),
                    selected.clone(),
                    panel.backward,
                    panel.wrap,
                )
            }
            None => return,
        };
        let stop = Arc::new(AtomicBool::new(false));
        panel.job = Some(stop.clone());
        let check = stop.clone();
        let id = tab.editor.entity_id();
        let revision = tab.revision;
        let page = tab
            .file
            .as_ref()
            .and_then(Source::page)
            .map(|p| (p.index, p.extra_pages));
        cx.notify();
        let task = cx.background_spawn(async move {
            let text = text.to_string();
            let cancelled = || check.load(Ordering::Relaxed);
            match search {
                ExtraQuery::Incremental(term, case, all) => {
                    let query = Query::new(&term, Mode::Literal, case, false)?;
                    let next =
                        query.step(&text, origin.clone(), backward, wrap, false, cancelled)?;
                    let highlights = all.then(|| {
                        query.matching_ranges(&text, 0..text.len(), styles::LIMIT, cancelled)
                    });
                    Ok((next, highlights, origin))
                }
                ExtraQuery::Character(points) => {
                    let next =
                        character_step(&text, origin.clone(), points, backward, wrap, cancelled);
                    Ok::<_, String>((next, None, origin))
                }
            }
        });
        cx.spawn_in(w, async move |view, cx| {
            let result = task.await;
            let _ = view.update_in(cx, |pad, _, cx| {
                let Some(panel) = &mut pad.find else { return };
                if !panel
                    .job
                    .as_ref()
                    .is_some_and(|job| Arc::ptr_eq(job, &stop))
                {
                    return;
                }
                panel.job = None;
                let tab = &pad.tabs[pad.active];
                if tab.editor.entity_id() != id
                    || tab.revision != revision
                    || tab
                        .file
                        .as_ref()
                        .and_then(Source::page)
                        .map(|p| (p.index, p.extra_pages))
                        != page
                    || tab.editor.read(cx).selected_range() != selected
                {
                    panel.message = "Document or selection changed. Try again.".into();
                } else {
                    panel.message = match result {
                        Ok((Some(next), highlights, origin)) => {
                            let wrapped = if backward {
                                next.end > origin.start
                            } else {
                                next.start < origin.end
                            };
                            let focus = panel.extra.as_ref().map(|extra| extra.focus().clone());
                            tab.editor.update(cx, |state, cx| {
                                state.set_selection_focus(focus, cx);
                                state.set_selected_range_with_direction(next, backward, cx)
                            });
                            match (&panel.extra, highlights) {
                                (Some(Extra::Incremental { preview, .. }), Some(Ok(ranges))) => {
                                    let count = ranges.len();
                                    preview.set(ranges, cx);
                                    format!("Matches: {count}")
                                }
                                (_, Some(Err(message))) => message,
                                _ if wrapped && backward => "Wrapped to the bottom".into(),
                                _ if wrapped => "Wrapped to the top".into(),
                                _ => "Match found".into(),
                            }
                        }
                        Ok((None, _, _)) if panel.tab == TabKind::CharacterRange => {
                            "No character in range".into()
                        }
                        Ok((None, _, origin)) => {
                            if step.is_none() {
                                tab.editor.update(cx, |state, cx| {
                                    state.set_selected_range(origin, cx);
                                });
                            }
                            "Phrase not found".into()
                        }
                        Err(message) => message,
                    };
                }
                cx.notify();
            });
        })
        .detach();
    }
}

enum ExtraQuery {
    Incremental(String, bool, bool),
    Character((u32, u32)),
}

#[cfg(test)]
mod tests {
    use super::{CharacterSet, character_step, code_points};

    #[test]
    fn decimal_character_ranges_include_supplementary_code_points() {
        assert_eq!(
            code_points(CharacterSet::Custom, " 128512 ", "128512"),
            Ok((128512, 128512))
        );
        assert!(code_points(CharacterSet::Custom, "200", "10").is_err());
        assert!(code_points(CharacterSet::Custom, "0", "1114112").is_err());
        let text = "a😀b¿";
        assert_eq!(
            character_step(text, 0..0, (128, 0x10ffff), false, false, || false),
            Some(1..5)
        );
        assert_eq!(
            character_step(text, 1..5, (128, 0x10ffff), false, false, || false),
            Some(6..8)
        );
        assert_eq!(
            character_step(text, 6..8, (128, 0x10ffff), false, true, || false),
            Some(1..5)
        );
        assert_eq!(
            character_step(text, 1..5, (128, 0x10ffff), true, true, || false),
            Some(6..8)
        );
        assert_eq!(
            character_step(text, 1..5, (128, 0x10ffff), true, false, || false),
            None
        );
    }
}
