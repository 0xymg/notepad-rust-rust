//! Fixed-size UTF-8 tail snapshots. Reopen by path so log rotation is visible.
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
        Self::read(path, None).map_err(|e| e.to_string())
    }

    /// The common, idle path performs only a metadata lookup.
    pub fn poll(previous: &Source) -> Result<Option<Self>, String> {
        if !previous.changed().map_err(|e| e.to_string())? {
            return Ok(None);
        }
        Self::read(previous.path(), Some(previous))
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

    fn read(path: &Path, previous: Option<&Source>) -> io::Result<Self> {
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
        if head.starts_with(&[0xff, 0xfe]) || head.starts_with(&[0xfe, 0xff]) {
            return Err(io::Error::other("Monitoring requires UTF-8"));
        }
        let bom = head == b"\xef\xbb\xbf";
        let start = size
            .saturating_sub(files::PAGE as u64)
            .max(if bom { 3 } else { 0 });
        // Look behind the cut to keep complete code points and CRLF pairs.
        let base = start.saturating_sub(4);
        let mut buf = vec![0; (size - base) as usize];
        file.read_exact_at(&mut buf, base)?;
        if !compatible(&meta, &file.metadata()?) || !compatible(&meta, &path.metadata()?) {
            return Err(io::Error::other("Log changed while reading"));
        }
        let mut begin = (start - base) as usize;
        if start > 3 {
            let mut skipped = 0;
            while begin < buf.len() && buf[begin] & 0xc0 == 0x80 && skipped < 3 {
                begin += 1;
                skipped += 1;
            }
            if buf.get(begin) == Some(&b'\n') && buf[begin - 1] == b'\r' {
                begin += 1;
            }
        }
        let data = &buf[begin..];
        if data.contains(&0) {
            return Err(io::Error::other("Binary data or embedded NUL"));
        }
        let text = match std::str::from_utf8(data) {
            Ok(text) => text,
            // Writers may split a code point across writes. A later snapshot
            // will include it once all bytes have arrived.
            Err(e) if e.error_len().is_none() => {
                std::str::from_utf8(&data[..e.valid_up_to()]).unwrap()
            }
            Err(_) => return Err(io::Error::other("Monitoring requires UTF-8")),
        };
        let count = size.div_ceil(files::PAGE as u64).max(1);
        let page = Page {
            index: count - 1,
            count,
            size,
            start: base + begin as u64,
            extended: false,
        };
        Ok(Self {
            change: change(previous, &stamp, size),
            source: Source {
                path,
                stamp,
                encoding: if bom { "UTF-8 BOM" } else { "UTF-8" }.into(),
                page: Some(page),
                bom: Some(if bom { 3 } else { 0 }),
                large_edit: false,
            },
            text: files::page_lines(text).unwrap_or_else(|| text.to_owned()),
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
        for bad in [&b"ab\0cd"[..], &[255, 254, 1, 1], &[255, 1]] {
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
