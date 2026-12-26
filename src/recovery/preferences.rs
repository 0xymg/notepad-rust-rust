//! Editor preferences are independent of draft recovery and contain no document data.
use super::*;
use std::collections::BTreeMap;
use std::io::{Read, Write};

const FILE: &str = "preferences-v1.json";
const MAX_BYTES: u64 = 8192;
const SHORTCUT_BYTES: u64 = 64 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

impl Appearance {
    pub fn dark(self, system_dark: bool) -> bool {
        match self {
            Self::System => system_dark,
            Self::Light => false,
            Self::Dark => true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Typeface {
    #[default]
    Menlo,
    Monaco,
    Courier,
}

impl Typeface {
    pub fn name(self) -> &'static str {
        // The first ones come from the same design, Bitstream Vera.
        let names = if cfg!(target_os = "linux") {
            ["DejaVu Sans Mono", "Noto Sans Mono", "Liberation Mono"]
        } else {
            ["Menlo", "Monaco", "Courier"]
        };
        names[self as usize]
    }
}

pub use crate::encoding::Encoding as NewEncoding;

pub mod desktop;
mod editor;
mod printing;
pub use editor::{Indentation, Language, LanguageIndents, NewEnding, TabLayout};
pub use printing::{PrintColor, PrintField, PrintSettings};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub appearance: Appearance,
    pub turkish: bool,
    pub custom_ui: bool,
    pub font: Typeface,
    pub size: u8,
    pub indent: u8,
    pub hard_tabs: bool,
    pub numbers: bool,
    pub whitespace: bool,
    pub symbols: u8,
    pub smart_highlight: bool,
    pub smart_other: bool,
    pub smart_whole: bool,
    pub smart_case: bool,
    pub smart_use_find: bool,
    pub match_tags: bool,
    pub tag_attributes: bool,
    pub toolbar: bool,
    pub backup_on_save: bool,
    pub simple_backup: bool,
    pub large_limit_mib: u16,
    // Preserve zero as the disabled state for older readers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled_limit_mib: Option<u16>,
    pub limit_syntax: bool,
    pub limit_completion: bool,
    pub limit_highlighting: bool,
    pub first_line_title: bool,
    pub recovery_seconds: u8,
    pub confirm_save_all: bool,
    pub reverse_date: bool,
    pub printing: PrintSettings,
    pub large_icons: bool,
    pub status_bar: bool,
    pub hide_single: bool,
    pub close_buttons: bool,
    pub auto_complete: bool,
    pub auto_pairs: u8,
    pub custom_pairs: [[char; 2]; 3],
    pub auto_reload: bool,
    pub reload_tail: bool,
    pub completion_min: u8,
    pub list_ext: bool,
    pub list_path: bool,
    pub hide_tabs: bool,
    pub lock_tabs: bool,
    pub double_close: bool,
    pub compact_tabs: bool,
    pub active_stripe: bool,
    pub indent_guides: bool,
    pub smart_indent: bool,
    pub focused_line: bool,
    pub new_encoding: NewEncoding,
    pub new_language: Language,
    pub new_ending: NewEnding,
    pub language_indents: LanguageIndents,
    pub virtual_space: bool,
    pub caret_width: u8,
    pub blink_ms: u16,
    pub edge_column: u16,
    pub scroll_beyond: bool,
    pub align_wrap: bool,
    pub tab_layout: TabLayout,
    pub tab_preview: bool,
    pub switcher: bool,
    pub switcher_mru: bool,
    pub new_wrap: bool,
    pub recent_limit: u8,
    pub recent_name_only: bool,
    pub find_selection: bool,
    pub find_word: bool,
    pub find_directory: bool,
    pub find_stay_open: bool,
    pub result_limit: usize,
    pub find_mono: bool,
    pub one_result_per_line: bool,
    pub prefer_disk: bool,
    pub purge_results: bool,
    pub wrap_results: bool,
    pub completion_keywords: bool,
    pub completion_words: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            appearance: Appearance::System,
            turkish: false,
            custom_ui: false,
            font: Typeface::Menlo,
            size: 13,
            indent: 4,
            hard_tabs: false,
            numbers: true,
            whitespace: false,
            symbols: 0,
            smart_highlight: true,
            smart_other: true,
            smart_whole: true,
            smart_case: false,
            smart_use_find: false,
            match_tags: true,
            tag_attributes: false,
            toolbar: true,
            backup_on_save: false,
            simple_backup: false,
            large_limit_mib: 0,
            disabled_limit_mib: None,
            limit_syntax: true,
            limit_completion: true,
            limit_highlighting: true,
            first_line_title: false,
            recovery_seconds: 5,
            confirm_save_all: false,
            reverse_date: false,
            printing: PrintSettings::default(),
            large_icons: false,
            status_bar: true,
            hide_single: false,
            close_buttons: true,
            auto_complete: true,
            auto_pairs: 31,
            custom_pairs: [['\0'; 2]; 3],
            auto_reload: false,
            reload_tail: false,
            completion_min: 3,
            list_ext: true,
            list_path: false,
            hide_tabs: false,
            lock_tabs: false,
            double_close: false,
            compact_tabs: false,
            active_stripe: true,
            indent_guides: true,
            smart_indent: true,
            focused_line: false,
            new_encoding: NewEncoding::Utf8,
            new_language: Language::default(),
            new_ending: NewEnding::Lf,
            language_indents: LanguageIndents::default(),
            virtual_space: false,
            caret_width: 1,
            blink_ms: 500,
            edge_column: 0,
            scroll_beyond: true,
            align_wrap: true,
            tab_layout: TabLayout::Single,
            tab_preview: true,
            switcher: true,
            switcher_mru: true,
            new_wrap: false,
            recent_limit: 20,
            recent_name_only: false,
            find_selection: true,
            find_word: false,
            find_directory: false,
            find_stay_open: false,
            result_limit: 500,
            find_mono: false,
            one_result_per_line: true,
            prefer_disk: true,
            purge_results: false,
            wrap_results: false,
            completion_keywords: true,
            completion_words: true,
        }
    }
}

impl Preferences {
    pub const MIN: u8 = 10;
    pub const MAX: u8 = 32;

    pub fn zoom(&mut self, step: i8) {
        self.size = self
            .size
            .saturating_add_signed(step)
            .clamp(Self::MIN, Self::MAX);
    }

    pub fn limit_field_mib(self) -> u16 {
        if self.large_limit_mib == 0 {
            self.disabled_limit_mib.unwrap_or(1)
        } else {
            self.large_limit_mib
        }
    }

    pub fn restrict(self, bytes: usize) -> bool {
        self.large_limit_mib != 0 && bytes >= usize::from(self.large_limit_mib) * 1024 * 1024
    }
    fn validate(self) -> io::Result<Self> {
        if self.large_limit_mib > 2046
            || self
                .disabled_limit_mib
                .is_some_and(|n| !(1..=2046).contains(&n))
            || !matches!(self.recovery_seconds, 1 | 5 | 10 | 30 | 60)
            || !self.printing.is_valid()
            || !(1..=4).contains(&self.caret_width)
            || !matches!(self.blink_ms, 0 | 250 | 500 | 750 | 1000)
            || self.edge_column > 512
            || self.auto_pairs & !63 != 0
            || (!self.completion_keywords && !self.completion_words)
            || self.recent_limit > 30
            || !matches!(self.result_limit, 100 | 500 | 1000 | 5000)
            || !(1..=9).contains(&self.completion_min)
            || !(Self::MIN..=Self::MAX).contains(&self.size)
            || !(1..=16).contains(&self.indent)
        {
            return Err(io::Error::other("Invalid editor preferences"));
        }
        Ok(self)
    }
}

/// Literal tokens for a user-defined language. No executable patterns.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UserLanguage {
    pub name: String,
    pub extensions: String,
    pub keywords: String,
    pub line_comment: String,
    pub block_start: String,
    pub block_end: String,
    pub function_word: String,
    pub ignore_case: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grammar: Option<UserLanguageGrammar>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub numbers: Option<UserNumbers>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UserNumbers {
    /// Prefix 1/2, extras 1/2, suffix 1/2, range.
    pub lists: [Vec<String>; 7],
    pub decimal_separator: u8,
}

impl UserLanguage {
    pub fn decimal_separator(&self) -> u8 {
        self.numbers
            .as_ref()
            .map(|n| n.decimal_separator)
            .or_else(|| self.grammar.as_ref().map(|g| g.decimal_separator))
            .unwrap_or_default()
    }
}

/// Structured rules from a Notepad++ UDL 2.x definition.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UserLanguageGrammar {
    pub keywords: [Vec<String>; 8],
    pub prefix: [bool; 8],
    pub operators: [Vec<String>; 2],
    /// Repeated opener/closer markers pair by index. Grouped alternatives do not.
    pub paired_delimiters: [bool; 8],
    pub comments: [Vec<String>; 5],
    pub delimiters: [[Vec<String>; 3]; 8],
    pub folders: [[Vec<String>; 3]; 3],
    pub styles: BTreeMap<String, UserTokenStyle>,
    pub fold_comments: bool,
    pub fold_compact: bool,
    pub pure_line_comment: u8,
    pub decimal_separator: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UserTokenStyle {
    pub foreground: Option<u32>,
    pub background: Option<u32>,
    pub font: Option<u8>,
    pub nesting: u32,
}

const LANGUAGES: &str = "languages-v1.json";
const LANGUAGE_BYTES: u64 = 512 * 1024;

impl Store {
    pub fn languages(&self) -> io::Result<Vec<UserLanguage>> {
        self.read_bounded(LANGUAGES, LANGUAGE_BYTES)
    }

    pub fn save_languages(&self, entries: &[UserLanguage]) -> io::Result<()> {
        self.write_bounded(LANGUAGES, &entries, LANGUAGE_BYTES)
    }

    pub fn preferences(&self) -> io::Result<Preferences> {
        self.read_options::<Preferences>(FILE)?.validate()
    }

    pub fn ui_pack(&self) -> io::Result<String> {
        self.read_bounded("interface-v1.json", 1024 * 1024)
    }
    pub fn save_ui_pack(&self, pack: &str) -> io::Result<()> {
        self.write_bounded("interface-v1.json", &pack, 1024 * 1024)
    }
    pub fn language_xml(&self) -> io::Result<BTreeMap<String, String>> {
        self.read_bounded("language-xml-v1.json", 16 * 1024 * 1024)
    }
    pub fn save_language_xml(&self, xml: &BTreeMap<String, String>) -> io::Result<()> {
        self.write_bounded("language-xml-v1.json", xml, 16 * 1024 * 1024)
    }
    pub fn commands(&self) -> io::Result<BTreeMap<String, String>> {
        self.read_bounded("commands-v1.json", 64 * 1024)
    }

    pub fn save_commands(&self, commands: &BTreeMap<String, String>) -> io::Result<()> {
        self.write_bounded("commands-v1.json", commands, 64 * 1024)
    }

    pub fn shortcuts(&self) -> io::Result<BTreeMap<String, String>> {
        self.read_bounded("shortcuts-v1.json", SHORTCUT_BYTES)
    }

    pub fn save_shortcuts(&self, shortcuts: &BTreeMap<String, String>) -> io::Result<()> {
        self.write_bounded("shortcuts-v1.json", shortcuts, SHORTCUT_BYTES)
    }

    fn read_options<T: serde::de::DeserializeOwned + Default>(&self, name: &str) -> io::Result<T> {
        self.read_bounded(name, MAX_BYTES)
    }

    pub(super) fn read_bounded<T: serde::de::DeserializeOwned + Default>(
        &self,
        name: &str,
        limit: u64,
    ) -> io::Result<T> {
        let file = match File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(self.dir.join(name))
        {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(T::default()),
            Err(e) => return Err(e),
        };
        if !file.metadata()?.is_file() {
            return Err(io::Error::other("Invalid settings file"));
        }
        let mut bytes = vec![];
        file.take(limit + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > limit {
            return Err(io::Error::other("Settings file too large"));
        }
        Ok(serde_json::from_slice(&bytes)?)
    }

    pub fn save_preferences(&self, prefs: Preferences) -> io::Result<()> {
        self.write_options(FILE, &prefs.validate()?)
    }

    fn write_options(&self, name: &str, data: &impl Serialize) -> io::Result<()> {
        self.write_bounded(name, data, MAX_BYTES)
    }

    pub(super) fn write_bounded(
        &self,
        name: &str,
        data: &impl Serialize,
        limit: u64,
    ) -> io::Result<()> {
        let bytes = serde_json::to_vec(data)?;
        if bytes.len() as u64 > limit {
            return Err(io::Error::other("Settings file too large"));
        }
        let mut tmp = NamedTempFile::new_in(&self.dir)?;
        tmp.write_all(&bytes)?;
        tmp.persist(self.dir.join(name))?;
        Ok(())
    }
}

/// One reviewed change across the three shortcut files. Prepare all files
/// before publishing any of them, including rollback copies for rename errors.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bindings {
    pub commands: BTreeMap<String, String>,
    pub shortcuts: BTreeMap<String, String>,
    pub macros: Vec<super::macros::Saved>,
}

impl Store {
    pub fn apply_bindings(&self, before: &Bindings, next: &Bindings) -> io::Result<()> {
        use super::macros;
        let _guard = self
            .macro_lock
            .lock()
            .map_err(|_| io::Error::other("Macro store unavailable"))?;
        let current = Bindings {
            commands: self.commands()?,
            shortcuts: self.shortcuts()?,
            macros: self.read_bounded(macros::FILE, macros::MAX_FILE)?,
        };
        if &current != before {
            return Err(io::Error::other(
                "Settings changed. Review the changes again.",
            ));
        }
        macros::validate(&next.macros)?;
        let mut pending = Vec::new();
        let mut stage = |name: &str, old: Vec<u8>, new: Vec<u8>, limit: u64| -> io::Result<()> {
            if old == new {
                return Ok(());
            }
            if new.len() as u64 > limit {
                return Err(io::Error::other("Settings file too large"));
            }
            let prepare = |data: &[u8]| -> io::Result<NamedTempFile> {
                let mut file = NamedTempFile::new_in(&self.dir)?;
                file.write_all(data)?;
                file.as_file().sync_all()?;
                Ok(file)
            };
            let path = self.dir.join(name);
            let backup = if path.try_exists()? {
                Some(prepare(&old)?)
            } else {
                None
            };
            pending.push((path, backup, prepare(&new)?));
            Ok(())
        };
        stage(
            "commands-v1.json",
            serde_json::to_vec(&before.commands)?,
            serde_json::to_vec(&next.commands)?,
            64 * 1024,
        )?;
        stage(
            "shortcuts-v1.json",
            serde_json::to_vec(&before.shortcuts)?,
            serde_json::to_vec(&next.shortcuts)?,
            SHORTCUT_BYTES,
        )?;
        stage(
            macros::FILE,
            serde_json::to_vec(&before.macros)?,
            serde_json::to_vec(&next.macros)?,
            macros::MAX_FILE,
        )?;
        let mut applied: Vec<(std::path::PathBuf, Option<NamedTempFile>)> = Vec::new();
        for (path, backup, temp) in pending {
            if let Err(error) = temp.persist(&path) {
                for (file, old) in applied.into_iter().rev() {
                    if let Some(old) = old {
                        old.persist(file)?;
                    } else {
                        std::fs::remove_file(file)?;
                    }
                }
                return Err(error.error);
            }
            applied.push((path, backup));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::Bindings;
    #[test]
    fn binding_import_rejects_stale_or_invalid_batches_before_writing() {
        let dir = tempfile::tempdir().unwrap();
        let store = super::Store::open(dir.path().to_owned()).unwrap().store;
        let before = Bindings::default();
        let mut next = before.clone();
        next.commands
            .insert("Example".into(), "/bin/echo test".into());
        next.shortcuts
            .insert("nrr.run.Example".into(), "cmd-f12".into());
        next.macros.push(crate::recovery::macros::Saved {
            name: "Select".into(),
            shortcut: None,
            steps: vec![],
        });
        assert!(store.apply_bindings(&before, &next).is_err());
        assert_eq!(store.commands().unwrap(), before.commands);
        next.macros[0]
            .steps
            .push(crate::recovery::macros::Step::Move {
                motion: crate::recovery::macros::Motion::All,
                extend: false,
            });
        store.apply_bindings(&before, &next).unwrap();
        assert!(store.apply_bindings(&before, &before).is_err());
        assert_eq!(store.commands().unwrap(), next.commands);
        assert_eq!(store.shortcuts().unwrap(), next.shortcuts);
        assert_eq!(
            store.macros(crate::recovery::macros::Action::List).unwrap(),
            next.macros
        );
        store.apply_bindings(&next, &before).unwrap();
        assert!(store.shortcuts().unwrap().is_empty());
    }

    use super::*;

    #[test]
    fn language_storage_and_old_preferences() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().to_owned()).unwrap().store;
        let old: Preferences = serde_json::from_str(r#"{"size":14}"#).unwrap();
        assert_eq!(old.completion_min, 3);
        assert!(old.auto_complete);
        let legacy: UserLanguage =
            serde_json::from_str(r#"{"name":"Legacy","keywords":"if else"}"#).unwrap();
        assert!(legacy.grammar.is_none());
        assert_eq!(legacy.decimal_separator(), 0);
        let imported: UserLanguage =
            serde_json::from_str(r#"{"name":"old","grammar":{"decimal_separator":1}}"#).unwrap();
        assert_eq!(imported.decimal_separator(), 1);
        assert_eq!(imported.grammar.unwrap().paired_delimiters, [false; 8]);
        let mut data = vec![UserLanguage {
            name: "Örnek".into(),
            keywords: "name ".repeat(2000),
            ..Default::default()
        }];
        let mut grammar = UserLanguageGrammar::default();
        grammar.keywords[0].push("end if".into());
        grammar.styles.insert(
            "KEYWORDS1".into(),
            UserTokenStyle {
                foreground: Some(0x10ff15),
                ..Default::default()
            },
        );
        grammar.paired_delimiters[1] = true;
        data[0].grammar = Some(grammar);
        let mut numbers = UserNumbers {
            decimal_separator: 2,
            ..Default::default()
        };
        numbers.lists[1].push("0x".into());
        numbers.lists[6].push("..".into());
        data[0].numbers = Some(numbers);
        store.save_languages(&data).unwrap();
        assert_eq!(store.languages().unwrap(), data);
        data[0].keywords = "x".repeat(LANGUAGE_BYTES as usize);
        assert!(store.save_languages(&data).is_err());
        assert_eq!(store.languages().unwrap()[0].name, "Örnek");
    }

    #[test]
    fn all_new_document_encodings_are_supported_by_the_writer() {
        for encoding in [
            NewEncoding::Utf8,
            NewEncoding::Utf8Bom,
            NewEncoding::Utf16Be,
            NewEncoding::Utf16Le,
            NewEncoding::Western,
            NewEncoding::Turkish,
        ] {
            let bytes = crate::files::encode("Test", encoding.label()).unwrap();
            assert!(!bytes.is_empty());
        }
        assert_eq!(
            crate::files::encode("A", NewEncoding::Utf16Le.label()).unwrap(),
            [255, 254, 65, 0]
        );
        assert_eq!(
            crate::files::encode("A", NewEncoding::Utf16Be.label()).unwrap(),
            [254, 255, 0, 65]
        );
    }

    #[test]
    fn language_imports_survive_restart_and_refuse_oversized_replacements() {
        let dir = tempfile::tempdir().unwrap();
        let data = BTreeMap::from([
            ("api/rust".to_string(), "<NotepadPlus/>".to_string()),
            ("list/python".to_string(), "İzmir".to_string()),
        ]);
        {
            let store = Store::open(dir.path().to_owned()).unwrap().store;
            assert!(store.language_xml().unwrap().is_empty());
            store.save_language_xml(&data).unwrap();
        }
        let store = Store::open(dir.path().to_owned()).unwrap().store;
        assert_eq!(store.language_xml().unwrap(), data);
        assert!(
            store
                .save_language_xml(&BTreeMap::from([(
                    "api/test".into(),
                    "a".repeat(16 * 1024 * 1024)
                )]))
                .is_err()
        );
        assert_eq!(store.language_xml().unwrap(), data);
        assert!(store.languages().unwrap().is_empty());
    }

    #[test]
    fn commands_are_local_and_bounded() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().to_owned()).unwrap().store;
        let saved = BTreeMap::from([(
            "Reveal".to_owned(),
            "/usr/bin/open -R $(FULL_CURRENT_PATH)".to_owned(),
        )]);
        assert!(store.commands().unwrap().is_empty());
        store.save_commands(&saved).unwrap();
        assert!(
            store
                .save_commands(&BTreeMap::from([("Large".into(), "a".repeat(65536))]))
                .is_err()
        );
        assert_eq!(store.commands().unwrap(), saved);
        assert!(store.shortcuts().unwrap().is_empty());
    }

    #[test]
    fn custom_shortcuts_remain_separate_from_preferences() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().to_owned()).unwrap().store;
        let mut custom = BTreeMap::from([("rspad::ZoomIn".to_owned(), "ctrl-shift-i".to_owned())]);
        for i in 0..400 {
            custom.insert(format!("command-{i:04}"), "ctrl-shift-x".to_owned());
        }
        assert!(serde_json::to_vec(&custom).unwrap().len() > MAX_BYTES as usize);
        store.save_shortcuts(&custom).unwrap();
        store.save_preferences(Preferences::default()).unwrap();
        assert_eq!(store.shortcuts().unwrap(), custom);
        assert!(
            store
                .save_shortcuts(&BTreeMap::from([(
                    "name".into(),
                    "a".repeat(SHORTCUT_BYTES as usize)
                )]))
                .is_err()
        );
        assert_eq!(store.shortcuts().unwrap(), custom);
    }

    #[test]
    fn old_search_preferences_preserve_disk_results_and_history() {
        let mut old = serde_json::to_value(Preferences::default()).unwrap();
        for key in ["prefer_disk", "purge_results", "wrap_results"] {
            old.as_object_mut().unwrap().remove(key).unwrap();
        }
        let prefs: Preferences = serde_json::from_value(old).unwrap();
        assert!(prefs.prefer_disk);
        assert!(!prefs.purge_results && !prefs.wrap_results);
    }

    #[test]
    fn settings_survive_disabling_recovery() {
        let dir = tempfile::tempdir().unwrap();
        let open = || Store::open(dir.path().to_owned()).unwrap().store;
        let store = open();
        assert_eq!(store.preferences().unwrap(), Preferences::default());
        let prefs = Preferences {
            appearance: Appearance::Dark,
            prefer_disk: false,
            first_line_title: true,
            recovery_seconds: 10,
            limit_syntax: false,
            limit_completion: false,
            limit_highlighting: false,
            purge_results: true,
            wrap_results: true,
            size: 16,
            font: Typeface::Monaco,
            numbers: false,
            indent: 2,
            turkish: true,
            hard_tabs: true,
            whitespace: true,
            symbols: 7,
            smart_highlight: false,
            smart_other: false,
            smart_whole: false,
            smart_case: true,
            smart_use_find: true,
            match_tags: false,
            tag_attributes: true,
            toolbar: false,
            lock_tabs: true,
            new_encoding: NewEncoding::Utf16Le,
            new_wrap: true,
            list_path: true,
            find_stay_open: true,
            find_mono: true,
            completion_min: 9,
            auto_reload: true,
            reload_tail: true,
            auto_pairs: 63,
            custom_pairs: [['«', '»'], ['「', '」'], ['\0'; 2]],
            completion_keywords: false,
            recent_limit: 30,
            ..Default::default()
        };
        store.save_preferences(prefs).unwrap();
        store.set_enabled(1, false).unwrap();
        drop(store);
        assert_eq!(open().preferences().unwrap(), prefs);
        assert_eq!(
            fs::metadata(dir.path().join(FILE))
                .unwrap()
                .permissions()
                .mode()
                & 0o077,
            0
        );
    }

    #[test]
    fn disabled_limit_round_trips_without_enabling_restrictions() {
        let dir = tempfile::tempdir().unwrap();
        let open = || Store::open(dir.path().to_owned()).unwrap().store;
        let prefs = Preferences {
            disabled_limit_mib: Some(2046),
            ..Default::default()
        };
        open().save_preferences(prefs).unwrap();
        for n in [0, 2047] {
            assert!(
                open()
                    .save_preferences(Preferences {
                        disabled_limit_mib: Some(n),
                        ..prefs
                    })
                    .is_err()
            );
        }
        let saved = open().preferences().unwrap();
        assert_eq!(saved.limit_field_mib(), 2046);
        assert!(!saved.restrict(usize::MAX));
        open().save_preferences(Preferences::default()).unwrap();
        assert_eq!(open().preferences().unwrap().limit_field_mib(), 1);
    }

    #[test]
    fn recovery_interval_and_feature_defaults_are_backward_compatible() {
        let p: Preferences = serde_json::from_str(r#"{"large_limit_mib":2}"#).unwrap();
        assert_eq!(p.recovery_seconds, 5);
        assert!(p.limit_highlighting && p.limit_completion && p.limit_syntax);
        assert!(!p.first_line_title);
        for n in [0, 1, 2, 5, 10, 30, 60, 61] {
            let custom = Preferences {
                recovery_seconds: n,
                ..p
            };
            assert_eq!(custom.validate().is_ok(), matches!(n, 1 | 5 | 10 | 30 | 60));
        }
    }

    #[test]
    fn settings_validate_and_default_missing_fields() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().to_owned()).unwrap().store;
        let path = dir.path().join(FILE);
        fs::write(&path, br#"{"size":17}"#).unwrap();
        let expected = Preferences {
            size: 17,
            ..Default::default()
        };
        assert_eq!(store.preferences().unwrap(), expected);
        assert!(
            store
                .save_preferences(Preferences {
                    indent: 0,
                    ..expected
                })
                .is_err()
        );
        assert_eq!(store.preferences().unwrap(), expected);
        for bad in [
            r#"{"size":0}"#,
            r#"{"new_encoding":"unknown"}"#,
            r#"{"completion_min":10}"#,
            r#"{"completion_keywords":false,"completion_words":false}"#,
            r#"{"recent_limit":31}"#,
            r#"{"caret_width":7}"#,
            r#"{"blink_ms":1}"#,
            r#"{"edge_column":513}"#,
            r#"{"indent":0}"#,
            r#"{"font":"Bad"}"#,
            "broken",
        ] {
            fs::write(&path, bad).unwrap();
            assert!(store.preferences().is_err());
        }
        fs::write(&path, vec![b' '; MAX_BYTES as usize + 1]).unwrap();
        assert!(store.preferences().is_err());
    }

    #[test]
    fn zoom_and_appearance_limits() {
        let mut prefs = Preferences::default();
        for _ in 0..100 {
            prefs.zoom(1);
        }
        assert_eq!(prefs.size, Preferences::MAX);
        for _ in 0..100 {
            prefs.zoom(-1);
        }
        assert_eq!(prefs.size, Preferences::MIN);
        for system in [false, true] {
            assert_eq!(Appearance::System.dark(system), system);
            assert!(Appearance::Dark.dark(system));
            assert!(!Appearance::Light.dark(system));
        }
    }
}
