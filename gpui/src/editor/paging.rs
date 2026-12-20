use super::*;
use input::RopeExt;
use rspad::search::Hit;

#[derive(Clone, Copy)]
pub(super) enum Direction {
    Page(u64),
    Offset(u64),
    First,
    Previous,
    Next,
    Last,
}

impl Pad {
    pub(super) fn edit_large_file(&mut self, w: &Window, cx: &mut Context<Self>) {
        let tab = &self.tabs[self.active];
        let Some(source) = tab.file.clone().filter(|s| s.page().is_some()) else {
            return;
        };
        if tab.monitor.is_some() || tab.read_only || tab.reading || tab.saving || self.replacing(cx)
        {
            self.status = "Stop monitoring and finish file operations before changing modes".into();
            cx.notify();
            return;
        }
        if source.editing_window() || tab.dirty() {
            return;
        }
        let editor = tab.editor.clone();
        let revision = tab.revision;
        self.tabs[self.active].reading = true;
        self.dismiss_tools();
        self.close_search(cx);
        self.status = "Opening editable buffer…".into();
        cx.notify();
        let task = cx.background_spawn(async move { source.edit_large_file() });
        cx.spawn_in(w, async move |view, cx| {
            let result = task.await;
            let _ = view.update_in(cx, |pad, w, cx| {
                let Some(i) = pad.tabs.iter().position(|t| t.editor == editor) else {
                    return;
                };
                let tab = &mut pad.tabs[i];
                tab.reading = false;
                cx.notify();
                if pad.active != i
                    || tab.revision != revision
                    || tab.read_only
                    || pad.panes.comparing()
                {
                    if i == pad.active {
                        pad.status = "The tab changed while opening the editable buffer".into();
                    }
                    return;
                }
                match result {
                    Ok((source, text, base)) => {
                        let selection = editor.read(cx).selected_range();
                        *tab.history.borrow_mut() = Default::default();
                        tab.highlights.clear_for_buffer_replacement(cx);
                        let windowed = source.editing_window();
                        tab.file = Some(source);
                        let (text, classic) = endings::for_editor(text, false);
                        tab.classic_mac = classic;
                        tab.external = None;
                        tab.revision += 1;
                        tab.saved = tab.revision;
                        editor.update(cx, |state, cx| {
                            state.nrr_set_classic_mac(classic, cx);
                            state.set_value(text, w, cx);
                            state.set_readonly(false, cx);
                            let range = base + selection.start..base + selection.end;
                            let position = state.text().offset_to_position(range.start);
                            state.set_cursor_position(position, w, cx);
                            state.set_selected_range(range, cx);
                        });
                        tab.refresh_language(&pad.definitions, pad.settings.prefs, true, cx);
                        pad.frame.dirty = true;
                        pad.status = if windowed {
                            "Editing a range. Save before jumping to another page."
                        } else {
                            "Large-file editing is enabled"
                        }
                        .into();
                        pad.schedule(cx);
                    }
                    Err(error) => pad.status = error,
                }
            });
        })
        .detach();
    }

    pub(super) fn navigate(&mut self, direction: Direction, w: &Window, cx: &mut Context<Self>) {
        self.load_page(Some(direction), None, w, cx);
    }

    pub(super) fn load_page(
        &mut self,
        direction: Option<Direction>,
        hit: Option<Hit>,
        w: &Window,
        cx: &mut Context<Self>,
    ) {
        self.pause_monitor(cx);
        let tab = &mut self.tabs[self.active];
        let Some(source) = tab.file.clone() else {
            return;
        };
        let Some(page) = source.page() else { return };
        if tab.dirty() {
            self.status = "Save your changes before leaving this range".into();
            cx.notify();
            return;
        }
        let revision = tab.revision;
        let index = match direction.unwrap_or(Direction::First) {
            Direction::Page(index) => index,
            Direction::Offset(_) => page.index,
            Direction::First => 0,
            Direction::Previous => page.index.saturating_sub(1),
            Direction::Next => (page.index + page.extra_pages + 1).min(page.count - 1),
            Direction::Last => page.count - 1,
        };
        let direct = matches!(direction, Some(Direction::Page(_) | Direction::Offset(_)));
        if (hit.is_none()
            && !direct
            && tab.monitor.is_none()
            && index == page.index
            && page.extra_pages == 0
            && !source.editing_window())
            || tab.reading
            || tab.saving
        {
            return;
        }
        tab.reading = true;
        let editor = tab.editor.clone();
        let monitoring = tab.monitor.is_some();
        let task = cx.background_spawn(async move {
            let source = if monitoring && hit.is_none() {
                rspad::document::monitor::Tail::navigation_source(source)?
            } else {
                source
            };
            let index = if matches!(direction, Some(Direction::Last)) {
                source.page().unwrap().count - 1
            } else {
                index
            };
            if let Some(Direction::Offset(pos)) = direction {
                source.read_offset(pos).map(|v| {
                    (
                        v.source,
                        v.text,
                        Some((v.range, format!("Byte offset {pos}"))),
                    )
                })
            } else if let Some(hit) = hit {
                source.read_match(&hit).map(|v| {
                    let description = if v.range.is_empty() {
                        "File line"
                    } else {
                        "Match on file line"
                    };
                    (
                        v.source,
                        v.text,
                        Some((v.range, format!("{description} {}", hit.line))),
                    )
                })
            } else {
                source.read_page(index).map(|(s, t)| (s, t, None))
            }
        });
        cx.spawn_in(w, async move |view, cx| {
            let result = task.await;
            let _ = view.update_in(cx, |pad, w, cx| {
                let Some(i) = pad.tabs.iter().position(|t| t.editor == editor) else {
                    return;
                };
                let tab = &mut pad.tabs[i];
                tab.reading = false;
                if tab.revision != revision || tab.dirty() {
                    cx.notify();
                    return;
                }
                match result {
                    Ok((source, text, selection)) => {
                        if let Some(monitor) = tab.monitor.as_mut() {
                            monitor.navigated();
                            tab.revision += 1;
                            tab.saved = tab.revision;
                        }
                        tab.highlights.clear_for_buffer_replacement(cx);
                        tab.file = Some(source);
                        tab.classic_mac = false;
                        tab.history.borrow_mut().clear();
                        pad.frame.dirty = true;
                        editor.update(cx, |state, cx| {
                            state.nrr_line_base(0, cx);
                            state.nrr_set_classic_mac(false, cx);
                            state.set_readonly(true, cx);
                            state.set_value(text, w, cx);
                            if i == pad.active {
                                if let Some((range, _)) = &selection {
                                    let position = state.text().offset_to_position(range.start);
                                    state.set_cursor_position(position, w, cx);
                                    state.set_selected_range(range.clone(), cx);
                                } else {
                                    state.set_cursor_position(input::Position::new(0, 0), w, cx);
                                }
                            }
                        });
                        if i == pad.active {
                            pad.status = selection
                                .map(|(_, description)| description)
                                .unwrap_or_default();
                        }
                        pad.schedule(cx);
                    }
                    Err(e) if i == pad.active => pad.status = e,
                    _ => {}
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
