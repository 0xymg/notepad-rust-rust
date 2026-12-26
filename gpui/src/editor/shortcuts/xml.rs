//! Notepad++ shortcuts.xml. Decode to inert data before mapping to editor actions.
//! Numeric IDs follow menuCmdID.h, Scintilla.h and FindReplaceDlg_rc.h (8.9.9.1).
use super::{Bindings, Command, run_id, tools};
use roxmltree::Node;
use rspad::recovery::macros::{
    self, ClipboardAction, Destination, Motion, Saved, SearchMode, SearchOperation, SearchStep,
    Step, TextCommand,
};
use std::fmt::Write;

type Result<T> = std::result::Result<T, String>;
#[derive(Default, Debug, PartialEq)]
struct File {
    keys: Vec<(u32, Key)>,
    macros: Vec<(String, Key, Vec<Record>)>,
    runs: Vec<(String, Key, String)>,
}
#[derive(Default, Debug, PartialEq)]
struct Record {
    kind: u32,
    msg: u32,
    w: u32,
    l: u32,
    text: String,
}
// Ctrl in the files of Notepad++. A Mac has Command in its place.
const MAIN: &str = if cfg!(target_os = "linux") {
    "ctrl-"
} else {
    "cmd-"
};
#[derive(Default, Debug, PartialEq)]
struct Key {
    ctrl: bool,
    alt: bool,
    shift: bool,
    code: u32,
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\r', "&#13;")
        .replace('\n', "&#10;")
        .replace('\t', "&#9;")
}
fn number(n: Node<'_, '_>, field: &str) -> Result<u32> {
    n.attribute(field)
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| format!("Invalid or missing {field}"))
}
fn yes(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}
fn key_name(code: u32) -> Option<String> {
    Some(match code {
        48..=57 | 65..=90 => (code as u8 as char).to_ascii_lowercase().to_string(),
        112..=135 => format!("f{}", code - 111),
        8 => "backspace".into(),
        9 => "tab".into(),
        13 => "enter".into(),
        27 => "escape".into(),
        32 => "space".into(),
        33 => "pageup".into(),
        34 => "pagedown".into(),
        35 => "end".into(),
        36 => "home".into(),
        37 => "left".into(),
        38 => "up".into(),
        39 => "right".into(),
        40 => "down".into(),
        46 => "delete".into(),
        186 => ";".into(),
        187 => "=".into(),
        188 => ",".into(),
        189 => "-".into(),
        190 => ".".into(),
        191 => "/".into(),
        192 => "\u{60}".into(),
        219 => "[".into(),
        220 => "\\".into(),
        221 => "]".into(),
        222 => "'".into(),
        _ => return None,
    })
}
impl Key {
    fn read(n: Node<'_, '_>) -> Result<Self> {
        let flag = |name: &str| match n.attribute(name) {
            Some("yes") => Ok(true),
            Some("no") => Ok(false),
            _ => Err(format!("Invalid or missing {name}")),
        };
        Ok(Self {
            ctrl: flag("Ctrl")?,
            alt: flag("Alt")?,
            shift: flag("Shift")?,
            code: number(n, "Key")?,
        })
    }
    fn attrs(&self) -> String {
        format!(
            "Ctrl=\"{}\" Alt=\"{}\" Shift=\"{}\" Key=\"{}\"",
            yes(self.ctrl),
            yes(self.alt),
            yes(self.shift),
            self.code
        )
    }
    fn shortcut(&self) -> Result<Option<String>> {
        if self.code == 0 {
            return Ok(None);
        }
        let base = key_name(self.code).ok_or_else(|| format!("Unknown key {}", self.code))?;
        let mut key = String::new();
        if self.alt {
            key.push_str("alt-")
        }
        if self.ctrl {
            key.push_str(MAIN)
        }
        if self.shift {
            key.push_str("shift-")
        }
        key.push_str(&base);
        Ok(Some(key))
    }
    fn from_key(key: &str) -> Result<Self> {
        let key = key.strip_prefix('!').unwrap_or(key);
        if key.is_empty() {
            return Ok(Self::default());
        }
        let stroke = super::Keystroke::parse_with_os(key, super::OperatingSystem::Mac)
            .map_err(|_| format!("Invalid key {key}"))?;
        let m = stroke.modifiers;
        let (ctrl, other) = if cfg!(target_os = "linux") {
            (m.control, m.platform)
        } else {
            (m.platform, m.control)
        };
        if !other
            && !m.function
            && let Some(code) = (1..=255).find(|&k| key_name(k).as_deref() == Some(&stroke.key))
        {
            return Ok(Self {
                ctrl,
                alt: m.alt,
                shift: m.shift,
                code,
            });
        }
        Err(format!("No Windows key for {key}"))
    }
}
impl File {
    fn read(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > rspad::recovery::portable::MAX_BYTES {
            return Err("XML exceeds 4 MiB".into());
        }
        let text = std::str::from_utf8(bytes).map_err(|_| "Expected UTF-8 XML")?;
        let doc = roxmltree::Document::parse_with_options(
            text,
            roxmltree::ParsingOptions {
                nodes_limit: 80000,
                ..Default::default()
            },
        )
        .map_err(|e| e.to_string())?;
        let root = doc.root_element();
        if !root.has_tag_name("NotepadPlus") {
            return Err("Expected NotepadPlus".into());
        }
        let mut file = Self::default();
        let mut seen = std::collections::BTreeSet::new();
        for section in root.children().filter(Node::is_element) {
            let kind = section.tag_name().name();
            if !matches!(
                kind,
                "InternalCommands"
                    | "Macros"
                    | "UserDefinedCommands"
                    | "PluginCommands"
                    | "ScintillaKeys"
            ) || !seen.insert(kind)
            {
                return Err(format!("Unexpected section {kind}"));
            }
            for n in section.children().filter(Node::is_element) {
                let name = || {
                    n.attribute("name")
                        .filter(|s| !s.trim().is_empty())
                        .map(str::to_owned)
                        .ok_or("Missing name")
                };
                let leaf = !n.children().any(|c| c.is_element());
                match (kind, n.tag_name().name()) {
                    ("InternalCommands", "Shortcut") if leaf => {
                        file.keys.push((number(n, "id")?, Key::read(n)?))
                    }
                    ("UserDefinedCommands", "Command") if leaf => {
                        let command: String = n
                            .children()
                            .filter(Node::is_text)
                            .filter_map(|t| t.text())
                            .collect();
                        file.runs.push((name()?, Key::read(n)?, command));
                    }
                    ("Macros", "Macro") => {
                        let mut records = vec![];
                        for a in n.children().filter(Node::is_element) {
                            if !a.has_tag_name("Action") || a.children().any(|c| c.is_element()) {
                                return Err("Expected macro Action".into());
                            }
                            records.push(Record {
                                kind: number(a, "type")?,
                                msg: number(a, "message")?,
                                w: number(a, "wParam")?,
                                l: number(a, "lParam")?,
                                text: a.attribute("sParam").unwrap_or_default().into(),
                            });
                        }
                        if records.is_empty() || records.len() > macros::MAX_STEPS * 6 {
                            return Err("Invalid macro length".into());
                        }
                        file.macros.push((name()?, Key::read(n)?, records));
                    }
                    (_, tag) => return Err(format!("Unsupported {kind} entry {tag}")),
                }
            }
        }
        if file.keys.len() > 512 || file.macros.len() > 64 || file.runs.len() > 32 {
            return Err("Too many entries".into());
        }
        Ok(file)
    }

    fn write(&self) -> String {
        let mut out = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<NotepadPlus>\n  <InternalCommands>\n",
        );
        for (id, key) in &self.keys {
            writeln!(out, "    <Shortcut id=\"{id}\" {} />", key.attrs()).unwrap();
        }
        out.push_str("  </InternalCommands>\n  <Macros>\n");
        for (name, key, actions) in &self.macros {
            writeln!(out, "    <Macro name=\"{}\" {}>", escape(name), key.attrs()).unwrap();
            for a in actions {
                writeln!(out,"      <Action type=\"{}\" message=\"{}\" wParam=\"{}\" lParam=\"{}\" sParam=\"{}\" />",a.kind,a.msg,a.w,a.l,escape(&a.text)).unwrap();
            }
            out.push_str("    </Macro>\n");
        }
        out.push_str("  </Macros>\n  <UserDefinedCommands>\n");
        for (name, key, text) in &self.runs {
            writeln!(
                out,
                "    <Command name=\"{}\" {}>{}</Command>",
                escape(name),
                key.attrs(),
                escape(text)
            )
            .unwrap();
        }
        out.push_str(
            "  </UserDefinedCommands>\n  <PluginCommands />\n  <ScintillaKeys />\n</NotepadPlus>\n",
        );
        out
    }
}

const MOTIONS: &[(u32, Motion)] = &[
    (2300, Motion::Down),
    (2302, Motion::Up),
    (2304, Motion::Left),
    (2306, Motion::Right),
    (2308, Motion::WordLeft),
    (2310, Motion::WordRight),
    (2312, Motion::Home),
    (2314, Motion::End),
    (2316, Motion::Start),
    (2318, Motion::Finish),
    (2441, Motion::WordEnd),
];
const EDITS: &[(u32, TextCommand)] = &[
    (42010, TextCommand::Duplicate),
    (42013, TextCommand::JoinLines),
    (42016, TextCommand::Upper),
    (42017, TextCommand::Lower),
    (42024, TextCommand::TrimEnd),
    (42042, TextCommand::TrimStart),
    (42043, TextCommand::TrimBoth),
    (42055, TextCommand::Nonempty),
    (42056, TextCommand::Nonblank),
    (42071, TextCommand::Invert),
    (42077, TextCommand::DedupAdjacent),
    (42079, TextCommand::Unique),
];
fn decode(records: &[Record]) -> Result<Vec<Step>> {
    let mut steps = vec![];
    let mut find = None;
    let mut mode = None;
    let mut flags = None;
    let mut replacement = None;
    let mut started = false;
    for r in records {
        if r.kind == 3 && r.w == 0 {
            match r.msg {
                1700 if !started => started = true,
                1601 if started && find.is_none() => find = Some(r.text.clone()),
                1602 if started && replacement.is_none() => replacement = Some(r.text.clone()),
                1625 if started && mode.is_none() => {
                    mode = Some(match r.l {
                        0 => SearchMode::Literal,
                        1 => SearchMode::Escaped,
                        2 => SearchMode::Regex,
                        _ => return Err("Unknown search mode".into()),
                    })
                }
                1702 if started && flags.is_none() && r.l & !0x783 == 0 => flags = Some(r.l),
                1701 if started => {
                    let operation = match r.l {
                        1 | 1723 => SearchOperation::FindNext,
                        1608 => SearchOperation::ReplaceOne,
                        1609 => SearchOperation::ReplaceAll,
                        _ => return Err(format!("Unsupported search {}", r.l)),
                    };
                    let bits = flags.take().ok_or("Missing search flags")?;
                    let search = SearchStep {
                        operation,
                        needle: find.take().ok_or("Missing query")?,
                        replacement: if operation == SearchOperation::FindNext {
                            replacement.take().unwrap_or_default()
                        } else {
                            replacement.take().ok_or("Missing replacement")?
                        },
                        mode: mode.take().ok_or("Missing mode")?,
                        case: bits & 2 != 0,
                        word: bits & 1 != 0,
                        dot_all: bits & 1024 != 0,
                        backward: bits & 512 == 0,
                        wrap: bits & 256 != 0,
                        in_selection: bits & 128 != 0,
                    };
                    let query = search.query()?;
                    if operation != SearchOperation::FindNext {
                        query.replace("", &search.replacement)?;
                    }
                    steps.push(Step::Search { search });
                    started = false;
                }
                id => return Err(format!("Invalid search action {id}")),
            }
            continue;
        }
        if started {
            return Err("Incomplete search".into());
        }
        let step = match (r.kind, r.msg, r.w, r.l) {
            (0, 2177..=2179, 0, 0) if r.text.is_empty() => Step::Clipboard {
                clipboard: match r.msg {
                    2177 => ClipboardAction::Cut,
                    2178 => ClipboardAction::Copy,
                    _ => ClipboardAction::Paste,
                },
            },
            (1, 2170, 0, 0) => Step::Type {
                typed: r.text.clone(),
            },
            (0, 2013, 0, 0) | (2, 0, 42007, 0) => Step::Move {
                motion: Motion::All,
                extend: false,
            },
            (0, 2326 | 2180, 0, 0) => Step::Erase {
                backspace: r.msg == 2326,
            },
            (0, id, 0, 0)
                if MOTIONS
                    .iter()
                    .any(|(code, _)| id == *code || id == code + 1) =>
            {
                let (code, motion) = MOTIONS
                    .iter()
                    .find(|(code, _)| id == *code || id == code + 1)
                    .unwrap();
                Step::Move {
                    motion: motion.clone(),
                    extend: *code != id,
                }
            }
            (2, 0, 43006 | 43007, 0) if r.text.is_empty() => Step::Bookmark {
                previous_bookmark: r.w == 43007,
            },
            (2, 0, 44072 | 44086..=44096, 0) if r.text.is_empty() => Step::Switch {
                switch: match r.w {
                    44072 => Destination::OtherView,
                    44095 => Destination::NextTab,
                    44096 => Destination::PreviousTab,
                    slot => Destination::Slot((slot - 44085) as u8),
                },
            },
            (2, 0, id, 0) => {
                let command = EDITS
                    .iter()
                    .find(|(code, _)| *code == id)
                    .ok_or_else(|| format!("Unsupported menu action {id}"))?
                    .1;
                Step::Command {
                    command,
                    has_selection: matches!(
                        command,
                        TextCommand::Upper | TextCommand::Lower | TextCommand::Invert
                    ),
                    tab_width: 4,
                }
            }
            _ => {
                return Err(format!(
                    "Unsupported action {} / {} / {}",
                    r.kind, r.msg, r.w
                ));
            }
        };
        steps.push(step);
    }
    if started {
        return Err("Incomplete search".into());
    }
    Ok(steps)
}

fn encode(steps: &[Step]) -> Result<Vec<Record>> {
    let mut records = vec![];
    for step in steps {
        let mut r = Record::default();
        match step {
            Step::Bookmark { previous_bookmark } => {
                r.kind = 2;
                r.w = if *previous_bookmark { 43007 } else { 43006 };
            }
            Step::Switch { switch } => {
                r.kind = 2;
                r.w = match switch {
                    Destination::OtherView => 44072,
                    Destination::NextTab => 44095,
                    Destination::PreviousTab => 44096,
                    Destination::Slot(n @ 1..=9) => 44085 + *n as u32,
                    Destination::Slot(_) => return Err("Invalid tab slot".into()),
                };
            }
            Step::Type { typed } => {
                r.kind = 1;
                r.msg = 2170;
                r.text = typed.clone();
            }
            Step::Clipboard { clipboard } => {
                r.msg = match clipboard {
                    ClipboardAction::Cut => 2177,
                    ClipboardAction::Copy => 2178,
                    ClipboardAction::Paste => 2179,
                }
            }
            Step::Erase { backspace } => r.msg = if *backspace { 2326 } else { 2180 },
            Step::Move {
                motion: Motion::All,
                ..
            } => r.msg = 2013,
            Step::Move { motion, extend } => {
                r.msg = MOTIONS
                    .iter()
                    .find(|(_, m)| m == motion)
                    .ok_or("Unknown motion")?
                    .0
                    + u32::from(*extend)
            }
            Step::Command {
                command,
                has_selection,
                ..
            } => {
                if *has_selection
                    != matches!(
                        command,
                        TextCommand::Upper | TextCommand::Lower | TextCommand::Invert
                    )
                {
                    return Err("Selection-specific transform".into());
                }
                r.kind = 2;
                r.w = EDITS
                    .iter()
                    .find(|(_, c)| c == command)
                    .ok_or("Unsupported text transform")?
                    .0;
            }
            Step::Edit { .. } => return Err("Relative edit has no portable equivalent".into()),
            Step::Search { search: s } => {
                let mut add = |msg, l, text: &str| {
                    records.push(Record {
                        kind: 3,
                        msg,
                        l,
                        text: text.into(),
                        ..Default::default()
                    })
                };
                add(1700, 0, "");
                add(1601, 0, &s.needle);
                add(
                    1625,
                    match s.mode {
                        SearchMode::Literal => 0,
                        SearchMode::Escaped => 1,
                        SearchMode::Regex => 2,
                    },
                    "",
                );
                if s.operation != SearchOperation::FindNext || !s.replacement.is_empty() {
                    add(1602, 0, &s.replacement);
                }
                let bits = u32::from(s.word)
                    + 2 * u32::from(s.case)
                    + 128 * u32::from(s.in_selection)
                    + 256 * u32::from(s.wrap)
                    + 512 * u32::from(!s.backward)
                    + 1024 * u32::from(s.dot_all);
                add(1702, bits, "");
                add(
                    1701,
                    match s.operation {
                        SearchOperation::FindNext => 1,
                        SearchOperation::ReplaceOne => 1608,
                        SearchOperation::ReplaceAll => 1609,
                    },
                    "",
                );
                continue;
            }
        }
        records.push(r);
    }
    Ok(records)
}

fn menu_id(c: &Command) -> Option<u32> {
    if let Some(slot) = c.action.as_any().downcast_ref::<super::ActivateSlot>() {
        return Some(44085 + slot.0 as u32);
    }
    Some(match c.action.name().rsplit("::").next()? {
        "NewTab" => 41001,
        "Open" => 41002,
        "CloseTab" => 41003,
        "Save" => 41006,
        "SaveAll" => 41007,
        "SaveAs" => 41008,
        "SelectAll" => 42007,
        "Search" => 43001,
        "Replace" => 43003,
        "GoLine" => 43004,
        "FindInFiles" => 43013,
        "NextResult" => 43046,
        "PreviousResult" => 43047,
        "MarkDialog" => 43054,
        "NextMark" => 43006,
        "PreviousMark" => 43007,
        "SwitchPane" => 44072,
        "NextTab" => 44095,
        "PreviousTab" => 44096,
        _ => return None,
    })
}

pub(super) fn export(current: &Bindings, entries: &[Command]) -> Result<(String, Vec<String>)> {
    let mut file = File::default();
    let mut notes = vec![];
    for (id, key) in &current.shortcuts {
        if id.starts_with("nrr.run.") {
            continue;
        }
        let Some(cmd) = entries.iter().find(|e| &e.id == id) else {
            return Err(format!("Unknown binding {id}"));
        };
        match (menu_id(cmd), Key::from_key(key)) {
            (Some(code), Ok(k)) => file.keys.push((code, k)),
            _ => notes.push(format!("Skipped shortcut · {}", cmd.title(false))),
        }
    }
    for (name, cmd) in &current.commands {
        let key = current
            .shortcuts
            .get(&run_id(name))
            .map(String::as_str)
            .unwrap_or_default();
        match Key::from_key(key) {
            Ok(k) => file.runs.push((name.clone(), k, cmd.clone())),
            Err(e) => notes.push(format!("Skipped Run {name} · {e}")),
        }
    }
    for item in &current.macros {
        match encode(&item.steps).and_then(|actions| {
            Ok((
                item.name.clone(),
                Key::from_key(item.shortcut.as_deref().unwrap_or_default())?,
                actions,
            ))
        }) {
            Ok(entry) => file.macros.push(entry),
            Err(e) => notes.push(format!("Skipped macro {} · {e}", item.name)),
        }
    }
    let xml = file.write();
    if File::read(xml.as_bytes())? != file {
        return Err("XML cannot represent all characters".into());
    }
    notes.insert(0,format!("{} shortcuts, {} macros, {} Run commands. Review the file before sharing. Text and command arguments are included.",file.keys.len(),file.macros.len(),file.runs.len()));
    Ok((xml, notes))
}

pub(super) fn review(
    bytes: &[u8],
    before: &Bindings,
    entries: &[Command],
) -> Result<(Bindings, Vec<String>)> {
    let file = File::read(bytes)?;
    let mut next = before.clone();
    let mut notes = vec![];
    let mut seen = std::collections::BTreeSet::new();
    for (id, key) in file.keys {
        let cmd = entries
            .iter()
            .find(|c| menu_id(c) == Some(id))
            .ok_or_else(|| format!("Unknown command {id}"))?;
        if !seen.insert(id) {
            return Err(format!("Duplicate command {id}"));
        }
        let new = key.shortcut()?.unwrap_or_default();
        let value = format!("!{new}");
        let old = next.shortcuts.insert(cmd.id.clone(), value.clone());
        if old.as_ref() != Some(&value) {
            notes.push(format!(
                "{} · {} → {}",
                cmd.title(false),
                old.as_deref().unwrap_or("default"),
                if new.is_empty() { "disabled" } else { &new }
            ));
        }
    }
    for (name, key, actions) in file.macros {
        let steps = decode(&actions).map_err(|e| format!("Macro {name} · {e}"))?;
        let shortcut = key.shortcut()?;
        if shortcut.is_some() && !key.ctrl {
            return Err(format!("Macro {name} requires Command or no key"));
        }
        let item = Saved {
            name: name.clone(),
            shortcut,
            steps,
        };
        if next.macros.contains(&item) {
            continue;
        }
        notes.push(format!(
            "+ Macro {name} · {} steps · {}",
            item.steps.len(),
            item.shortcut.as_deref().unwrap_or("no key")
        ));
        next.macros.push(item);
    }
    for (name, key, cmd) in file.runs {
        if name.trim() != name || name.chars().count() > 60 || name.chars().any(char::is_control) {
            return Err("Invalid Run name".into());
        }
        tools::run::validate(&cmd).map_err(|e| format!("Run {name} · {e}"))?;
        let binding = key.shortcut()?;
        let id = run_id(&name);
        if next.commands.contains_key(&name) {
            if next.commands[&name] == cmd && next.shortcuts.get(&id) == binding.as_ref() {
                continue;
            }
            return Err(format!("Run name already exists · {name}"));
        }
        notes.push(format!(
            "+ Run {name} · {} · {cmd}",
            binding.as_deref().unwrap_or("no key")
        ));
        next.commands.insert(name, cmd);
        if let Some(key) = binding {
            next.shortcuts.insert(id, key);
        }
    }
    if next.commands.len() > 32 {
        return Err("At most 32 Run commands".into());
    }
    macros::validate(&next.macros).map_err(|e| e.to_string())?;
    let mut keys = std::collections::BTreeSet::new();
    for value in next
        .shortcuts
        .values()
        .chain(next.macros.iter().filter_map(|m| m.shortcut.as_ref()))
    {
        let k = value.strip_prefix('!').unwrap_or(value);
        if !k.is_empty() && !keys.insert(k) {
            return Err(format!("Shortcut conflict · {k}"));
        }
    }
    Ok((next, notes))
}

#[cfg(test)]
mod tests {
    use super::{Bindings, File, export, review};
    const SAMPLE: &str = r#"<NotepadPlus>
    <InternalCommands><Shortcut id="44087" Ctrl="yes" Alt="no" Shift="yes" Key="112"/></InternalCommands>
    <Macros><Macro name="İ &amp; 🦀" Ctrl="yes" Alt="yes" Shift="yes" Key="75">
    <Action type="0" message="2315" wParam="0" lParam="0" sParam=""/>
    <Action type="1" message="2170" wParam="0" lParam="0" sParam="a&lt;&amp;&#10;"/>
    <Action type="3" message="1700" wParam="0" lParam="0" sParam=""/>
    <Action type="3" message="1601" wParam="0" lParam="0" sParam="a"/>
    <Action type="3" message="1625" wParam="0" lParam="2" sParam=""/>
    <Action type="3" message="1602" wParam="0" lParam="0" sParam="b"/>
    <Action type="3" message="1702" wParam="0" lParam="770" sParam=""/>
    <Action type="3" message="1701" wParam="0" lParam="1609" sParam=""/>
    </Macro></Macros>
    <UserDefinedCommands><Command name="Test" Ctrl="yes" Alt="no" Shift="no" Key="117">/bin/echo &quot;hi &amp; bye&quot;</Command></UserDefinedCommands>
    </NotepadPlus>"#;
    #[test]
    fn navigation_menu_actions_round_trip() {
        use super::{Record, decode, encode};
        let records = [43006, 43007, 44072, 44086, 44094, 44095, 44096].map(|w| Record {
            kind: 2,
            w,
            ..Record::default()
        });
        let steps = decode(&records).unwrap();
        assert_eq!(encode(&steps).unwrap(), records);
        for id in [43005, 44085, 44097] {
            assert!(
                decode(&[Record {
                    kind: 2,
                    w: id,
                    ..Default::default()
                }])
                .is_err()
            );
        }
    }

    #[test]
    fn clipboard_actions_round_trip_without_text() {
        use super::{ClipboardAction::*, Step, decode, encode};
        let steps = [Copy, Cut, Paste].map(|clipboard| Step::Clipboard { clipboard });
        let records = encode(&steps).unwrap();
        assert_eq!(
            records.iter().map(|r| r.msg).collect::<Vec<_>>(),
            [2178, 2177, 2179]
        );
        assert!(records.iter().all(|r| r.text.is_empty()));
        assert_eq!(decode(&records).unwrap(), steps);
    }
    #[test]
    fn xml_round_trip_and_cancel() {
        let catalog = super::super::commands();
        let before = Bindings::default();
        let (preview, notes) = review(SAMPLE.as_bytes(), &before, &catalog).unwrap();
        assert_eq!(notes.len(), 3);
        let expected = format!("!{}shift-f1", super::MAIN);
        assert_eq!(preview.shortcuts["nrr.slot.2"], expected);
        assert_eq!(preview.macros[0].steps.len(), 3);
        let (out, info) = export(&preview, &catalog).unwrap();
        assert_eq!(info.len(), 1);
        assert_eq!(
            review(out.as_bytes(), &before, &catalog).unwrap().0,
            preview
        );
        assert!(
            review(out.as_bytes(), &preview, &catalog)
                .unwrap()
                .1
                .is_empty()
        );
        assert_eq!(before, Bindings::default());
    }
    #[test]
    fn bad_or_unsafe_xml_never_yields_a_partial_plan() {
        let catalog = super::super::commands();
        let before = Bindings::default();
        for bad in [
            SAMPLE.replace("2315", "99999"),
            SAMPLE.replace("44087", "0"),
            SAMPLE.replace("1701", "1700"),
            SAMPLE
                .replace("117", "112")
                .replace("Shift=\"yes\"", "Shift=\"no\""),
            SAMPLE.replace("</Macros>", ""),
            SAMPLE.replace("/bin/echo", "echo"),
            SAMPLE.replace("1609", "1635"),
            SAMPLE.replace("Key=\"75\"", "Key=\"abc\""),
        ] {
            assert!(review(bad.as_bytes(), &before, &catalog).is_err(), "{bad}");
        }
        assert_eq!(before, Bindings::default());
    }
    #[test]
    fn upstream_shortcuts_fixture() {
        let Some(path) = std::env::var_os("NRR_NPP_SHORTCUTS_FIXTURE") else {
            return;
        };
        let original = File::read(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(original.runs.len(), 3);
        let xml = original.write();
        assert_eq!(File::read(xml.as_bytes()).unwrap(), original);
        let error = review(
            xml.as_bytes(),
            &Bindings::default(),
            &super::super::commands(),
        )
        .unwrap_err();
        assert!(error.contains("41006"), "{error}");
    }
}
