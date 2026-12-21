mod transfer;
mod xml;
use super::*;
use input::{Input, InputState};
use std::cell::OnceCell;
use std::collections::{BTreeMap, HashMap};
pub(super) use transfer::Transfer;

use rspad::recovery::preferences::Bindings;
#[derive(Action, Clone, Copy, PartialEq, Debug)]
#[action(namespace=rspad,no_json)]
pub(super) struct ActivateSlot(pub usize);

impl ActivateSlot {
    pub(super) fn index(self, len: usize) -> Option<usize> {
        self.0.checked_sub(1).filter(|&i| i < len)
    }
}
fn run_id(name: &str) -> String {
    format!("nrr.run.{name}")
}
fn rename_run(extra: &mut Overrides, old: &str, new: Option<&str>) {
    if let Some(key) = extra.remove(&run_id(old))
        && let Some(name) = new
    {
        extra.insert(run_id(name), key);
    }
}

type Overrides = BTreeMap<String, String>;

// Existing shortcuts-v1.json entries are additional keys. A leading ! replaces
// the defaults, and a bare ! disables the action's shortcuts entirely.
const REPLACE: char = '!';

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Group {
    #[default]
    Main,
    Language,
    Encoding,
    Macros,
}

#[derive(Default)]
pub(super) struct Mapper {
    group: Group,
    extra: Overrides,
    // Preserve the actual file for optimistic concurrency when startup skipped
    // a conflicting key or migrated an old command ID.
    original: Option<Overrides>,
    load_warning: Option<&'static str>,
    defaults: Vec<KeyBinding>,
    listener: Option<Subscription>,
    message: String,
    names: Vec<String>,
    catalog: OnceCell<Vec<Command>>,
    filter: Option<(Entity<InputState>, Subscription)>,
    scroll: UniformListScrollHandle,
}

struct Command {
    id: String,
    group: Group,
    path: Vec<SharedString>,
    label: SharedString,
    action: Box<dyn Action>,
}

impl Command {
    fn title(&self, turkish: bool) -> SharedString {
        let tr = |s: &SharedString| i18n::display(s.clone(), turkish);
        let mut parts = self.path.iter().map(tr).collect::<Vec<_>>();
        let label = if let Some(slot) = self.action.as_any().downcast_ref::<ActivateSlot>() {
            i18n::labels(turkish)("Activate Tab {}")
                .replace("{}", &slot.0.to_string())
                .into()
        } else if self.action.as_any().is::<syntax::SetLanguage>()
            || self.action.as_any().is::<tools::SavedCommand>()
        {
            self.label.clone()
        } else {
            tr(&self.label)
        };
        parts.push(label);
        parts
            .iter()
            .map(|s| s.as_ref())
            .collect::<Vec<&str>>()
            .join(" › ")
            .into()
    }
}

// Use the original English menu, never translated labels or the order of the
// commands. GPUI's Action::name alone identifies the type, not its arguments.
fn commands() -> Vec<Command> {
    fn collect(menu: Menu, path: &mut Vec<SharedString>, out: &mut Vec<Command>) {
        path.push(menu.name);
        for item in menu.items {
            match item {
                MenuItem::Submenu(sub) => collect(sub, path, out),
                MenuItem::Action { name, action, .. } => {
                    let any = action.as_any();
                    let group = match path[0].as_ref() {
                        "Macro" => Group::Macros,
                        "Language" if any.is::<syntax::SetLanguage>() => Group::Language,
                        "Encoding" => Group::Encoding,
                        _ if path
                            .get(1)
                            .is_some_and(|p| p.as_ref() == "Open with Encoding") =>
                        {
                            Group::Encoding
                        }
                        _ => Group::Main,
                    };
                    let label = if any.is::<OpenWestern>() || any.is::<OpenTurkish>() {
                        format!("Open as {name}").into()
                    } else if any.is::<Encode4>() || any.is::<Encode5>() {
                        format!("Convert to {name}").into()
                    } else {
                        name
                    };
                    out.push(Command {
                        id: action.name().into(),
                        group,
                        path: path.clone(),
                        label,
                        action,
                    });
                }
                _ => {}
            }
        }
        path.pop();
    }
    let mut entries = Vec::new();
    for menu in document_menus(
        languages::AUTO,
        &[],
        0,
        &[],
        ViewChecks::default(),
        &Default::default(),
        &Default::default(),
    ) {
        collect(menu, &mut Vec::new(), &mut entries);
    }
    collect(
        Menu::new("File").items([
            MenuItem::action("Edit Large File", EditLargeFile),
            MenuItem::action("Quit NotepadRR", Quit),
        ]),
        &mut Vec::new(),
        &mut entries,
    );

    collect(
        Menu::new("Window").items([
            MenuItem::action("Next Tab", NextTab),
            MenuItem::action("Previous Tab", PreviousTab),
        ]),
        &mut Vec::new(),
        &mut entries,
    );
    let mut by_type: HashMap<_, Vec<usize>> = HashMap::new();
    let mut unique: Vec<Command> = Vec::new();
    for entry in entries {
        let indices = by_type.entry(entry.action.name()).or_default();
        if indices
            .iter()
            .any(|&i| unique[i].action.partial_eq(entry.action.as_ref()))
        {
            continue;
        }
        indices.push(unique.len());
        unique.push(entry);
    }
    for indices in by_type.values().filter(|v| v.len() > 1) {
        for &i in indices {
            let item = &mut unique[i];
            item.id = format!("{}|{}", item.action.name(), item.title(false));
        }
    }
    for slot in 1..=9 {
        unique.push(Command {
            id: format!("nrr.slot.{slot}"),
            group: Group::Main,
            path: vec!["Window".into()],
            label: format!("Activate Tab {slot}").into(),
            action: Box::new(ActivateSlot(slot)),
        });
    }
    unique
}

fn migrate(saved: Overrides, commands: &[Command]) -> Overrides {
    let mut result = Overrides::new();
    for (name, value) in saved {
        if let Some(item) = commands.iter().find(|c| c.id == name) {
            result.insert(item.id.clone(), value);
        } else if let Some(item) = commands.iter().find(|c| {
            // The old, shallow menu walker encountered Proper Case before any
            // other Edit command. Keep those bindings on the original action.
            c.action.name() == name
                && c.action
                    .as_any()
                    .downcast_ref::<transform::Edit>()
                    .is_none_or(|a| a.0 == transform::Op::Proper(true))
        }) {
            result.entry(item.id.clone()).or_insert(value);
        }
    }
    result
}

fn retained_defaults(
    defaults: &[KeyBinding],
    entries: &[Command],
    overrides: &Overrides,
) -> Vec<KeyBinding> {
    let removed: Vec<_> = entries
        .iter()
        .filter(|item| {
            overrides
                .get(&item.id)
                .is_some_and(|v| v.starts_with(REPLACE))
        })
        .map(|item| item.action.as_ref())
        .collect();
    defaults
        .iter()
        .filter(|b| !removed.iter().any(|a| b.action().partial_eq(*a)))
        .cloned()
        .collect()
}

fn allowed(stroke: &Keystroke) -> bool {
    stroke.modifiers.platform
        || stroke.modifiers.control
        || stroke
            .key
            .strip_prefix('f')
            .and_then(|n| n.parse::<u8>().ok())
            .is_some_and(|n| (1..=24).contains(&n))
}

fn conflicts(bindings: &[KeyBinding], stroke: &Keystroke) -> bool {
    // A one-key binding also collides with the start of a longer chord.
    bindings
        .iter()
        .any(|b| b.match_keystrokes(std::slice::from_ref(stroke)).is_some())
}

impl Mapper {
    pub fn additional(&self) -> Self {
        Self {
            names: self.names.clone(),
            extra: self.extra.clone(),
            original: self.original.clone(),
            load_warning: self.load_warning,
            defaults: self.defaults.clone(),
            ..Self::default()
        }
    }
    pub fn cancel(&mut self) {
        self.listener = None;
        self.message.clear();
    }

    fn entries(&self) -> &[Command] {
        self.catalog.get_or_init(|| {
            let mut result = commands();
            result.extend(self.names.iter().map(|name| Command {
                id: run_id(name),
                group: Group::Main,
                path: vec!["Run".into()],
                label: name.clone().into(),
                action: Box::new(tools::SavedCommand(name.clone())),
            }));
            result
        })
    }

    pub(super) fn set_commands(&mut self, values: &tools::Commands) {
        self.names = values.keys().cloned().collect();
        self.catalog.take();
    }

    pub fn restore(&mut self, saved: std::io::Result<Overrides>, cx: &mut App) {
        self.defaults = cx.key_bindings().borrow().bindings().cloned().collect();
        let Ok(saved) = saved else {
            self.load_warning = Some("Could not read custom shortcuts");
            return;
        };
        if saved.is_empty() {
            return;
        }
        let mut overrides = migrate(saved.clone(), self.entries());
        // Remove invalid overrides before installing anything. Recompute the
        // defaults after each rejection so a corrupt replacement cannot
        // silently disable its original key.
        loop {
            match self.plan(&overrides, cx) {
                Ok(bindings) => {
                    self.original = (overrides != saved).then_some(saved);
                    self.extra = overrides;
                    cx.clear_key_bindings();
                    cx.bind_keys(bindings);
                    return;
                }
                Err(id) => {
                    overrides.remove(&id);
                    self.load_warning = Some("Skipped invalid or conflicting shortcuts");
                }
            }
        }
    }

    fn named_edit(&self, old: Option<&str>, new: Option<&str>) -> Option<Overrides> {
        let mut raw = self.original.clone()?;
        if let Some(old) = old {
            rename_run(&mut raw, old, new);
        }
        Some(raw)
    }

    fn set_saved(&mut self, active: Overrides, raw: Option<Overrides>) {
        self.original = raw.filter(|saved| *saved != active);
        self.extra = active;
        if self.original.is_none() {
            self.load_warning = None;
        }
    }

    fn plan(&self, overrides: &Overrides, cx: &App) -> Result<Vec<KeyBinding>, String> {
        let entries = self.entries();
        let mut result = retained_defaults(&self.defaults, entries, overrides);
        for (id, value) in overrides {
            let key = value.strip_prefix(REPLACE).unwrap_or(value);
            if value == "!" {
                continue;
            }
            let Some(entry) = entries.iter().find(|e| e.id == *id) else {
                return Err(id.clone());
            };
            let Ok(stroke) = Keystroke::parse_with_os(key, cx.platform_info().os) else {
                return Err(id.clone());
            };
            if !allowed(&stroke)
                || key.chars().any(char::is_whitespace)
                || conflicts(&result, &stroke)
            {
                return Err(id.clone());
            }
            // Respect the original input scope (e.g. editor-only commands).
            let mut predicates = Vec::new();
            for binding in self
                .defaults
                .iter()
                .filter(|b| b.action().partial_eq(entry.action.as_ref()))
            {
                let predicate = binding.predicate();
                if !predicates.contains(&predicate) {
                    predicates.push(predicate);
                }
            }
            if predicates.is_empty() {
                predicates.push(None);
            }
            for predicate in predicates {
                let binding =
                    KeyBinding::load(key, entry.action.boxed_clone(), predicate, false, None, cx)
                        .map_err(|_| id.clone())?;
                result.push(binding);
            }
        }
        Ok(result)
    }
}

impl Pad {
    fn binding_snapshot(&self) -> Bindings {
        Bindings {
            commands: self.commands.clone(),
            shortcuts: self.shortcuts.extra.clone(),
            macros: self.library.items.clone(),
        }
    }

    fn install_snapshot(
        &mut self,
        next: &Bindings,
        raw: Option<Overrides>,
        cx: &mut Context<Self>,
    ) {
        self.commands = next.commands.clone();
        self.shortcuts.cancel();
        self.shortcuts.set_commands(&self.commands);
        self.shortcuts.set_saved(next.shortcuts.clone(), raw);
        if self.library.items != next.macros {
            self.library.close();
            self.library.items = next.macros.clone();
        }
        self.frame.dirty = true;
        cx.notify();
    }

    fn commit_bindings(
        &mut self,
        before: &Bindings,
        next: &Bindings,
        raw: Option<Overrides>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.library.busy || &self.binding_snapshot() != before {
            return Err("Settings changed. Review again.".into());
        }
        let bindings = self.check_plan(next, cx)?;
        let store = self.recovery.store.as_ref().ok_or("Settings unavailable")?;
        if let Some(original) = &self.shortcuts.original {
            let mut disk_before = before.clone();
            disk_before.shortcuts.clone_from(original);
            let mut disk_next = next.clone();
            if let Some(saved) = &raw {
                disk_next.shortcuts.clone_from(saved);
            }
            store.apply_bindings(&disk_before, &disk_next)
        } else {
            store.apply_bindings(before, next)
        }
        .map_err(|e| e.to_string())?;
        cx.clear_key_bindings();
        cx.bind_keys(bindings);
        self.install_snapshot(next, raw.clone(), cx);
        for peer in self.peers(cx) {
            peer.update(cx, |p, cx| p.install_snapshot(next, raw.clone(), cx));
        }
        Ok(())
    }

    pub(super) fn save_named_commands(
        &mut self,
        commands: tools::Commands,
        old: Option<&str>,
        new: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let before = self.binding_snapshot();
        let mut next = before.clone();
        next.commands = commands;
        if let Some(old) = old {
            rename_run(&mut next.shortcuts, old, new);
        }
        self.commit_bindings(&before, &next, self.shortcuts.named_edit(old, new), cx)
    }

    pub(super) fn prepare_shortcut_filter(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let tr = i18n::labels(self.settings.prefs.turkish);
        let filter =
            cx.new(|cx| InputState::new(w, cx).placeholder(tr("Filter commands or shortcuts")));
        let change = cx.subscribe(&filter, |p, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                p.shortcuts.scroll.scroll_to_item(0, ScrollStrategy::Top);
                cx.notify();
            }
        });
        self.shortcuts.filter = Some((filter, change));
        self.shortcuts.scroll = UniformListScrollHandle::new();
    }

    fn assign_key(&mut self, command: &str, value: Option<String>, cx: &mut Context<Self>) {
        self.shortcuts.cancel();
        let tr = i18n::labels(self.settings.prefs.turkish);
        let Some(store) = &self.recovery.store else {
            self.shortcuts.message = tr("Settings store unavailable").into();
            cx.notify();
            return;
        };
        let mut overrides = self.shortcuts.extra.clone();
        if let Some(value) = value {
            overrides.insert(command.into(), value);
        } else {
            overrides.remove(command);
        }
        let Ok(bindings) = self.shortcuts.plan(&overrides, cx) else {
            self.shortcuts.message =
                tr("Shortcut conflict. Clear the other assignment first.").into();
            cx.notify();
            return;
        };
        // A reset can reintroduce a default that has since been assigned to a macro.
        if self
            .shortcuts
            .entries()
            .iter()
            .find(|e| e.id == command)
            .is_some_and(|item| {
                bindings.iter().any(|b| {
                    b.action().partial_eq(item.action.as_ref())
                        && b.keystrokes().len() == 1
                        && self.macro_shortcut_in_use(b.keystrokes()[0].inner(), cx)
                })
            })
        {
            self.shortcuts.message = tr("Shortcut already used by a macro").into();
        } else if let Err(e) = store.save_shortcuts(&overrides) {
            self.shortcuts.message = format!("{} · {e}", tr("Could not save shortcut"));
        } else {
            self.shortcuts.set_saved(overrides, None);
            cx.clear_key_bindings();
            cx.bind_keys(bindings);
            for peer in self.peers(cx) {
                peer.update(cx, |p, cx| {
                    p.shortcuts.set_saved(self.shortcuts.extra.clone(), None);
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
        command: String,
        label: SharedString,
        add: bool,
        cx: &mut Context<Self>,
    ) {
        let tr = i18n::labels(self.settings.prefs.turkish);
        if self.recovery.store.is_none() {
            self.shortcuts.message = tr("Settings store unavailable").into();
            cx.notify();
            return;
        }
        let pad = cx.weak_entity();
        let window = self.handle;
        self.shortcuts.message =
            format!("{label} · {}", tr("Press a shortcut or Escape to cancel"));
        self.shortcuts.listener = Some(cx.intercept_keystrokes(move |ev, w, cx| {
            if w.window_handle() != window {
                return;
            }
            cx.stop_propagation();
            let stroke = &ev.keystroke;
            let _ = pad.update(cx, |p, cx| {
                if stroke.key == "escape" {
                    p.shortcuts.cancel();
                } else if !allowed(stroke) {
                    p.shortcuts.message =
                        tr("Use Command, Control or F1–F24. Escape cancels.").into();
                } else if p.macro_shortcut_in_use(stroke, cx) {
                    p.shortcuts.message = tr("Shortcut already used by a macro").into();
                } else {
                    let key = stroke.unparse(cx.platform_info().os);
                    p.assign_key(
                        &command,
                        Some(if add { key } else { format!("{REPLACE}{key}") }),
                        cx,
                    );
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn shortcut_row(&self, index: usize, colors: chrome::Colors, cx: &Context<Self>) -> AnyElement {
        let tr = i18n::labels(self.settings.prefs.turkish);
        let item = &self.shortcuts.entries()[index];
        let title = item.title(self.settings.prefs.turkish);
        let custom = self.shortcuts.extra.contains_key(&item.id);
        let mut shortcuts = Vec::new();
        for binding in cx
            .key_bindings()
            .borrow()
            .bindings_for_action(item.action.as_ref())
        {
            let display = binding
                .keystrokes()
                .iter()
                .map(|s| s.display(cx.platform_info().os).to_string())
                .collect::<Vec<_>>()
                .join(" ");
            if !shortcuts.contains(&display) {
                shortcuts.push(display);
            }
        }
        let assigned = !shortcuts.is_empty();
        let shortcut = if assigned {
            shortcuts.join(" / ")
        } else {
            "—".into()
        };
        let button = |label: &'static str| {
            div()
                .id((label, index))
                .role(Role::Button)
                .aria_label(tr(label))
                .cursor_pointer()
                .rounded_sm()
                .px_2()
                .hover(move |d| d.bg(rgb(colors.line)))
                .child(tr(label))
        };
        let command = item.id.clone();
        let label = title.clone();
        div()
            .id(("shortcut-row", index))
            .flex()
            .h(px(26.))
            .items_center()
            .hover(move |d| d.bg(rgb(colors.soft)))
            .child(
                div()
                    .id(("change-shortcut", index))
                    .role(Role::Button)
                    .aria_label(title.clone())
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .h_full()
                    .cursor_pointer()
                    .child(div().flex_1().min_w_0().truncate().child(title.clone()))
                    .child(div().text_color(rgb(colors.muted)).child(shortcut))
                    .on_click(cx.listener(move |p, _, _, cx| {
                        p.capture_shortcut(command.clone(), label.clone(), false, cx)
                    })),
            )
            .child(
                div()
                    .w(px(171.))
                    .flex()
                    .justify_end()
                    .when(assigned && !custom, |row| {
                        let command = item.id.clone();
                        row.child(button("Add").on_click(cx.listener(move |p, _, _, cx| {
                            p.capture_shortcut(command.clone(), title.clone(), true, cx)
                        })))
                    })
                    .when(assigned, |row| {
                        let command = item.id.clone();
                        let has_default = self
                            .shortcuts
                            .defaults
                            .iter()
                            .any(|b| b.action().partial_eq(item.action.as_ref()));
                        row.child(button("Clear").on_click(cx.listener(move |p, _, _, cx| {
                            p.assign_key(&command, has_default.then(|| REPLACE.to_string()), cx)
                        })))
                    })
                    .when(custom, |row| {
                        let command = item.id.clone();
                        row.child(button("Reset").on_click(
                            cx.listener(move |p, _, _, cx| p.assign_key(&command, None, cx)),
                        ))
                    }),
            )
            .into_any_element()
    }

    pub(super) fn shortcut_panel(
        &self,
        colors: chrome::Colors,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let tr = i18n::labels(self.settings.prefs.turkish);
        let msg = if self.shortcuts.message.is_empty() {
            tr(self
                .shortcuts
                .load_warning
                .unwrap_or("Click a name to set or replace its shortcuts. Add keeps the defaults."))
        } else {
            &self.shortcuts.message
        };
        let active = self.shortcuts.group;
        let tabs = div()
            .flex()
            .gap_1()
            .flex_wrap()
            .id("shortcut-tabs")
            .role(Role::TabList)
            .children(
                [
                    ("Main menu", Group::Main),
                    ("Language", Group::Language),
                    ("Encoding", Group::Encoding),
                    ("Macros", Group::Macros),
                ]
                .map(|(name, group)| {
                    div()
                        .id(name)
                        .role(Role::Tab)
                        .aria_label(tr(name))
                        .aria_selected(group == active)
                        .rounded_t_md()
                        .px_3()
                        .py_2()
                        .cursor_pointer()
                        .when(group == active, |s| {
                            s.bg(rgb(colors.soft)).font_weight(FontWeight::MEDIUM)
                        })
                        .hover(move |s| s.bg(rgb(colors.soft)))
                        .child(tr(name))
                        .on_click(cx.listener(move |p, _, _, cx| {
                            p.shortcuts.cancel();
                            p.shortcuts.group = group;
                            p.shortcuts.scroll.scroll_to_item(0, ScrollStrategy::Top);
                            cx.notify();
                        }))
                }),
            );
        let filter = self.shortcuts.filter.as_ref().map(|(input, _)| input);
        let query = filter
            .map(|input| input.read(cx).value().trim().to_lowercase())
            .unwrap_or_default();
        let bindings = cx.key_bindings();
        let keys = bindings.borrow();
        let os = cx.platform_info().os;
        let rows: Vec<_> = self
            .shortcuts
            .entries()
            .iter()
            .enumerate()
            .filter(|(_, item)| item.group == active)
            .filter(|(_, item)| {
                query.is_empty()
                    || item
                        .title(self.settings.prefs.turkish)
                        .to_lowercase()
                        .contains(&query)
                    || keys
                        .bindings_for_action(item.action.as_ref())
                        .any(|binding| {
                            binding.keystrokes().iter().any(|key| {
                                key.unparse(os).to_lowercase().contains(&query)
                                    || key.display(os).to_string().to_lowercase().contains(&query)
                            })
                        })
            })
            .map(|(i, _)| i)
            .collect();
        let list = uniform_list(
            ("shortcut-commands", active as usize),
            rows.len(),
            cx.processor(move |p, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|i| p.shortcut_row(rows[i], colors, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.shortcuts.scroll)
        .h(px(238.))
        .w_full();
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(tabs)
            .when_some(filter, |s, field| {
                s.child(Input::new(field).aria_label(tr("Filter commands or shortcuts")))
            })
            .child(
                div()
                    .flex()
                    .justify_between()
                    .px_2()
                    .py_1()
                    .bg(rgb(colors.soft))
                    .child(tr("Name"))
                    .child(div().mr(px(171.)).child(tr("Shortcut"))),
            )
            .child(list)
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
    use super::{
        Group, KeyBinding, Keystroke, Overrides, Save, SaveAs, ZoomIn, allowed, commands,
        conflicts, migrate, retained_defaults, transform,
    };
    use std::collections::BTreeSet;

    #[test]
    fn nested_and_parameterized_menu_entries_have_distinct_identifiers() {
        let catalog = commands();
        let mut ids = BTreeSet::new();
        for entry in &catalog {
            assert!(
                ids.insert(entry.id.as_str()),
                "duplicate shortcut key {}",
                entry.id
            );
        }
        let count = |group| catalog.iter().filter(|e| e.group == group).count();
        assert_eq!(count(Group::Language), super::languages::MODES.len());
        assert_eq!(count(Group::Encoding), 3 * super::Encoding::ALL.len() - 2);
        let id = |title: &str| {
            &catalog
                .iter()
                .find(|e| e.title(false).as_ref() == title)
                .unwrap_or_else(|| panic!("missing {title}"))
                .id
        };
        assert_ne!(
            id("Search › Select and Find Next"),
            id("Search › Select and Find Previous")
        );
        assert_ne!(
            id("Search › Jump Up › 1st Style"),
            id("Search › Jump Down › 1st Style")
        );
        assert_ne!(
            id("Format › Proper Case"),
            id("Format › Proper Case (blend)")
        );
        assert_ne!(id("View › Fold Level › 1"), id("View › Unfold Level › 1"));
        assert_ne!(
            id("Edit › Occurrences › Select Next Occurrence › Match Case"),
            id("Edit › Occurrences › Select All Occurrences › Match Case")
        );
        assert_ne!(
            id("Tools › MD5 › Generate…"),
            id("Tools › SHA-256 › Generate…")
        );
        assert!(
            catalog
                .iter()
                .any(|e| e.label.as_ref() == "Edit Large File")
        );
    }

    #[test]
    fn migrate_preserves_previously_reachable_variants_and_user_keys() {
        let catalog = commands();
        let proper = catalog
            .iter()
            .find(|e| e.label.as_ref() == "Proper Case")
            .unwrap();
        let blend = catalog
            .iter()
            .find(|e| e.label.as_ref() == "Proper Case (blend)")
            .unwrap();
        let saved = Overrides::from([
            (proper.action.name().to_owned(), "cmd-shift-7".to_owned()),
            (blend.id.clone(), "!f8".to_owned()),
            ("missing".into(), "ctrl-3".into()),
        ]);
        let migrated = migrate(saved, &catalog);
        assert_eq!(migrated.len(), 2);
        assert_eq!(migrated[&proper.id], "cmd-shift-7");
        assert_eq!(migrated[&blend.id], "!f8");
        assert_eq!(migrate(migrated.clone(), &catalog), migrated);
    }

    #[test]
    fn clear_and_replace_only_remove_the_selected_action_and_reset_restores_all() {
        let catalog = commands();
        let defaults = vec![
            KeyBinding::new("cmd-s", Save, None),
            KeyBinding::new("cmd-shift-s", SaveAs, None),
            KeyBinding::new("cmd-=", ZoomIn, None),
            KeyBinding::new("cmd-+", ZoomIn, None),
            KeyBinding::new(
                "cmd-j",
                transform::Edit(transform::Op::JoinLines),
                Some("Input && mode == editor"),
            ),
            KeyBinding::new(
                "cmd-/",
                transform::Edit(transform::Op::ToggleLineComment),
                Some("Input && mode == editor"),
            ),
        ];
        let id = |label: &str| {
            catalog
                .iter()
                .find(|e| e.label.as_ref() == label)
                .unwrap()
                .id
                .clone()
        };
        let mut overrides = Overrides::from([
            (id("Save"), "cmd-alt-z".to_owned()),
            (id("Increase Font Size"), "!".to_owned()),
            (id("Join Lines"), "!ctrl-j".to_owned()),
        ]);
        let kept = retained_defaults(&defaults, &catalog, &overrides);
        assert_eq!(kept.len(), 3);
        assert!(kept[0].action().as_any().is::<Save>());
        assert!(kept[1].action().as_any().is::<SaveAs>());
        assert!(
            kept[2]
                .action()
                .partial_eq(&transform::Edit(transform::Op::ToggleLineComment))
        );
        assert!(kept[2].predicate().is_some());
        overrides.clear();
        assert_eq!(
            retained_defaults(&defaults, &catalog, &overrides).len(),
            defaults.len()
        );
    }

    #[test]
    fn assignment_checks_complete_bindings_and_prefixes() {
        let bindings = vec![
            KeyBinding::new("cmd-k cmd-s", Save, None),
            KeyBinding::new("cmd-shift-s", SaveAs, Some("Input")),
        ];
        let stroke = |s| Keystroke::parse(s).unwrap();
        assert!(conflicts(&bindings, &stroke("cmd-k")));
        assert!(conflicts(&bindings, &stroke("cmd-shift-s")));
        assert!(!conflicts(&bindings, &stroke("ctrl-j")));
        assert!(allowed(&stroke("f12")));
        assert!(allowed(&stroke("cmd-s")));
        assert!(!allowed(&stroke("x")));
        assert!(!allowed(&stroke("shift-x")));
    }

    #[test]
    fn named_edits_preserve_skipped_keys_and_warning_in_peer_windows() {
        let mut mapper = super::Mapper::default();
        let mut keys = Overrides::from([(super::run_id("Old"), "cmd-alt-8".into())]);
        let mut disk = keys.clone();
        disk.insert("nrr.slot.2".into(), "cmd-alt-2".into());
        mapper.load_warning = Some("Skipped invalid or conflicting shortcuts");
        mapper.set_saved(keys.clone(), Some(disk.clone()));
        let mut peer = mapper.additional();
        peer.cancel();
        assert_eq!(peer.load_warning, mapper.load_warning);
        assert_eq!(peer.named_edit(None, None), Some(disk));
        super::rename_run(&mut keys, "Old", Some("New"));
        peer.set_saved(keys.clone(), peer.named_edit(Some("Old"), Some("New")));
        let raw = peer.original.as_ref().unwrap();
        assert_eq!(raw["nrr.slot.2"], "cmd-alt-2");
        assert_eq!(raw["nrr.run.New"], "cmd-alt-8");
        assert!(!raw.contains_key("nrr.run.Old"));
        assert!(!peer.extra.contains_key("nrr.slot.2"));
        peer.set_saved(keys, None);
        assert!(peer.load_warning.is_none() && peer.original.is_none());
    }

    #[test]
    fn named_runs_and_slots_follow_window_state() {
        let mut m = super::Mapper::default();
        m.set_commands(&[("Original".into(), "/bin/echo".into())].into());
        m.extra.insert(super::run_id("Original"), "cmd-f12".into());
        assert_eq!(super::migrate(m.extra.clone(), m.entries()), m.extra);
        super::rename_run(&mut m.extra, "Original", Some("Yeni"));
        m.set_commands(&[("Yeni".into(), "/bin/echo".into())].into());
        let peer = m.additional();
        assert_eq!(super::migrate(peer.extra.clone(), peer.entries()), m.extra);
        let item = peer
            .entries()
            .iter()
            .find(|c| c.id == "nrr.run.Yeni")
            .unwrap();
        assert_eq!(
            item.action
                .as_any()
                .downcast_ref::<super::tools::SavedCommand>()
                .unwrap()
                .0,
            "Yeni"
        );
        let slot = peer
            .entries()
            .iter()
            .find(|c| c.id == "nrr.slot.2")
            .unwrap()
            .action
            .as_any()
            .downcast_ref::<super::ActivateSlot>()
            .unwrap();
        assert_eq!((slot.index(1), slot.index(3)), (None, Some(1)));
        let item = peer
            .entries()
            .iter()
            .find(|c| c.id == "nrr.slot.2")
            .unwrap();
        assert!(item.title(true).ends_with("2. sekmeyi etkinleştir"));
        assert!(item.title(false).ends_with("Activate Tab 2"));
        super::rename_run(&mut m.extra, "Yeni", None);
        m.set_commands(&Default::default());
        assert!(m.extra.is_empty() && !m.entries().iter().any(|e| e.id.starts_with("nrr.run.")));
    }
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
                    .filter(|item| item.label.as_ref() == name)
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
                    .filter(|item| item.label.as_ref() == name)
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
                        .filter(|item| item.action.partial_eq(action.as_ref()))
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
