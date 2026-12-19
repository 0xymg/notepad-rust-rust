use super::*;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Mapper {
    macros: bool,
    extra: BTreeMap<String, String>,
    defaults: Vec<KeyBinding>,
    listener: Option<Subscription>,
    message: String,
}

fn commands() -> Vec<(SharedString, Box<dyn Action>)> {
    let mut seen = std::collections::HashSet::new();
    document_menus(
        languages::AUTO,
        &[],
        0,
        &[],
        ViewChecks::default(),
        &Default::default(),
    )
    .into_iter()
    .flat_map(|m| m.items)
    .chain(bookmarks::menu().items)
    .chain(edit_extras::insert_menu().items)
    .chain(edit_extras::paths_menu().items)
    .chain(edit_extras::special_menu().items)
    .chain(edit_extras::lock_menu(false).items)
    .chain([
        MenuItem::action("Open as Windows-1252…", OpenWestern),
        MenuItem::action("Open as Windows-1254…", OpenTurkish),
        MenuItem::action("Convert to Windows-1252", Encode4),
        MenuItem::action("Convert to Windows-1254", Encode5),
        MenuItem::action("Project Panel 1", ProjectOne),
        MenuItem::action("Project Panel 2", ProjectTwo),
        MenuItem::action("Project Panel 3", ProjectThree),
    ])
    .filter_map(|item| {
        if let MenuItem::Action { name, action, .. } = item
            && !action.as_any().is::<syntax::SetLanguage>()
            && seen.insert(action.name())
        {
            Some((name, action))
        } else {
            None
        }
    })
    .collect()
}

impl Mapper {
    pub fn additional(&self) -> Self {
        Self {
            extra: self.extra.clone(),
            defaults: self.defaults.clone(),
            ..Self::default()
        }
    }
    pub fn cancel(&mut self) {
        self.listener = None;
        self.message.clear();
    }

    pub fn restore(&mut self, saved: std::io::Result<BTreeMap<String, String>>, cx: &mut App) {
        self.defaults = cx.key_bindings().borrow().bindings().cloned().collect();
        let Ok(saved) = saved else {
            self.message = "Could not read custom shortcuts".into();
            return;
        };
        if saved.is_empty() {
            return;
        }
        let actions = commands();
        for (name, key) in saved {
            if let Some((_, action)) = actions.iter().find(|(_, a)| a.name() == name)
                && let Ok(stroke) = Keystroke::parse_with_os(&key, cx.platform_info().os)
                && Self::allowed(&stroke, cx)
                && let Ok(binding) =
                    KeyBinding::load(&key, action.boxed_clone(), None, false, None, cx)
            {
                self.extra.insert(name, key);
                cx.bind_keys([binding]);
            }
        }
    }

    fn allowed(stroke: &Keystroke, cx: &App) -> bool {
        (stroke.modifiers.platform || stroke.modifiers.control)
            && cx
                .key_bindings()
                .borrow()
                .all_bindings_for_input(std::slice::from_ref(stroke))
                .is_empty()
    }

    fn rebuild(&self, cx: &mut App) {
        let mut bindings = self.defaults.clone();
        for (_, action) in commands() {
            if let Some(key) = self.extra.get(action.name())
                && let Ok(binding) = KeyBinding::load(key, action, None, false, None, cx)
            {
                bindings.push(binding);
            }
        }
        cx.clear_key_bindings();
        cx.bind_keys(bindings);
    }
}

impl Pad {
    fn assign_key(&mut self, command: &str, key: Option<String>, cx: &mut Context<Self>) {
        let Some(store) = &self.recovery.store else {
            return;
        };
        let mut extra = self.shortcuts.extra.clone();
        if let Some(key) = key {
            extra.insert(command.into(), key);
        } else {
            extra.remove(command);
        }
        self.shortcuts.cancel();
        if let Err(e) = store.save_shortcuts(&extra) {
            self.shortcuts.message = format!("Could not save shortcut · {e}");
        } else {
            self.shortcuts.extra = extra;
            self.shortcuts.rebuild(cx);
            for peer in self.peers(cx) {
                peer.update(cx, |p, cx| {
                    p.shortcuts.extra = self.shortcuts.extra.clone();
                    p.frame.dirty = true;
                    cx.notify();
                });
            }
            self.frame.dirty = true;
        }
        cx.notify();
    }

    fn capture_shortcut(
        &mut self,
        command: &'static str,
        label: SharedString,
        cx: &mut Context<Self>,
    ) {
        if self.recovery.store.is_none() {
            self.shortcuts.message = "Settings store unavailable".into();
            cx.notify();
            return;
        }
        let pad = cx.weak_entity();
        self.shortcuts.message = format!("{label} · Press a shortcut or Escape to cancel");
        self.shortcuts.listener = Some(cx.intercept_keystrokes(move |ev, _, cx| {
            cx.stop_propagation();
            let stroke = &ev.keystroke;
            let _ = pad.update(cx, |p, cx| {
                if stroke.key == "escape" {
                    p.shortcuts.cancel();
                } else if !Mapper::allowed(stroke, cx) || p.macro_shortcut_in_use(stroke, cx) {
                    p.shortcuts.message =
                        "Use an unused Command or Control combination, or Escape".into();
                } else {
                    p.assign_key(command, Some(stroke.unparse(cx.platform_info().os)), cx);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn shortcut_panel(
        &self,
        colors: chrome::Colors,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let msg = if self.shortcuts.message.is_empty() {
            "Click a command to add a shortcut. Built-in shortcuts stay available."
        } else {
            &self.shortcuts.message
        };
        let bindings = cx.key_bindings();
        let keys = bindings.borrow();
        let tr = i18n::labels(self.settings.prefs.turkish);
        let macro_tab = self.shortcuts.macros;
        let tabs = div()
            .flex()
            .gap_1()
            .id("shortcut-tabs")
            .role(Role::TabList)
            .children(
                [("Main menu", false), ("Macros", true)].map(|(name, macros)| {
                    div()
                        .id(name)
                        .role(Role::Tab)
                        .aria_label(name)
                        .aria_selected(macros == macro_tab)
                        .rounded_t_md()
                        .px_3()
                        .py_2()
                        .cursor_pointer()
                        .when(macros == macro_tab, |s| {
                            s.bg(rgb(colors.soft)).font_weight(FontWeight::MEDIUM)
                        })
                        .hover(move |s| s.bg(rgb(colors.soft)))
                        .child(tr(name))
                        .on_click(cx.listener(move |p, _, _, cx| {
                            p.shortcuts.cancel();
                            p.shortcuts.macros = macros;
                            cx.notify();
                        }))
                }),
            );
        let entries = commands().into_iter().filter(move |(_, a)| {
            let action = a.as_any();
            macro_tab
                == (action.is::<RecordMacro>()
                    || action.is::<PlayMacro>()
                    || action.is::<RepeatMacro>()
                    || action.is::<SavedMacros>()
                    || action.is::<ClearMacro>())
        });
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(tabs)
            .child(
                div()
                    .flex()
                    .justify_between()
                    .px_2()
                    .py_1()
                    .bg(rgb(colors.soft))
                    .child(tr("Name"))
                    .child(tr("Shortcut")),
            )
            .child(
                div()
                    .id("shortcut-commands")
                    .h(px(255.))
                    .overflow_y_scroll()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .children(entries.map(|(label, action)| {
                                let label = i18n::display(label, self.settings.prefs.turkish);
                                let command = action.name();
                                let custom = self.shortcuts.extra.contains_key(command);
                                let shortcut = keys
                                    .bindings_for_action(action.as_ref())
                                    .next_back()
                                    .and_then(|b| b.keystrokes().first())
                                    .map(|s| s.unparse(cx.platform_info().os))
                                    .unwrap_or_else(|| "—".into());
                                div()
                                    .flex()
                                    .items_center()
                                    .child(
                                        div()
                                            .id(command)
                                            .role(Role::Button)
                                            .aria_label(label.clone())
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .px_2()
                                            .py_1()
                                            .cursor_pointer()
                                            .rounded_md()
                                            .hover(move |s| s.bg(rgb(colors.soft)))
                                            .child(div().flex_1().truncate().child(label.clone()))
                                            .child(
                                                div().text_color(rgb(colors.muted)).child(shortcut),
                                            )
                                            .on_click(cx.listener(move |p, _, _, cx| {
                                                p.capture_shortcut(command, label.clone(), cx)
                                            })),
                                    )
                                    .when(custom, |s| {
                                        s.child(
                                            div()
                                                .id(SharedString::from(format!("reset-{command}")))
                                                .cursor_pointer()
                                                .px_2()
                                                .child("Reset")
                                                .on_click(cx.listener(move |p, _, _, cx| {
                                                    p.assign_key(command, None, cx)
                                                })),
                                        )
                                    })
                            })),
                    ),
            )
            .child(
                div()
                    .py_1()
                    .text_color(rgb(colors.muted))
                    .child(msg.to_owned()),
            )
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn window_commands_are_mappable_and_new_window_works_on_welcome() {
        let actions = super::commands();
        for name in [
            "New Window",
            "Move Tab to New Window",
            "Move Tab to Other Window…",
            "Clone to Other View",
        ] {
            assert_eq!(
                actions
                    .iter()
                    .filter(|(label, _)| label.as_ref() == name)
                    .count(),
                1,
                "{name}"
            );
        }
        let edit_large = |paged| {
            super::file_menu(true, paged).items.iter().any(|item| matches!(item,super::MenuItem::Action{action,..} if action.as_any().is::<super::EditLargeFile>()))
        };
        assert!(edit_large(true));
        assert!(!edit_large(false));
        assert!(super::file_menu(false, false).items.iter().any(|item| matches!(item,super::MenuItem::Action{action,..} if action.as_any().is::<super::NewWindow>())));
    }

    #[test]
    fn dock_and_search_commands_are_mappable() {
        let actions = super::commands();
        for name in [
            "Open as Windows-1252…",
            "Open as Windows-1254…",
            "Convert to UTF-8",
            "Convert to UTF-8 BOM",
            "Convert to UTF-16 LE",
            "Convert to UTF-16 BE",
            "Convert to Windows-1252",
            "Convert to Windows-1254",
            "Run…",
            "Run a Macro Multiple Times…",
            "Document List",
            "Project Panel 1",
            "Project Panel 2",
            "Project Panel 3",
            "Search Results Window",
            "Next Search Result",
            "Previous Search Result",
            "Find (Volatile) Next",
            "Find (Volatile) Previous",
            "Copy All File Paths",
            "Copy All Filenames",
            "Date Time (customized)",
            "Read-Only for All Documents",
            "Clear Read-Only for All Documents",
            "Paste HTML Content",
            "Paste RTF Content",
            "Copy Binary Content",
            "Paste Binary Content",
            "Cut Binary Content",
            "Copy Hex as Binary",
            "Begin/End Select",
            "Begin/End Select in Column Mode",
            "Redact Selection █ (Shift: ●)",
            "Summary…",
            "Hide Lines",
            "Show All Lines",
            "Always on Top",
            "Post-It Mode",
            "Automatic Text Direction",
            "Text Direction RTL",
            "Text Direction LTR",
            "Print Now",
            "Convert to CR (Classic Mac)",
            "About NotepadRR",
            "Debug Info…",
        ] {
            assert_eq!(
                actions
                    .iter()
                    .filter(|(label, _)| label.as_ref() == name)
                    .count(),
                1,
                "{name}"
            );
        }
    }

    #[test]
    fn bookmark_menu_actions_are_mappable_once() {
        let actions = super::commands();
        let mut count = 0;
        for item in super::bookmarks::menu().items {
            if let super::MenuItem::Action { action, .. } = item {
                assert_eq!(
                    actions
                        .iter()
                        .filter(|(_, other)| other.name() == action.name())
                        .count(),
                    1,
                    "{}",
                    action.name()
                );
                count += 1;
            }
        }
        assert_eq!(count, 10);
    }
}
