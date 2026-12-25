//! Moves a file to the trash as the freedesktop.org specification describes it.
use super::rename_exclusive;
use std::{
    fs::{self, DirBuilder, File, Metadata},
    io::{self, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
};

struct Trash {
    folder: PathBuf,
    // A volume's own trash names files relative to the volume.
    base: Option<PathBuf>,
}

fn user() -> u32 {
    // SAFETY: the call has no preconditions.
    unsafe { libc::geteuid() }
}

// Accept only a real folder of this user.
fn private(folder: &Path) -> io::Result<()> {
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)?;
    let meta = folder.symlink_metadata()?;
    if meta.is_dir() && meta.uid() == user() {
        Ok(())
    } else {
        Err(io::Error::other("The trash belongs to another user"))
    }
}

// The trash has to be on the volume of the file, because nothing is copied.
fn candidates(home: &Path, parent: &Path, device: u64) -> Vec<Trash> {
    let mut found = Vec::new();
    let mut offer = |folder: PathBuf, base: Option<&Path>| {
        if private(&folder).is_ok() && folder.metadata().is_ok_and(|m| m.dev() == device) {
            let base = base.map(Path::to_owned);
            found.push(Trash { folder, base });
        }
    };
    offer(home.to_owned(), None);
    let top = parent
        .ancestors()
        .take_while(|p| p.metadata().is_ok_and(|m| m.dev() == device))
        .last();
    if let Some(top) = top {
        let shared = top.join(".Trash");
        // The administrator prepares it for everybody, with the sticky bit.
        if shared
            .symlink_metadata()
            .is_ok_and(|m| m.is_dir() && m.mode() & 0o1000 != 0)
        {
            offer(shared.join(user().to_string()), Some(top));
        }
        offer(top.join(format!(".Trash-{}", user())), Some(top));
    }
    found
}

fn escape(path: &Path) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for &byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~".contains(&byte) {
            out.push(byte.into());
        } else {
            write!(out, "%{byte:02X}").unwrap();
        }
    }
    out
}

fn local_time() -> String {
    // SAFETY: both structures are valid for the calls.
    let t = unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut parts: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut parts);
        parts
    };
    let (year, month) = (t.tm_year + 1900, t.tm_mon + 1);
    let (day, hour, minute, second) = (t.tm_mday, t.tm_hour, t.tm_min, t.tm_sec);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}")
}

// Leave room for the number and the suffix of the information file.
fn stored_name(name: &str, attempt: u32) -> String {
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && ext.len() < 32 => (stem, format!(".{ext}")),
        _ => (name, String::new()),
    };
    let stem = &stem[..stem.floor_char_boundary(200)];
    match attempt {
        1 => format!("{stem}{ext}"),
        n => format!("{stem}.{n}{ext}"),
    }
}

fn same_file(a: &Metadata, b: &Metadata) -> bool {
    (a.dev(), a.ino()) == (b.dev(), b.ino())
}

fn store(trash: &Trash, path: &Path, seen: &Metadata) -> io::Result<bool> {
    let [files, info] = ["files", "info"].map(|name| trash.folder.join(name));
    private(&files)?;
    private(&info)?;
    let original = match &trash.base {
        Some(base) => path.strip_prefix(base).map_err(io::Error::other)?,
        None => path,
    };
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    // The information file reserves the name.
    let mut attempt = 1;
    let (target, record, mut note) = loop {
        let name = stored_name(&name, attempt);
        let record = info.join(format!("{name}.trashinfo"));
        let target = files.join(name);
        let note = File::options()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&record);
        match note {
            Ok(note) if target.symlink_metadata().is_err() => break (target, record, note),
            // A file without its information. Leave both alone.
            Ok(_) => fs::remove_file(&record)?,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
        attempt += 1;
        if attempt > 10_000 {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
    };
    let entry = format!(
        "[Trash Info]\nPath={}\nDeletionDate={}\n",
        escape(original),
        local_time()
    );
    let result = note.write_all(entry.as_bytes()).and_then(|()| {
        let now = path.symlink_metadata()?;
        if !same_file(&now, seen)
            || now.nlink() != 1
            || (now.ctime(), now.ctime_nsec()) != (seen.ctime(), seen.ctime_nsec())
        {
            return Ok(false);
        }
        rename_exclusive(path, &target)?;
        if same_file(&target.symlink_metadata()?, seen) {
            return Ok(true);
        }
        // Another file took the name in the meantime. Put it back.
        rename_exclusive(&target, path)?;
        Ok(false)
    });
    if !matches!(result, Ok(true)) && target.symlink_metadata().is_err() {
        let _ = fs::remove_file(record);
    }
    result
}

fn put_in(home: &Path, path: &Path, seen: &Metadata) -> io::Result<bool> {
    let parent = path.parent().unwrap_or(path).canonicalize()?;
    let path = parent.join(path.file_name().unwrap_or_default());
    let mut last = io::Error::other("no trash on this volume");
    for trash in candidates(home, &parent, seen.dev()) {
        match store(&trash, &path, seen) {
            // The same device can be mounted twice. Try the next folder.
            Err(e) => last = e,
            done => return done,
        }
    }
    Err(last)
}

/// Move the file that `seen` describes. Nothing is deleted when that fails.
pub fn put(path: &Path, seen: &Metadata) -> Result<(), String> {
    match crate::paths::data_home().and_then(|home| put_in(&home.join("Trash"), path, seen)) {
        Ok(true) => Ok(()),
        Ok(false) => Err("File changed. Nothing moved.".into()),
        Err(e) => Err(format!("Could not move this file to the Trash · {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_go_to_the_trash_and_can_be_restored() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("Trash");
        let file = dir.path().join("İzmir #1 %.txt");
        for (text, stored) in [("one", "İzmir #1 %.txt"), ("two", "İzmir #1 %.2.txt")] {
            fs::write(&file, text).unwrap();
            let seen = file.symlink_metadata().unwrap();
            assert!(put_in(&home, &file, &seen).unwrap());
            assert!(!file.exists());
            let target = home.join("files").join(stored);
            assert_eq!(fs::read_to_string(target).unwrap(), text);
            let info = home.join("info").join(format!("{stored}.trashinfo"));
            let info = fs::read_to_string(info).unwrap();
            let lines: Vec<_> = info.lines().collect();
            assert_eq!(lines[0], "[Trash Info]");
            let folder = escape(&dir.path().canonicalize().unwrap());
            assert_eq!(
                lines[1],
                format!("Path={folder}/%C4%B0zmir%20%231%20%25.txt")
            );
            let date = lines[2].strip_prefix("DeletionDate=").unwrap();
            assert!(date.len() == 19 && date.as_bytes()[10] == b'T');
        }
    }

    #[test]
    fn changed_files_stay_where_they_are() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("Trash");
        let file = dir.path().join("a.txt");
        fs::write(&file, "seen").unwrap();
        let seen = file.symlink_metadata().unwrap();
        fs::remove_file(&file).unwrap();
        fs::write(dir.path().join("takes the inode"), "").unwrap();
        fs::write(&file, "another").unwrap();
        assert!(!put_in(&home, &file, &seen).unwrap());
        assert_eq!(fs::read_to_string(&file).unwrap(), "another");
        let seen = file.symlink_metadata().unwrap();
        fs::hard_link(&file, dir.path().join("link")).unwrap();
        assert!(!put_in(&home, &file, &seen).unwrap());
        assert_eq!(fs::read_dir(home.join("info")).unwrap().count(), 0);
        assert_eq!(fs::read_dir(home.join("files")).unwrap().count(), 0);
    }

    #[test]
    fn long_names_leave_room_for_the_suffix() {
        let long = "ş".repeat(127);
        assert!(stored_name(&long, 9999).len() + ".trashinfo".len() <= 255);
        assert_eq!(stored_name(".env", 2), ".env.2");
        assert_eq!(stored_name("a.tar.gz", 3), "a.tar.3.gz");
    }
}
