//! Where the private files of this user live.
use std::{
    env, io,
    path::{Path, PathBuf},
};

pub(crate) fn home() -> io::Result<PathBuf> {
    env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| io::Error::other("Home directory unavailable"))
}

/// The folder for applications' data, which also holds the trash.
#[cfg(target_os = "linux")]
pub(crate) fn data_home() -> io::Result<PathBuf> {
    match env::var_os("XDG_DATA_HOME").map(PathBuf::from) {
        Some(path) if path.is_absolute() => Ok(path),
        _ => Ok(home()?.join(".local/share")),
    }
}

/// Sessions, preferences and backups below the given home folder.
pub fn data_in(home: &Path) -> PathBuf {
    home.join(if cfg!(target_os = "macos") {
        "Library/Application Support/me.ymg.notepadrr"
    } else {
        ".local/share/notepadrr"
    })
}

pub fn data() -> io::Result<PathBuf> {
    #[cfg(target_os = "linux")]
    return Ok(data_home()?.join("notepadrr"));
    #[cfg(not(target_os = "linux"))]
    Ok(data_in(&home()?))
}
