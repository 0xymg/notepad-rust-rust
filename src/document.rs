//! Typed I/O for native Rust front ends. No second editor buffer lives here.
pub mod monitor;

pub(crate) const PAGED_THRESHOLD: u64 = 10 * 1024 * 1024;
use crate::files;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct Page {
    pub index: u64,
    pub count: u64,
    pub size: u64,
    #[serde(default)]
    pub start: u64,
    #[serde(skip)]
    pub extended: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Source {
    path: PathBuf,
    stamp: String,
    encoding: String,
    #[serde(default)]
    page: Option<Page>,
}

pub struct MatchPage {
    pub source: Source,
    pub text: String,
    pub range: std::ops::Range<usize>,
}

impl Source {
    pub fn new_utf8(path: &Path) -> Result<Self, String> {
        let path = std::path::absolute(path).map_err(|e| e.to_string())?;
        if path.try_exists().map_err(|e| e.to_string())? {
            return Err("Choose an unused filename.".into());
        }
        Ok(Self {
            path,
            stamp: String::new(),
            encoding: "UTF-8".into(),
            page: None,
        })
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn stamp(&self) -> &str {
        &self.stamp
    }
    /// The timestamp captured when this version was opened or saved.
    pub fn modified_time(&self) -> Option<(i64, u32)> {
        let mut fields = self.stamp.split(':').skip(3);
        Some((fields.next()?.parse().ok()?, fields.next()?.parse().ok()?))
    }
    pub fn encoding(&self) -> &str {
        &self.encoding
    }
    pub fn page(&self) -> Option<Page> {
        self.page
    }

    pub fn open(path: &Path) -> Result<(Self, String), String> {
        let (source, text) = Self::load(path, None, "")?;
        if source.page.is_some() {
            return Err("Use the paged viewer for this file.".into());
        }
        Ok((source, text))
    }

    pub fn open_editor(path: &Path) -> Result<(Self, String), String> {
        Self::open_with_hint(path, "")
    }

    pub fn open_with_hint(path: &Path, hint: &str) -> Result<(Self, String), String> {
        let size = path.metadata().map_err(|e| e.to_string())?.len();
        Self::load(path, (size >= PAGED_THRESHOLD).then_some(0), hint)
    }

    pub fn legacy_hint(&self) -> &'static str {
        use crate::encoding::Encoding;
        match Encoding::from_label(self.encoding()) {
            Some(Encoding::Utf8 | Encoding::Utf8Bom) | None => "",
            Some(enc) => enc.label(),
        }
    }

    pub fn changed(&self) -> std::io::Result<bool> {
        Ok(files::version(&self.path.metadata()?) != self.stamp)
    }

    /// Find a one-based absolute line, including an empty last line after LF.
    pub fn line_hit(
        &self,
        line: usize,
        cancelled: impl Fn() -> bool,
    ) -> Result<crate::search::Hit, String> {
        use std::io::Read;
        let page = self.page.ok_or("Expected a paged file")?;
        let mut remaining = line.checked_sub(1).ok_or("Line numbers start at 1")?;
        let mut file = std::fs::File::open(self.path()).map_err(|e| e.to_string())?;
        let meta = file.metadata().map_err(|e| e.to_string())?;
        if !meta.is_file() || files::version(&meta) != self.stamp {
            return Err("File changed on disk".into());
        }
        let mut chunk = vec![0; files::PAGE];
        let mut offset = if self.encoding == "UTF-8 BOM" && line == 1 {
            3
        } else {
            0
        };
        while remaining != 0 {
            if cancelled() {
                return Err("Navigation cancelled".into());
            }
            let n = file.read(&mut chunk).map_err(|e| e.to_string())?;
            if n == 0 || offset as u64 >= page.size {
                return Err("Line outside the file".into());
            }
            let count = memchr::memchr_iter(b'\n', &chunk[..n]).count();
            if remaining <= count {
                offset += memchr::memchr_iter(b'\n', &chunk[..n])
                    .nth(remaining - 1)
                    .unwrap()
                    + 1;
                break;
            }
            remaining -= count;
            offset += n;
        }
        if self.changed().map_err(|e| e.to_string())? {
            return Err("File changed on disk".into());
        }
        Ok(crate::search::Hit {
            range: offset..offset,
            line,
            stamp: Some(self.stamp.clone()),
            preview: String::new(),
        })
    }

    pub fn read_page(&self, index: u64) -> Result<(Self, String), String> {
        let page = self.page.ok_or("Not a paged file")?;
        if index >= page.count {
            return Err("Page out of bounds".into());
        }
        let offset = index
            .checked_mul(files::PAGE as u64)
            .ok_or("Invalid offset")?;
        let (mut source, text) = Self::load(&self.path, Some(offset), "")?;
        if self.stamp != source.stamp {
            return Err("File changed on disk. Close and reopen it.".into());
        }
        source.encoding.clone_from(&self.encoding);
        Ok((source, text))
    }

    /// Absolute, zero-based file byte position. Read a bounded page,
    /// checking its neighbor when a character straddles the grid.
    pub fn read_offset(&self, offset: u64) -> Result<MatchPage, String> {
        let page = self.page.ok_or("Not a paged file")?;
        if offset > page.size {
            return Err("Offset outside the file".into());
        }
        let mut index = (offset / files::PAGE as u64).min(page.count - 1);
        let (mut source, mut text) = self.read_page(index)?;
        let mut start = source.page.unwrap().start;
        if offset < start && index > 0 {
            index -= 1;
            (source, text) = self.read_page(index)?;
            start = source.page.unwrap().start;
        }
        let relative = offset
            .checked_sub(start)
            .ok_or("Offset inside the byte order mark")? as usize;
        if !text.is_char_boundary(relative)
            || (relative > 0
                && text.as_bytes().get(relative) == Some(&b'\n')
                && text.as_bytes()[relative - 1] == b'\r')
        {
            return Err("Choose a UTF-8 boundary outside a CRLF pair".into());
        }
        Ok(MatchPage {
            source,
            text,
            range: relative..relative,
        })
    }

    /// Fetch only the page containing the match and any continuation.
    pub fn read_match(&self, hit: &crate::search::Hit) -> Result<MatchPage, String> {
        let page = self.page.ok_or("Not a paged file")?;
        if hit.stamp.as_deref() != Some(self.stamp())
            || hit.range.start > hit.range.end
            || hit.range.end as u64 > page.size
            || hit.range.len() > files::PAGE - 8
        {
            return Err("Invalid or stale match".into());
        }
        let start = hit.range.start as u64;
        let index = (start / files::PAGE as u64).min(page.count.saturating_sub(1));
        let (mut source, mut text) = self.read_page(index)?;
        // A grid boundary may have moved forward to preserve a CRLF pair.
        if index > 0 && start < source.page.unwrap().start {
            (source, text) = self.read_page(index - 1)?;
        }
        let first = source.page.unwrap();
        let base = first.start as usize;
        if hit.range.start < base {
            return Err("Invalid match offset".into());
        }
        let range = hit.range.start - base..hit.range.end - base;
        if range.end > text.len() {
            let (_, more) = self.read_page(first.index + 1)?;
            text.push_str(&more);
            source.page.as_mut().unwrap().extended = true;
        }
        text.get(range.clone()).ok_or("Invalid UTF-8 match range")?;
        Ok(MatchPage {
            source,
            text,
            range,
        })
    }

    fn load(path: &Path, offset: Option<u64>, hint: &str) -> Result<(Self, String), String> {
        let path = std::path::absolute(path).map_err(|e| e.to_string())?;
        let mut data = files::load(&path, hint, offset).map_err(|e| e.to_string())?;
        let page = if data.get("offset").is_some() {
            if !matches!(data["encoding"].as_str(), Some("UTF-8" | "UTF-8 BOM")) {
                return Err("Paged view requires UTF-8".into());
            }
            let size = data["size"].as_u64().ok_or("Missing size")?;
            Some(Page {
                index: offset.unwrap_or_default() / files::PAGE as u64,
                count: size.div_ceil(files::PAGE as u64).max(1),
                size,
                start: data["offset"].as_u64().ok_or("Missing page offset")?
                    + if data["encoding"] == "UTF-8 BOM" {
                        3
                    } else {
                        0
                    },
                extended: false,
            })
        } else {
            None
        };
        let source = Self {
            path,
            page,
            stamp: data["stamp"].as_str().ok_or("Missing revision")?.into(),
            encoding: data["encoding"].as_str().ok_or("Missing encoding")?.into(),
        };
        let serde_json::Value::String(text) = data["text"].take() else {
            return Err("Missing file contents".into());
        };
        Ok((source, text))
    }

    /// Move only the saved file. The editor keeps its own unsaved buffer.
    #[cfg(target_os = "macos")]
    pub fn rename(&mut self, name: &str) -> Result<(), String> {
        use std::{ffi::CString, fs, os::unix::ffi::OsStrExt};
        if name.trim().is_empty() || name.contains(['/', ':', '\0']) || matches!(name, "." | "..") {
            return Err("Enter a filename without a path.".into());
        }
        let target = self.path.with_file_name(name);
        if target == self.path {
            return Ok(());
        }
        let cpath = |p: &Path| CString::new(p.as_os_str().as_bytes()).map_err(|e| e.to_string());
        let from = cpath(&self.path)?;
        let to = cpath(&target)?;
        use std::os::unix::fs::OpenOptionsExt;
        let file = fs::File::options()
            .read(true)
            .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
            .open(&self.path)
            .map_err(|e| e.to_string())?;
        let meta = fs::symlink_metadata(&self.path).map_err(|e| e.to_string())?;
        if !files::safe(&meta)
            || files::version(&meta) != self.stamp
            || files::version(&file.metadata().map_err(|e| e.to_string())?) != self.stamp
        {
            return Err("The file is protected, linked or changed on disk.".into());
        }
        // SAFETY: both paths are live C strings. RENAME_EXCL atomically refuses
        // a competing destination even if it appeared after the dialog closed.
        if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) } != 0 {
            let error = std::io::Error::last_os_error();
            return Err(if error.kind() == std::io::ErrorKind::AlreadyExists {
                "That filename is already in use.".into()
            } else {
                error.to_string()
            });
        }
        self.path = target;
        // A rename changes ctime. Only adopt the stamp of the original inode,
        // and never mark intervening edits as the version we loaded.
        if let Ok(after) = file.metadata() {
            use std::os::unix::fs::MetadataExt;
            if meta.len() == after.len()
                && meta.mtime() == after.mtime()
                && meta.mtime_nsec() == after.mtime_nsec()
            {
                self.stamp = files::version(&after);
            }
        }
        Ok(())
    }

    pub fn save(&mut self, text: &str) -> Result<(), String> {
        self.save_as_encoding(text, &self.encoding.clone())
    }

    pub fn save_as_encoding(&mut self, text: &str, encoding: &str) -> Result<(), String> {
        if self.page.is_some() {
            return Err("Paged files are read-only".into());
        }
        let bytes = files::encode(text, encoding).map_err(|e| e.to_string())?;
        let info = files::save(&self.path, &self.stamp, &bytes).map_err(|e| e.to_string())?;
        self.encoding = encoding.to_owned();
        self.stamp = info["stamp"].as_str().ok_or("Missing revision")?.into();
        Ok(())
    }
}

/// Publish a completed export without replacing an existing file.
pub fn write_new_export(path: &Path, bytes: &[u8]) -> Result<(), String> {
    files::save(path, "", bytes)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn exports_cannot_replace_documents() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.pdf");
        write_new_export(&path, b"first").unwrap();
        assert!(write_new_export(&path, b"second").is_err());
        assert_eq!(fs::read(path).unwrap(), b"first");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn rename_keeps_saved_content_and_revision_and_rejects_conflicts() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        let taken = dir.path().join("taken.txt");
        fs::write(&path, b"saved\r\n").unwrap();
        fs::write(&taken, b"other").unwrap();
        let (mut doc, _) = Source::open(&path).unwrap();
        for name in ["", "..", ".", "../escape", "/tmp/file", "a\0b", "taken.txt"] {
            assert!(doc.rename(name).is_err());
            assert_eq!(doc.path(), path);
        }
        assert_eq!(fs::read(taken).unwrap(), b"other");
        doc.rename("İzmir.md").unwrap();
        assert!(!path.exists());
        assert_eq!(fs::read(doc.path()).unwrap(), b"saved\r\n");
        assert!(!doc.changed().unwrap());
        doc.save("after rename").unwrap();
        fs::write(doc.path(), "other process").unwrap();
        assert!(doc.rename("stale.txt").is_err());
        assert!(!dir.path().join("stale.txt").exists());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn rename_leaves_links_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file");
        let link = dir.path().join("link");
        fs::write(&path, "text").unwrap();
        std::os::unix::fs::symlink(&path, &link).unwrap();
        let (mut source, _) = Source::open(&link).unwrap();
        assert!(source.rename("moved").is_err());
        assert!(link.is_symlink() && path.exists());
    }

    #[test]
    fn new_documents_never_overwrite_another_writer() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("new.txt");
        let mut first = Source::new_utf8(&file).unwrap();
        let mut second = Source::new_utf8(&file).unwrap();
        first.save("İlk 🦀").unwrap();
        assert!(Source::new_utf8(&file).is_err());
        assert!(second.save("late").is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "İlk 🦀");
        first.save("Güncel").unwrap();
        assert_eq!(fs::read_to_string(file).unwrap(), "Güncel");
    }

    #[test]
    fn native_editor_retains_encoding_and_rejects_stale_saves() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("sample.txt");
        let body = "İstanbul\r\n🦀\n";
        let bytes = files::encode(body, "UTF-16 BE").unwrap();
        fs::write(&file, &bytes).unwrap();
        let (mut owner, text) = Source::open(&file).unwrap();
        let (mut other, _) = Source::open(&file).unwrap();
        assert_eq!(text, body);
        owner.save(&text).unwrap();
        assert_eq!(fs::read(&file).unwrap(), bytes);
        owner.save("Ş").unwrap();
        assert!(other.save("late").is_err());
        assert_eq!(
            fs::read(file).unwrap(),
            files::encode("Ş", "UTF-16 BE").unwrap()
        );
    }

    #[test]
    fn never_save_viewer_pages_as_documents() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("sample.log");
        fs::write(&file, vec![b'x'; 300000]).unwrap();
        assert!(Source::open(&file).is_err());
        assert_eq!(fs::metadata(file).unwrap().len(), 300000);
    }
}

#[cfg(test)]
mod page_tests {
    use super::*;
    use std::{
        fs,
        io::{Seek, SeekFrom, Write},
    };

    #[test]
    fn seek_absolute_offsets_without_splitting_unicode_or_crlf() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("offset.log");
        let page = files::PAGE;
        let mut bytes = vec![b'x'; 7 * page];
        bytes[..3].copy_from_slice(b"\xef\xbb\xbf");
        bytes[page - 1..page + 3].copy_from_slice("🦀".as_bytes());
        bytes[2 * page - 1..2 * page + 1].copy_from_slice(b"\r\n");
        fs::write(&path, &bytes).unwrap();
        let (source, _) = Source::open_editor(&path).unwrap();
        for pos in [
            3,
            page - 1,
            page + 3,
            2 * page - 1,
            2 * page + 1,
            4 * page,
            7 * page,
        ] {
            let view = source.read_offset(pos as u64).unwrap();
            assert!(view.range.is_empty());
            assert_eq!(
                view.source.page().unwrap().start + view.range.start as u64,
                pos as u64
            );
            assert!(view.text.is_char_boundary(view.range.start));
        }
        for pos in [0, 1, 2, page, page + 1, page + 2, 2 * page, 7 * page + 1] {
            assert!(source.read_offset(pos as u64).is_err(), "{pos}");
        }
        fs::write(&path, "changed").unwrap();
        assert!(source.read_offset(3).is_err());
    }

    #[test]
    fn bounded_sparse_gigabyte_and_rotation() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("huge.rs");
        let mut f = fs::File::create(&path).unwrap();
        let size = 1024 * 1024 * 1024u64;
        f.write_all(&vec![b'x'; files::PAGE + 8]).unwrap();
        f.seek(SeekFrom::Start(size - files::PAGE as u64)).unwrap();
        f.write_all(&vec![b'y'; files::PAGE]).unwrap();
        let (mut first, text) = Source::open_editor(&path).unwrap();
        assert_eq!(text.len(), files::PAGE);
        assert!(first.save("never").is_err());
        let page = first.page().unwrap();
        assert_eq!(page.size, size);
        let (last, text) = first.read_page(page.count - 1).unwrap();
        assert_eq!(text, "y".repeat(files::PAGE));
        assert!(last.read_page(page.count).is_err());
        fs::write(&path, "replaced").unwrap();
        assert!(last.read_page(0).is_err());
    }

    #[test]
    fn adjacent_pages_preserve_utf8_crlf_and_internal_bom() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("long.txt");
        let mut input = "a".repeat(files::PAGE - 1);
        input.push('🦀');
        input.push_str(&"b".repeat(files::PAGE - 4));
        input.push_str("\r\n\u{feff}");
        input.push_str(&"c".repeat(5 * files::PAGE));
        fs::write(&path, &input).unwrap();
        let (source, _) = Source::open_editor(&path).unwrap();
        let mut parts = vec![];
        for n in (0..source.page().unwrap().count).rev() {
            let (_, part) = source.read_page(n).unwrap();
            assert!(!part.ends_with('\r'));
            parts.push(part);
        }
        parts.reverse();
        assert_eq!(parts.concat(), input);
    }
}

#[cfg(test)]
mod conversion_tests {
    use super::*;
    use std::fs;

    #[test]
    fn encoding_changes_commit_only_after_safe_write() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("text.txt");
        let mut source = Source::new_utf8(&path).unwrap();
        let text = "İstanbul ğış\r\n";
        for encoding in [
            "UTF-8 BOM",
            "UTF-16 LE",
            "UTF-16 BE",
            "Windows-1254",
            "UTF-8",
        ] {
            source.save_as_encoding(text, encoding).unwrap();
            let (opened, value) = Source::open_with_hint(&path, source.legacy_hint()).unwrap();
            assert_eq!(opened.encoding(), encoding);
            assert_eq!(value, text);
            assert!(!source.changed().unwrap());
        }
        assert!(source.save_as_encoding(text, "Windows-1252").is_err());
        assert_eq!(source.encoding(), "UTF-8");
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        fs::write(&path, "other").unwrap();
        assert!(source.changed().unwrap());
        assert!(source.save_as_encoding(text, "UTF-16 LE").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "other");
        fs::remove_file(path).unwrap();
        assert!(source.changed().is_err());
    }

    #[test]
    fn jump_to_absolute_line_in_paged_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.log");
        fs::write(
            &path,
            format!("\u{feff}{}\r\n東京\n", "a".repeat(5 * files::PAGE - 4)),
        )
        .unwrap();
        let (source, _) = Source::open_editor(&path).unwrap();
        assert_eq!(source.line_hit(1, || false).unwrap().range.start, 3);
        let hit = source.line_hit(2, || false).unwrap();
        let page = source.read_match(&hit).unwrap();
        assert_eq!(&page.text[page.range.start..], "東京\n");
        assert_eq!(
            source.line_hit(3, || false).unwrap().range.start as u64,
            path.metadata().unwrap().len()
        );
        assert!(source.line_hit(0, || false).is_err());
        assert!(source.line_hit(4, || false).is_err());
        assert!(source.line_hit(2, || true).is_err());
    }
}

impl Source {
    /// Resolve a one-based terminal position without loading an entire long line.
    pub fn position_hit(&self, line: u32, column: u32) -> Result<crate::search::Hit, String> {
        let mut hit = self.line_hit(line as usize, || false)?;
        let mut skip = column.checked_sub(1).ok_or("Columns start at 1")? as usize;
        let mut offset = hit.range.start;
        while skip > 0 && (offset as u64) < self.page.unwrap().size {
            let part = self.read_offset(offset as u64)?;
            let chunk = &part.text[part.range.start..];
            let mut end_line = false;
            for ch in chunk.chars().take(skip) {
                if matches!(ch, '\r' | '\n') {
                    end_line = true;
                    break;
                }
                offset += ch.len_utf8();
                skip -= 1;
            }
            if chunk.is_empty() || end_line {
                break;
            }
        }
        hit.range = offset..offset;
        Ok(hit)
    }
}

#[cfg(test)]
mod terminal_tests {
    use super::*;
    #[test]
    fn unicode_column_crosses_page_and_clamps_at_crlf() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("position");
        let text = format!(
            "{}\n🦀İx\r\n{}",
            "a".repeat(files::PAGE - 3),
            "b".repeat(files::PAGE * 5)
        );
        std::fs::write(&path, &text).unwrap();
        let file = Source::open_editor(&path).unwrap().0;
        for (column, expected) in [(1, "🦀"), (2, "İ"), (3, "x"), (99, "\r")] {
            let hit = file.position_hit(2, column).unwrap();
            assert!(text[hit.range.start..].starts_with(expected));
            assert!(file.read_match(&hit).is_ok());
        }
        assert!(file.position_hit(0, 1).is_err());
        assert!(file.position_hit(2, 0).is_err());
    }
}
