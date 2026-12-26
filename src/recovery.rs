//! Private, atomic checkpoints shared by native Rust editor views.
mod backup;
pub mod draft;
pub mod macros;
pub mod portable;
pub mod preferences;
pub mod projects;
pub mod styles;
use crate::document::Source;
use draft::Streamed;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::fmt::Display;
use std::fs::{self, File};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tempfile::NamedTempFile;

const CURRENT: &str = "session-v1.json";
const PREVIOUS: &str = "previous-v1.json";

#[derive(Serialize, Deserialize, Debug)]
pub struct Record<T> {
    pub file: Option<Source>,
    #[serde(default)]
    pub output_encoding: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub classic_mac: bool,
    #[serde(default)]
    pub crlf: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rtl: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manual_language: Option<String>,
    pub title: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab_color: Option<u8>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub read_only: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scroll_y: Option<f64>,
    pub wrap: bool,
    #[serde(default)]
    pub bookmarks: Vec<usize>,
    pub cursor: (u32, u32),
    // None means reopen from disk. An empty draft is a real edit.
    pub draft: Option<T>,
}

/// Indices follow the same tab order as Layout. A shared document has a
/// single record even when it appears in both tab groups.
#[derive(Serialize, Deserialize, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct TabGroups {
    pub right: Vec<usize>,
    pub shared: Vec<usize>,
    pub stacked: bool,
}

impl TabGroups {
    pub fn is_empty(&self) -> bool {
        !self.stacked && self.right.is_empty() && self.shared.is_empty()
    }
}

/// Pane references are positions in the original window's saved tab list.
/// A clone only needs its other viewport. Both sides share one draft.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub enum Layout {
    Split {
        left: usize,
        right: usize,
    },
    Clone {
        active_right: bool,
        cursor: (u32, u32),
        scroll_y: f64,
    },
}

#[derive(Serialize, Deserialize, Debug, Default)]
#[serde(bound(deserialize = "T: Deserialize<'de>"))]
pub struct Session<T> {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub windows: Vec<Session<T>>,
    #[serde(default)]
    pub recent: Vec<Recent>,
    #[serde(default)]
    pub projects: [Vec<PathBuf>; 3],
    #[serde(default)]
    pub workspaces: [projects::Workspace; 3],
    #[serde(default)]
    pub folders: Vec<PathBuf>,
    pub active: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<Layout>,
    #[serde(default, skip_serializing_if = "TabGroups::is_empty")]
    pub groups: TabGroups,
    pub tabs: Vec<Record<T>>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Recent {
    pub path: PathBuf,
    pub hint: String,
}

impl From<&Source> for Recent {
    fn from(file: &Source) -> Self {
        Self {
            path: file.path().to_owned(),
            hint: file.legacy_hint().into(),
        }
    }
}

pub struct Store {
    dir: PathBuf,
    lock: File,
    // Background snapshots can finish out of order, especially during quit.
    last: Mutex<u64>,
    macro_lock: Mutex<()>,
}

impl Drop for Store {
    fn drop(&mut self) {
        // A child spawned on another thread can still hold a duplicate until
        // exec. Release at the end of our ownership, before the final close.
        let _ = self.lock.unlock();
    }
}

pub struct Restored<T = String> {
    pub store: Store,
    pub session: Session<T>,
    pub fallback: bool,
    pub enabled: bool,
}

fn read<T: DeserializeOwned>(path: &Path) -> io::Result<Session<T>> {
    let session = serde_json::from_slice(&fs::read(path)?)?;
    validate_session(&session)?;
    Ok(session)
}

// A checkpoint must satisfy the same invariants as the reader before it can
// replace either recovery file, including on an explicit purge.
fn validate_session<T>(session: &Session<T>) -> io::Result<()> {
    let invalid = |session: &Session<T>| {
        session.active >= session.tabs.len().max(1)
            || session
                .tabs
                .iter()
                .any(|t| t.file.as_ref().is_some_and(|s| !s.path().is_absolute()))
    };
    if invalid(session)
        || session
            .windows
            .iter()
            .any(|w| !w.windows.is_empty() || invalid(w))
    {
        return Err(io::Error::other("Invalid session metadata"));
    }
    Ok(())
}

fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

impl Store {
    pub fn open(dir: PathBuf) -> io::Result<Restored> {
        Self::restore(dir)
    }

    /// Open the store with the drafts in a type of the caller, see [`draft::read`].
    pub fn restore<T: DeserializeOwned + Default>(dir: PathBuf) -> io::Result<Restored<T>> {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)?;
        if !dir.symlink_metadata()?.is_dir() {
            return Err(io::Error::other("Expected a private profile directory"));
        }
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
        let lock = File::options()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(dir.join("session.lock"))?;
        lock.try_lock()
            .map_err(|_| io::Error::other("Session is already in use"))?;
        let enabled = !dir.join("disabled").try_exists()?;
        let current = dir.join(CURRENT);
        let previous = dir.join(PREVIOUS);
        let mut fallback = false;
        let session = if !enabled || (!current.try_exists()? && !previous.try_exists()?) {
            Session::default()
        } else {
            match read(&current) {
                Ok(data) => data,
                Err(_) => {
                    let data = read(&previous)?;
                    // Keep the valid backup until the next successful checkpoint.
                    if current.try_exists()? {
                        let quarantine = NamedTempFile::new_in(&dir)?.into_temp_path();
                        let path = quarantine.keep().map_err(|e| e.error)?;
                        fs::rename(&current, path)?;
                    }
                    fallback = true;
                    data
                }
            }
        };
        Ok(Restored {
            store: Self {
                dir,
                lock,
                last: Mutex::new(0),
                macro_lock: Mutex::new(()),
            },
            session,
            fallback,
            enabled,
        })
    }

    pub fn checkpoint<T: Display>(
        &self,
        generation: u64,
        state: Session<T>,
        purge: bool,
    ) -> io::Result<()> {
        let mut last = self
            .last
            .lock()
            .map_err(|_| io::Error::other("Session unavailable"))?;
        if generation <= *last {
            return Ok(());
        }
        validate_session(&state)?;
        if self.dir.join("disabled").try_exists()? {
            return Err(io::Error::other("Recovery is disabled"));
        }
        let mut temp = NamedTempFile::new_in(&self.dir)?;
        fn streamed<T>(state: Session<T>) -> Session<Streamed<T>> {
            Session {
                windows: state.windows.into_iter().map(streamed).collect(),
                recent: state.recent,
                projects: state.projects,
                workspaces: state.workspaces,
                folders: state.folders,
                active: state.active,
                layout: state.layout,
                groups: state.groups,
                tabs: state
                    .tabs
                    .into_iter()
                    .map(|t| Record {
                        file: t.file,
                        output_encoding: t.output_encoding,
                        classic_mac: t.classic_mac,
                        crlf: t.crlf,
                        rtl: t.rtl,
                        manual_language: t.manual_language,
                        title: t.title,
                        pinned: t.pinned,
                        tab_color: t.tab_color.filter(|&c| c < 5),
                        read_only: t.read_only,
                        scroll_y: t.scroll_y,
                        wrap: t.wrap,
                        bookmarks: t.bookmarks,
                        cursor: t.cursor,
                        draft: t.draft.map(Streamed),
                    })
                    .collect(),
            }
        }
        let state = streamed(state);
        {
            let mut writer = io::BufWriter::new(temp.as_file_mut());
            serde_json::to_writer(&mut writer, &state)?;
            writer.flush()?;
        }
        temp.as_file().sync_all()?;
        let current = self.dir.join(CURRENT);
        let previous = self.dir.join(PREVIOUS);
        if purge {
            remove(&previous)?;
        } else if current.try_exists()? {
            // The current generation stays readable until atomic replacement.
            remove(&previous)?;
            fs::hard_link(&current, &previous)?;
        }
        temp.persist(current)?;
        *last = generation;
        File::open(&self.dir)?.sync_all()
    }

    pub fn set_enabled(&self, generation: u64, enabled: bool) -> io::Result<()> {
        let mut last = self
            .last
            .lock()
            .map_err(|_| io::Error::other("Session unavailable"))?;
        if generation <= *last {
            return Ok(());
        }
        *last = generation;
        let marker = self.dir.join("disabled");
        if enabled && !marker.try_exists()? {
            return Ok(());
        }
        if !enabled {
            File::create(&marker)?.sync_all()?;
            File::open(&self.dir)?.sync_all()?;
        }
        // A crash during disable can leave both drafts behind. Keep the
        // marker until their removal is durable, even on a later enable.
        remove(&self.dir.join(PREVIOUS))?;
        remove(&self.dir.join(CURRENT))?;
        if enabled {
            File::open(&self.dir)?.sync_all()?;
            remove(&marker)?;
        }
        File::open(&self.dir)?.sync_all()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::process::ExitStatusExt;
    use std::process::Command;

    fn read(path: &Path) -> io::Result<Session<String>> {
        super::read(path)
    }

    fn sample<T: Default>(text: T) -> Session<T> {
        Session {
            windows: vec![],
            recent: vec![],
            projects: Default::default(),
            workspaces: Default::default(),
            folders: vec![],
            active: 1,
            layout: None,
            groups: Default::default(),
            tabs: vec![
                Record {
                    file: None,
                    output_encoding: None,
                    classic_mac: false,
                    crlf: false,
                    rtl: None,
                    manual_language: None,
                    title: "Untitled 1".into(),
                    pinned: false,
                    tab_color: None,
                    read_only: false,
                    scroll_y: None,
                    wrap: false,
                    bookmarks: vec![0],
                    cursor: (0, 0),
                    draft: Some(T::default()),
                },
                Record {
                    file: None,
                    output_encoding: None,
                    classic_mac: false,
                    crlf: false,
                    rtl: None,
                    manual_language: None,
                    title: "Untitled 2".into(),
                    pinned: false,
                    tab_color: None,
                    read_only: false,
                    scroll_y: None,
                    wrap: true,
                    bookmarks: vec![0],
                    cursor: (1, 2),
                    draft: Some(text),
                },
            ],
        }
    }

    #[test]
    fn recovery_restores_active_and_staged_large_ranges() {
        use crate::document::EditJump;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("log.txt");
        std::fs::write(&path, vec![b'x'; 10 * crate::files::PAGE]).unwrap();
        std::fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(129 << 20)
            .unwrap();
        let (file, _, _) = Source::open_editor(&path)
            .unwrap()
            .0
            .edit_large_file()
            .unwrap();
        let second = file
            .move_edit_window("first", EditJump::Next)
            .unwrap()
            .unwrap();
        let mut session = sample("second");
        session.tabs[1].file = Some(second.source);
        let profile = dir.path().join("profile");
        Store::open(profile.clone())
            .unwrap()
            .store
            .checkpoint(1, session, false)
            .unwrap();
        let mut recovered = Store::open(profile).unwrap();
        let tab = recovered.session.tabs.pop().unwrap();
        assert_eq!(tab.draft.as_deref(), Some("second"));
        let first = tab
            .file
            .unwrap()
            .move_edit_window(&tab.draft.unwrap(), EditJump::Previous)
            .unwrap()
            .unwrap();
        assert_eq!(first.edited.as_deref(), Some("first"));
        assert_eq!(first.source.pending_ranges(), 1);
    }

    #[test]
    fn split_and_clone_layouts_round_trip_without_duplicate_drafts() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let store = Store::open(root.clone()).unwrap().store;
        let mut state = sample("primary");
        state.tabs[0].pinned = true;
        state.tabs[0].crlf = true;
        state.tabs[0].tab_color = Some(2);
        state.tabs[0].read_only = true;
        state.tabs[1].scroll_y = Some(-225.5);
        let split = Layout::Split { left: 1, right: 0 };
        state.layout = Some(split);
        let mut other = sample("secondary");
        let clone = Layout::Clone {
            active_right: true,
            cursor: (17, 4),
            scroll_y: -381.25,
        };
        other.layout = Some(clone);
        state.windows.push(other);
        store.checkpoint(1, state, false).unwrap();
        drop(store);
        let state = Store::open(root).unwrap().session;
        assert_eq!(state.layout, Some(split));
        assert!(state.tabs[0].pinned);
        assert!(state.tabs[0].crlf);
        assert!(!state.windows[0].tabs[0].crlf);
        assert!(state.tabs[0].read_only);
        assert_eq!(state.tabs[0].tab_color, Some(2));
        assert_eq!(state.tabs[1].scroll_y, Some(-225.5));
        assert_eq!(state.windows[0].layout, Some(clone));
        assert_eq!(state.windows[0].tabs.len(), 2);
        assert_eq!(state.windows[0].tabs[1].draft.as_deref(), Some("secondary"));
    }

    #[test]
    fn windows_share_one_generation_and_validate_each_active_tab() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let store = Store::open(root.clone()).unwrap().store;
        let mut state = sample("primary");
        state.windows.push(sample("secondary"));
        store.checkpoint(2, state, false).unwrap();
        store.checkpoint(1, sample("stale"), false).unwrap();
        let mut broken = sample("bad");
        broken.windows.push(sample("invalid"));
        broken.windows[0].active = 99;
        // Simulate corruption on disk independently of the writer's checks.
        store.checkpoint(3, sample("latest"), false).unwrap();
        fs::write(root.join(CURRENT), serde_json::to_vec(&broken).unwrap()).unwrap();
        drop(store);
        let reopened = Store::open(root).unwrap();
        assert!(reopened.fallback);
        assert_eq!(reopened.session.tabs[1].draft.as_deref(), Some("primary"));
        assert_eq!(
            reopened.session.windows[0].tabs[1].draft.as_deref(),
            Some("secondary")
        );
    }

    #[test]
    fn closing_last_tab_keeps_history_without_restoring_a_draft() {
        let tmp = tempfile::tempdir().unwrap();
        let open = || Store::open(tmp.path().into()).unwrap();
        let store = open().store;
        store.checkpoint(1, sample("draft"), false).unwrap();
        let mut closed = sample("");
        closed.active = 0;
        closed.tabs.clear();
        let recent = Recent {
            path: tmp.path().join("notes.txt"),
            hint: "Windows-1254".into(),
        };
        closed.recent.push(recent.clone());
        store.checkpoint(2, closed, true).unwrap();
        drop(store);
        let session = open().session;
        assert!(session.tabs.is_empty());
        assert_eq!(session.active, 0);
        assert_eq!(session.recent, vec![recent]);
        assert!(!tmp.path().join(PREVIOUS).exists());
    }

    #[test]
    fn old_sessions_accept_new_history_and_pending_conversion() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let old=br#"{"active":0,"tabs":[{"title":"Untitled 1","file":null,"wrap":false,"cursor":[0,0],"draft":"text"}]}"#;
        fs::write(dir.join(CURRENT), old).unwrap();
        let restored = Store::open(dir.into()).unwrap();
        let mut state = restored.session;
        assert_eq!(state.tabs[0].output_encoding, None);
        assert!(!state.tabs[0].crlf);
        assert!(!state.tabs[0].classic_mac && state.tabs[0].rtl.is_none());
        state.tabs[0].classic_mac = true;
        state.tabs[0].rtl = Some(true);
        assert_eq!(state.tabs[0].manual_language, None);
        state.tabs[0].manual_language = Some("typescript".into());
        assert!(state.recent.is_empty());
        let entry = Recent {
            path: dir.join("İstanbul.txt"),
            hint: "Windows-1254".into(),
        };
        assert!(state.projects.iter().all(Vec::is_empty));
        state.projects[2].push(entry.path.clone());
        state.recent.push(entry.clone());
        state.tabs[0].output_encoding = Some("UTF-16 BE".into());
        restored.store.checkpoint(1, state, false).unwrap();
        drop(restored.store);
        let restored = Store::open(dir.into()).unwrap();
        assert_eq!(
            restored.session.tabs[0].output_encoding.as_deref(),
            Some("UTF-16 BE")
        );
        assert!(restored.session.tabs[0].classic_mac);
        assert_eq!(restored.session.tabs[0].rtl, Some(true));
        assert_eq!(restored.session.projects[2], vec![entry.path.clone()]);
        assert_eq!(restored.session.recent, vec![entry]);
        assert_eq!(
            restored.session.tabs[0].manual_language.as_deref(),
            Some("typescript")
        );
        let mut cleared = restored.session;
        cleared.recent.clear();
        restored.store.checkpoint(1, cleared, true).unwrap();
        assert!(!dir.join(PREVIOUS).exists());
        assert!(read(&dir.join(CURRENT)).unwrap().recent.is_empty());
    }

    #[test]
    fn killed_after_large_range_checkpoint() {
        use crate::document::EditJump;
        use std::os::unix::fs::FileExt;
        const KEY: &str = "NRR_TEST_RANGE_CHILD";
        const FIRST: &str = "İzmir 🦀\r\n";
        const SECOND: &str = "東京\n";
        if let Some(dir) = std::env::var_os(KEY) {
            let root = PathBuf::from(dir);
            let store = Store::open(root.join("profile")).unwrap().store;
            let file = Source::open_editor(&root.join("log.txt")).unwrap().0;
            let (start, _, _) = file.edit_large_file().unwrap();
            let next = start
                .move_edit_window(FIRST, EditJump::Next)
                .unwrap()
                .unwrap();
            let mut session = sample(SECOND);
            session.tabs[1].file = Some(next.source);
            store.checkpoint(2, session, false).unwrap();
            // The test child has completed an atomic checkpoint but never closes its profile.
            unsafe {
                libc::raise(libc::SIGKILL);
            }
            panic!("test child did not exit");
        }
        let tmp = tempfile::tempdir().unwrap();
        let profile = tmp.path().join("profile");
        Store::open(profile.clone())
            .unwrap()
            .store
            .checkpoint(1, sample("previous"), false)
            .unwrap();
        let path = tmp.path().join("log.txt");
        let fixture = fs::File::create_new(&path).unwrap();
        fixture
            .write_all_at(&vec![b'x'; 10 * crate::files::PAGE], 0)
            .unwrap();
        fixture.set_len(129 << 20).unwrap();
        drop(fixture);
        let status = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "recovery::tests::killed_after_large_range_checkpoint",
            ])
            .env(KEY, tmp.path())
            .status()
            .unwrap();
        assert_eq!(status.signal(), Some(libc::SIGKILL));
        let mut recovered = Store::open(profile.clone()).unwrap();
        assert_eq!(
            read(&profile.join(PREVIOUS)).unwrap().tabs[1]
                .draft
                .as_deref(),
            Some("previous")
        );
        let tab = recovered.session.tabs.pop().unwrap();
        let mut file = tab.file.unwrap();
        assert_eq!(file.pending_ranges(), 1);
        assert_eq!(tab.draft.as_deref(), Some(SECOND));
        let end = file.editing_window_end().unwrap();
        let mut prefix = vec![0; FIRST.len() + SECOND.len() + 1];
        fs::File::open(&path)
            .unwrap()
            .read_exact_at(&mut prefix, 0)
            .unwrap();
        assert!(prefix.iter().all(|&b| b == b'x'));
        file.save_as_encoding(&tab.draft.unwrap(), "UTF-8").unwrap();
        let saved = fs::File::open(path).unwrap();
        saved.read_exact_at(&mut prefix, 0).unwrap();
        assert_eq!(prefix, format!("{FIRST}{SECOND}x").as_bytes());
        assert_eq!(
            saved.metadata().unwrap().len(),
            (129 << 20) - end + (FIRST.len() + SECOND.len()) as u64
        );
    }

    #[test]
    #[ignore = "fills the volume that NRR_SMALL_VOLUME names"]
    fn a_checkpoint_without_room_keeps_the_last_two() {
        let draft = |path: &Path| read(path).unwrap().tabs.pop().unwrap().draft.unwrap();
        let tmp = crate::files::small_volume();
        let profile = tmp.path().join("profile");
        let store = Store::open(profile.clone()).unwrap().store;
        store.checkpoint(1, sample("first"), false).unwrap();
        store.checkpoint(2, sample("second"), false).unwrap();
        let filler = crate::files::fill(tmp.path(), 1 << 20);
        // Eight times what is left.
        let large = "ş".repeat(4 << 20);
        let error = store
            .checkpoint(3, sample(large.as_str()), false)
            .unwrap_err();
        assert_eq!(error.raw_os_error(), Some(libc::ENOSPC), "{error}");
        let mut names: Vec<_> = fs::read_dir(&profile)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        names.sort();
        assert_eq!(names, [PREVIOUS, CURRENT, "session.lock"]);
        assert_eq!(draft(&profile.join(CURRENT)), "second");
        assert_eq!(draft(&profile.join(PREVIOUS)), "first");
        // The next start finds the same, also while the volume is still full.
        drop(store);
        let restored = Store::open(profile.clone()).unwrap();
        assert!(restored.enabled && !restored.fallback);
        assert_eq!(restored.session.tabs[1].draft.as_deref(), Some("second"));
        // A generation that failed can be written once there is room.
        drop(restored);
        let store = Store::open(profile.clone()).unwrap().store;
        assert!(store.checkpoint(3, sample(large.as_str()), false).is_err());
        fs::remove_file(filler).unwrap();
        store.checkpoint(3, sample(large.as_str()), false).unwrap();
        assert_eq!(draft(&profile.join(CURRENT)), large);
        assert_eq!(draft(&profile.join(PREVIOUS)), "second");
    }

    #[test]
    fn closing_a_store_releases_the_lock_with_a_duplicate_descriptor() {
        let tmp = tempfile::tempdir().unwrap();
        let open = || Store::open(tmp.path().into());
        let store = open().unwrap().store;
        // Model the descriptor a concurrent child can hold until exec.
        let duplicate = store.lock.try_clone().unwrap();
        assert!(open().is_err());
        drop(store);
        let next = open().unwrap().store;
        drop(duplicate);
        assert!(open().is_err());
        drop(next);
        assert!(open().is_ok());
    }

    #[test]
    fn a_draft_written_in_pieces_reads_back_whole() {
        #[derive(Default)]
        struct Pieces(Vec<char>);
        impl Display for Pieces {
            fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                let mut piece = |chars: &[char]| f.write_str(&chars.iter().collect::<String>());
                // Separate everything that has to be escaped or combined.
                let (single, rest) = self.0.split_at(self.0.len() / 2);
                single.iter().try_for_each(|&c| piece(&[c]))?;
                rest.chunks(3).try_for_each(piece)
            }
        }
        let text = "\"\\\0\t\r\n\u{1b}</a>\u{2028}é👩\u{200d}💻\\u00e9\\\"".repeat(4);
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::open(tmp.path().into()).unwrap().store;
        let draft = Pieces(text.chars().collect());
        store.checkpoint(1, sample(draft), false).unwrap();
        let pieces = fs::read(tmp.path().join(CURRENT)).unwrap();
        store.checkpoint(2, sample(text.as_str()), false).unwrap();
        assert_eq!(pieces, fs::read(tmp.path().join(CURRENT)).unwrap());
        drop(store);
        let restored = Store::open(tmp.path().into()).unwrap().session;
        assert_eq!(restored.tabs[0].draft.as_deref(), Some(""));
        assert_eq!(restored.tabs[1].draft, Some(text));
    }

    #[test]
    fn invalid_window_cannot_replace_the_last_usable_checkpoint() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::open(tmp.path().into()).unwrap().store;
        store.checkpoint(1, sample("first"), false).unwrap();
        store.checkpoint(2, sample("second"), false).unwrap();
        let mut bad = sample("third");
        let mut peer = sample("other");
        peer.active = peer.tabs.len();
        bad.windows.push(peer);
        assert!(store.checkpoint(3, bad, true).is_err());
        assert_eq!(
            read(&tmp.path().join(CURRENT)).unwrap().tabs[1]
                .draft
                .as_deref(),
            Some("second")
        );
        assert_eq!(
            read(&tmp.path().join(PREVIOUS)).unwrap().tabs[1]
                .draft
                .as_deref(),
            Some("first")
        );
        store.checkpoint(3, sample("retry"), false).unwrap();
        drop(store);
        assert_eq!(
            Store::open(tmp.path().into()).unwrap().session.tabs[1]
                .draft
                .as_deref(),
            Some("retry")
        );
    }

    #[test]
    fn interrupted_disable_does_not_resurrect_discarded_drafts_on_enable() {
        let tmp = tempfile::tempdir().unwrap();
        let open = || Store::open(tmp.path().into()).unwrap();
        let store = open().store;
        store.checkpoint(1, sample("old"), false).unwrap();
        store.checkpoint(2, sample("new"), false).unwrap();
        drop(store);
        // Interrupted after the disable marker reached disk but before cleanup.
        fs::write(tmp.path().join("disabled"), []).unwrap();
        let restored = open();
        assert!(!restored.enabled);
        assert!(restored.store.checkpoint(1, sample("late"), false).is_err());
        restored.store.set_enabled(2, true).unwrap();
        drop(restored);
        let fresh = open();
        assert!(fresh.enabled);
        assert!(fresh.session.tabs.is_empty());
        assert!(!tmp.path().join(PREVIOUS).exists());
    }

    #[test]
    fn killed_after_checkpoint() {
        const KEY: &str = "RSPAD_TEST_CHILD_TEMP";
        const BODY: &str = "İzmir\r\n🦀e\u{301}";
        if let Some(dir) = std::env::var_os(KEY) {
            let store = Store::open(PathBuf::from(dir)).unwrap().store;
            let mut main = sample(BODY);
            let mut other = sample("二 🦀");
            other.layout = Some(Layout::Split { left: 0, right: 1 });
            other.groups.right.push(1);
            main.windows.push(other);
            store.checkpoint(1, main, false).unwrap();
            // The test child alone terminates here, without running destructors.
            unsafe {
                libc::raise(libc::SIGKILL);
            }
            panic!("signal failed");
        }
        let tmp = tempfile::tempdir().unwrap();
        let status = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "recovery::tests::killed_after_checkpoint"])
            .env(KEY, tmp.path())
            .status()
            .unwrap();
        assert_eq!(status.signal(), Some(libc::SIGKILL));
        let state = Store::open(tmp.path().into()).unwrap().session;
        assert_eq!(state.active, 1);
        assert_eq!(state.windows.len(), 1);
        let other = &state.windows[0];
        assert_eq!(other.layout, Some(Layout::Split { left: 0, right: 1 }));
        assert_eq!(other.groups.right, vec![1]);
        assert_eq!(other.tabs[other.active].draft.as_deref(), Some("二 🦀"));
        assert_eq!(state.tabs[0].draft.as_deref(), Some(""));
        let tab = &state.tabs[state.active];
        assert_eq!(tab.draft.as_deref(), Some(BODY));
        assert_eq!(tab.cursor, (1, 2));
        assert!(tab.wrap);
        assert_eq!(tab.bookmarks, vec![0]);
        assert_eq!(
            fs::metadata(tmp.path()).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(
            fs::metadata(tmp.path().join(CURRENT))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }

    #[test]
    fn stale_writers_and_disabled_recovery() {
        let tmp = tempfile::tempdir().unwrap();
        let open = || Store::open(tmp.path().into());
        let store = open().unwrap().store;
        assert!(open().is_err());
        store.checkpoint(2, sample("latest"), false).unwrap();
        store.checkpoint(1, sample("older"), false).unwrap();
        assert_eq!(
            read(&tmp.path().join(CURRENT)).unwrap().tabs[1]
                .draft
                .as_deref(),
            Some("latest")
        );
        store.checkpoint(3, sample("newer"), true).unwrap();
        assert!(!tmp.path().join(PREVIOUS).exists());
        store.set_enabled(4, false).unwrap();
        store.checkpoint(3, sample("late"), false).unwrap();
        assert!(!tmp.path().join(CURRENT).exists());
        drop(store);
        let reopened = open().unwrap();
        assert!(!reopened.enabled);
        assert!(reopened.session.tabs.is_empty());
        reopened.store.set_enabled(1, true).unwrap();
        drop(reopened);
        assert!(open().unwrap().enabled);
    }

    #[test]
    fn broken_session_falls_back_without_overwriting_bad_data() {
        let tmp = tempfile::tempdir().unwrap();
        let open = || Store::open(tmp.path().into());
        let store = open().unwrap().store;
        store.checkpoint(1, sample("first"), false).unwrap();
        store.checkpoint(2, sample("second"), false).unwrap();
        drop(store);
        fs::write(tmp.path().join(CURRENT), "{").unwrap();
        let restored = open().unwrap();
        assert!(restored.fallback);
        assert_eq!(restored.session.tabs[1].draft.as_deref(), Some("first"));
        drop(restored);
        fs::write(tmp.path().join(PREVIOUS), "broken").unwrap();
        assert!(open().is_err());
        assert_eq!(fs::read(tmp.path().join(PREVIOUS)).unwrap(), b"broken");
    }

    #[test]
    fn restored_source_keeps_revision_and_encoding() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("input.txt");
        fs::write(&path, [255, 254, 65, 0]).unwrap();
        let (file, _) = Source::open(&path).unwrap();
        let mut state = sample("new");
        state.tabs[1].file = Some(file);
        let store = Store::open(tmp.path().join("profile")).unwrap().store;
        store.checkpoint(1, state, false).unwrap();
        drop(store);
        fs::write(&path, "changed externally").unwrap();
        let mut state = Store::open(tmp.path().join("profile")).unwrap().session;
        let mut source = state.tabs[1].file.take().unwrap();
        assert_eq!(source.encoding(), "UTF-16 LE");
        assert!(source.save("new").is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "changed externally");
    }
}
