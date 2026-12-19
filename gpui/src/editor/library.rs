use super::*;
use input::{Input, InputState};
use macros::Repeat;
use rspad::recovery::macros::{Action as LibraryAction, Saved};

#[derive(Default)]
pub(super) struct Library {
    name: Option<Entity<InputState>>,
    count: Option<Entity<InputState>>,
    until_end: bool,
    enter: Option<Subscription>,
    items: Vec<Saved>,
    message: String,
    confirm: Option<usize>,
    pub busy: bool,
}

impl Library {
    pub fn visible(&self) -> bool {
        self.name.is_some()
    }
    pub fn close(&mut self) {
        self.name = None;
        self.count = None;
        self.enter = None;
        self.confirm = None;
    }
}

impl Pad {
    pub(super) fn toggle_library(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.dismiss_tools();
        if self.library.visible() {
            self.library.close();
            self.tabs[self.active].editor.focus_handle(cx).focus(w, cx);
            cx.notify();
            return;
        }
        if self.panes.comparing() {
            self.exit_review(w, cx);
        }
        self.stop_recording();
        self.find = None;
        self.library.count = Some(cx.new(|cx| InputState::new(w, cx).default_value("1")));
        self.library.until_end = false;
        let name = cx.new(|cx| InputState::new(w, cx).placeholder("Macro name"));
        self.library.enter = Some(cx.subscribe(&name, |pad, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                pad.save_recording(cx);
            }
        }));
        name.focus_handle(cx).focus(w, cx);
        self.library.name = Some(name);
        self.update_library(LibraryAction::List, cx);
        cx.notify();
    }

    fn save_recording(&mut self, cx: &mut Context<Self>) {
        if !self.tape.ready() {
            self.library.message = "Record a macro first".into();
            cx.notify();
            return;
        }
        if let Some(input) = &self.library.name {
            let item = Saved {
                name: input.read(cx).value().trim().to_owned(),
                steps: self.tape.steps.clone(),
            };
            self.update_library(LibraryAction::Save(item), cx);
        }
    }

    fn update_library(&mut self, action: LibraryAction, cx: &mut Context<Self>) {
        if self.library.busy {
            return;
        }
        let Some(store) = self.recovery.store.clone() else {
            self.library.message =
                "Local profile unavailable. Reopen this panel after startup.".into();
            cx.notify();
            return;
        };
        let success = match &action {
            LibraryAction::List => "",
            LibraryAction::Save(_) => "Macro saved",
            LibraryAction::Delete(_) => "Macro removed",
        };
        self.library.busy = true;
        self.library.confirm = None;
        self.library.message = "Working…".into();
        cx.notify();
        let task = cx.background_spawn(async move { store.macros(action) });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |pad, cx| {
                pad.library.busy = false;
                pad.library.message = match result {
                    Ok(items) => {
                        pad.library.items = items;
                        success.into()
                    }
                    Err(e) => e.to_string(),
                };
                if !pad.library.visible() {
                    pad.status = pad.library.message.clone();
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn repeat_panel(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.library.visible() {
            self.toggle_library(w, cx);
        }
        if let Some(field) = &self.library.count {
            self.library.until_end = false;
            field.focus_handle(cx).focus(w, cx);
            cx.notify();
        }
    }

    fn run_recording(&mut self, index: Option<usize>, w: &mut Window, cx: &mut Context<Self>) {
        if self.tape.recording() {
            return;
        }
        let repeat = if self.library.until_end {
            Repeat::UntilEnd
        } else if let Some(n) = self
            .library
            .count
            .as_ref()
            .and_then(|field| Repeat::count(&field.read(cx).value()))
        {
            n
        } else {
            self.library.message = "Enter a count from 1 to 10,000".into();
            cx.notify();
            return;
        };
        let steps = match index {
            Some(i) if !self.library.busy => self.library.items.get(i).map(|item| &item.steps),
            None if self.tape.ready() => Some(&self.tape.steps),
            _ => None,
        };
        if let Some(steps) = steps.cloned() {
            self.play_steps(&steps, repeat, w, cx);
            if self.library.visible() {
                self.library.message = self.status.clone();
            }
            cx.notify();
        }
    }

    pub(super) fn library_panel(
        &self,
        soft: u32,
        line: u32,
        ink: u32,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let name = self.library.name.as_ref()?;
        let button = |id: &'static str, primary: bool| {
            div()
                .id(id)
                .px_2()
                .py_1()
                .cursor_pointer()
                .rounded_md()
                .text_color(rgb(if primary { soft } else { ink }))
                .bg(rgb(if primary { ink } else { soft }))
                .hover(move |s| {
                    if primary {
                        s.opacity(0.85)
                    } else {
                        s.bg(rgb(line))
                    }
                })
                .child(id)
        };
        let mut head = div()
            .flex()
            .gap_2()
            .flex_wrap()
            .items_center()
            .child("Name:")
            .child(
                div()
                    .max_w(px(280.))
                    .flex_1()
                    .child(Input::new(name).aria_label("Macro name")),
            );
        if self.tape.ready() {
            head = head.child(
                button("Save recording", true)
                    .on_click(cx.listener(|p, _, _, cx| p.save_recording(cx))),
            );
        }
        head = head.child(div().flex_1()).child(
            button("Done", false).on_click(cx.listener(|p, _, w, cx| p.toggle_library(w, cx))),
        );
        let mut playback = div()
            .flex()
            .gap_2()
            .items_center()
            .flex_wrap()
            .child(
                button("Repeat", !self.library.until_end).on_click(cx.listener(|p, _, w, cx| {
                    p.repeat_panel(w, cx);
                })),
            )
            .child(
                div().w(px(76.)).child(
                    Input::new(self.library.count.as_ref()?)
                        .aria_label("Number of repetitions")
                        .readonly(self.library.until_end),
                ),
            )
            .child("times")
            .child(
                button("Until end of file", self.library.until_end).on_click(cx.listener(
                    |p, _, _, cx| {
                        p.library.until_end = true;
                        cx.notify();
                    },
                )),
            )
            .child(div().flex_1());
        if self.tape.ready() {
            playback = playback.child(
                button("Run last recording", true)
                    .on_click(cx.listener(|p, _, w, cx| p.run_recording(None, w, cx))),
            );
        }
        let mut panel = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .bg(rgb(soft))
            .p_2()
            .gap_1()
            .border_b_1()
            .border_color(rgb(line))
            .child(head)
            .child(playback)
            .when(!self.library.message.is_empty(), |p| {
                p.child(div().child(self.library.message.clone()))
            })
            .child(
                div()
                    .text_size(px(11.))
                    .opacity(0.75)
                    .child(if self.tape.ready() {
                        "Saved edits include inserted text, stored locally in plain text."
                    } else {
                        "Use Record, make your edits, then Stop to save a new macro."
                    }),
            );
        if !self.library.items.is_empty() {
            panel = panel.child(
                div()
                    .id("saved-macros")
                    .max_h(px(180.))
                    .overflow_y_scroll()
                    .children(self.library.items.iter().enumerate().map(|(i, item)| {
                        let confirm = self.library.confirm == Some(i);
                        div()
                            .id(("saved", i))
                            .flex()
                            .items_center()
                            .gap_2()
                            .border_t_1()
                            .border_color(rgb(line))
                            .py_1()
                            .child(div().flex_1().truncate().child(item.name.clone()))
                            .child(format!(
                                "{} {}",
                                item.steps.len(),
                                if item.steps.len() == 1 {
                                    "edit"
                                } else {
                                    "edits"
                                }
                            ))
                            .child(
                                button(if confirm { "Cancel" } else { "Run" }, false).on_click(
                                    cx.listener(move |p, _, w, cx| {
                                        if confirm {
                                            p.library.confirm = None;
                                            cx.notify();
                                        } else {
                                            p.run_recording(Some(i), w, cx);
                                        }
                                    }),
                                ),
                            )
                            .child(
                                button(if confirm { "Confirm delete" } else { "Delete" }, confirm)
                                    .on_click(cx.listener(move |p, _, _, cx| {
                                        if p.library.busy {
                                            return;
                                        }
                                        if confirm && p.library.confirm == Some(i) {
                                            if let Some(item) = p.library.items.get(i) {
                                                p.update_library(
                                                    LibraryAction::Delete(item.name.clone()),
                                                    cx,
                                                );
                                            }
                                        } else {
                                            p.library.confirm = Some(i);
                                            cx.notify();
                                        }
                                    })),
                            )
                    })),
            );
        }
        Some(self.tool_card("Run and Save Macros", 665., panel, cx))
    }
}
