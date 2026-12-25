//! What the desktop does for us on macOS and an application does itself on Linux.
pub mod instance;
pub mod trash;

use std::{
    ffi::CString,
    fs::File,
    io,
    os::{fd::AsRawFd, unix::ffi::OsStrExt},
    path::Path,
};

pub(crate) fn c_path(path: &Path) -> io::Result<CString> {
    Ok(CString::new(path.as_os_str().as_bytes())?)
}

fn check(status: libc::c_int) -> io::Result<()> {
    if status == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Rename without ever replacing a file, even one that appears at this moment.
pub(crate) fn rename_exclusive(from: &Path, to: &Path) -> io::Result<()> {
    let (old, new) = (c_path(from)?, c_path(to)?);
    let cwd = libc::AT_FDCWD;
    // SAFETY: both paths are live C strings.
    let result = check(unsafe {
        libc::renameat2(cwd, old.as_ptr(), cwd, new.as_ptr(), libc::RENAME_NOREPLACE)
    });
    match result {
        Err(e) if matches!(e.raw_os_error(), Some(libc::EINVAL | libc::ENOSYS)) => {
            // NFS and some FUSE volumes lack the flag. A link refuses a taken name too.
            // SAFETY: both paths are live C strings.
            check(unsafe { libc::linkat(cwd, old.as_ptr(), cwd, new.as_ptr(), 0) })?;
            std::fs::remove_file(from).inspect_err(|_| {
                let _ = std::fs::remove_file(to);
            })
        }
        result => result,
    }
}

// Access lists, tags and the security label. The kernel keeps the others itself.
fn is_kept(name: &[u8]) -> bool {
    name.starts_with(b"user.") || name.starts_with(b"system.") || name == b"security.selinux"
}

// Ask for the size first. Another process can still change it before the second call.
fn sized(mut call: impl FnMut(*mut libc::c_void, usize) -> isize) -> io::Result<Vec<u8>> {
    let len = usize::try_from(call(std::ptr::null_mut(), 0));
    let mut data = vec![0u8; len.map_err(|_| io::Error::last_os_error())?];
    if !data.is_empty() {
        let len = usize::try_from(call(data.as_mut_ptr().cast(), data.len()));
        data.truncate(len.map_err(|_| io::Error::last_os_error())?);
    }
    Ok(data)
}

fn attributes(file: &File) -> io::Result<Vec<(CString, Vec<u8>)>> {
    let fd = file.as_raw_fd();
    // SAFETY: the buffer is valid for the given length and the descriptor is open.
    let names = match sized(|p, n| unsafe { libc::flistxattr(fd, p.cast(), n) }) {
        Err(e) if e.raw_os_error() == Some(libc::ENOTSUP) => return Ok(Vec::new()),
        names => names?,
    };
    names
        .split(|c| *c == 0)
        .filter(|name| is_kept(name))
        .map(|name| {
            let name = CString::new(name)?;
            // SAFETY: as above, and the name is a live C string.
            let value = sized(|p, n| unsafe { libc::fgetxattr(fd, name.as_ptr(), p, n) })?;
            Ok((name, value))
        })
        .collect()
}

/// Give a replacement the group, access list and attributes of the original.
pub(crate) fn copy_metadata(from: &File, to: &File) -> io::Result<()> {
    use std::os::unix::fs::{MetadataExt, fchown};
    let (old, new) = (from.metadata()?, to.metadata()?);
    if (old.uid(), old.gid()) != (new.uid(), new.gid()) {
        // Only root can give a file away. The group has to stay for the others who use it.
        fchown(to, Some(old.uid()), Some(old.gid()))
            .or_else(|_| fchown(to, None, Some(old.gid())))?;
    }
    let (wanted, present) = (attributes(from)?, attributes(to)?);
    let fd = to.as_raw_fd();
    for (name, _) in present
        .iter()
        .filter(|(n, _)| !wanted.iter().any(|(w, _)| w == n))
    {
        // A default access list of the folder must not widen the access to this file.
        // SAFETY: the name is a live C string.
        check(unsafe { libc::fremovexattr(fd, name.as_ptr()) })?;
    }
    for (name, value) in wanted.iter().filter(|entry| !present.contains(entry)) {
        // SAFETY: the name is a live C string and the value has the given length.
        check(unsafe {
            libc::fsetxattr(fd, name.as_ptr(), value.as_ptr().cast(), value.len(), 0)
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn set(file: &File, name: &std::ffi::CStr, value: &[u8]) -> io::Result<()> {
        // SAFETY: the name is a live C string and the value has the given length.
        check(unsafe {
            let data = value.as_ptr().cast();
            libc::fsetxattr(file.as_raw_fd(), name.as_ptr(), data, value.len(), 0)
        })
    }

    #[test]
    fn a_rename_never_replaces_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let [a, b, c] = ["a", "b", "c"].map(|n| dir.path().join(n));
        fs::write(&a, "one").unwrap();
        fs::write(&b, "two").unwrap();
        let error = rename_exclusive(&a, &b).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&b).unwrap(), b"two");
        rename_exclusive(&a, &c).unwrap();
        assert!(!a.exists());
        assert_eq!(fs::read(c).unwrap(), b"one");
    }

    #[test]
    fn replacements_take_over_attributes() {
        // The system's folder for temporary files may be a tmpfs without user attributes.
        let dir = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))
            .or_else(|_| tempfile::tempdir())
            .unwrap();
        let [from, to] = ["a", "b"].map(|n| File::create_new(dir.path().join(n)).unwrap());
        if set(&from, c"user.nrr.tag", b"red").is_err() {
            return; // This volume keeps none.
        }
        set(&from, c"user.nrr.empty", b"").unwrap();
        set(&to, c"user.nrr.tag", b"blue").unwrap();
        set(&to, c"user.nrr.extra", b"x").unwrap();
        // Version 2 with entries for the owner, user 12345, group, mask and others.
        let mut list = 2u32.to_le_bytes().to_vec();
        for (tag, access, id) in [
            (1u16, 6u16, u32::MAX),
            (2, 6, 12345),
            (4, 4, u32::MAX),
            (16, 6, u32::MAX),
            (32, 0, u32::MAX),
        ] {
            list.extend(tag.to_le_bytes());
            list.extend(access.to_le_bytes());
            list.extend(id.to_le_bytes());
        }
        let lists = set(&from, c"system.posix_acl_access", &list).is_ok();
        copy_metadata(&from, &to).unwrap();
        assert_eq!(attributes(&from).unwrap(), attributes(&to).unwrap());
        assert_eq!(attributes(&to).unwrap().len(), 2 + usize::from(lists));
        copy_metadata(&to, &from).unwrap();
    }
}
