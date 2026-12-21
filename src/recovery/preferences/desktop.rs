//! Desktop-specific options are separate from portable, copyable preferences.
use super::*;
const LOCAL: &str = "desktop-v1.json";
const PORTABLE: &str = "NotepadRR-settings-v1.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Item {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Upper,
    Lower,
    Random,
    Search,
    Pin,
    NewWindow,
    OtherWindow,
    Move,
    Clone,
    Color,
    Close,
}

pub const EDITOR: &[Item] = &[
    Item::Undo,
    Item::Redo,
    Item::Cut,
    Item::Copy,
    Item::Paste,
    Item::SelectAll,
    Item::Upper,
    Item::Lower,
    Item::Random,
    Item::Search,
];
pub const TABS: &[Item] = &[
    Item::Pin,
    Item::NewWindow,
    Item::OtherWindow,
    Item::Move,
    Item::Clone,
    Item::Color,
    Item::Close,
];

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Directory {
    #[default]
    Current,
    Last,
    Fixed(PathBuf),
}
#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Engine {
    #[default]
    DuckDuckGo,
    Google,
    Yahoo,
    StackOverflow,
    Custom(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub directory: Directory,
    pub last: Option<PathBuf>,
    pub new_window: bool,
    pub pair: [char; 2],
    pub multiline: bool,
    pub word_chars: String,
    pub print_templates: [String; 6],
    pub links: bool,
    pub cloud: Option<PathBuf>,
    pub backups: Option<PathBuf>,
    pub engine: Engine,
    pub proxy: Option<String>,
    #[serde(deserialize_with = "read_editor")]
    pub editor: Vec<Item>,
    #[serde(deserialize_with = "read_tabs")]
    pub tabs: Vec<Item>,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            directory: Directory::Current,
            last: None,
            new_window: false,
            pair: ['(', ')'],
            multiline: false,
            word_chars: String::new(),
            print_templates: Default::default(),
            links: false,
            cloud: None,
            backups: None,
            engine: Engine::default(),
            proxy: None,
            editor: EDITOR[..6].to_vec(),
            tabs: TABS.to_vec(),
        }
    }
}

fn valid_layout(items: &[Item], allowed: &[Item]) -> bool {
    !items.is_empty()
        && items.len() <= allowed.len()
        && items
            .iter()
            .enumerate()
            .all(|(i, x)| allowed.contains(x) && !items[..i].contains(x))
}
// Corrupt layout data must not change the backup destination or proxy.
fn read_layout<'de, D: serde::Deserializer<'de>>(
    data: D,
    allowed: &[Item],
    fallback: &[Item],
) -> Result<Vec<Item>, D::Error> {
    let value = serde_json::Value::deserialize(data)?;
    Ok(serde_json::from_value::<Vec<Item>>(value)
        .ok()
        .filter(|v| valid_layout(v, allowed))
        .unwrap_or_else(|| fallback.to_vec()))
}
fn read_editor<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Item>, D::Error> {
    read_layout(d, EDITOR, &EDITOR[..6])
}
fn read_tabs<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Item>, D::Error> {
    read_layout(d, TABS, TABS)
}
impl Options {
    // A copy destination need not appear in recent documents. Use recents
    // only when the user has never recorded a last directory.
    pub fn use_last_directory(&mut self, recent: Option<&Path>) {
        self.directory = Directory::Last;
        if self.last.is_none()
            && let Some(file) = recent
        {
            self.remember_directory(file);
        }
    }

    pub fn remember_directory(&mut self, file: &Path) {
        if self.directory == Directory::Last
            && let Some(parent) = file.parent().filter(|p| p.is_absolute())
        {
            self.last = Some(parent.to_owned());
        }
    }

    pub fn folder(&self, current: Option<&Path>) -> Option<PathBuf> {
        let active = current.and_then(Path::parent);
        match &self.directory {
            Directory::Current => active,
            Directory::Last => self.last.as_deref().or(active),
            Directory::Fixed(path) => Some(path.as_path()),
        }
        .map(Path::to_owned)
    }
    pub fn proxy_parts(&self) -> io::Result<Option<(&str, u16)>> {
        let Some(address) = self.proxy.as_deref() else {
            return Ok(None);
        };
        let invalid = || io::Error::other("Enter a proxy as host:port without credentials");
        let (host, port) = address.rsplit_once(':').ok_or_else(invalid)?;
        if host.is_empty()
            || host.len() > 253
            || host.split('.').any(|part| {
                part.is_empty()
                    || part.len() > 63
                    || part.starts_with('-')
                    || part.ends_with('-')
                    || !part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
            })
            || !port.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(invalid());
        }
        Ok(Some((
            host,
            port.parse::<u16>()
                .ok()
                .filter(|v| *v != 0)
                .ok_or_else(invalid)?,
        )))
    }
    fn validate(&self) -> io::Result<()> {
        self.proxy_parts()?;
        if self
            .print_templates
            .iter()
            .any(|v| v.len() > 512 || v.chars().any(char::is_control))
        {
            return Err(io::Error::other(
                "Print fields must be single lines up to 512 bytes",
            ));
        }
        if self.pair.iter().any(|c| c.is_control())
            || self.word_chars.chars().count() > 64
            || self.word_chars.chars().any(char::is_whitespace)
            || [&self.last, &self.cloud, &self.backups]
                .into_iter()
                .flatten()
                .any(|p| !p.is_absolute())
            || matches!(&self.directory,Directory::Fixed(p) if !p.is_absolute())
        {
            return Err(io::Error::other("Invalid folder or delimiter settings"));
        }
        for (items, allowed) in [(&self.editor, EDITOR), (&self.tabs, TABS)] {
            if !valid_layout(items, allowed) {
                return Err(io::Error::other("Choose distinct commands for each menu"));
            }
        }
        Ok(())
    }
}

fn portable(parent: &Path) -> io::Result<PathBuf> {
    if !parent.is_absolute() || !parent.symlink_metadata()?.is_dir() {
        return Err(io::Error::other("Choose an existing settings directory"));
    }
    Ok(parent.join(PORTABLE))
}

impl Store {
    pub fn desktop(&self) -> io::Result<Options> {
        let options: Options = self.read_bounded(LOCAL, 65536)?;
        options.validate()?;
        Ok(options)
    }
    pub fn save_desktop(&self, options: &Options) -> io::Result<()> {
        options.validate()?;
        self.write_bounded(LOCAL, options, 65536)
    }
    // Only mirror the portable settings. Never send sessions, paths, commands or proxy options.
    pub fn read_portable(&self, parent: &Path) -> io::Result<Preferences> {
        let f = File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(portable(parent)?)?;
        if !f.metadata()?.is_file() {
            return Err(io::Error::other("Invalid settings file"));
        }
        let mut bytes = Vec::new();
        f.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(io::Error::other("Settings file too large"));
        }
        serde_json::from_slice::<Preferences>(&bytes)?.validate()
    }
    pub fn write_portable(
        &self,
        parent: &Path,
        prefs: Preferences,
        initial: bool,
    ) -> io::Result<()> {
        let path = portable(parent)?;
        let mut tmp = NamedTempFile::new_in(parent)?;
        tmp.write_all(&serde_json::to_vec(&prefs.validate()?)?)?;
        tmp.as_file().sync_all()?;
        if initial {
            tmp.persist_noclobber(path).map_err(|e| e.error)?;
        } else {
            tmp.persist(path).map_err(|e| e.error)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn directory_modes_keep_the_copy_destination_separate_from_recents() {
        let mut options = Options::default();
        let recent = Path::new("/documents/source.rs");
        options.use_last_directory(Some(recent));
        assert_eq!(options.folder(None).as_deref(), recent.parent());
        options.remember_directory(Path::new("/copies/İstanbul.rs"));
        for mode in [Directory::Current, Directory::Fixed("/fixed".into())] {
            options.directory = mode;
            options.remember_directory(Path::new("/elsewhere/test.rs"));
            options.use_last_directory(Some(recent));
            assert_eq!(options.folder(None).as_deref(), Some(Path::new("/copies")));
        }
        let mut cleared = Options::default();
        cleared.use_last_directory(None);
        assert_eq!(cleared.folder(None), None);
        assert_eq!(cleared.folder(Some(recent)).as_deref(), recent.parent());
    }

    #[test]
    fn last_directory_tracks_successful_copies_and_survives_restart() {
        let dir = tempfile::tempdir().unwrap();
        let profile = dir.path().join("profile");
        let file = dir.path().join("original.txt");
        let copy = dir.path().join("Kopya/İzmir.txt");
        let mut options = Options {
            directory: Directory::Last,
            ..Default::default()
        };
        options.remember_directory(&file);
        options.remember_directory(&copy);
        Store::open(profile.clone())
            .unwrap()
            .store
            .save_desktop(&options)
            .unwrap();
        let mut restored = Store::open(profile).unwrap().store.desktop().unwrap();
        assert_eq!(restored.folder(Some(&file)).as_deref(), copy.parent());
        restored.directory = Directory::Fixed(dir.path().to_owned());
        restored.remember_directory(&file);
        assert_eq!(restored.last.as_deref(), copy.parent());
        assert_eq!(restored.folder(Some(&copy)).as_deref(), file.parent());
        restored.directory = Directory::Current;
        assert_eq!(restored.folder(Some(&copy)).as_deref(), copy.parent());
    }

    #[test]
    fn desktop_restart_reset_and_portable_scope() {
        let d = tempfile::tempdir().unwrap();
        let profile = d.path().join("profile");
        let root = d.path().to_owned();
        let mut options = Options {
            directory: Directory::Last,
            last: Some(root.clone()),
            backups: Some(root.clone()),
            cloud: Some(root.clone()),
            new_window: true,
            engine: Engine::Google,
            proxy: Some("localhost:3128".into()),
            links: true,
            pair: ['«', '»'],
            multiline: true,
            word_chars: "-".into(),
            ..Options::default()
        };
        options.tabs.reverse();
        options.editor = vec![Item::Copy, Item::Random];
        let prefs = Preferences {
            large_limit_mib: 4,
            confirm_save_all: true,
            reverse_date: true,
            ..Preferences::default()
        };
        {
            let store = Store::open(profile.clone()).unwrap().store;
            store.save_desktop(&options).unwrap();
            store.save_preferences(prefs).unwrap();
            store.write_portable(&root, prefs, true).unwrap();
            assert!(
                store
                    .write_portable(&root, Preferences::default(), true)
                    .is_err()
            );
            assert!(
                !fs::read_to_string(root.join(PORTABLE))
                    .unwrap()
                    .contains("localhost")
            );
        }
        let store = Store::open(profile.clone()).unwrap().store;
        let restored = store.desktop().unwrap();
        assert_eq!(restored, options);
        assert_eq!(
            restored.folder(Some(Path::new("/tmp/a"))),
            Some(root.clone())
        );
        assert_eq!(restored.proxy_parts().unwrap(), Some(("localhost", 3128)));
        assert_eq!(store.read_portable(&root).unwrap(), prefs);
        assert_eq!(store.preferences().unwrap(), prefs);
        assert!(prefs.restrict(4 << 20));
        assert!(!prefs.restrict((4 << 20) - 1));
        for proxy in [
            "",
            "http://host:80",
            "name@host:80",
            "host:0",
            "h:99999",
            "host:42\n",
        ] {
            options.proxy = Some(proxy.into());
            assert!(store.save_desktop(&options).is_err());
        }
        for bad in [
            r#"{"editor":["Pin"]}"#,
            r#"{"tabs":["Pin","Pin"]}"#,
            r#"{"editor":[]}"#,
            r#"{"tabs":["invalid"]}"#,
        ] {
            let mut corrupted: serde_json::Value = serde_json::from_str(bad).unwrap();
            corrupted["proxy"] = "localhost:3128".into();
            fs::write(profile.join(LOCAL), corrupted.to_string()).unwrap();
            let recovered = store.desktop().unwrap();
            assert_eq!(recovered.tabs, TABS);
            assert_eq!(recovered.editor, EDITOR[..6]);
            assert_eq!(recovered.proxy_parts().unwrap(), Some(("localhost", 3128)));
        }
        store.save_desktop(&Options::default()).unwrap();
        store.save_preferences(Preferences::default()).unwrap();
        assert_eq!(store.desktop().unwrap(), Options::default());
        assert_eq!(store.preferences().unwrap(), Preferences::default());
        assert_eq!(store.desktop().unwrap().proxy_parts().unwrap(), None);
    }
}
