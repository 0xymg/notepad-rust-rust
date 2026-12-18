//! Editor preferences are independent of draft recovery and contain no document data.
use super::*;
use std::collections::BTreeMap;
use std::io::{Read, Write};

const FILE: &str = "preferences-v1.json";
const MAX_BYTES: u64 = 8192;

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
        match self {
            Self::Menlo => "Menlo",
            Self::Monaco => "Monaco",
            Self::Courier => "Courier",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub appearance: Appearance,
    pub font: Typeface,
    pub size: u8,
    pub indent: u8,
    pub hard_tabs: bool,
    pub numbers: bool,
    pub whitespace: bool,
    pub toolbar: bool,
    pub large_icons: bool,
    pub status_bar: bool,
    pub hide_single: bool,
    pub close_buttons: bool,
    pub auto_complete: bool,
    pub completion_min: u8,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            appearance: Appearance::System,
            font: Typeface::Menlo,
            size: 13,
            indent: 4,
            hard_tabs: false,
            numbers: true,
            whitespace: false,
            toolbar: true,
            large_icons: false,
            status_bar: true,
            hide_single: false,
            close_buttons: true,
            auto_complete: true,
            completion_min: 3,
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

    fn validate(self) -> io::Result<Self> {
        if !(1..=5).contains(&self.completion_min)
            || !(Self::MIN..=Self::MAX).contains(&self.size)
            || !matches!(self.indent, 2 | 4 | 8)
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

    pub fn shortcuts(&self) -> io::Result<BTreeMap<String, String>> {
        self.read_options("shortcuts-v1.json")
    }

    pub fn save_shortcuts(&self, shortcuts: &BTreeMap<String, String>) -> io::Result<()> {
        self.write_options("shortcuts-v1.json", shortcuts)
    }

    fn read_options<T: serde::de::DeserializeOwned + Default>(&self, name: &str) -> io::Result<T> {
        self.read_bounded(name, MAX_BYTES)
    }

    fn read_bounded<T: serde::de::DeserializeOwned + Default>(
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

    fn write_bounded(&self, name: &str, data: &impl Serialize, limit: u64) -> io::Result<()> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_storage_and_old_preferences() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().to_owned()).unwrap().store;
        let old: Preferences = serde_json::from_str(r#"{"size":14}"#).unwrap();
        assert_eq!(old.completion_min, 3);
        assert!(old.auto_complete);
        let mut data = vec![UserLanguage {
            name: "Örnek".into(),
            keywords: "name ".repeat(2000),
            ..Default::default()
        }];
        store.save_languages(&data).unwrap();
        assert_eq!(store.languages().unwrap(), data);
        data[0].keywords = "x".repeat(LANGUAGE_BYTES as usize);
        assert!(store.save_languages(&data).is_err());
        assert_eq!(store.languages().unwrap()[0].name, "Örnek");
    }

    #[test]
    fn custom_shortcuts_remain_separate_from_preferences() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().to_owned()).unwrap().store;
        let custom = BTreeMap::from([("rspad::ZoomIn".to_owned(), "ctrl-shift-i".to_owned())]);
        store.save_shortcuts(&custom).unwrap();
        store.save_preferences(Preferences::default()).unwrap();
        assert_eq!(store.shortcuts().unwrap(), custom);
        assert!(
            store
                .save_shortcuts(&BTreeMap::from([("name".into(), "a".repeat(9000))]))
                .is_err()
        );
        assert_eq!(store.shortcuts().unwrap(), custom);
    }

    #[test]
    fn settings_survive_disabling_recovery() {
        let dir = tempfile::tempdir().unwrap();
        let open = || Store::open(dir.path().to_owned()).unwrap().store;
        let store = open();
        assert_eq!(store.preferences().unwrap(), Preferences::default());
        let prefs = Preferences {
            appearance: Appearance::Dark,
            size: 16,
            font: Typeface::Monaco,
            numbers: false,
            indent: 2,
            hard_tabs: true,
            whitespace: true,
            toolbar: false,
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
            r#"{"indent":3}"#,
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
