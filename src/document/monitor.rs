//! Fixed-size tail snapshots. Reopen by path so log rotation is visible.
use super::{Page, Source, files};
use std::fs::{File, Metadata};
use std::io;
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Opened,
    Grew(u64),
    Truncated,
    Replaced,
    Rewritten,
}

#[derive(Debug)]
pub struct Tail {
    pub source: Source,
    pub text: String,
    pub change: Change,
}

fn change(previous: Option<&Source>, stamp: &str, size: u64) -> Change {
    let Some(prev) = previous else {
        return Change::Opened;
    };
    // files::version starts with device, inode and byte length.
    let mut before = prev.stamp().split(':');
    let mut after = stamp.split(':');
    if before.next() != after.next() || before.next() != after.next() {
        return Change::Replaced;
    }
    let old = before
        .next()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(size);
    match size.cmp(&old) {
        std::cmp::Ordering::Less => Change::Truncated,
        std::cmp::Ordering::Greater => Change::Grew(size - old),
        std::cmp::Ordering::Equal => Change::Rewritten,
    }
}

fn compatible(before: &Metadata, after: &Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    before.dev() == after.dev()
        && before.ino() == after.ino()
        && (after.len() > before.len() || files::version(before) == files::version(after))
}

impl Tail {
    pub fn open(path: &Path) -> Result<Self, String> {
        Self::open_with_hint(path, "")
    }

    pub fn open_with_hint(path: &Path, hint: &str) -> Result<Self, String> {
        Self::read(path, None, hint).map_err(|e| e.to_string())
    }

    /// The common, idle path performs only a metadata lookup.
    pub fn poll(previous: &Source) -> Result<Option<Self>, String> {
        if !previous.changed().map_err(|e| e.to_string())? {
            return Ok(None);
        }
        Self::read(previous.path(), Some(previous), previous.monitor_hint())
            .map(Some)
            .map_err(|e| e.to_string())
    }

    /// Numeric jumps in a paused log may use a newer snapshot after growth.
    /// Search results must always use the precise revision that produced them.
    pub fn navigation_source(previous: Source) -> Result<Source, String> {
        let Some(frame) = Self::poll(&previous)? else {
            return Ok(previous);
        };
        if matches!(frame.change, Change::Grew(_)) {
            Ok(frame.source)
        } else {
            Err("Log replaced or truncated. Resume monitoring to follow the new file.".into())
        }
    }

    fn read(path: &Path, previous: Option<&Source>, hint: &str) -> io::Result<Self> {
        let path = std::path::absolute(path)?;
        if !path.metadata()?.is_file() {
            return Err(io::Error::other("Regular files only"));
        }
        let file = File::options()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(&path)?;
        let meta = file.metadata()?;
        if !meta.is_file() {
            return Err(io::Error::other("Regular files only"));
        }
        let size = meta.len();
        let stamp = files::version(&meta);
        let mut prefix = [0; 3];
        let head = &mut prefix[..size.min(3) as usize];
        file.read_exact_at(head, 0)?;
        let (encoding, bom) = files::detect(head, hint);
        let codec = files::Utf16::for_encoding(encoding);
        let single = matches!(encoding, "Windows-1252" | "Windows-1254");
        if !single && codec.is_none() && !matches!(encoding, "UTF-8" | "UTF-8 BOM") {
            return Err(io::Error::other(
                "Choose UTF-8, UTF-16, Windows-1252 or Windows-1254 for monitoring",
            ));
        }
        let start = size.saturating_sub(files::PAGE as u64).max(bom as u64);
        let base = start.saturating_sub(4) & !1;
        let mut buf = vec![0; (size - base) as usize];
        file.read_exact_at(&mut buf, base)?;
        if !compatible(&meta, &file.metadata()?) || !compatible(&meta, &path.metadata()?) {
            return Err(io::Error::other("Log changed while reading"));
        }
        let mut begin = (start - base) as usize;
        let mut end = buf.len();
        if let Some(codec) = codec {
            // A writer may stop inside a code unit or a surrogate pair.
            end -= end % 2;
            begin += begin % 2;
            if end >= begin + 2 && (0xd800..=0xdbff).contains(&codec.unit(&buf[end - 2..])) {
                end -= 2;
            }
            if start > bom as u64 && begin >= 2 && begin + 2 <= end {
                let left = codec.unit(&buf[begin - 2..]);
                let right = codec.unit(&buf[begin..]);
                if (left == 13 && right == 10)
                    || ((0xd800..=0xdbff).contains(&left) && (0xdc00..=0xdfff).contains(&right))
                {
                    begin += 2;
                }
            }
        } else {
            if start > bom as u64 {
                if !single {
                    let stop = (begin + 3).min(end);
                    while begin < stop && buf[begin] & 0xc0 == 0x80 {
                        begin += 1;
                    }
                }
                if begin < end && buf[begin] == 10 && buf[begin - 1] == 13 {
                    begin += 1;
                }
            }
        }
        let text = if !single && codec.is_none() {
            let bytes = &buf[begin..end];
            if bytes.contains(&0) {
                return Err(io::Error::other("Binary data or embedded NUL"));
            }
            let valid = match std::str::from_utf8(bytes) {
                Ok(s) => s,
                Err(e) if e.error_len().is_none() => {
                    std::str::from_utf8(&bytes[..e.valid_up_to()]).unwrap()
                }
                Err(_) => return Err(io::Error::other("Invalid UTF-8. Choose a log encoding.")),
            };
            files::page_lines(valid).unwrap_or_else(|| valid.to_owned())
        } else {
            let decoded = files::decode_body(&buf[begin..end], encoding)
                .map_err(|e| io::Error::other(e.to_string()))?;
            files::page_lines(&decoded).unwrap_or(decoded)
        };
        // A log may keep growing. Pair the counter with this snapshot only if it has not.
        let generation = files::generation(&file)
            .filter(|_| files::verify_open(&file, &path, &stamp, "Log changed").is_ok());
        let count = size.div_ceil(files::PAGE as u64).max(1);
        let page = Page {
            index: count - 1,
            count,
            size,
            start: base + begin as u64,
            extra_pages: 0,
        };
        Ok(Self {
            change: change(previous, &stamp, size),
            source: Source {
                path,
                stamp,
                generation,
                encoding: encoding.into(),
                page: Some(page),
                bom: Some(bom as u8),
                large_edit: false,
                edit_end: None,
                drafts: Vec::new(),
            },
            text,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io::Write};

    #[test]
    fn empty_append_partial_unicode_and_truncation() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("live.log");
        let mut writer = File::create(&p).unwrap();
        let mut frame = Tail::open(&p).unwrap();
        assert_eq!(frame.text, "");
        assert_eq!(frame.source.page().unwrap().count, 1);
        assert!(frame.source.save("overwrite").is_err());
        assert!(Tail::poll(&frame.source).unwrap().is_none());
        writer.write_all(b"ok\r\n\xf0\x9f").unwrap();
        let half = Tail::poll(&frame.source).unwrap().unwrap();
        assert_eq!(half.text, "ok\r\n");
        assert_eq!(half.change, Change::Grew(6));
        writer.write_all(b"\xa6\x80").unwrap();
        let full = Tail::poll(&half.source).unwrap().unwrap();
        assert_eq!(full.text, "ok\r\n🦀");
        writer.set_len(0).unwrap();
        let truncated = Tail::poll(&full.source).unwrap().unwrap();
        assert_eq!(truncated.change, Change::Truncated);
        assert!(truncated.text.is_empty());
    }

    #[test]
    fn follows_replacement_after_gap_and_rejects_non_text() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("rotate.log");
        fs::write(&p, "old").unwrap();
        let old = Tail::open(&p).unwrap();
        fs::rename(&p, d.path().join("old.log")).unwrap();
        assert!(Tail::poll(&old.source).is_err());
        fs::write(&p, "\u{feff}yeni").unwrap();
        let next = Tail::poll(&old.source).unwrap().unwrap();
        assert_eq!(next.change, Change::Replaced);
        assert_eq!(next.text, "yeni");
        assert_eq!(next.source.page().unwrap().start, 3);
        for bad in [&b"ab\0cd"[..], &[255, 254, 0, 0], &[255, 1]] {
            fs::write(&p, bad).unwrap();
            assert!(Tail::open(&p).is_err());
        }
        assert!(Tail::open(d.path()).is_err());
    }

    #[test]
    fn paused_navigation_can_follow_growth_but_rejects_replaced_contents() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("grow.log");
        let mut writer = File::create(&p).unwrap();
        writer.write_all(&vec![b'a'; files::PAGE]).unwrap();
        let initial = Tail::open(&p).unwrap();
        writer.write_all(b"new line\n").unwrap();
        assert!(initial.source.read_page(0).is_err());
        let next = Tail::navigation_source(initial.source).unwrap();
        assert_eq!(next.read_page(1).unwrap().1, "new line\n");
        writer.set_len(0).unwrap();
        assert!(Tail::navigation_source(next).is_err());
    }

    #[test]
    fn split_utf16_rotated_and_simultaneous_legacy_logs() {
        let d = tempfile::tempdir().unwrap();
        for name in ["UTF-16 LE", "UTF-16 BE"] {
            let path = d.path().join(name);
            let mut writer = File::create(&path).unwrap();
            writer
                .write_all(&files::encode("a", name).unwrap())
                .unwrap();
            let mut source = Tail::open(&path).unwrap().source;
            let bytes = files::fragment("🦀\r\n", name).unwrap();
            for (i, b) in bytes.iter().enumerate() {
                writer.write_all(&[*b]).unwrap();
                let tail = Tail::poll(&source).unwrap().unwrap();
                assert_eq!(
                    tail.text,
                    match i {
                        0..=2 => "a",
                        3 | 4 => "a🦀",
                        5 | 6 => "a🦀\n",
                        _ => "a🦀\r\n",
                    }
                );
                source = tail.source;
            }
            let paused = source.clone();
            writer
                .write_all(&files::fragment("B", name).unwrap())
                .unwrap();
            let resumed = Tail::navigation_source(paused).unwrap();
            assert_eq!(resumed.read_page(0).unwrap().1, "a🦀\r\nB");
            writer.set_len(2).unwrap();
            let tail = Tail::poll(&resumed).unwrap().unwrap();
            assert_eq!(tail.change, Change::Truncated);
            fs::rename(&path, d.path().join(format!("{name}.old"))).unwrap();
            fs::write(&path, "rotated").unwrap();
            let new = Tail::poll(&tail.source).unwrap().unwrap();
            assert_eq!(
                (new.change, new.text.as_str()),
                (Change::Replaced, "rotated")
            );
        }
        let mut sources = vec![];
        for (name, word) in [("Windows-1252", "Été"), ("Windows-1254", "İğde")] {
            let path = d.path().join(name);
            fs::write(&path, files::encode(word, name).unwrap()).unwrap();
            let t = Tail::open_with_hint(&path, name).unwrap();
            assert_eq!(t.text, word);
            sources.push((t.source, word));
        }
        for (s, word) in sources {
            fs::OpenOptions::new()
                .append(true)
                .open(s.path())
                .unwrap()
                .write_all(b"!")
                .unwrap();
            let next = Tail::poll(&s).unwrap().unwrap();
            assert_eq!(next.text, format!("{word}!"));
            let m = next
                .source
                .read_offset(word.chars().count() as u64)
                .unwrap();
            assert_eq!(&m.text[m.range.start..], "!");
        }
    }

    #[test]
    fn many_appends_keep_a_fixed_window_and_latest_record() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("events.log");
        let mut writer = File::create(&p).unwrap();
        let mut frame = Tail::open(&p).unwrap();
        for n in 0..96 {
            let line = format!("{} · event {n} 🦀\r\n", "x".repeat(2055));
            writer.write_all(line.as_bytes()).unwrap();
            frame = Tail::poll(&frame.source).unwrap().unwrap();
            assert!(frame.text.len() <= files::PAGE);
            assert!(frame.text.ends_with(&line));
            let page = frame.source.page().unwrap();
            assert_eq!(page.start + frame.text.len() as u64, page.size);
        }
    }

    #[test]
    fn sparse_gib_tail_is_bounded_and_aligns_utf8_and_crlf() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("large.log");
        let writer = File::create(&p).unwrap();
        let size = 1u64 << 30;
        let cut = size - files::PAGE as u64;
        let mut bytes = vec![b'x'; files::PAGE + 1];
        bytes[..4].copy_from_slice("🦀".as_bytes());
        writer.write_all_at(&bytes, cut - 1).unwrap();
        let frame = Tail::open(&p).unwrap();
        assert_eq!(frame.source.page().unwrap().start, cut + 3);
        assert_eq!(frame.text.len(), files::PAGE - 3);
        writer.write_all_at(b"\r\nxx", cut - 1).unwrap();
        let next = Tail::open(&p).unwrap();
        assert_eq!(next.source.page().unwrap().start, cut + 1);
        assert_eq!(next.text.len(), files::PAGE - 1);
    }
}
