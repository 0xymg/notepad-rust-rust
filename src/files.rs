use super::*;
use encoding_rs::{WINDOWS_1252, WINDOWS_1254};
use std::io::{Read, Write};
use std::os::unix::fs::{FileExt, MetadataExt};
use tempfile::NamedTempFile;

pub const PAGE: usize = 65536;
pub const LIMIT: u64 = 100 * 1024 * 1024;

pub fn decode(bytes: &[u8], hint: &str) -> Result<(String, String)> {
    let (name, b) = if let Some(b) = bytes.strip_prefix(&[239, 187, 191]) {
        ("UTF-8 BOM", b)
    } else if let Some(b) = bytes.strip_prefix(&[255, 254]) {
        ("UTF-16 LE", b)
    } else if let Some(b) = bytes.strip_prefix(&[254, 255]) {
        ("UTF-16 BE", b)
    } else if hint.is_empty() {
        ("UTF-8", bytes)
    } else {
        (hint, bytes)
    };
    let text = match name {
        "UTF-8" | "UTF-8 BOM" => std::str::from_utf8(b)
            .map_err(|_| "Unknown encoding")?
            .to_owned(),
        "UTF-16 LE" | "UTF-16 BE" => {
            if !b.len().is_multiple_of(2) {
                return Err("Odd UTF-16 length".into());
            }
            let units = b
                .chunks_exact(2)
                .map(|p| {
                    if name.ends_with("LE") {
                        u16::from_le_bytes([p[0], p[1]])
                    } else {
                        u16::from_be_bytes([p[0], p[1]])
                    }
                })
                .collect::<Vec<_>>();
            String::from_utf16(&units)?
        }
        "Windows-1254" | "Windows-1252" => {
            let codec = if name.ends_with("54") {
                WINDOWS_1254
            } else {
                WINDOWS_1252
            };
            codec
                .decode_without_bom_handling_and_without_replacement(b)
                .ok_or("Malformed legacy text")?
                .into_owned()
        }
        _ => return Err("Unsupported encoding".into()),
    };
    if text.contains('\0') {
        return Err("Binary data or embedded NUL".into());
    }
    Ok((text, name.to_string()))
}
pub fn encode(s: &str, name: &str) -> Result<Vec<u8>> {
    if s.contains('\0') {
        return Err("Embedded NUL".into());
    }
    Ok(match name {
        "UTF-8" => s.as_bytes().to_vec(),
        "UTF-8 BOM" => [&[239, 187, 191], s.as_bytes()].concat(),
        "UTF-16 LE" | "UTF-16 BE" => std::iter::once(0xfeff)
            .chain(s.encode_utf16())
            .flat_map(|u| {
                if name.ends_with("LE") {
                    u.to_le_bytes()
                } else {
                    u.to_be_bytes()
                }
            })
            .collect(),
        "Windows-1254" | "Windows-1252" => {
            let codec = if name.ends_with("54") {
                WINDOWS_1254
            } else {
                WINDOWS_1252
            };
            let (out, _, bad) = codec.encode(s);
            if bad
                || codec
                    .decode_without_bom_handling_and_without_replacement(&out)
                    .as_deref()
                    != Some(s)
            {
                return Err("Cannot represent text in this encoding. Convert to UTF-8.".into());
            }
            out.into_owned()
        }
        _ => return Err("Unsupported encoding".into()),
    })
}
pub fn version(m: &fs::Metadata) -> String {
    format!(
        "{}:{}:{}:{}:{}:{}:{}",
        m.dev(),
        m.ino(),
        m.len(),
        m.mtime(),
        m.mtime_nsec(),
        m.ctime(),
        m.ctime_nsec()
    )
}
pub(crate) fn safe(m: &fs::Metadata) -> bool {
    m.is_file() && m.nlink() == 1 && !m.permissions().readonly() && m.mode() & 0o7000 == 0
}
pub fn stat(p: &Path) -> Result<Value> {
    let m = fs::metadata(p)?;
    Ok(
        json!({"stamp":version(&m),"size":m.len(),"identity":format!("{}:{}",m.dev(),m.ino()),"protected":!safe(&m)||p.is_symlink()}),
    )
}
pub fn save(p: &Path, expected: &str, bytes: &[u8]) -> Result<Value> {
    let parent = p.parent().ok_or("Missing directory")?;
    let mut tmp = NamedTempFile::new_in(parent)?;
    let conflict = "File changed externally. Reload or save a copy.";
    if !expected.is_empty() {
        let m = fs::symlink_metadata(p)?;
        if version(&m) != expected {
            return Err(conflict.into());
        }
        if !safe(&m) {
            return Err("Protected or linked file. Save a copy.".into());
        }
        #[cfg(target_os = "macos")]
        {
            use std::os::fd::AsRawFd;
            let original = fs::File::open(p)?;
            if version(&original.metadata()?) != expected {
                return Err(conflict.into());
            }
            // COPYFILE_ACL | COPYFILE_XATTR, using descriptors pinned to the checked files.
            if unsafe {
                libc::fcopyfile(
                    original.as_raw_fd(),
                    tmp.as_file().as_raw_fd(),
                    std::ptr::null_mut(),
                    5,
                )
            } != 0
            {
                return Err("Cannot preserve metadata. Save a copy.".into());
            }
        }
        tmp.as_file().set_permissions(m.permissions())?;
    }
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    if expected.is_empty() {
        tmp.persist_noclobber(p)?;
    } else {
        if version(&fs::symlink_metadata(p)?) != expected {
            return Err(conflict.into());
        }
        tmp.persist(p)?;
    }
    fs::File::open(parent)?.sync_all()?;
    stat(p)
}

pub fn load(p: &Path, hint: &str, offset: Option<u64>) -> Result<Value> {
    let mut info = stat(p)?;
    if !fs::metadata(p)?.is_file() {
        return Err("Regular files only".into());
    }
    let mut f = fs::File::open(p)?;
    let len = f.metadata()?.len();
    if !f.metadata()?.is_file() {
        return Err("Regular files only".into());
    }
    let mut data = Vec::new();
    let mut viewer = offset.is_some() || len >= LIMIT;
    let mut run = 0;
    while !viewer {
        let mut buf = [0; PAGE];
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        for &b in &buf[..n] {
            if b == 10 || b == 13 {
                run = 0
            } else {
                run += 1
            }
            if run >= 256 * 1024 {
                viewer = true;
                break;
            }
        }
        if data.len() + n > LIMIT as usize {
            viewer = true;
        }
        data.extend_from_slice(&buf[..n]);
    }
    let (text, codec) = if viewer {
        let at = offset.unwrap_or(0).min(len.saturating_sub(1));
        let base = at.saturating_sub(4);
        let mut buf = vec![0; ((len - base).min(PAGE as u64 + 12)) as usize];
        f.read_exact_at(&mut buf, base)?;
        let boundary = |mut i: usize| {
            while i < buf.len()
                && (buf[i] & 192 == 128 || (buf[i] == 10 && i > 0 && buf[i - 1] == 13))
            {
                i += 1;
            }
            i
        };
        let start = boundary((at - base) as usize);
        // Align both ends to the same grid so reverse navigation is lossless.
        let end = boundary(((at - base) as usize + PAGE).min(buf.len()));
        info["offset"] = json!(base + start as u64);
        info["next"] = json!(base + end as u64);
        if base + start as u64 == 0 {
            decode(&buf[start..end], hint)?
        } else {
            // A BOM-like sequence inside a file is content.
            let text = std::str::from_utf8(&buf[start..end])?;
            if text.contains('\0') {
                return Err("Binary data or embedded NUL".into());
            }
            (text.to_owned(), "UTF-8".into())
        }
    } else {
        decode(&data, hint)?
    };
    if info["stamp"] != version(&f.metadata()?) || info["stamp"] != stat(p)?["stamp"] {
        return Err("Changed while reading".into());
    }
    info["text"] = json!(text);
    info["encoding"] = json!(codec);
    Ok(info)
}
