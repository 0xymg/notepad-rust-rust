use super::*;
use input::RopeExt;
use rspad::search::Hit;

#[derive(Clone, Copy)]
pub(super) enum Direction {
    First,
    Previous,
    Next,
    Last,
}

impl Pad {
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
        let tab = &mut self.tabs[self.active];
        let Some(source) = tab.file.clone() else {
            return;
        };
        let Some(page) = source.page() else { return };
        let index = match direction.unwrap_or(Direction::First) {
            Direction::First => 0,
            Direction::Previous => page.index.saturating_sub(1),
            Direction::Next => (page.index + 1).min(page.count - 1),
            Direction::Last => page.count - 1,
        };
        if (hit.is_none() && index == page.index && !page.extended) || tab.reading || tab.saving {
            return;
        }
        tab.reading = true;
        let editor = tab.editor.clone();
        let task = cx.background_spawn(async move {
            if let Some(hit) = hit {
                source
                    .read_match(&hit)
                    .map(|v| (v.source, v.text, Some((v.range, hit.line))))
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
                match result {
                    Ok((source, text, selection)) => {
                        tab.file = Some(source);
                        editor.update(cx, |state, cx| {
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
                                .map(|(range, line)| {
                                    if range.is_empty() {
                                        format!("File line {line}")
                                    } else {
                                        format!("Match on file line {line}")
                                    }
                                })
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
