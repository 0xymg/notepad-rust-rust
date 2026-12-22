use super::*;
use input::{Input, InputState};
use macros::Repeat;
use rspad::recovery::macros::{Action as LibraryAction, Saved};

#[derive(Clone, Copy)]
enum NameEdit {
    Rename,
    Duplicate,
}

#[derive(Default)]
pub(super) struct Library {
    name: Option<Entity<InputState>>,
    count: Option<Entity<InputState>>,
    until_end: bool,
    enter: Option<Subscription>,
    pub(super) items: Vec<Saved>,
    pub(super) message: String,
    confirm: Option<usize>,
    editing: Option<(NameEdit, String)>,
    capture: Option<String>,
    shortcuts: Option<Subscription>,
    pub busy: bool,
}

#[derive(Action, Clone, Debug, PartialEq)]
#[action(namespace=rspad,no_json)]
pub(super) struct RunSaved(pub String);

impl Library {
    // Both the menu label and the RunSaved payload use the name. Shortcuts
    // and recorded steps can change without reinstalling native menus.
    fn menu_changed(&self, next: &[Saved]) -> bool {
        !self
            .items
            .iter()
            .map(|m| &m.name)
            .eq(next.iter().map(|m| &m.name))
    }

    // The saved commands belong to the profile. Panel state and keystroke
    // subscriptions belong to a single window. An in-flight list may be stale.
    pub(super) fn additional(&self) -> Option<Self> {
        (!self.busy).then(|| Self {
            items: self.items.clone(),
            ..Self::default()
        })
    }

    pub(super) fn menu(&self) -> Menu {
        let mut items = vec![
            MenuItem::action("Start or Stop Recording", RecordMacro),
            MenuItem::action("Play Last Macro", PlayMacro),
            MenuItem::action("Run a Macro Multiple Times…", RepeatMacro),
            MenuItem::action("Saved Macros…", SavedMacros),
            MenuItem::action("Clear Recording", ClearMacro),
        ];
        if !self.items.is_empty() {
            items.push(MenuItem::separator());
            items.extend(
                self.items
                    .iter()
                    .map(|item| MenuItem::action(item.name.clone(), RunSaved(item.name.clone()))),
            );
        }
        Menu::new("Macro").items(items)
    }

    pub fn visible(&self) -> bool {
        self.name.is_some()
    }
    pub fn close(&mut self) {
        self.name = None;
        self.editing = None;
        self.count = None;
        self.enter = None;
        self.confirm = None;
        self.capture = None;
    }
}

impl Pad {
    pub(super) fn run_saved_macro(
        &mut self,
        action: &RunSaved,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.library.busy || self.tape.recording() {
            return;
        }
        if let Some(item) = self.library.items.iter().find(|item| item.name == action.0) {
            let steps = item.steps.clone();
            self.play_steps(&steps, Repeat::Count(1), w, cx);
        }
    }

    pub(super) fn load_macro_library(&mut self, cx: &mut Context<Self>) {
        self.bind_macro_shortcuts(cx);
        self.update_library(LibraryAction::List, cx);
    }

    pub(super) fn bind_macro_shortcuts(&mut self, cx: &mut Context<Self>) {
        let window = self.handle;
        let pad = cx.weak_entity();
        self.library.shortcuts = Some(cx.intercept_keystrokes(move |ev, w, cx| {
            if w.window_handle() != window {
                return;
            }
            let Some(view) = pad.upgrade() else { return };
            let stroke = &ev.keystroke;
            let state = view.read(cx);
            if state.library.capture.is_some() {
                cx.stop_propagation();
                view.update(cx, |pad, cx| pad.capture_macro_shortcut(stroke, cx));
                return;
            }
            let Some(item) = state.macro_for_shortcut(stroke, cx) else {
                return;
            };
            if state.tape.recording()
                || state.library.busy
                || state
                    .tabs
                    .get(state.active)
                    .is_none_or(|tab| tab.reading || !tab.editor.focus_handle(cx).is_focused(w))
                || !state.can_assign_macro_shortcut(stroke, cx)
            {
                return;
            }
            let steps = item.steps.clone();
            cx.stop_propagation();
            view.update(cx, |pad, cx| {
                pad.play_steps(&steps, Repeat::Count(1), w, cx)
            });
        }));
    }

    fn macro_for_shortcut(&self, stroke: &Keystroke, cx: &App) -> Option<&Saved> {
        if !(stroke.modifiers.platform || stroke.modifiers.control) {
            return None;
        }
        let key = stroke.unparse(cx.platform_info().os);
        self.library
            .items
            .iter()
            .find(|item| item.shortcut.as_ref() == Some(&key))
    }

    pub(super) fn macro_shortcut_in_use(&self, stroke: &Keystroke, cx: &App) -> bool {
        self.macro_for_shortcut(stroke, cx).is_some()
    }

    fn can_assign_macro_shortcut(&self, stroke: &Keystroke, cx: &App) -> bool {
        (stroke.modifiers.platform || stroke.modifiers.control)
            && cx
                .key_bindings()
                .borrow()
                .all_bindings_for_input(std::slice::from_ref(stroke))
                .is_empty()
    }

    fn capture_macro_shortcut(&mut self, stroke: &Keystroke, cx: &mut Context<Self>) {
        let Some(name) = self.library.capture.clone() else {
            return;
        };
        if stroke.key == "escape" {
            self.library.capture = None;
            self.library.message.clear();
        } else if !self.can_assign_macro_shortcut(stroke, cx)
            || self
                .macro_for_shortcut(stroke, cx)
                .is_some_and(|item| item.name != name)
        {
            self.library.message =
                "Press an unused Command or Control combination, or Escape".into();
        } else {
            let key = stroke.unparse(cx.platform_info().os);
            self.update_library(
                LibraryAction::Shortcut {
                    name,
                    key: Some(key),
                },
                cx,
            );
        }
        cx.notify();
    }

    pub(super) fn toggle_library(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.dismiss_tools();
        if self.library.visible() {
            self.library.close();
            if let Some(tab) = self.tabs.get(self.active) {
                tab.editor.focus_handle(cx).focus(w, cx);
            } else {
                self.welcome_focus.focus(w, cx);
            }
            cx.notify();
            return;
        }
        if self.panes.comparing() {
            self.exit_review(w, cx);
        }
        self.stop_recording();
        self.close_search(cx);
        self.library.count = Some(cx.new(|cx| InputState::new(w, cx).default_value("1")));
        self.library.until_end = false;
        let name = cx.new(|cx| {
            InputState::new(w, cx)
                .placeholder(i18n::labels(self.settings.prefs.turkish)("Macro name"))
        });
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

    fn edit_name(&mut self, index: usize, edit: NameEdit, w: &mut Window, cx: &mut Context<Self>) {
        if self.library.busy {
            return;
        }
        let (Some(item), Some(input)) = (self.library.items.get(index), &self.library.name) else {
            return;
        };
        let name = item.name.clone();
        input.update(cx, |field, cx| {
            field.set_value(name.clone(), w, cx);
            field.select_all(w, cx);
        });
        input.focus_handle(cx).focus(w, cx);
        self.library.editing = Some((edit, name));
        self.library.confirm = None;
        self.library.message.clear();
        cx.notify();
    }

    fn save_recording(&mut self, cx: &mut Context<Self>) {
        if let Some((edit, name)) = self.library.editing.clone()
            && let Some(input) = &self.library.name
        {
            let new_name = input.read(cx).value().trim().to_owned();
            let action = match edit {
                NameEdit::Rename => LibraryAction::Rename { name, new_name },
                NameEdit::Duplicate => LibraryAction::Duplicate { name, new_name },
            };
            self.update_library(action, cx);
            return;
        }
        if !self.tape.ready() {
            self.library.message = "Record a macro first".into();
            cx.notify();
            return;
        }
        if let Some(input) = &self.library.name {
            let item = Saved {
                name: input.read(cx).value().trim().to_owned(),
                steps: self.tape.steps.clone(),
                shortcut: None,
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
            LibraryAction::Rename { .. } => "Macro renamed",
            LibraryAction::Duplicate { .. } => "Macro duplicated",
            LibraryAction::Shortcut { key: Some(_), .. } => "Shortcut saved",
            LibraryAction::Shortcut { key: None, .. } => "Shortcut cleared",
        };
        let editing_name = matches!(
            action,
            LibraryAction::Rename { .. } | LibraryAction::Duplicate { .. }
        );
        let mutation = !matches!(action, LibraryAction::List);
        if mutation && self.peers(cx).iter().any(|peer| peer.read(cx).library.busy) {
            self.library.message = "Macros are being updated in another window".into();
            cx.notify();
            return;
        }
        self.library.busy = true;
        self.library.confirm = None;
        self.library.capture = None;
        self.library.message = "Working…".into();
        cx.notify();
        let task = cx.background_spawn(async move { store.macros(action) });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |pad, cx| {
                pad.library.busy = false;
                pad.library.message = match result {
                    Ok(items) => {
                        pad.frame.dirty |= pad.library.menu_changed(&items);
                        pad.library.items = items;
                        if editing_name {
                            pad.library.editing = None;
                        }
                        if mutation {
                            for peer in pad.peers(cx) {
                                peer.update(cx, |other, cx| {
                                    other.frame.dirty |=
                                        other.library.menu_changed(&pad.library.items);
                                    other.library.items = pad.library.items.clone();
                                    other.library.confirm = None;
                                    if other.library.editing.take().is_some() {
                                        other.library.message =
                                            "Macro list changed in another window".into();
                                    }
                                    other.library.capture = None;
                                    cx.notify();
                                });
                            }
                        }
                        success.into()
                    }
                    Err(e) => e.to_string(),
                };
                if mutation && !pad.library.visible() {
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
        let tr = i18n::labels(self.settings.prefs.turkish);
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
                .child(tr(id))
        };
        let mut head =
            div()
                .flex()
                .gap_2()
                .flex_wrap()
                .items_center()
                .child(i18n::labels(self.settings.prefs.turkish)("Name:"))
                .child(
                    div().max_w(px(280.)).flex_1().child(
                        Input::new(name)
                            .aria_label(i18n::labels(self.settings.prefs.turkish)("Macro name")),
                    ),
                );
        if let Some((edit, _)) = &self.library.editing {
            let title = match edit {
                NameEdit::Rename => "Rename",
                NameEdit::Duplicate => "Duplicate",
            };
            head = head
                .child(
                    button(title, true).on_click(cx.listener(|p, _, _, cx| p.save_recording(cx))),
                )
                .child(button("Cancel", false).on_click(cx.listener(|p, _, _, cx| {
                    if !p.library.busy {
                        p.library.editing = None;
                        p.library.message.clear();
                        cx.notify();
                    }
                })));
        } else if self.tape.ready() {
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
                        .aria_label(i18n::labels(self.settings.prefs.turkish)(
                            "Number of repetitions",
                        ))
                        .readonly(self.library.until_end),
                ),
            )
            .child(i18n::labels(self.settings.prefs.turkish)("times"))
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
                p.child(div().child(i18n::message(&self.library.message,self.settings.prefs.turkish)))
            })
            .child(
                div()
                    .text_size(px(11.))
                    .opacity(0.75)
                    .child(if self.tape.ready() {
                        "Macros are stored locally in plain text, including inserted text and search terms."
                    } else {
                        "Use Record, edit or search, then Stop to save a new macro."
                    }),
            );
        if self.library.editing.is_none() && !self.library.items.is_empty() {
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
                            .flex_wrap()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(100.))
                                    .truncate()
                                    .child(item.name.clone()),
                            )
                            .child(format!(
                                "{} {}",
                                item.steps.len(),
                                if item.steps.len() == 1 {
                                    "step"
                                } else {
                                    "steps"
                                }
                            ))
                            .when(!confirm, |row| {
                                row.child(button("Rename", false).on_click(cx.listener(
                                    move |p, _, w, cx| p.edit_name(i, NameEdit::Rename, w, cx),
                                )))
                                .child(button("Duplicate", false).on_click(cx.listener(
                                    move |p, _, w, cx| p.edit_name(i, NameEdit::Duplicate, w, cx),
                                )))
                                .child(div().child(item.shortcut.clone().unwrap_or_default()))
                                .child(
                                    button(
                                        if item.shortcut.is_some() {
                                            "Change shortcut"
                                        } else {
                                            "Set shortcut"
                                        },
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        move |p, _, _, cx| {
                                            if !p.library.busy
                                                && let Some(item) = p.library.items.get(i)
                                            {
                                                let name = item.name.clone();
                                                p.library.message = format!(
                                                    "{name} · Press a shortcut or Escape to cancel"
                                                );
                                                p.library.capture = Some(name);
                                                cx.notify();
                                            }
                                        },
                                    )),
                                )
                                .when(
                                    item.shortcut.is_some(),
                                    |row| {
                                        row.child(button("Clear shortcut", false).on_click(
                                            cx.listener(move |p, _, _, cx| {
                                                if let Some(item) = p.library.items.get(i) {
                                                    p.update_library(
                                                        LibraryAction::Shortcut {
                                                            name: item.name.clone(),
                                                            key: None,
                                                        },
                                                        cx,
                                                    );
                                                }
                                            }),
                                        ))
                                    },
                                )
                            })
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
        Some(self.tool_card("Run and Save Macros", 810., panel, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::{Library, MenuItem, RunSaved, Saved, i18n};

    #[test]
    fn only_a_change_to_the_ordered_macro_names_invalidates_menus() {
        let mut library = Library::default();
        assert!(!library.menu_changed(&[]));
        let entries = ["One", "Two"].map(|name| Saved {
            name: name.into(),
            steps: vec![],
            shortcut: None,
        });
        assert!(library.menu_changed(&entries));
        library.items = entries.to_vec();
        library.items[0].shortcut = Some("ctrl-9".into());
        assert!(!library.menu_changed(&entries));
        assert!(library.menu_changed(&entries[..1]));
        library.items.reverse();
        assert!(library.menu_changed(&entries));
        library.items.reverse();
        library.items[0].name = "New name".into();
        assert!(library.menu_changed(&entries));
    }

    #[test]
    fn new_window_is_ready_for_transfer_and_keeps_saved_macro_shortcuts() {
        let mut source = Library::default();
        assert!(source.additional().unwrap().items.is_empty());
        source.items.push(Saved {
            name: "Insert marker".into(),
            steps: vec![rspad::recovery::macros::Step::Type {
                typed: "marker".into(),
            }],
            shortcut: Some("ctrl-9".into()),
        });
        source.capture = Some("Insert marker".into());
        let target = source.additional().unwrap();
        assert_eq!(target.items, source.items);
        assert!(!target.busy);
        assert!(target.capture.is_none());
        assert!(target.shortcuts.is_none());
        source.busy = true;
        assert!(source.additional().is_none());
    }

    #[test]
    fn saved_menu_names_are_not_localized_or_tied_to_indexes() {
        let mut library = Library::default();
        let base = library.menu().items.len();
        for name in ["File", "Run"] {
            library.items.push(Saved {
                name: name.into(),
                steps: vec![],
                shortcut: None,
            });
        }
        let menu = i18n::menus(vec![library.menu()], true).remove(0);
        assert!(matches!(menu.items[base], MenuItem::Separator));
        for (item, expected) in menu.items[base + 1..].iter().zip(["File", "Run"]) {
            let MenuItem::Action { name, action, .. } = item else {
                panic!()
            };
            assert_eq!(name.as_ref(), expected);
            assert_eq!(
                action.as_any().downcast_ref::<RunSaved>(),
                Some(&RunSaved(expected.into()))
            );
        }
    }
}
