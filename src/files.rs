use super::*;
use crate::encoding::Encoding;
use std::io::Write;
use std::os::unix::fs::{FileExt, MetadataExt, OpenOptionsExt};

pub const PAGE: usize = 65536;
pub(crate) const LONG_LINE: usize = 256 * 1024;
pub const LIMIT: u64 = 100 * 1024 * 1024;

pub(crate) fn detect<'a>(bytes: &[u8], hint: &'a str) -> (&'a str, usize) {
    if bytes.starts_with(b"\xef\xbb\xbf") {
        ("UTF-8 BOM", 3)
    } else if bytes.starts_with(b"\xff\xfe") {
        ("UTF-16 LE", 2)
    } else if bytes.starts_with(b"\xfe\xff") {
        ("UTF-16 BE", 2)
    } else if hint.is_empty() {
        ("UTF-8", 0)
    } else {
        (hint, 0)
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Utf16 {
    Le,
    Be,
}

impl Utf16 {
    pub(crate) fn for_encoding(name: &str) -> Option<Self> {
        match name {
            "UTF-16 LE" => Some(Self::Le),
            "UTF-16 BE" => Some(Self::Be),
            _ => None,
        }
    }

    pub(crate) fn unit(self, bytes: &[u8]) -> u16 {
        let pair = [bytes[0], bytes[1]];
        match self {
            Self::Le => u16::from_le_bytes(pair),
            Self::Be => u16::from_be_bytes(pair),
        }
    }

    fn bytes(self, unit: u16) -> [u8; 2] {
        match self {
            Self::Le => unit.to_le_bytes(),
            Self::Be => unit.to_be_bytes(),
        }
    }
}

pub fn decode(bytes: &[u8], hint: &str) -> Result<(String, String)> {
    let (name, bom) = detect(bytes, hint);
    Ok((decode_body(&bytes[bom..], name)?, name.into()))
}

/// Decode a buffer the caller no longer needs. UTF-8 keeps the same allocation,
/// so a large document never exists as raw bytes and text at the same time.
fn decode_owned(bytes: Vec<u8>, name: &str) -> Result<String> {
    if !matches!(name, "UTF-8" | "UTF-8 BOM") {
        return decode_body(&bytes, name);
    }
    let text = String::from_utf8(bytes).map_err(|_| "Unknown encoding")?;
    if text.contains('\0') {
        return Err("Binary data or embedded NUL".into());
    }
    Ok(text)
}

/// Decode a whole UTF-8 or UTF-16 body in pieces, so the text is never held in
/// one allocation. Accepts and rejects the same bytes as [`decode_body`].
fn decode_into(
    file: &fs::File,
    (mut at, end): (u64, u64),
    name: &str,
    sink: &mut dyn FnMut(&str),
) -> Result<()> {
    const CHUNK: u64 = 1024 * 1024;
    let codec = Utf16::for_encoding(name);
    if codec.is_some() && !(end - at).is_multiple_of(2) {
        return Err("Odd UTF-16 length".into());
    }
    let mut buf = vec![0; (end - at).min(CHUNK) as usize];
    let mut wide = String::new();
    // Bytes of an unfinished character, kept at the front of the buffer.
    let mut kept = 0;
    while at < end {
        let n = (end - at).min((buf.len() - kept) as u64) as usize;
        file.read_exact_at(&mut buf[kept..kept + n], at)?;
        at += n as u64;
        let filled = kept + n;
        let mut used = filled;
        let text = if let Some(codec) = codec {
            if at < end && (0xd800..=0xdbff).contains(&codec.unit(&buf[filled - 2..])) {
                used -= 2;
            }
            wide.clear();
            for ch in
                char::decode_utf16(buf[..used].as_chunks::<2>().0.iter().map(|p| codec.unit(p)))
            {
                wide.push(ch?);
            }
            wide.as_str()
        } else {
            match std::str::from_utf8(&buf[..filled]) {
                Ok(text) => text,
                Err(e) if e.error_len().is_none() && at < end => {
                    used = e.valid_up_to();
                    std::str::from_utf8(&buf[..used])?
                }
                Err(_) => return Err("Unknown encoding".into()),
            }
        };
        if memchr::memchr(0, text.as_bytes()).is_some() {
            return Err("Binary data or embedded NUL".into());
        }
        sink(text);
        buf.copy_within(used..filled, 0);
        kept = filled - used;
    }
    Ok(())
}

pub(crate) fn decode_body(bytes: &[u8], name: &str) -> Result<String> {
    let text = if let Some(codec) = Utf16::for_encoding(name) {
        if !bytes.len().is_multiple_of(2) {
            return Err("Odd UTF-16 length".into());
        }
        let mut text = String::with_capacity(bytes.len() / 2 * 3);
        for ch in char::decode_utf16(bytes.as_chunks::<2>().0.iter().map(|p| codec.unit(p))) {
            text.push(ch?);
        }
        text
    } else if matches!(name, "UTF-8" | "UTF-8 BOM") {
        std::str::from_utf8(bytes)
            .map_err(|_| "Unknown encoding")?
            .to_owned()
    } else {
        let codec = Encoding::legacy_codec(name).ok_or("Unsupported encoding")?;
        codec
            .decode(bytes)
            .ok_or("Malformed legacy text")?
            .into_owned()
    };
    if text.contains('\0') {
        return Err("Binary data or embedded NUL".into());
    }
    Ok(text)
}

pub(crate) fn is_unicode(name: &str) -> bool {
    matches!(name, "UTF-8" | "UTF-8 BOM") || Utf16::for_encoding(name).is_some()
}

pub fn encode(s: &str, name: &str) -> Result<Vec<u8>> {
    if is_unicode(name) {
        let mut out = Vec::with_capacity(s.len() + 3);
        write_unicode(&mut out, std::iter::once(s), name, name != "UTF-8")?;
        return Ok(out);
    }
    if s.contains('\0') {
        return Err("Embedded NUL".into());
    }
    let codec = Encoding::legacy_codec(name).ok_or("Unsupported encoding")?;
    let unrepresentable = "Cannot represent text in this encoding. Convert to UTF-8.";
    let out = codec.encode(s).ok_or(unrepresentable)?;
    if encoding_rs::Encoding::for_bom(&out).is_some() || codec.decode(&out).as_deref() != Some(s) {
        return Err(unrepresentable.into());
    }
    Ok(out.into_owned())
}

/// Write one piece of text after the other in a Unicode encoding.
fn write_unicode<'a>(
    out: &mut impl Write,
    pieces: impl Iterator<Item = &'a str>,
    name: &str,
    bom: bool,
) -> Result<()> {
    let utf16 = Utf16::for_encoding(name);
    for piece in bom.then_some("\u{feff}").into_iter().chain(pieces) {
        if memchr::memchr(0, piece.as_bytes()).is_some() {
            return Err("Embedded NUL".into());
        }
        let Some(order) = utf16 else {
            out.write_all(piece.as_bytes())?;
            continue;
        };
        let mut block = [0; 4096];
        let mut len = 0;
        for unit in piece.encode_utf16() {
            block[len..len + 2].copy_from_slice(&order.bytes(unit));
            len += 2;
            if len == block.len() {
                out.write_all(&block)?;
                len = 0;
            }
        }
        out.write_all(&block[..len])?;
    }
    Ok(())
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
/// The filesystem's data revision. Attribute, permission and timestamp changes
/// leave it alone. None when the volume does not maintain one.
#[cfg(target_os = "macos")]
pub(crate) fn generation(file: &fs::File) -> Option<u32> {
    use std::os::fd::AsRawFd;
    let mut request = libc::attrlist {
        bitmapcount: libc::ATTR_BIT_MAP_COUNT,
        reserved: 0,
        commonattr: libc::ATTR_CMN_GEN_COUNT,
        volattr: 0,
        dirattr: 0,
        fileattr: 0,
        forkattr: 0,
    };
    // The reply is its own length followed by the counter.
    let mut reply = [0u32; 2];
    // SAFETY: both pointers are valid for the call and the size bounds the write.
    let status = unsafe {
        libc::fgetattrlist(
            file.as_raw_fd(),
            (&raw mut request).cast(),
            reply.as_mut_ptr().cast(),
            size_of_val(&reply),
            libc::FSOPT_ATTR_CMN_EXTENDED,
        )
    };
    (status == 0 && reply[0] as usize == size_of_val(&reply) && reply[1] != 0).then_some(reply[1])
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn generation(_: &fs::File) -> Option<u32> {
    None
}

// Device, inode, length and both modification time fields. Only ctime may differ.
pub(crate) fn same_content_fields(a: &str, b: &str) -> bool {
    a.split(':').take(5).eq(b.split(':').take(5))
}

/// Accept attribute changes made while the bytes were read. Finder records the
/// last use of a file as it opens it, which must not refuse the document.
fn settle_read(
    file: &fs::File,
    path: &Path,
    before: (&str, Option<u32>),
) -> Result<(String, Option<u32>, fs::Metadata)> {
    let meta = file.metadata()?;
    let stamp = version(&meta);
    // Read the counter before the final stamp check so both name these bytes.
    let after = generation(file);
    let untouched = stamp == before.0
        || (same_content_fields(&stamp, before.0) && after.is_some() && after == before.1);
    if !untouched {
        return Err("Changed while reading".into());
    }
    verify_open(file, path, &stamp, "Changed while reading")?;
    Ok((stamp, after, meta))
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
    save_with(p, expected, |tmp| {
        tmp.write_all(bytes)?;
        Ok(())
    })
}

/// Save text in a Unicode encoding without joining its pieces in memory.
pub(crate) fn save_unicode<'a>(
    p: &Path,
    expected: &str,
    pieces: impl Iterator<Item = &'a str>,
    name: &str,
    bom: bool,
) -> Result<Value> {
    save_with(p, expected, |tmp| {
        let mut out = std::io::BufWriter::with_capacity(1024 * 1024, tmp);
        write_unicode(&mut out, pieces, name, bom)?;
        Ok(out.flush()?)
    })
}

pub(crate) struct Patch {
    pub range: std::ops::Range<u64>,
    pub bytes: Vec<u8>,
}

// Preserve untouched bytes, metadata and the same final stamp check as normal saves.
pub(crate) fn save_patches(p: &Path, expected: &str, edits: &[Patch]) -> Result<Value> {
    use std::io::{Read, Seek, SeekFrom};
    let mut original = open_regular(p)?;
    let len = original.metadata()?.len();
    let changed = "File changed during streamed save";
    verify_open(&original, p, expected, changed)?;
    save_with(p, expected, |out| {
        let mut offset = 0;
        for edit in edits {
            if edit.range.start < offset
                || edit.range.start > edit.range.end
                || edit.range.end > len
            {
                return Err("Invalid replacement range".into());
            }
            let keep = edit.range.start - offset;
            if std::io::copy(&mut (&mut original).take(keep), out)? != keep {
                return Err(changed.into());
            }
            out.write_all(&edit.bytes)?;
            offset = edit.range.end;
            original.seek(SeekFrom::Start(offset))?;
        }
        if std::io::copy(&mut (&mut original).take(len - offset), out)? != len - offset {
            return Err(changed.into());
        }
        verify_open(&original, p, expected, changed)
    })
}

pub(crate) fn fragment(text: &str, name: &str) -> Result<Vec<u8>> {
    let mut bytes = encode(text, if name == "UTF-8 BOM" { "UTF-8" } else { name })?;
    if Utf16::for_encoding(name).is_some() {
        bytes.drain(..2);
    }
    Ok(bytes)
}

fn save_with(
    p: &Path,
    expected: &str,
    write: impl FnOnce(&mut fs::File) -> Result<()>,
) -> Result<Value> {
    let parent = p.parent().ok_or("Missing directory")?;
    #[cfg(not(target_os = "linux"))]
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    // A new file follows the umask, or the default access list of its folder.
    #[cfg(target_os = "linux")]
    let mut tmp = {
        use std::os::unix::fs::PermissionsExt;
        let mode = if expected.is_empty() { 0o666 } else { 0o600 };
        tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(mode))
            .tempfile_in(parent)?
    };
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
        #[cfg(target_os = "linux")]
        {
            let original = fs::File::open(p)?;
            if version(&original.metadata()?) != expected {
                return Err(conflict.into());
            }
            crate::linux::copy_metadata(&original, tmp.as_file())
                .map_err(|e| format!("Cannot preserve metadata. Save a copy. {e}"))?;
        }
        tmp.as_file().set_permissions(m.permissions())?;
    }
    write(tmp.as_file_mut())?;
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

pub(crate) const EDITABLE_BYTES: u64 = 128 * 1024 * 1024;
pub(crate) const EDITABLE_TEXT: usize = EDITABLE_BYTES as usize / 2 * 3;

pub(crate) enum OpenMode<'a> {
    Auto(u64),
    Page(u64),
    EditLarge,
    // Pass the text on in pieces and leave Loaded::text empty.
    EditLargeInto(&'a mut dyn FnMut(&str)),
}

pub(crate) struct Loaded {
    pub stamp: String,
    pub generation: Option<u32>,
    pub size: u64,
    pub identity: String,
    pub protected: bool,
    pub encoding: String,
    pub bom: usize,
    pub text: String,
    // Requested page boundaries in physical file bytes, excluding the BOM.
    pub range: Option<std::ops::Range<u64>>,
}

pub(crate) fn open_regular(path: &Path) -> Result<fs::File> {
    let file = fs::File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err("Regular files only".into());
    }
    Ok(file)
}

pub(crate) fn verify_open(file: &fs::File, path: &Path, stamp: &str, message: &str) -> Result<()> {
    if version(&file.metadata()?) != stamp || version(&fs::metadata(path)?) != stamp {
        return Err(message.to_owned().into());
    }
    Ok(())
}

// A lone CR and LF occupy the same space in UTF-8 and UTF-16. Keep CRLF
// intact so read_offset can still reject the middle of a two-unit break.
pub(crate) fn page_lines(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut breaks = memchr::memchr_iter(b'\r', bytes)
        .filter(|&i| bytes.get(i + 1) != Some(&b'\n'))
        .peekable();
    breaks.peek()?;
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for i in breaks {
        out.push_str(&text[from..i]);
        out.push('\n');
        from = i + 1;
    }
    out.push_str(&text[from..]);
    Some(out)
}

// Scan whole line terminators without decoding the rest of the file. If the
// last code unit might start a CRLF, read it again with the following chunk.
pub(crate) fn line_chunk<'a>(
    file: &fs::File,
    offset: u64,
    end: u64,
    buf: &'a mut [u8],
    codec: Option<Utf16>,
) -> std::io::Result<&'a [u8]> {
    let mut n = (end - offset).min(buf.len() as u64) as usize;
    file.read_exact_at(&mut buf[..n], offset)?;
    if offset + (n as u64) < end {
        let width = if codec.is_some() { 2 } else { 1 };
        if codec.map_or(buf[n - 1] == b'\r', |c| c.unit(&buf[n - width..]) == 13) {
            n -= width;
        }
    }
    Ok(&buf[..n])
}

pub(crate) fn line_ends(bytes: &[u8], codec: Option<Utf16>) -> impl Iterator<Item = usize> + '_ {
    let width = if codec.is_some() { 2 } else { 1 };
    let unit = move |i: usize| codec.map_or(bytes[i] as u16, |c| c.unit(&bytes[i..]));
    memchr::memchr2_iter(b'\r', b'\n', bytes).filter_map(move |i| {
        let start = i - i % width;
        let end = start + width;
        if end > bytes.len() {
            return None;
        }
        match unit(start) {
            10 => Some(end),
            13 if end + width > bytes.len() || unit(end) != 10 => Some(end),
            _ => None,
        }
    })
}

fn page_text(
    file: &fs::File,
    len: u64,
    at: u64,
    name: &str,
    bom: usize,
) -> Result<(String, std::ops::Range<u64>)> {
    let utf16 = Utf16::for_encoding(name);
    let single = matches!(name, "Windows-1252" | "Windows-1254");
    if !single && utf16.is_none() && !matches!(name, "UTF-8" | "UTF-8 BOM") {
        return Err("Paged view requires UTF-8 or UTF-16".into());
    }
    if utf16.is_some() && !len.is_multiple_of(2) {
        return Err("Odd UTF-16 length".into());
    }
    let at = at.min(len);
    let base = at.saturating_sub(4) & !1;
    let mut buffer = vec![0; ((len - base).min(PAGE as u64 + 12)) as usize];
    file.read_exact_at(&mut buffer, base)?;
    let boundary = |pos: u64| {
        let mut i = (pos.max(bom as u64) - base) as usize;
        if let Some(codec) = utf16 {
            i += i % 2;
            if i > 0 && i < buffer.len() {
                let prev = codec.unit(&buffer[i - 2..]);
                let next = codec.unit(&buffer[i..]);
                if ((0xd800..=0xdbff).contains(&prev) && (0xdc00..=0xdfff).contains(&next))
                    || (prev == 13 && next == 10)
                {
                    i += 2;
                }
            }
        } else {
            let end = (i + 3).min(buffer.len());
            while !single && i < end && buffer[i] & 0xc0 == 0x80 {
                i += 1;
            }
            if buffer.get(i) == Some(&b'\n') && i > 0 && buffer[i - 1] == b'\r' {
                i += 1;
            }
        }
        i
    };
    let start = boundary(at);
    let end = boundary(at.saturating_add(PAGE as u64).min(len));
    let text = decode_body(&buffer[start..end], name)?;
    Ok((
        page_lines(&text).unwrap_or(text),
        base + start as u64..base + end as u64,
    ))
}

pub(crate) fn load_text(
    path: &Path,
    hint: &str,
    mode: OpenMode,
    expected: Option<&str>,
) -> Result<Loaded> {
    let file = open_regular(path)?;
    let meta = file.metadata()?;
    let size = meta.len();
    let stamp = version(&meta);
    if expected.is_some_and(|expected| expected != stamp) {
        return Err("File changed on disk. Reload before continuing.".into());
    }
    let before = generation(&file);
    let protected = !safe(&meta) || fs::symlink_metadata(path)?.is_symlink();
    let mut prefix = [0; 3];
    let prefix = &mut prefix[..size.min(3) as usize];
    file.read_exact_at(prefix, 0)?;
    let (name, bom) = detect(prefix, hint);
    let mut range = None;
    let mut read_page = |at| {
        let (text, bytes) = page_text(&file, size, at, name, bom)?;
        range = Some(bytes);
        Ok::<_, Box<dyn std::error::Error>>(text)
    };
    let text = match mode {
        OpenMode::Page(at) => read_page(at)?,
        OpenMode::Auto(threshold) if size >= threshold => read_page(0)?,
        mode @ (OpenMode::EditLarge | OpenMode::EditLargeInto(_)) => {
            if size > EDITABLE_BYTES {
                return Err("Editable mode is limited to 128 MiB on disk".into());
            }
            if protected {
                return Err("Protected or linked file".into());
            }
            if Utf16::for_encoding(name).is_none() && !matches!(name, "UTF-8" | "UTF-8 BOM") {
                return Err("Large-file editing requires UTF-8 or UTF-16".into());
            }
            if let OpenMode::EditLargeInto(sink) = mode {
                decode_into(&file, (bom as u64, size), name, sink)?;
                String::new()
            } else {
                let mut data = vec![0; size as usize - bom];
                file.read_exact_at(&mut data, bom as u64)?;
                decode_owned(data, name)?
            }
        }
        OpenMode::Auto(_) => {
            // The mark counts toward the first line but never enters the text buffer.
            let mut left = size - bom as u64;
            let mut data = Vec::with_capacity(left as usize);
            let mut run = bom;
            let mut buf = [0; PAGE];
            let utf16 = Utf16::for_encoding(name);
            while left != 0 && run < LONG_LINE {
                let n = left.min(PAGE as u64) as usize;
                file.read_exact_at(&mut buf[..n], size - left)?;
                left -= n as u64;
                let reached = if let Some(codec) = utf16 {
                    buf[..n].as_chunks::<2>().0.iter().any(|p| {
                        run = if matches!(codec.unit(p), 10 | 13) {
                            0
                        } else {
                            run + 2
                        };
                        run >= LONG_LINE
                    })
                } else {
                    buf[..n].iter().any(|b| {
                        run = if matches!(b, b'\r' | b'\n') {
                            0
                        } else {
                            run + 1
                        };
                        run >= LONG_LINE
                    })
                };
                if reached {
                    break;
                }
                data.extend_from_slice(&buf[..n]);
            }
            if run >= LONG_LINE {
                read_page(0)?
            } else {
                decode_owned(data, name)?
            }
        }
    };
    let (stamp, generation, meta) = settle_read(&file, path, (&stamp, before))?;
    Ok(Loaded {
        stamp,
        generation,
        size,
        identity: format!("{}:{}", meta.dev(), meta.ino()),
        protected: protected || !safe(&meta),
        encoding: name.into(),
        bom,
        text,
        range,
    })
}

pub fn load(path: &Path, hint: &str, offset: Option<u64>) -> Result<Value> {
    let file = load_text(
        path,
        hint,
        offset.map_or(OpenMode::Auto(LIMIT), OpenMode::Page),
        None,
    )?;
    let mut info = json!({
        "stamp": file.stamp,
        "size": file.size,
        "identity": file.identity,
        "protected": file.protected,
        "encoding": file.encoding,
        "text": file.text,
    });
    if let Some(range) = file.range {
        info["offset"] = json!(if offset.unwrap_or_default() == 0 {
            0
        } else {
            range.start
        });
        info["next"] = json!(range.end);
    }
    Ok(info)
}

#[test]
fn streamed_decoding_matches_whole_decoding() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.txt");
    // Shift multi-byte characters and surrogate pairs across the 1 MiB pieces.
    let mut cases = vec![];
    for shift in 0..5 {
        let text = format!("{}{}", "a".repeat(shift), "é東🤗\r\n".repeat(200_000));
        for name in ["UTF-8", "UTF-8 BOM", "UTF-16 LE", "UTF-16 BE"] {
            cases.push((name, encode(&text, name).unwrap()));
        }
    }
    cases.push(("UTF-8", vec![]));
    // Truncated or invalid at the end, at a piece boundary, and an embedded NUL.
    let filler = vec![b'a'; 1024 * 1024 - 1];
    for tail in [
        &b"\xe2\x82"[..],
        b"\xffabc",
        b"\xe2\x82a",
        b"\0",
        b"a\xe2\x82\xac",
    ] {
        cases.push(("UTF-8", [&filler[..], tail].concat()));
    }
    for tail in [&b"\x3d\xd8"[..], b"\x3d\xd8a\0", b"\x17\xdd", b"\0\0"] {
        let body: Vec<u8> = [&b"a\0".repeat(512 * 1024 - 1)[..], tail].concat();
        cases.push(("UTF-16 LE", [&b"\xff\xfe"[..], &body].concat()));
    }
    for (i, (name, bytes)) in cases.into_iter().enumerate() {
        fs::write(&path, &bytes).unwrap();
        let bom = detect(&bytes, name).1;
        let mut streamed = String::new();
        let file = open_regular(&path).unwrap();
        let result = decode_into(&file, (bom as u64, bytes.len() as u64), name, &mut |s| {
            streamed.push_str(s)
        });
        match decode_body(&bytes[bom..], name) {
            Ok(whole) => {
                result.unwrap();
                assert!(streamed == whole, "case {i}");
            }
            Err(_) => assert!(result.is_err(), "case {i}"),
        }
    }
}

#[test]
#[cfg(target_os = "macos")]
fn reads_survive_attribute_changes_but_not_writes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.txt");
    fs::write(&path, "one two").unwrap();
    let file = open_regular(&path).unwrap();
    let stamp = version(&file.metadata().unwrap());
    let Some(before) = generation(&file) else {
        return; // This volume keeps no data revision.
    };
    let settle = |stamp: &str, before| settle_read(&file, &path, (stamp, before));
    // An older ctime stands in for one that moved during the read.
    let older = format!("{}:0:0", stamp.rsplitn(3, ':').last().unwrap());
    assert_eq!(settle(&older, Some(before)).unwrap().0, stamp);
    assert!(settle(&older, None).is_err());
    assert!(settle(&stamp, None).is_ok());

    // Same size and modification time, but new bytes.
    let modified = file.metadata().unwrap().modified().unwrap();
    let writer = fs::File::options().write(true).open(&path).unwrap();
    writer.write_all_at(b"six", 0).unwrap();
    writer.set_modified(modified).unwrap();
    assert!(settle(&older, Some(before)).is_err());
}

#[test]
fn owned_loads_match_borrowed_decoding() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.txt");
    // Put multi-byte characters across the 64 KiB read boundary, with and without a mark.
    let long = format!(
        "{}\n{}🤗λ\r\nend",
        "a".repeat(PAGE / 2),
        "b".repeat(PAGE / 2 - 3)
    );
    let mut cases: Vec<Vec<u8>> = ["", "a\rb", "İ\r\nλ", &long]
        .iter()
        .flat_map(|text| {
            ["UTF-8", "UTF-8 BOM", "UTF-16 LE", "UTF-16 BE"].map(|name| encode(text, name).unwrap())
        })
        .collect();
    cases.extend([
        b"bad\xff".to_vec(),
        b"nul\0".to_vec(),
        b"\xef\xbb\xbf\0".to_vec(),
        b"\xff\xfea".to_vec(),
    ]);
    for bytes in cases {
        fs::write(&path, &bytes).unwrap();
        let expected = decode(&bytes, "").map_err(|e| e.to_string());
        for mode in [OpenMode::Auto(LIMIT), OpenMode::EditLarge] {
            let got = load_text(&path, "", mode, None)
                .map(|file| {
                    assert!(file.range.is_none());
                    (file.text, file.encoding)
                })
                .map_err(|e| e.to_string());
            assert_eq!(got, expected);
        }
    }
}

#[test]
fn long_line_limit_includes_the_byte_order_mark() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("line.txt");
    for (len, paged) in [(LONG_LINE - 4, false), (LONG_LINE - 3, true)] {
        fs::write(&path, encode(&"x".repeat(len), "UTF-8 BOM").unwrap()).unwrap();
        let file = load_text(&path, "", OpenMode::Auto(LIMIT), None).unwrap();
        assert_eq!(file.range.is_some(), paged);
    }
}

/// A folder on the volume that `NRR_SMALL_VOLUME` names, for tests that fill it. The
/// volume has to be smaller than 1 GiB, so that nobody fills a disk in use by mistake.
#[cfg(test)]
pub(crate) fn small_volume() -> tempfile::TempDir {
    let volume = std::env::var_os("NRR_SMALL_VOLUME")
        .expect("Set NRR_SMALL_VOLUME to an empty volume of about 480 MiB");
    let (free, size) = space(Path::new(&volume));
    assert!(
        size < 1 << 30 && free >= 300 << 20,
        "{free} of {size} bytes are free on NRR_SMALL_VOLUME, expected a volume under 1 GiB with 300 MiB free"
    );
    tempfile::tempdir_in(volume).unwrap()
}

/// The bytes that a new file in this folder can still take.
#[cfg(test)]
pub(crate) fn room(dir: &Path) -> u64 {
    space(dir).0
}

/// The same, and the size of the whole volume.
#[cfg(test)]
fn space(dir: &Path) -> (u64, u64) {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(dir.as_os_str().as_bytes()).unwrap();
    let mut volume: libc::statvfs = unsafe { std::mem::zeroed() };
    assert_eq!(unsafe { libc::statvfs(path.as_ptr(), &mut volume) }, 0);
    // Root may also write into the blocks that ext4 keeps back for it.
    let blocks = if unsafe { libc::geteuid() } == 0 {
        volume.f_bfree
    } else {
        volume.f_bavail
    };
    let unit = volume.f_frsize as u64;
    (blocks as u64 * unit, volume.f_blocks as u64 * unit)
}

/// Fill the volume of a folder until at most `leave` bytes are free.
#[cfg(test)]
pub(crate) fn fill(dir: &Path, leave: u64) -> std::path::PathBuf {
    let path = dir.join("filler.bin");
    let mut file = fs::File::create(&path).unwrap();
    let block = vec![0x55; 1 << 20];
    loop {
        // A file system counts the room only once the data is on the disk.
        file.sync_all().unwrap();
        let free = room(dir);
        if free <= leave {
            return path;
        }
        let part = (free - leave).min(block.len() as u64) as usize;
        if file.write_all(&block[..part]).is_err() {
            return path;
        }
    }
}

#[test]
fn no_space_during_streamed_save_keeps_original_and_cleans_temp() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("original.txt");
    fs::write(&path, b"unchanged").unwrap();
    let stamp = version(&fs::metadata(&path).unwrap());
    let result = save_with(&path, &stamp, |out| {
        out.write_all(b"partial output")?;
        Err(std::io::Error::from_raw_os_error(libc::ENOSPC).into())
    });
    assert!(result.is_err());
    assert_eq!(fs::read(&path).unwrap(), b"unchanged");
    assert_eq!(version(&fs::metadata(&path).unwrap()), stamp);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[cfg(target_os = "linux")]
#[test]
fn saves_follow_the_umask_first_and_the_original_later() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("new.txt");
    let mode = |p: &Path| fs::metadata(p).unwrap().mode() & 0o7777;
    let plain = dir.path().join("plain");
    fs::File::create(&plain).unwrap();
    let info = save(&path, "", b"one").unwrap();
    assert_eq!(mode(&path), mode(&plain));
    // Linux stamps a file with the time of the last tick, up to 10 ms ago. In the tick of
    // the save the stamp stays as it was, so change the mode until the tick has passed.
    loop {
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        if version(&fs::metadata(&path).unwrap()) != info["stamp"].as_str().unwrap() {
            break;
        }
    }
    assert!(save(&path, info["stamp"].as_str().unwrap(), b"two").is_err());
    let stamp = version(&fs::metadata(&path).unwrap());
    save(&path, &stamp, b"two").unwrap();
    assert_eq!(mode(&path), 0o640);
    assert_eq!(fs::read(path).unwrap(), b"two");
}
