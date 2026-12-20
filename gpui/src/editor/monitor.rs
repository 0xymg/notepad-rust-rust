//! One background poller follows the live tabs in each window.
use super::*;
use rspad::document::monitor::{Change, Tail};
use std::time::Duration;

#[derive(Default)]
pub(super) struct Monitor {
    paused: bool,
    at_tail: bool,
    notice: String,
    retrying: bool,
    marks: Vec<usize>,
    wrap: bool,
}

impl Monitor {
    pub(super) fn at_tail(&self) -> bool {
        self.at_tail
    }
    fn live(&self) -> bool {
        !self.paused
    }
    pub(super) fn previous(self) -> (Vec<usize>, bool) {
        (self.marks, self.wrap)
    }
    pub(super) fn navigated(&mut self) {
        self.paused = true;
        self.at_tail = false;
        self.notice.clear();
        self.retrying = false;
    }
}

impl Pad {
    pub(super) fn toggle_monitor(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let t = &self.tabs[self.active];
        if t.monitor.is_some() {
            self.reload(w, cx);
            return;
        }
        let Some(file) = t.file.clone() else {
            self.status = "Save this tab before monitoring".into();
            cx.notify();
            return;
        };
        if t.dirty() || t.saving || t.reading || self.panes.comparing() || self.replacing(cx) {
            self.status = "Save changes and finish file operations before monitoring".into();
            cx.notify();
            return;
        }
        if !matches!(file.encoding(), "UTF-8" | "UTF-8 BOM") {
            self.status = "Monitoring requires UTF-8".into();
            cx.notify();
            return;
        }
        let editor = t.editor.clone();
        let revision = t.revision;
        self.tabs[self.active].reading = true;
        cx.notify();
        let task = cx.background_spawn(async move { Tail::open(file.path()) });
        cx.spawn_in(w, async move |view, cx| {
            let result = task.await;
            let _ = view.update_in(cx, |p, w, cx| {
                let Some(i) = p.tabs.iter().position(|t| t.editor == editor) else {
                    return;
                };
                p.tabs[i].reading = false;
                cx.notify();
                if p.active != i
                    || p.tabs[i].revision != revision
                    || p.tabs[i].dirty()
                    || p.panes.comparing()
                {
                    return;
                }
                match result {
                    Ok(tail) => p.begin_monitor(Some(tail), w, cx),
                    Err(message) => p.status = message,
                }
            });
        })
        .detach();
    }

    // Open Log has already created a paged editor. Toggling on an existing
    // file first prepares a snapshot off the UI thread, then changes modes.
    pub(super) fn begin_monitor(
        &mut self,
        tail: Option<Tail>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.stop_recording();
        self.panes.end_clone();
        self.dismiss_tools();
        self.close_search(cx);
        self.status.clear();
        let t = &mut self.tabs[self.active];
        t.selection_anchor = None;
        t.monitor = Some(Monitor {
            at_tail: true,
            marks: t.marked_rows(cx),
            wrap: t.wrap,
            ..Default::default()
        });
        t.set_marks(&[], cx);
        t.wrap = false;
        t.external = None;
        *t.history.borrow_mut() = Default::default();
        t.editor.update(cx, |s, cx| {
            s.set_soft_wrap(false, w, cx);
            s.set_scroll_beyond_last_line(Some(0), w, cx);
            s.set_readonly(true, cx);
        });
        if let Some(tail) = tail {
            t.apply_tail(tail, w, cx);
            t.refresh_language(&self.definitions, self.settings.prefs, true, cx);
        } else {
            t.editor.update(cx, reveal_tail);
        }
        self.frame.dirty = true;
        self.follow_active(w, cx);
        self.schedule(cx);
        cx.notify();
    }

    pub(super) fn pause_monitor(&mut self, cx: &mut Context<Self>) {
        if let Some(m) = self
            .tabs
            .get_mut(self.active)
            .and_then(|t| t.monitor.as_mut())
        {
            m.paused = true;
            if m.retrying {
                m.retrying = false;
                m.notice.clear();
            }
            cx.notify();
        }
    }

    fn resume_monitor(&mut self, w: &Window, cx: &mut Context<Self>) {
        let t = &mut self.tabs[self.active];
        if t.reading || t.saving {
            return;
        }
        if let Some(m) = &mut t.monitor {
            m.paused = false;
            m.notice.clear();
            // The user may be looking at an earlier page of the same revision.
            m.at_tail = false;
            self.status.clear();
            self.follow_active(w, cx);
            cx.notify();
        }
    }

    pub(super) fn follow_active(&mut self, w: &Window, cx: &mut Context<Self>) {
        if self.follow.is_some() || !self.tabs.iter().any(Tab::following) {
            return;
        }
        self.follow = Some(cx.spawn_in(w, async move |view, cx| {
            loop {
                let Ok(files) = view.read_with(cx, |p, _| {
                    p.tabs
                        .iter()
                        .filter_map(|tab| {
                            let monitor = tab.monitor.as_ref()?;
                            if !monitor.live() || tab.reading || tab.saving || tab.dirty() {
                                return None;
                            }
                            Some((
                                tab.editor.entity_id(),
                                tab.revision,
                                tab.file.clone()?,
                                !monitor.at_tail,
                            ))
                        })
                        .collect::<Vec<_>>()
                }) else {
                    break;
                };
                let idle = files.is_empty();
                for (id, revision, file, force) in files {
                    let result = cx
                        .background_spawn(async move {
                            if force {
                                Tail::open(file.path()).map(Some)
                            } else {
                                Tail::poll(&file)
                            }
                        })
                        .await;
                    if view
                        .update_in(cx, |p, w, cx| {
                            let Some(t) = p.tabs.iter_mut().find(|t| t.editor.entity_id() == id)
                            else {
                                return;
                            };
                            if t.revision != revision || t.reading || t.saving || t.dirty() {
                                return;
                            }
                            let Some(m) = t
                                .monitor
                                .as_mut()
                                .filter(|m| m.live() && m.at_tail != force)
                            else {
                                return;
                            };
                            match result {
                                Ok(Some(frame)) => {
                                    if !t.editor.read(cx).selected_range().is_empty() && m.at_tail {
                                        m.paused = true;
                                        m.notice = "Selection preserved".into();
                                    } else {
                                        t.apply_tail(frame, w, cx);
                                    }
                                    cx.notify();
                                }
                                Ok(None) => {
                                    if m.retrying {
                                        m.retrying = false;
                                        m.notice.clear();
                                        cx.notify();
                                    }
                                }
                                Err(error) => {
                                    m.retrying = true;
                                    let notice = format!("Retrying · {error}");
                                    if m.notice != notice {
                                        m.notice = notice;
                                        cx.notify();
                                    }
                                }
                            }
                        })
                        .is_err()
                    {
                        return;
                    }
                }
                let delay = if idle { 1000 } else { 500 };
                cx.background_executor()
                    .timer(Duration::from_millis(delay))
                    .await;
            }
        }));
    }

    pub(super) fn monitor_bar(
        &self,
        colors: chrome::Colors,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let t = &self.tabs[self.active];
        let m = t.monitor.as_ref()?;
        let page = t.file.as_ref()?.page()?;
        let state = if m.paused { "Paused" } else { "Monitoring" };
        let label = if m.paused { "Resume" } else { "Pause" };
        let detail = format!(
            "{} · {} bytes{}",
            state,
            page.size,
            if m.notice.is_empty() {
                String::new()
            } else {
                format!(" · {}", m.notice)
            }
        );
        let button = |label: &'static str| {
            div()
                .id(label)
                .role(Role::Button)
                .aria_label(label)
                .px_2()
                .py_1()
                .rounded_md()
                .cursor_pointer()
                .hover(move |s| s.bg(rgb(colors.line)))
                .child(label)
        };
        Some(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap_2()
                .px_3()
                .h(px(32.))
                .bg(rgb(colors.soft))
                .border_b_1()
                .border_color(rgb(colors.line))
                .child(div().size(px(7.)).rounded_full().bg(rgb(if m.paused {
                    colors.muted
                } else if m.retrying {
                    0xe48336
                } else {
                    0x36af71
                })))
                .child(div().flex_1().min_w_0().truncate().child(detail))
                .child(button(label).on_click(cx.listener(|p, _, w, cx| {
                    if p.tabs[p.active].monitor.as_ref().is_some_and(Monitor::live) {
                        p.pause_monitor(cx);
                    } else {
                        p.resume_monitor(w, cx);
                    }
                })))
                .child(button("Stop").on_click(cx.listener(|p, _, w, cx| p.reload(w, cx))))
                .into_any_element(),
        )
    }
}

impl Tab {
    pub(super) fn following(&self) -> bool {
        self.monitor.as_ref().is_some_and(Monitor::live)
    }
    fn apply_tail(&mut self, tail: Tail, w: &mut Window, cx: &mut App) {
        let monitor = self.monitor.as_mut().unwrap();
        monitor.at_tail = true;
        monitor.retrying = false;
        monitor.notice = match tail.change {
            Change::Opened => String::new(),
            Change::Grew(n) => format!("+{n} bytes"),
            Change::Truncated => "Log truncated".into(),
            Change::Replaced => "Log rotated".into(),
            Change::Rewritten => "Log updated".into(),
        };
        self.file = Some(tail.source);
        self.classic_mac = false;
        self.revision += 1;
        self.saved = self.revision;
        self.highlights.clear_for_buffer_replacement(cx);
        self.editor.update(cx, |s, cx| {
            s.nrr_set_classic_mac(false, cx);
            s.set_value(tail.text, w, cx);
            reveal_tail(s, cx);
        });
    }
}

// A newly opened editor has no measured layout yet. GPUI clamps the
// requested offset to the last row during prepaint.
fn reveal_tail(s: &mut EditorState, cx: &mut Context<EditorState>) {
    let end = s.text().len();
    s.set_selected_range(end..end, cx);
    s.set_scroll_y_f64(-f64::from(i32::MAX), cx);
}

#[cfg(test)]
mod tests {
    #[test]
    fn navigation_freezes_a_live_tail_without_changing_original_options() {
        let mut state = super::Monitor {
            marks: vec![0, 12],
            wrap: true,
            at_tail: true,
            ..Default::default()
        };
        assert!(state.live() && state.at_tail());
        state.navigated();
        assert!(!state.live() && !state.at_tail());
        assert_eq!(state.previous(), (vec![0, 12], true));
    }
}
