//! User-saved editor commands, separate from recovery and never executed at load.
use super::*;
use crate::search::{Mode, Query};
use std::io::Read;

pub(super) const FILE: &str = "macros-v1.json";
pub(super) const MAX_FILE: u64 = 8 * 1024 * 1024;
pub const MAX_INSERT: usize = 1024 * 1024;
pub const MAX_STEPS: usize = 1024;

/// Document-local commands whose result is computed against the playback text.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TextCommand {
    Duplicate,
    Delete,
    Up,
    Down,
    Asc,
    Desc,
    Numeric,
    NumericDesc,
    Reverse,
    DedupAdjacent,
    Nonempty,
    TrimStart,
    TrimEnd,
    TrimBoth,
    Invert,
    Unique,
    Nonblank,
    Upper,
    Lower,
    JoinLines,
    TabsToSpaces,
    IgnoreCase(bool),
    ByLength(bool),
    DecimalComma(bool),
    Integer(bool),
    Locale(bool),
    Proper(bool),
    Sentence(bool),
    SpacesToTabs(bool),
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Motion {
    Left,
    Right,
    WordLeft,
    WordEnd,
    WordRight,
    Up,
    Down,
    Home,
    End,
    Start,
    Finish,
    All,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ClipboardAction {
    Copy,
    Cut,
    Paste,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Destination {
    NextTab,
    PreviousTab,
    OtherView,
    Slot(u8),
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(untagged, deny_unknown_fields)]
pub enum Step {
    Bookmark {
        previous_bookmark: bool,
    },
    Switch {
        switch: Destination,
    },
    Clipboard {
        clipboard: ClipboardAction,
    },
    Move {
        motion: Motion,
        extend: bool,
    },
    Type {
        typed: String,
    },
    Erase {
        backspace: bool,
    },
    Edit {
        skip: isize,
        remove: usize,
        insert: String,
    },
    Command {
        command: TextCommand,
        has_selection: bool,
        tab_width: u8,
    },
    Search {
        search: SearchStep,
    },
}

impl Step {
    fn valid(&self) -> bool {
        match self {
            Self::Switch {
                switch: Destination::Slot(slot),
            } => (1..=9).contains(slot),
            Self::Bookmark { .. }
            | Self::Switch { .. }
            | Self::Clipboard { .. }
            | Self::Move { .. }
            | Self::Erase { .. } => true,
            Self::Type { typed } => !typed.contains('\0'),
            Self::Edit { remove, insert, .. } => *remove <= MAX_INSERT && !insert.contains('\0'),
            Self::Command { tab_width, .. } => matches!(tab_width, 2 | 4 | 8),
            Self::Search { search } => {
                !search.needle.is_empty()
                    && search.needle.len() <= 8192
                    && search.replacement.len() <= 65536
                    && !search.needle.contains('\0')
                    && !search.replacement.contains('\0')
                    && (!search.in_selection || search.operation == SearchOperation::ReplaceAll)
            }
        }
    }

    pub fn bytes(&self) -> usize {
        match self {
            Self::Bookmark { .. }
            | Self::Switch { .. }
            | Self::Clipboard { .. }
            | Self::Move { .. }
            | Self::Erase { .. } => 0,
            Self::Type { typed } => typed.len(),
            Self::Edit { insert, .. } => insert.len(),
            Self::Command { .. } => 0,
            Self::Search { search } => search.needle.len() + search.replacement.len(),
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SearchOperation {
    FindNext,
    ReplaceOne,
    ReplaceAll,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SearchMode {
    Literal,
    Escaped,
    Regex,
}

impl From<Mode> for SearchMode {
    fn from(mode: Mode) -> Self {
        match mode {
            Mode::Literal => Self::Literal,
            Mode::Escaped => Self::Escaped,
            Mode::Regex => Self::Regex,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SearchStep {
    pub operation: SearchOperation,
    pub needle: String,
    pub replacement: String,
    pub mode: SearchMode,
    pub case: bool,
    pub word: bool,
    pub dot_all: bool,
    pub backward: bool,
    pub wrap: bool,
    pub in_selection: bool,
}

impl SearchStep {
    pub fn query(&self) -> Result<Query, String> {
        let mode = match self.mode {
            SearchMode::Literal => Mode::Literal,
            SearchMode::Escaped => Mode::Escaped,
            SearchMode::Regex => Mode::Regex,
        };
        let wrapped;
        let needle = if mode == Mode::Regex && self.dot_all {
            wrapped = format!("(?s:{})", self.needle);
            &wrapped
        } else {
            &self.needle
        };
        Query::new(needle, mode, self.case, self.word)
    }

    pub fn same_query(&self, other: &Self) -> bool {
        self.needle == other.needle
            && self.mode == other.mode
            && self.case == other.case
            && self.word == other.word
            && self.dot_all == other.dot_all
            && self.backward == other.backward
            && self.wrap == other.wrap
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Saved {
    pub name: String,
    pub steps: Vec<Step>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shortcut: Option<String>,
}

pub enum Action {
    List,
    Save(Saved),
    Delete(String),
    Rename { name: String, new_name: String },
    Duplicate { name: String, new_name: String },
    Shortcut { name: String, key: Option<String> },
}

pub fn validate(entries: &[Saved]) -> io::Result<()> {
    if entries.len() > 64 {
        return Err(io::Error::other("Up to 64 macros can be saved"));
    }
    for (i, item) in entries.iter().enumerate() {
        let name = &item.name;
        if name.trim() != name
            || name.is_empty()
            || name.chars().count() > 64
            || name.chars().any(char::is_control)
        {
            return Err(io::Error::other("Use a name with 1–64 visible characters"));
        }
        if entries[..i]
            .iter()
            .any(|e| e.name.to_lowercase() == name.to_lowercase())
        {
            return Err(io::Error::other("That name is already in use"));
        }
        if item.steps.is_empty()
            || item.steps.len() > MAX_STEPS
            || item.steps.iter().any(|s| !s.valid())
            || item.steps.iter().map(Step::bytes).sum::<usize>() > MAX_INSERT
        {
            return Err(io::Error::other("Invalid or oversized macro"));
        }
        if let Some(key) = &item.shortcut {
            if key.is_empty()
                || key.len() > 96
                || key.chars().any(|c| c.is_whitespace() || c.is_control())
            {
                return Err(io::Error::other("Invalid macro shortcut"));
            }
            if entries[..i]
                .iter()
                .any(|item| item.shortcut.as_ref() == Some(key))
            {
                return Err(io::Error::other("That shortcut is already in use"));
            }
        }
    }
    Ok(())
}

impl Store {
    pub fn macros(&self, action: Action) -> io::Result<Vec<Saved>> {
        let _lock = self
            .macro_lock
            .lock()
            .map_err(|_| io::Error::other("Macro store unavailable"))?;
        let path = self.dir.join(FILE);
        let mut entries: Vec<Saved> = match File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&path)
        {
            Ok(file) => {
                if !file.metadata()?.is_file() {
                    return Err(io::Error::other("Invalid macro file"));
                }
                let mut data = vec![];
                file.take(MAX_FILE + 1).read_to_end(&mut data)?;
                if data.len() as u64 > MAX_FILE {
                    return Err(io::Error::other("Macro file too large"));
                }
                serde_json::from_slice(&data)?
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => vec![],
            Err(e) => return Err(e),
        };
        validate(&entries)?;
        match action {
            Action::List => return Ok(entries),
            Action::Save(item) => entries.push(item),
            Action::Delete(name) => entries.retain(|entry| entry.name != name),
            Action::Rename { name, new_name } => {
                let item = entries
                    .iter_mut()
                    .find(|item| item.name == name)
                    .ok_or_else(|| io::Error::other("Macro no longer exists"))?;
                item.name = new_name;
            }
            Action::Duplicate { name, new_name } => {
                let original = entries
                    .iter()
                    .find(|item| item.name == name)
                    .ok_or_else(|| io::Error::other("Macro no longer exists"))?;
                entries.push(Saved {
                    name: new_name,
                    steps: original.steps.clone(),
                    shortcut: None,
                });
            }
            Action::Shortcut { name, key } => {
                let item = entries
                    .iter_mut()
                    .find(|item| item.name == name)
                    .ok_or_else(|| io::Error::other("Macro no longer exists"))?;
                item.shortcut = key;
            }
        }
        validate(&entries)?;
        let data = serde_json::to_vec(&entries)?;
        if data.len() as u64 > MAX_FILE {
            return Err(io::Error::other("Saved macros exceed 8 MiB"));
        }
        let mut tmp = NamedTempFile::new_in(&self.dir)?;
        tmp.write_all(&data)?;
        tmp.as_file().sync_all()?;
        tmp.persist(path)?;
        File::open(&self.dir)?.sync_all()?;
        Ok(entries)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn navigation_steps_are_portable_and_slot_bounds_are_checked() {
        let steps = [
            Step::Bookmark {
                previous_bookmark: false,
            },
            Step::Switch {
                switch: Destination::Slot(9),
            },
            Step::Switch {
                switch: Destination::OtherView,
            },
        ];
        let saved = serde_json::to_string(&steps).unwrap();
        assert_eq!(serde_json::from_str::<Vec<Step>>(&saved).unwrap(), steps);
        for slot in [0, 1, 9, 10, 255] {
            assert_eq!(
                Step::Switch {
                    switch: Destination::Slot(slot)
                }
                .valid(),
                (1..=9).contains(&slot)
            );
        }
    }

    #[test]
    fn clipboard_steps_store_commands_only() {
        let steps = [
            ClipboardAction::Copy,
            ClipboardAction::Cut,
            ClipboardAction::Paste,
        ]
        .map(|clipboard| Step::Clipboard { clipboard });
        let raw = serde_json::to_string(&steps).unwrap();
        assert_eq!(
            raw,
            r#"[{"clipboard":"copy"},{"clipboard":"cut"},{"clipboard":"paste"}]"#
        );
        assert_eq!(serde_json::from_str::<Vec<Step>>(&raw).unwrap(), steps);
        assert!(serde_json::from_str::<Step>(r#"{"clipboard":"paste","text":"old"}"#).is_err());
    }
    fn sample() -> Saved {
        Saved {
            name: "Başlık".into(),
            steps: vec![Step::Edit {
                skip: -1,
                remove: 1,
                insert: "日本語🦀\n".into(),
            }],
            shortcut: None,
        }
    }
    #[test]
    fn rename_keeps_shortcut_and_copy_does_not_claim_it() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().into()).unwrap().store;
        let mut original = sample();
        original.shortcut = Some("ctrl-7".into());
        store.macros(Action::Save(original.clone())).unwrap();
        let name = "Düzenle".to_owned();
        store
            .macros(Action::Rename {
                name: original.name.clone(),
                new_name: name.clone(),
            })
            .unwrap();
        let items = store
            .macros(Action::Duplicate {
                name: name.clone(),
                new_name: "Copy".into(),
            })
            .unwrap();
        original.name = name.clone();
        assert_eq!(items[0], original);
        assert_eq!(items[1].steps, original.steps);
        assert_eq!(items[1].shortcut, None);
        for bad in ["copy", "", "a\nb"] {
            assert!(
                store
                    .macros(Action::Rename {
                        name: name.clone(),
                        new_name: bad.into()
                    })
                    .is_err()
            );
        }
        assert!(
            store
                .macros(Action::Duplicate {
                    name: "Missing".into(),
                    new_name: "Another".into()
                })
                .is_err()
        );
        drop(store);
        assert_eq!(
            Store::open(dir.path().into())
                .unwrap()
                .store
                .macros(Action::List)
                .unwrap(),
            items
        );
    }

    #[test]
    fn named_recordings_survive_relaunch_and_recovery_toggle() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().into()).unwrap().store;
        let item = sample();
        store.macros(Action::Save(item.clone())).unwrap();
        assert!(store.macros(Action::Save(item.clone())).is_err());
        assert_eq!(
            fs::metadata(dir.path().join(FILE))
                .unwrap()
                .permissions()
                .mode()
                & 0o077,
            0
        );
        store.set_enabled(1, false).unwrap();
        drop(store);
        let store = Store::open(dir.path().into()).unwrap().store;
        assert_eq!(store.macros(Action::List).unwrap(), vec![item.clone()]);
        assert!(store.macros(Action::Delete(item.name)).unwrap().is_empty());
        assert!(store.macros(Action::List).unwrap().is_empty());
    }
    #[test]
    fn reject_invalid_data_without_replacing_it() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().into()).unwrap().store;
        let mut bad = sample();
        let Step::Edit { remove, .. } = &mut bad.steps[0] else {
            unreachable!()
        };
        *remove = usize::MAX;
        assert!(store.macros(Action::Save(bad)).is_err());
        fs::write(dir.path().join(FILE), "broken").unwrap();
        assert!(store.macros(Action::Save(sample())).is_err());
        assert_eq!(fs::read_to_string(dir.path().join(FILE)).unwrap(), "broken");
    }

    #[test]
    fn legacy_steps_open_and_search_settings_and_shortcuts_survive_reload() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().into()).unwrap().store;
        fs::write(
            dir.path().join(FILE),
            r#"[{"name":"old","steps":[{"skip":0,"remove":0,"insert":"x"}]}]"#,
        )
        .unwrap();
        let old = store.macros(Action::List).unwrap().remove(0);
        assert_eq!(
            old.steps,
            vec![Step::Edit {
                skip: 0,
                remove: 0,
                insert: "x".into()
            }]
        );
        assert_eq!(old.shortcut, None);
        let mut next = Saved {
            name: "search".into(),
            steps: vec![Step::Search {
                search: SearchStep {
                    operation: SearchOperation::ReplaceAll,
                    needle: "a.+b".into(),
                    replacement: "x".into(),
                    mode: SearchMode::Regex,
                    case: true,
                    word: false,
                    dot_all: true,
                    backward: false,
                    wrap: true,
                    in_selection: true,
                },
            }],
            shortcut: None,
        };
        next.steps.push(Step::Command {
            command: TextCommand::Integer(true),
            has_selection: true,
            tab_width: 4,
        });
        store.macros(Action::Save(next.clone())).unwrap();
        next.shortcut = Some("cmd-alt-9".into());
        store
            .macros(Action::Shortcut {
                name: next.name.clone(),
                key: next.shortcut.clone(),
            })
            .unwrap();
        assert!(
            store
                .macros(Action::Shortcut {
                    name: old.name.clone(),
                    key: next.shortcut.clone()
                })
                .is_err()
        );
        drop(store);
        let store = Store::open(dir.path().into()).unwrap().store;
        assert_eq!(store.macros(Action::List).unwrap(), vec![old, next]);
    }
}
