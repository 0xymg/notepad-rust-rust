//! Optional, versioned copies of the previous disk bytes. Independent of drafts.
use super::*;
use crate::files;
use std::io::Read;

impl Store {
    pub fn backup_folder(&self) -> io::Result<PathBuf> {
        let path = self.dir.join("Backups");
        match fs::DirBuilder::new().mode(0o700).create(&path) {
            Ok(()) => (),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(e),
        }
        let m = path.symlink_metadata()?;
        if !m.is_dir() || m.permissions().mode() & 0o077 != 0 {
            return Err(io::Error::other("Expected a private Backups folder"));
        }
        Ok(path)
    }

    pub fn backup_before_save(&self, source: &Source) -> io::Result<PathBuf> {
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
        let folder = self.backup_folder()?;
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
    fn backup_never_follows_a_redirected_folder() {
        let d = tempfile::tempdir().unwrap();
        let store = Store::open(d.path().join("profile")).unwrap().store;
        std::os::unix::fs::symlink(d.path(), store.dir.join("Backups")).unwrap();
        assert!(store.backup_folder().is_err());
    }
}
