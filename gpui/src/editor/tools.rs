mod checksum;
mod run;

use super::*;
use checksum::Algorithm;
use input::{Input, InputState, Textarea, TextareaState};
use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

pub(super) type Commands = BTreeMap<String, String>;
actions!(rspad, [RunCommand]);

#[derive(Action, Clone, Copy, Debug, PartialEq)]
#[action(namespace=rspad,no_json)]
pub(super) enum Generate {
    Text(Algorithm),
    Files(Algorithm),
    Selection(Algorithm),
}

#[derive(Action, Clone, Debug, PartialEq)]
#[action(namespace=rspad,no_json)]
pub(super) struct SavedCommand(pub String);

pub(super) fn menu() -> Menu {
    Menu::new("Tools").items(Algorithm::ALL.map(|algo| {
        MenuItem::submenu(Menu::new(algo.label()).items([
            MenuItem::action("Generate…", Generate::Text(algo)),
            MenuItem::action("Generate from files…", Generate::Files(algo)),
            MenuItem::action(
                "Generate from selection into clipboard",
                Generate::Selection(algo),
            ),
        ]))
    }))
}

pub(super) fn run_menu(commands: &Commands) -> Menu {
    let mut items = vec![MenuItem::action("Run…", RunCommand)];
    if !commands.is_empty() {
        items.push(MenuItem::separator());
        items.extend(
            commands
                .keys()
                .map(|name| MenuItem::action(name.clone(), SavedCommand(name.clone()))),
        );
    }
    Menu::new("Run").items(items)
}

pub(super) enum Tool {
    Hash {
        algorithm: Algorithm,
        input: Option<Entity<TextareaState>>,
        result: Entity<TextareaState>,
        per_line: bool,
        pending: Option<Cancel>,
        _change: Option<Subscription>,
        message: String,
    },
    Run {
        command: Entity<InputState>,
        name: Entity<InputState>,
        original: Option<(String, String)>,
        _enter: Subscription,
        message: String,
    },
}

pub(super) struct Cancel(Arc<AtomicBool>);
impl Drop for Cancel {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed)
    }
}

impl Pad {
    fn prepare_tool(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.panes.comparing() {
            self.exit_review(w, cx);
        }
        self.stop_recording();
        self.close_search(cx);
        self.library.close();
        self.dismiss_tools();
        cx.notify();
    }

    pub(super) fn generate(&mut self, action: &Generate, w: &mut Window, cx: &mut Context<Self>) {
        let tr = i18n::labels(self.settings.prefs.turkish);
        match *action {
            Generate::Selection(algo) => {
                let Some(tab) = self.tabs.get(self.active) else {
                    return;
                };
                let editor = tab.editor.read(cx);
                let mut ranges = editor
                    .selections()
                    .into_iter()
                    .map(|(r, _)| r)
                    .filter(|r| !r.is_empty())
                    .collect::<Vec<_>>();
                if ranges.is_empty() || !editor.is_copyable() {
                    self.status = tr("Select some text first.").into();
                    cx.notify();
                    return;
                }
                ranges.sort_by_key(|r| r.start);
                let rope = editor.text().clone();
                let job = cx.background_spawn(async move {
                    let mut text = String::new();
                    for (i, range) in ranges.into_iter().enumerate() {
                        if i > 0 {
                            text.push('\n')
                        }
                        for part in rope.slice(range).chunks() {
                            text.push_str(part)
                        }
                    }
                    algo.text(&text, false)
                });
                cx.spawn(async move |view, cx| {
                    if let Ok(sum) = job.await {
                        let _ = view.update(cx, |p, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(sum));
                            p.status = format!("{} · {}", algo.label(), tr("Copied to clipboard"));
                            cx.notify();
                        });
                    }
                })
                .detach();
            }
            Generate::Text(algo) => {
                self.prepare_tool(w, cx);
                let input = cx.new(|cx| TextareaState::new(w, cx).rows(5));
                input.focus_handle(cx).focus(w, cx);
                let change = cx.subscribe_in(&input, w, |pad, _, event: &InputEvent, w, cx| {
                    if matches!(event, InputEvent::Change) {
                        pad.calculate_text(w, cx)
                    }
                });
                self.tool = Some(Tool::Hash {
                    algorithm: algo,
                    input: Some(input),
                    result: cx.new(|cx| TextareaState::new(w, cx).rows(4)),
                    per_line: false,
                    pending: None,
                    _change: Some(change),
                    message: String::new(),
                });
                self.calculate_text(w, cx);
            }
            Generate::Files(algo) => {
                let prompt = cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: true,
                    prompt: None,
                });
                cx.spawn_in(w, async move |view, cx| {
                    if let Ok(Ok(Some(paths))) = prompt.await
                        && !paths.is_empty()
                    {
                        let _ = view.update_in(cx, |p, w, cx| p.hash_files(algo, paths, w, cx));
                    }
                })
                .detach();
            }
        }
    }

    fn calculate_text(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Tool::Hash {
            algorithm,
            input: Some(input),
            result,
            per_line,
            message,
            ..
        }) = &mut self.tool
        else {
            return;
        };
        let text = input.read(cx).value();
        let value = if text.len() > 4 * 1024 * 1024 {
            Err("Paste up to 4 MiB or use a file.")
        } else {
            algorithm.text(&text, *per_line)
        };
        *message = value
            .as_ref()
            .err()
            .map(|e| i18n::labels(self.settings.prefs.turkish)(e).to_owned())
            .unwrap_or_default();
        result.update(cx, |s, cx| s.set_value(value.unwrap_or_default(), w, cx));
        cx.notify();
    }

    fn hash_files(
        &mut self,
        algorithm: Algorithm,
        paths: Vec<PathBuf>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tr = i18n::labels(self.settings.prefs.turkish);
        if paths.len() > 512 {
            self.status = tr("Choose at most 512 files.").into();
            cx.notify();
            return;
        }
        self.prepare_tool(w, cx);
        self.dialog_focus.focus(w, cx);
        let token = Arc::new(AtomicBool::new(false));
        self.tool = Some(Tool::Hash {
            algorithm,
            input: None,
            result: cx.new(|cx| TextareaState::new(w, cx).rows(8)),
            per_line: false,
            pending: Some(Cancel(token.clone())),
            _change: None,
            message: format!("{} · {}", tr("Reading files…"), paths.len()),
        });
        let worker = token.clone();
        let job = cx.background_spawn(async move {
            let mut rows = Vec::new();
            for path in paths {
                if worker.load(Ordering::Relaxed) {
                    break;
                }
                let name = path
                    .to_string_lossy()
                    .replace('\\', "\\\\")
                    .replace('\n', "\\n")
                    .replace('\r', "\\r");
                rows.push(match algorithm.file(&path, &worker) {
                    Ok(sum) => format!("{sum}  {name}"),
                    Err(e) => format!("{} · {name} · {e}", tr("Error")),
                });
            }
            rows.join("\n")
        });
        cx.spawn_in(w, async move |view, cx| {
            let text = job.await;
            let _ = view.update_in(cx, |p, w, cx| {
                if let Some(Tool::Hash {
                    result,
                    pending,
                    message,
                    ..
                }) = &mut p.tool
                    && pending.as_ref().is_some_and(|c| Arc::ptr_eq(&c.0, &token))
                {
                    *pending = None;
                    message.clear();
                    result.update(cx, |s, cx| s.set_value(text, w, cx));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn run_dialog(&mut self, key: Option<&str>, w: &mut Window, cx: &mut Context<Self>) {
        let (name, value) = match key {
            Some(name) => match self.commands.get(name) {
                Some(s) => (name.to_owned(), s.clone()),
                None => return,
            },
            None => (String::new(), String::new()),
        };
        let original = key.map(|key| (key.to_owned(), value.clone()));
        self.prepare_tool(w, cx);
        let command = cx.new(|cx| {
            InputState::new(w, cx)
                .placeholder("/usr/bin/open -R $(FULL_CURRENT_PATH)")
                .default_value(value)
        });
        command.focus_handle(cx).focus(w, cx);
        let enter = cx.subscribe_in(&command, w, |pad, _, event: &InputEvent, w, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                pad.launch_command(w, cx)
            }
        });
        self.tool = Some(Tool::Run {
            _enter: enter,
            command,
            name: cx.new(|cx| InputState::new(w, cx).default_value(name)),
            original,
            message: String::new(),
        });
    }

    fn command_error(&mut self, msg: &'static str, cx: &mut Context<Self>) {
        if let Some(Tool::Run { message, .. }) = &mut self.tool {
            *message = i18n::labels(self.settings.prefs.turkish)(msg).into();
            cx.notify();
        }
    }

    fn save_command(&mut self, remove: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Tool::Run {
            command,
            name,
            original,
            ..
        }) = &self.tool
        else {
            return;
        };
        let mut next = self.commands.clone();
        if let Some((key, value)) = original {
            if next.get(key) != Some(value) {
                return self.command_error("Command changed in another window. Reopen it.", cx);
            }
            next.remove(key);
        }
        if !remove {
            let name = name.read(cx).value().trim().to_owned();
            let text = command.read(cx).value().trim().to_owned();
            if name.is_empty()
                || name.chars().count() > 60
                || name.chars().any(char::is_control)
                || next.contains_key(&name)
            {
                return self.command_error("Choose a unique name of 1–60 characters.", cx);
            }
            if next.len() >= 32 {
                return self.command_error("Save up to 32 commands.", cx);
            }
            if let Err(e) = run::validate(&text) {
                return self.command_error(e, cx);
            }
            next.insert(name, text);
        }
        let Some(store) = &self.recovery.store else {
            return self.command_error("Settings unavailable.", cx);
        };
        if !matches!(store.commands(),Ok(saved) if saved==self.commands)
            || store.save_commands(&next).is_err()
        {
            return self.command_error("Could not save commands. Check your settings file.", cx);
        }
        self.commands = next;
        self.frame.dirty = true;
        for peer in self.peers(cx) {
            peer.update(cx, |p, cx| {
                p.commands = self.commands.clone();
                p.frame.dirty = true;
                cx.notify();
            });
        }
        self.close_tools(w, cx);
    }

    fn launch_command(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Tool::Run { command, .. }) = &self.tool else {
            return;
        };
        let tab = self.tabs.get(self.active);
        let path = tab.and_then(|t| t.file.as_ref().map(Source::path));
        let pos = tab
            .map(|t| t.editor.read(cx).cursor_position())
            .unwrap_or_default();
        let mut process = match run::prepare(
            &command.read(cx).value(),
            path,
            pos.line + 1,
            pos.character + 1,
        ) {
            Ok(cmd) => cmd,
            Err(e) => return self.command_error(e, cx),
        };
        let tr = i18n::labels(self.settings.prefs.turkish);
        let (tx, rx) = async_channel::bounded(1);
        // Long-running programs must not occupy the editor's background worker pool.
        if std::thread::Builder::new()
            .name("nrr-run".into())
            .spawn(move || {
                let _ = tx.send_blocking(process.status());
            })
            .is_err()
        {
            return self.command_error("Could not start the program.", cx);
        }
        self.close_tools(w, cx);
        self.status = tr("Running command…").into();
        cx.spawn(async move |view, cx| {
            if let Ok(status) = rx.recv().await {
                let _ = view.update(cx, |p, cx| {
                    p.status = match status {
                        Ok(code) if code.success() => tr("Command completed.").into(),
                        Ok(code) => format!("{} · {code}", tr("Command failed.")),
                        Err(e) => format!("{} · {e}", tr("Could not start the program.")),
                    };
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn browse_program(&self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Tool::Run { command, .. }) = &self.tool else {
            return;
        };
        let field = command.clone();
        let dialog = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(w, async move |view, cx| {
            if let Ok(Ok(Some(paths))) = dialog.await
                && let Some(path) = paths.first()
                && let Some(path) = path.to_str()
                && let Ok(quoted) = shlex::try_quote(path)
            {
                let value = if path.ends_with(".app") {
                    format!("/usr/bin/open -a {quoted}")
                } else {
                    quoted.into_owned()
                };
                let _ = view.update_in(cx, |p, w, cx| {
                    if matches!(&p.tool,Some(Tool::Run{command,..}) if command==&field) {
                        field.update(cx, |s, cx| s.set_value(value, w, cx));
                        field.focus_handle(cx).focus(w, cx);
                    }
                });
            }
        })
        .detach();
    }

    pub(super) fn tools_panel(
        &self,
        colors: chrome::Colors,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let tr = i18n::labels(self.settings.prefs.turkish);
        let chrome::Colors {
            soft,
            ink,
            line,
            muted,
            ..
        } = colors;
        let button = |key: &'static str, primary: bool| {
            div()
                .id(key)
                .role(Role::Button)
                .aria_label(tr(key))
                .cursor_pointer()
                .px_3()
                .py_1()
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
                .child(tr(key))
        };
        let row = || div().flex().flex_wrap().gap_2().items_center();
        let body = div().flex().flex_col().p_3().gap_2();
        let close =
            button("Close", false).on_click(cx.listener(|p, _, w, cx| p.close_tools(w, cx)));
        let (title, body) =
            match self.tool.as_ref()? {
                Tool::Hash {
                    algorithm,
                    input,
                    result,
                    per_line,
                    message,
                    pending,
                    ..
                } => {
                    let mut form = body;
                    if let Some(input) = input {
                        form = form
                            .child(tr("Text (UTF-8)"))
                            .child(
                                Textarea::new(input)
                                    .aria_label(tr("Text (UTF-8)"))
                                    .h(px(124.)),
                            )
                            .child(row().child(
                                button("Each line separately", *per_line).on_click(cx.listener(
                                    |p, _, w, cx| {
                                        if let Some(Tool::Hash { per_line, .. }) = &mut p.tool {
                                            *per_line = !*per_line;
                                        }
                                        p.calculate_text(w, cx);
                                    },
                                )),
                            ));
                    }
                    let output = result.clone();
                    let body = form
                        .child(tr("Result"))
                        .child(
                            Textarea::new(result)
                                .aria_label(tr("Result"))
                                .h(px(if input.is_some() { 98. } else { 210. }))
                                .readonly(true),
                        )
                        .child(
                            row()
                                .child(div().flex_1().text_color(rgb(muted)).child(message.clone()))
                                .when(pending.is_none() && result.read(cx).text().len() > 0, |r| {
                                    r.child(button("Copy to clipboard", true).on_click(
                                        cx.listener(move |p, _, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                output.read(cx).value().to_string(),
                                            ));
                                            if let Some(Tool::Hash { message, .. }) = &mut p.tool {
                                                *message = tr("Copied to clipboard").into();
                                            }
                                            cx.notify();
                                        }),
                                    ))
                                })
                                .child(close),
                        );
                    (algorithm.label(), body)
                }
                Tool::Run {
                    command,
                    name,
                    original,
                    message,
                    ..
                } => {
                    let body =
                        body.child(tr("The program to run"))
                            .child(
                                row()
                                    .child(div().min_w_0().flex_1().child(
                                        Input::new(command).aria_label(tr("The program to run")),
                                    ))
                                    .child(button("Browse…", false).on_click(
                                        cx.listener(|p, _, w, cx| p.browse_program(w, cx)),
                                    )),
                            )
                            .child(div().text_color(rgb(muted)).child(tr(
                                "Use an absolute program path. Quote paths with spaces.",
                            )))
                            .child(div().text_color(rgb(muted)).child(
                                "$(FULL_CURRENT_PATH)   $(CURRENT_DIRECTORY)   $(FILE_NAME)",
                            ))
                            .child(div().text_color(rgb(muted)).child(
                                "$(NAME_PART)   $(EXT_PART)   $(CURRENT_LINE)   $(CURRENT_COLUMN)",
                            ))
                            .child(
                                row().child(tr("Name")).child(
                                    div()
                                        .flex_1()
                                        .child(Input::new(name).aria_label(tr("Name"))),
                                ),
                            )
                            .when(!message.is_empty(), |d| d.child(message.clone()))
                            .child(
                                row()
                                    .when(original.is_some(), |r| {
                                        r.child(button("Remove", false).on_click(
                                            cx.listener(|p, _, w, cx| p.save_command(true, w, cx)),
                                        ))
                                    })
                                    .child(div().flex_1())
                                    .child(button("Run", true).on_click(
                                        cx.listener(|p, _, w, cx| p.launch_command(w, cx)),
                                    ))
                                    .child(button("Save", false).on_click(
                                        cx.listener(|p, _, w, cx| p.save_command(false, w, cx)),
                                    ))
                                    .child(
                                        button("Cancel", false).on_click(
                                            cx.listener(|p, _, w, cx| p.close_tools(w, cx)),
                                        ),
                                    ),
                            );
                    ("Run", body)
                }
            };
        Some(self.tool_card(title, 600., body, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::{Algorithm, Commands, Generate, MenuItem, SavedCommand, i18n, menu, run_menu};
    #[test]
    fn tools_menu_and_saved_names_survive_translation() {
        let saved = Commands::from([(
            "File".to_string(),
            "/usr/bin/open -R $(FULL_CURRENT_PATH)".to_string(),
        )]);
        let menus = i18n::menus(vec![menu(), run_menu(&saved)], true);
        assert_eq!(menus[0].name.as_ref(), "Araçlar");
        assert_eq!(menus[0].items.len(), 4);
        for (item, algorithm) in menus[0].items.iter().zip(Algorithm::ALL) {
            let MenuItem::Submenu(sub) = item else {
                panic!()
            };
            assert_eq!(sub.name.as_ref(), algorithm.label());
            assert_eq!(sub.items.len(), 3);
            for (choice, expected) in sub.items.iter().zip([
                Generate::Text(algorithm),
                Generate::Files(algorithm),
                Generate::Selection(algorithm),
            ]) {
                let MenuItem::Action { action, .. } = choice else {
                    panic!()
                };
                assert_eq!(action.as_any().downcast_ref::<Generate>(), Some(&expected));
            }
        }
        assert_eq!(menus[1].name.as_ref(), "Çalıştır");
        assert!(
            matches!(&menus[1].items[2],MenuItem::Action{name,action,..} if name.as_ref()=="File" && action.as_any().is::<SavedCommand>())
        );
    }
}
