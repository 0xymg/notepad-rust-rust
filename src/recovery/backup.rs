//! Optional, versioned copies of the previous disk bytes. Independent of drafts.
use super::*;
use crate::files;
use std::io::Read;

use std::os::unix::ffi::OsStrExt;

fn private_directory(path: PathBuf, create: bool) -> io::Result<PathBuf> {
    if create {
        match fs::DirBuilder::new().mode(0o700).create(&path) {
            Ok(()) => (),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(e),
        }
    }
    let m = path.symlink_metadata()?;
    if !m.is_dir() || m.permissions().mode() & 0o077 != 0 {
        return Err(io::Error::other("Expected a private Backups folder"));
    }
    Ok(path)
}

impl Store {
    pub fn backup_folder(&self) -> io::Result<PathBuf> {
        self.backups_in(None)
    }

    pub fn document_backup_folder(&self, path: &Path) -> io::Result<PathBuf> {
        self.document_backups_in(None, path)
    }

    fn backup_root(&self, custom: Option<&Path>, create: bool) -> io::Result<PathBuf> {
        let root = if let Some(parent) = custom {
            if !parent.is_absolute() || !parent.symlink_metadata()?.is_dir() {
                return Err(io::Error::other("Choose an existing backup directory"));
            }
            parent.canonicalize()?.join("NotepadRR Backups")
        } else {
            self.dir.join("Backups")
        };
        private_directory(root, create)
    }

    pub fn check_backup_folder(&self, parent: &Path) -> io::Result<()> {
        let mut probe = NamedTempFile::new_in(self.backups_in(Some(parent))?)?;
        probe.write_all(b"NotepadRR")?;
        probe.as_file().sync_all()?;
        probe.close()
    }

    pub fn backups_in(&self, custom: Option<&Path>) -> io::Result<PathBuf> {
        self.backup_root(custom, true)
    }

    pub fn document_backups_in(&self, custom: Option<&Path>, path: &Path) -> io::Result<PathBuf> {
        self.backup_location(custom, path, false)
    }

    fn backup_location(
        &self,
        custom: Option<&Path>,
        path: &Path,
        create: bool,
    ) -> io::Result<PathBuf> {
        let root = self.backup_root(custom, create)?;
        if path.starts_with(&root) || path.canonicalize()?.starts_with(root.canonicalize()?) {
            return Err(io::Error::other("Save a copy outside Backups first"));
        }
        let title: String = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .chars()
            .take(40)
            .collect();
        let bytes = path.as_os_str().as_bytes();
        // Stable FNV-1a index for the folder name. The exact path below is
        // authoritative, so even a collision cannot replace another backup.
        let id = bytes.iter().fold(0xcbf29ce484222325u64, |acc, &b| {
            (acc ^ u64::from(b)).wrapping_mul(0x100000001b3)
        });
        let folder = private_directory(root.join(format!("File-{title}.{id:016x}")), create)?;
        let identity = folder.join(".source");
        if create && !identity.try_exists()? {
            let mut marker = NamedTempFile::new_in(&folder)?;
            marker.write_all(bytes)?;
            marker.as_file().sync_all()?;
            if let Err(e) = marker.persist_noclobber(&identity)
                && e.error.kind() != io::ErrorKind::AlreadyExists
            {
                return Err(e.error);
            }
        }
        let marker = File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(identity)?;
        if !marker.metadata()?.is_file() {
            return Err(io::Error::other("Invalid backup identity"));
        }
        let mut saved = Vec::new();
        marker
            .take(bytes.len() as u64 + 1)
            .read_to_end(&mut saved)?;
        if saved != bytes {
            return Err(io::Error::other(
                "Backup folder belongs to a different file",
            ));
        }
        Ok(folder)
    }

    /// The new copy is durable before writing the document. Rotate the single
    /// backup only after the save succeeds. A failed rotation leaves both copies.
    pub fn with_backup<T>(
        &self,
        source: Source,
        simple: bool,
        write: impl FnOnce(Source) -> Result<T, String>,
    ) -> Result<T, String> {
        self.with_backup_in(None, source, simple, write)
    }

    pub fn with_backup_in<T>(
        &self,
        custom: Option<&Path>,
        source: Source,
        simple: bool,
        write: impl FnOnce(Source) -> Result<T, String>,
    ) -> Result<T, String> {
        let source = source.metadata_only_change().unwrap_or(source);
        let copy = self
            .copy_previous(custom, &source)
            .map_err(|e| format!("Backup failed · {e}"))?;
        let original = source.clone();
        let result = write(source);
        if result.is_err() && matches!(original.changed(), Ok(false)) {
            // Validation failed without touching the file. The last successful
            // backup must remain the only simple copy.
            let _ = fs::remove_file(&copy);
        }
        if simple && result.is_ok() {
            let folder = copy.parent().expect("backup has a parent");
            let latest = folder.join("latest.bak");
            if fs::rename(&copy, latest).is_ok() {
                let _ = File::open(folder).and_then(|d| d.sync_all());
            }
        }
        result
    }

    pub fn backup_before_save(&self, source: &Source) -> io::Result<PathBuf> {
        self.copy_previous(None, source)
    }

    fn copy_previous(&self, custom: Option<&Path>, source: &Source) -> io::Result<PathBuf> {
        let path = source.path();
        let meta = path.symlink_metadata()?;
        let conflict = || io::Error::other("Cannot back up a protected or changed file");
        if !files::safe(&meta) || files::version(&meta) != source.stamp() {
            return Err(conflict());
        }
        let input = File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(path)?;
        if files::version(&input.metadata()?) != source.stamp() {
            return Err(conflict());
        }
        let folder = self.backup_location(custom, path, true)?;
        let mut output = NamedTempFile::new_in(&folder)?;
        let written = io::copy(&mut (&input).take(meta.len() + 1), &mut output)?;
        if written != meta.len()
            || files::version(&input.metadata()?) != source.stamp()
            || files::version(&path.symlink_metadata()?) != source.stamp()
        {
            return Err(conflict());
        }
        output.as_file().sync_all()?;
        let title: String = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .trim_start_matches('.')
            .chars()
            .take(45)
            .collect();
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_nanos();
        let destination = folder.join(format!("{title}.{stamp}.bak"));
        output
            .persist_noclobber(&destination)
            .map_err(|e| e.error)?;
        File::open(folder)?.sync_all()?;
        Ok(destination)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custom_folder_checks_writes_keeps_names_separate_and_recovers_old_bytes() {
        let d = tempfile::tempdir().unwrap();
        let store = Store::open(d.path().join("profile")).unwrap().store;
        let root = d.path().join("archive");
        assert!(store.check_backup_folder(&root).is_err());
        fs::create_dir(&root).unwrap();
        store.check_backup_folder(&root).unwrap();
        for name in ["a", "b"] {
            let folder = d.path().join(name);
            fs::create_dir(&folder).unwrap();
            let path = folder.join("ş.txt");
            fs::write(&path, name).unwrap();
            let (file, _) = Source::open_editor(&path).unwrap();
            store
                .with_backup_in(Some(&root), file, true, |mut f| f.save("new"))
                .unwrap();
        }
        for name in ["a", "b"] {
            let path = d.path().join(name).join("ş.txt");
            let folder = store.document_backups_in(Some(&root), &path).unwrap();
            assert!(folder.starts_with(root.canonicalize().unwrap()));
            assert_eq!(fs::read_to_string(folder.join("latest.bak")).unwrap(), name);
            assert!(store.document_backup_folder(&path).is_err());
            fs::write(folder.join(".source"), "wrong").unwrap();
            let (file, _) = Source::open_editor(&path).unwrap();
            assert!(
                store
                    .with_backup_in(Some(&root), file, true, |_: Source| -> Result<(), String> {
                        panic!("must not save")
                    })
                    .is_err()
            );
            assert_eq!(fs::read_to_string(folder.join("latest.bak")).unwrap(), name);
        }
        let link = d.path().join("link");
        std::os::unix::fs::symlink(&root, &link).unwrap();
        assert!(store.check_backup_folder(&link).is_err());
        assert!(
            store
                .check_backup_folder(&d.path().join("a/ş.txt"))
                .is_err()
        );
    }
    #[test]
    fn backup_preserves_bytes_and_rejects_stale_sources() {
        let d = tempfile::tempdir().unwrap();
        let store = Store::open(d.path().join("profile")).unwrap().store;
        let path = d.path().join("ç.txt");
        let bytes = b"\xff\xfea\0\r\0\n\0";
        fs::write(&path, bytes).unwrap();
        let (mut file, _) = Source::open_editor(&path).unwrap();
        let copy = store.backup_before_save(&file).unwrap();
        assert_eq!(fs::read(&copy).unwrap(), bytes);
        assert_eq!(copy.metadata().unwrap().permissions().mode() & 0o077, 0);
        file.save("second").unwrap();
        assert_ne!(copy, store.backup_before_save(&file).unwrap());
        fs::write(&path, "outside").unwrap();
        assert!(store.backup_before_save(&file).is_err());
        assert_eq!(fs::read(&copy).unwrap(), bytes);
    }
    #[test]
    fn simple_backup_rotates_after_success_and_keeps_other_files_separate() {
        let d = tempfile::tempdir().unwrap();
        let store = Store::open(d.path().join("profile")).unwrap().store;
        let path = d.path().join("é.txt");
        let other = d.path().join("sub/é.txt");
        fs::create_dir(other.parent().unwrap()).unwrap();
        fs::write(&path, "first").unwrap();
        fs::write(&other, "different").unwrap();
        let save = |path: &Path, text: &str, encoding: &str| {
            let file = Source::open_editor(path).unwrap().0;
            store.with_backup(file, true, |mut file| file.save_as_encoding(text, encoding))
        };
        assert!(store.document_backup_folder(&path).is_err());
        assert!(!store.dir.join("Backups").exists());
        save(&path, "second", "UTF-8").unwrap();
        save(&other, "new", "UTF-8").unwrap();
        let folder = store.document_backup_folder(&path).unwrap();
        let latest = folder.join("latest.bak");
        let separate = store
            .document_backup_folder(&other)
            .unwrap()
            .join("latest.bak");
        assert_eq!(fs::read_to_string(&latest).unwrap(), "first");
        assert_eq!(fs::read_to_string(&separate).unwrap(), "different");
        save(&path, "third", "UTF-8").unwrap();
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 2);
        assert!(save(&path, "🦀", "Windows-1252").is_err());
        assert_eq!(fs::read_to_string(&latest).unwrap(), "second");
        assert_eq!(fs::read_to_string(&path).unwrap(), "third");
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 2);
        fs::write(folder.join(".source"), "wrong path").unwrap();
        assert!(save(&path, "fourth", "UTF-8").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "third");
    }
    #[test]
    fn backup_never_follows_a_redirected_folder() {
        let d = tempfile::tempdir().unwrap();
        let store = Store::open(d.path().join("profile")).unwrap().store;
        std::os::unix::fs::symlink(d.path(), store.dir.join("Backups")).unwrap();
        assert!(store.backup_folder().is_err());
    }
}
