//! Typed I/O for native Rust front ends. No second editor buffer lives here.
pub mod monitor;
mod windows;
pub use windows::{EditJump, EditWindow};

pub(crate) const PAGED_THRESHOLD: u64 = 10 * 1024 * 1024;
pub const LARGE_EDIT_LIMIT: u64 = files::EDITABLE_BYTES;
/// Limit the decoded-search fallback and the largest selectable match together.
pub(crate) const SEARCH_BUFFER_LIMIT: u64 = 64 * 1024 * 1024;
use crate::files::{self, OpenMode, Utf16};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct Page {
    pub index: u64,
    pub count: u64,
    pub size: u64,
    #[serde(default)]
    pub start: u64,
    #[serde(default)]
    pub extra_pages: u64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Source {
    path: PathBuf,
    stamp: String,
    /// The volume's data revision for the same bytes as the stamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    generation: Option<u32>,
    encoding: String,
    #[serde(default)]
    page: Option<Page>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bom: Option<u8>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    large_edit: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    edit_end: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    drafts: Vec<windows::Draft>,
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
            generation: None,
            encoding: "UTF-8".into(),
            page: None,
            bom: None,
            large_edit: false,
            edit_end: None,
            drafts: Vec::new(),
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
        let (source, text) = Self::load(path, OpenMode::Auto(files::LIMIT), "", None)?;
        if source.page.is_some() {
            return Err("Use the paged viewer for this file.".into());
        }
        Ok((source, text))
    }

    pub fn open_editor(path: &Path) -> Result<(Self, String), String> {
        Self::open_with_hint(path, "")
    }

    pub fn open_with_hint(path: &Path, hint: &str) -> Result<(Self, String), String> {
        Self::load(path, OpenMode::Auto(PAGED_THRESHOLD), hint, None)
    }

    pub fn editable_large_file(&self) -> bool {
        self.large_edit
    }

    pub fn editing_window(&self) -> bool {
        self.page.is_some() && self.edit_end.is_some()
    }
    /// First disk byte outside an editable window. Saving can move this off the page grid.
    pub fn editing_window_end(&self) -> Option<u64> {
        self.edit_end
    }
    pub fn read_only_page(&self) -> bool {
        self.page.is_some() && !self.editing_window()
    }

    // Keep both neighbours so a selection can cross either edge of a grid page.
    fn edit_window(&self, page: Page) -> Result<(Self, String, usize), String> {
        use std::os::unix::fs::FileExt;
        if page.extra_pages > 14 {
            return Err("Select a smaller range before editing (up to 15 pages)".into());
        }
        if self.editing_window() {
            return Err("Already editing this window".into());
        }
        if !matches!(
            self.encoding(),
            "UTF-8" | "UTF-8 BOM" | "UTF-16 LE" | "UTF-16 BE"
        ) {
            return Err("Window editing requires UTF-8 or UTF-16".into());
        }
        let meta = std::fs::symlink_metadata(self.path()).map_err(|e| e.to_string())?;
        if !files::safe(&meta) || files::version(&meta) != self.stamp {
            return Err("Protected, linked or changed file".into());
        }
        let first = page.index.saturating_sub(1);
        let last = (page.index + page.extra_pages + 1).min(page.count - 1);
        let (mut source, _) = self.read_page(first)?;
        let start = source.page.unwrap().start;
        let (tail, end_text) = self.read_page(last)?;
        let end = tail.page_end(&end_text);
        let mut data = vec![0; (end - start) as usize];
        let f = files::open_regular(self.path()).map_err(|e| e.to_string())?;
        f.read_exact_at(&mut data, start)
            .map_err(|e| e.to_string())?;
        files::verify_open(&f, self.path(), self.stamp(), "File changed during read")
            .map_err(|e| e.to_string())?;
        let text = files::decode_body(&data, self.encoding()).map_err(|e| e.to_string())?;
        let offset = source.text_offset(&text, page.start)?;
        source.edit_end = Some(end);
        source.page.as_mut().unwrap().extra_pages = last - first;
        Ok((source, text, offset))
    }

    /// Promote the exact revision or open a bounded range for larger files.
    pub fn edit_large_file(&self) -> Result<(Self, String, usize), String> {
        if let Some(current) = self.metadata_only_change() {
            return current.edit_large_file();
        }
        let page = self.page.ok_or("The file is already editable")?;
        if page.size > LARGE_EDIT_LIMIT || self.editing_window() {
            return self.edit_window(page);
        }
        let (source, text) = Self::load(
            &self.path,
            OpenMode::EditLarge,
            self.legacy_hint(),
            Some(&self.stamp),
        )?;
        let offset = source.text_offset(&text, page.start)?;
        Ok((source, text, offset))
    }

    /// Like [`Self::edit_large_file`], but hands the text over in pieces so the
    /// caller can build its buffer without a second copy of the document.
    /// Discard the pieces when this fails.
    pub fn edit_large_file_into(
        &self,
        sink: &mut dyn FnMut(&str),
    ) -> Result<(Self, usize), String> {
        if let Some(current) = self.metadata_only_change() {
            return current.edit_large_file_into(sink);
        }
        let page = self.page.ok_or("The file is already editable")?;
        if page.size > LARGE_EDIT_LIMIT || self.editing_window() {
            let (source, text, offset) = self.edit_window(page)?;
            sink(&text);
            return Ok((source, offset));
        }
        let target = page
            .start
            .checked_sub(self.content_start() as u64)
            .ok_or("Offset is inside the byte order mark")?;
        let wide = Utf16::for_encoding(self.encoding()).is_some();
        // Disk bytes and text bytes before the current piece.
        let (mut disk, mut seen) = (0, 0);
        let mut offset = (target == 0).then_some(0);
        let mut place = |text: &str| {
            if offset.is_none() && !wide {
                let index = target.checked_sub(seen as u64).map(|left| left as usize);
                offset = index
                    .filter(|&index| text.is_char_boundary(index))
                    .map(|index| seen + index);
            } else if offset.is_none() {
                for (index, ch) in text.char_indices() {
                    if disk >= target {
                        break;
                    }
                    disk += (ch.len_utf16() * 2) as u64;
                    if disk == target {
                        offset = Some(seen + index + ch.len_utf8());
                    }
                }
            }
            seen += text.len();
            sink(text);
        };
        let (source, _) = Self::load(
            &self.path,
            OpenMode::EditLargeInto(&mut place),
            self.legacy_hint(),
            Some(&self.stamp),
        )?;
        Ok((source, offset.ok_or("Choose a character boundary")?))
    }

    pub fn reload(&self, hint: &str) -> Result<(Self, String), String> {
        let mode = if self.large_edit {
            OpenMode::EditLarge
        } else {
            OpenMode::Auto(PAGED_THRESHOLD)
        };
        Self::load(&self.path, mode, hint, None)
    }

    pub(crate) fn content_start(&self) -> usize {
        self.bom
            .map(usize::from)
            .unwrap_or_else(|| match self.encoding() {
                "UTF-8 BOM" => 3,
                "UTF-16 LE" | "UTF-16 BE" => 2,
                _ => 0,
            })
    }

    pub fn monitor_hint(&self) -> &str {
        if self.content_start() == 0 {
            self.legacy_hint()
        } else {
            ""
        }
    }
    pub(crate) fn single_byte(&self) -> bool {
        matches!(self.encoding(), "Windows-1252" | "Windows-1254")
    }
    fn character_bytes(&self, ch: char) -> usize {
        if self.single_byte() {
            return 1;
        }
        if Utf16::for_encoding(self.encoding()).is_some() {
            ch.len_utf16() * 2
        } else {
            ch.len_utf8()
        }
    }

    fn text_offset(&self, text: &str, disk_offset: u64) -> Result<usize, String> {
        let base = self
            .page
            .map(|page| page.start)
            .unwrap_or(self.content_start() as u64);
        let relative = disk_offset
            .checked_sub(base)
            .ok_or("Offset precedes the page text or is inside the byte order mark")?;
        if self.single_byte() {
            return text
                .char_indices()
                .map(|(i, _)| i)
                .chain(std::iter::once(text.len()))
                .nth(relative as usize)
                .ok_or_else(|| "Offset outside text".into());
        }
        if Utf16::for_encoding(self.encoding()).is_none() {
            let index = usize::try_from(relative).map_err(|e| e.to_string())?;
            return text
                .is_char_boundary(index)
                .then_some(index)
                .ok_or_else(|| "Choose a character boundary".into());
        }
        let mut disk = 0;
        for (index, ch) in text.char_indices() {
            if disk == relative {
                return Ok(index);
            }
            disk += (ch.len_utf16() * 2) as u64;
            if disk > relative {
                break;
            }
        }
        (disk == relative)
            .then_some(text.len())
            .ok_or_else(|| "Choose a character boundary".into())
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

    /// Adopt a new stamp after a change to attributes or permissions alone.
    /// This never reads the document, so it also covers paged and unsaved tabs.
    ///
    /// The modification time must match too. The counter alone lags behind a
    /// writer that syncs a live memory mapping, which does advance that time.
    pub fn metadata_only_change(&self) -> Option<Self> {
        let expected = self.generation?;
        let file = files::open_regular(&self.path).ok()?;
        let stamp = files::version(&file.metadata().ok()?);
        if stamp == self.stamp || !files::same_content_fields(&stamp, &self.stamp) {
            return None;
        }
        // Check the counter between two identical stamps.
        if files::generation(&file) != Some(expected) {
            return None;
        }
        files::verify_open(&file, &self.path, &stamp, "File changed").ok()?;
        Some(Self {
            stamp,
            ..self.clone()
        })
    }

    fn adopt_metadata_change(&mut self) {
        if let Some(current) = self.metadata_only_change() {
            *self = current;
        }
    }

    /// Name the bytes just written. Another writer may already have replaced them.
    fn adopt_saved(&mut self, info: &serde_json::Value) -> Result<(), String> {
        self.stamp = info["stamp"].as_str().ok_or("Missing revision")?.into();
        self.generation = files::open_regular(&self.path).ok().and_then(|file| {
            let generation = files::generation(&file)?;
            files::verify_open(&file, &self.path, &self.stamp, "File changed").ok()?;
            Some(generation)
        });
        Ok(())
    }

    /// Launch Services may update last-used metadata on an otherwise unchanged file.
    /// Only advance the stamp after checking the exact bytes of a clean UTF-8 buffer.
    pub fn refreshed_metadata(&self, buffer: impl FnOnce() -> String) -> Option<Self> {
        use std::{fs, io::Read, os::unix::fs::OpenOptionsExt};
        if self.page.is_some() || self.large_edit || self.encoding != "UTF-8" {
            return None;
        }
        let meta = self.path.symlink_metadata().ok()?;
        if !files::safe(&meta) || meta.len() > PAGED_THRESHOLD {
            return None;
        }
        let stamp = files::version(&meta);
        if stamp == self.stamp || !files::same_content_fields(&stamp, &self.stamp) {
            return None;
        }
        let mut file = fs::File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&self.path)
            .ok()?;
        if !file.metadata().ok()?.is_file() {
            return None;
        }
        let text = buffer();
        if text.len() as u64 != meta.len() {
            return None;
        }
        let mut bytes = [0; 16384];
        for chunk in text.as_bytes().chunks(bytes.len()) {
            file.read_exact(&mut bytes[..chunk.len()]).ok()?;
            if chunk != &bytes[..chunk.len()] {
                return None;
            }
        }
        files::verify_open(&file, &self.path, &stamp, "File changed").ok()?;
        if self.path.is_symlink() {
            return None;
        }
        Some(Self {
            stamp,
            ..self.clone()
        })
    }

    /// Find a one-based absolute line, including an empty last line after CR, LF or CRLF.
    pub fn line_hit(
        &self,
        line: usize,
        cancelled: impl Fn() -> bool,
    ) -> Result<crate::search::Hit, String> {
        let page = self.page.ok_or("Expected a paged file")?;
        let mut remaining = line.checked_sub(1).ok_or("Line numbers start at 1")?;
        let file = files::open_regular(self.path()).map_err(|e| e.to_string())?;
        let changed = "File changed on disk";
        if files::version(&file.metadata().map_err(|e| e.to_string())?) != self.stamp {
            return Err(changed.into());
        }
        let mut offset = self.content_start();
        let mut chunk = [0; files::PAGE];
        let utf16 = Utf16::for_encoding(self.encoding());
        if cancelled() {
            return Err("Navigation cancelled".into());
        }
        while remaining != 0 {
            if cancelled() {
                return Err("Navigation cancelled".into());
            }
            let bytes = files::line_chunk(&file, offset as u64, page.size, &mut chunk, utf16)
                .map_err(|e| e.to_string())?;
            if bytes.is_empty() {
                return Err("Line outside the file".into());
            }
            let start = files::line_ends(bytes, utf16).find(|_| {
                remaining -= 1;
                remaining == 0
            });
            offset += start.unwrap_or(bytes.len());
        }
        files::verify_open(&file, self.path(), self.stamp(), changed).map_err(|e| e.to_string())?;
        Ok(crate::search::Hit {
            range: offset..offset,
            line,
            stamp: Some(self.stamp.clone()),
            disk_offsets: true,
            encoding_hint: None,
            preview: String::new(),
        })
    }

    pub fn read_page(&self, index: u64) -> Result<(Self, String), String> {
        if let Some(current) = self.metadata_only_change() {
            return current.read_page(index);
        }
        let page = self.page.ok_or("Not a paged file")?;
        if index >= page.count {
            return Err("Page out of bounds".into());
        }
        let offset = index
            .checked_mul(files::PAGE as u64)
            .ok_or("Invalid offset")?;
        Self::load(
            &self.path,
            OpenMode::Page(offset),
            self.encoding(),
            Some(&self.stamp),
        )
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
        let start = source.page.unwrap().start;
        if offset < start && index > 0 {
            index -= 1;
            (source, text) = self.read_page(index)?;
        }
        let relative = source.text_offset(&text, offset)?;
        if relative > 0
            && text.as_bytes().get(relative) == Some(&b'\n')
            && text.as_bytes()[relative - 1] == b'\r'
        {
            return Err("Choose an offset outside a CRLF pair".into());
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
        if !hit.disk_offsets
            || hit.stamp.as_deref() != Some(self.stamp())
            || hit.range.start > hit.range.end
            || hit.range.end as u64 > page.size
            || hit.range.len() as u64 > SEARCH_BUFFER_LIMIT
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
        // An unbounded expression can match across many pages. Compute each
        // UTF-16 chunk's disk width just once, and verify every read's stamp.
        let mut end = source.page_end(&text);
        for next in first.index + 1..first.count {
            if hit.range.end as u64 <= end {
                break;
            }
            let (page, more) = self.read_page(next)?;
            if page.page.unwrap().start != end {
                return Err("Invalid match continuation".into());
            }
            end = page.page_end(&more);
            text.push_str(&more);
            source.page.as_mut().unwrap().extra_pages = next - first.index;
        }
        let range =
            source.text_offset(&text, start)?..source.text_offset(&text, hit.range.end as u64)?;
        Ok(MatchPage {
            source,
            text,
            range,
        })
    }

    /// Map a physical search hit into a fully loaded editor buffer.
    pub fn editor_hit(
        &self,
        hit: &crate::search::Hit,
        chars: impl Iterator<Item = char>,
    ) -> Result<std::ops::Range<usize>, String> {
        if hit.stamp.as_deref() != Some(self.stamp()) || self.page.is_some() {
            return Err("File changed. Search the open tab again.".into());
        }
        if !hit.disk_offsets {
            return Ok(hit.range.clone());
        }
        let mut disk = self.content_start();
        if hit.range.start < disk || hit.range.start > hit.range.end {
            return Err("Result outside the file contents".into());
        }
        if Utf16::for_encoding(self.encoding()).is_none() {
            return Ok(hit.range.start - disk..hit.range.end - disk);
        }
        let mut text = 0;
        let mut start = None;
        for ch in chars.map(Some).chain(std::iter::once(None)) {
            if disk == hit.range.start {
                start = Some(text);
            }
            if disk >= hit.range.end {
                if let Some(start) = start.filter(|_| disk == hit.range.end) {
                    return Ok(start..text);
                }
                break;
            }
            if let Some(ch) = ch {
                text += ch.len_utf8();
                disk += ch.len_utf16() * 2;
            }
        }
        Err("Result outside the file contents".into())
    }

    fn page_end(&self, text: &str) -> u64 {
        let bytes = if self.single_byte() {
            text.chars().count()
        } else if Utf16::for_encoding(self.encoding()).is_some() {
            text.encode_utf16().count() * 2
        } else {
            text.len()
        };
        self.page.unwrap().start + bytes as u64
    }

    fn load(
        path: &Path,
        mode: OpenMode,
        hint: &str,
        expected: Option<&str>,
    ) -> Result<(Self, String), String> {
        let path = std::path::absolute(path).map_err(|e| e.to_string())?;
        let large_edit = matches!(mode, OpenMode::EditLarge | OpenMode::EditLargeInto(_));
        let index = match mode {
            OpenMode::Page(offset) => offset / files::PAGE as u64,
            _ => 0,
        };
        let data = files::load_text(&path, hint, mode, expected).map_err(|e| e.to_string())?;
        let page = data.range.map(|range| Page {
            index,
            count: data.size.div_ceil(files::PAGE as u64).max(1),
            size: data.size,
            start: range.start,
            extra_pages: 0,
        });
        let source = Self {
            path,
            page,
            stamp: data.stamp,
            generation: data.generation,
            encoding: data.encoding,
            bom: Some(data.bom as u8),
            large_edit,
            edit_end: None,
            drafts: Vec::new(),
        };
        Ok((source, data.text))
    }

    /// Move only the saved file. The editor keeps its own unsaved buffer.
    pub fn rename(&mut self, name: &str) -> Result<(), String> {
        use std::fs;
        // The Finder shows a colon as a slash. Elsewhere it is an ordinary character.
        let colon = cfg!(target_os = "macos") && name.contains(':');
        if name.trim().is_empty()
            || colon
            || name.contains(['/', '\0'])
            || matches!(name, "." | "..")
        {
            return Err("Enter a filename without a path.".into());
        }
        let target = self.path.with_file_name(name);
        if target == self.path {
            return Ok(());
        }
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
        if let Err(error) = rename_exclusive(&self.path, &target) {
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
        self.save_pieces(std::iter::once(text), encoding)
    }

    /// Save a text that comes in pieces. In a Unicode encoding a document is
    /// written piece by piece and never exists as a whole in memory.
    pub fn save_pieces<'a>(
        &mut self,
        pieces: impl Iterator<Item = &'a str> + Clone,
        encoding: &str,
    ) -> Result<(), String> {
        self.adopt_metadata_change();
        if self.page.is_some() {
            return self.save_window(&pieces.collect::<String>(), encoding);
        }
        let bom = match encoding {
            "UTF-8 BOM" => 3,
            "UTF-16 LE" | "UTF-16 BE" if encoding != self.encoding || self.bom != Some(0) => 2,
            _ => 0,
        };
        if self.large_edit {
            let len = pieces.clone().map(str::len).sum::<usize>();
            if len > files::EDITABLE_TEXT {
                return Err("Large-file edits exceed the 192 MiB text limit".into());
            }
            if !files::is_unicode(encoding) {
                return Err("Large-file editing requires UTF-8 or UTF-16".into());
            }
            let size = if Utf16::for_encoding(encoding).is_some() {
                let units = pieces.clone().map(|piece| piece.encode_utf16().count());
                units.sum::<usize>() * 2
            } else {
                len
            };
            if (size + bom as usize) as u64 > LARGE_EDIT_LIMIT {
                return Err("Editable mode is limited to 128 MiB on disk".into());
            }
        }
        let saved = if files::is_unicode(encoding) {
            files::save_unicode(&self.path, &self.stamp, pieces, encoding, bom != 0)
        } else {
            files::encode(&pieces.collect::<String>(), encoding)
                .and_then(|bytes| files::save(&self.path, &self.stamp, &bytes))
        };
        let info = saved.map_err(|e| e.to_string())?;
        self.bom = Some(bom);
        self.encoding = encoding.to_owned();
        self.adopt_saved(&info)
    }
}

/// Atomically refuse a competing destination, even one that appeared after the dialog closed.
#[cfg(target_os = "macos")]
fn rename_exclusive(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let from = CString::new(from.as_os_str().as_bytes())?;
    let to = CString::new(to.as_os_str().as_bytes())?;
    // SAFETY: both paths are live C strings.
    if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}
#[cfg(target_os = "linux")]
use crate::linux::rename_exclusive;

/// Publish a completed export without replacing an existing file.
pub fn write_new_export(path: &Path, bytes: &[u8]) -> Result<(), String> {
    files::save(path, "", bytes)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

// Both routes to a full buffer have to agree, including on refusals.
#[cfg(test)]
fn promote(source: &Source) -> Result<(Source, String, usize), String> {
    let whole = source.edit_large_file();
    let mut text = String::new();
    let pieces = source.edit_large_file_into(&mut |piece| text.push_str(piece));
    match (&whole, &pieces) {
        (Ok((a, expected, start)), Ok((b, offset))) => {
            assert!(text == *expected);
            assert_eq!(
                (offset, &b.stamp, b.large_edit),
                (start, &a.stamp, a.large_edit)
            );
            assert_eq!(
                (b.encoding(), b.page().is_some()),
                (a.encoding(), a.page().is_some())
            );
        }
        (Err(_), Err(_)) => {}
        _ => panic!("The routes disagree"),
    }
    whole
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn metadata_refresh_requires_same_identity_and_exact_clean_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("İzmir #1 + & 東京.html");
        let text = "東京".repeat(4000);
        fs::write(&path, &text).unwrap();
        let (mut original, _) = Source::open_editor(&path).unwrap();
        assert!(original.refreshed_metadata(|| panic!()).is_none());
        // Simulate older ctime without relying on the filesystem's clock resolution.
        original.stamp = format!("{}:0:0", original.stamp.rsplitn(3, ':').last().unwrap());
        assert!(original.changed().unwrap());
        assert!(
            original
                .refreshed_metadata(|| "東西".repeat(4000))
                .is_none()
        );
        let next = original.refreshed_metadata(|| text.clone()).unwrap();
        assert!(!next.changed().unwrap());
        fs::rename(&path, dir.path().join("old")).unwrap();
        fs::write(&path, &text).unwrap();
        assert!(original.refreshed_metadata(|| panic!()).is_none());
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        original.path = link;
        assert!(original.refreshed_metadata(|| panic!()).is_none());
    }

    // Write content without leaving a trace in the modification time.
    #[cfg(target_os = "macos")]
    fn rewrite_quietly(path: &Path, at: u64, bytes: &[u8]) {
        use std::os::unix::fs::FileExt;
        let modified = fs::metadata(path).unwrap().modified().unwrap();
        let file = fs::File::options().write(true).open(path).unwrap();
        file.write_all_at(bytes, at).unwrap();
        file.set_modified(modified).unwrap();
    }

    #[cfg(target_os = "macos")]
    fn touch_metadata(path: &Path, value: &str) {
        use std::{ffi::CString, os::unix::ffi::OsStrExt};
        let path = CString::new(path.as_os_str().as_bytes()).unwrap();
        // SAFETY: all pointers are live and the length matches the value.
        let status = unsafe {
            libc::setxattr(
                path.as_ptr(),
                c"com.example.nrr".as_ptr(),
                value.as_ptr().cast(),
                value.len(),
                0,
                0,
            )
        };
        assert_eq!(status, 0);
    }

    // Skip on volumes without a counter. The warning simply stays there.
    #[cfg(target_os = "macos")]
    fn fixture(dir: &tempfile::TempDir, encoding: &str, len: usize) -> Option<PathBuf> {
        let path = dir.path().join("doc.txt");
        let line = "0123456789 abcde\n";
        let text = line.repeat(len / line.len());
        fs::write(&path, files::encode(&text, encoding).unwrap()).unwrap();
        files::generation(&fs::File::open(&path).unwrap()).map(|_| path)
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn attribute_changes_keep_paged_and_editable_documents_current() {
        use std::os::unix::fs::PermissionsExt;
        for (encoding, len) in [
            ("UTF-8", 4096),
            ("UTF-16 LE", 4096),
            ("UTF-8 BOM", PAGED_THRESHOLD as usize + 4096),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let Some(path) = fixture(&dir, encoding, len) else {
                return;
            };
            let (opened, _) = Source::open_editor(&path).unwrap();
            assert!(opened.metadata_only_change().is_none());
            touch_metadata(&path, "a");
            assert!(opened.changed().unwrap());
            let current = opened.metadata_only_change().unwrap();
            assert!(!current.changed().unwrap());
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
            assert!(!current.metadata_only_change().unwrap().changed().unwrap());

            // A pending warning must not block paging, promotion or saving.
            let (mut editable, text) = if opened.page().is_some() {
                assert!(opened.read_page(1).is_ok());
                let (source, text, _) = promote(&opened).unwrap();
                (source, text)
            } else {
                Source::open_editor(&path).unwrap()
            };
            touch_metadata(&path, "b");
            let edited = format!("λ{text}");
            editable.save(&edited).unwrap();
            assert_eq!(
                fs::read(&path).unwrap(),
                files::encode(&edited, encoding).unwrap()
            );
            touch_metadata(&path, "c");
            assert!(editable.metadata_only_change().is_some(), "after saving");
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn content_changes_are_never_mistaken_for_metadata() {
        type Change = fn(&Path);
        let changes: [(&str, Change); 6] = [
            ("same size, restored time", |p| rewrite_quietly(p, 9, b"X")),
            ("restored time plus attribute", |p| {
                rewrite_quietly(p, 9, b"X");
                touch_metadata(p, "x");
            }),
            ("append", |p| {
                use std::io::Write;
                let mut file = fs::File::options().append(true).open(p).unwrap();
                file.write_all(b"tail").unwrap();
            }),
            ("truncate", |p| {
                let file = fs::File::options().write(true).open(p).unwrap();
                file.set_len(100).unwrap();
            }),
            ("atomic replacement", |p| {
                let next = p.with_extension("next");
                fs::copy(p, &next).unwrap();
                fs::rename(next, p).unwrap();
            }),
            ("symbolic link to a copy", |p| {
                let other = p.with_extension("other");
                fs::copy(p, &other).unwrap();
                fs::remove_file(p).unwrap();
                std::os::unix::fs::symlink(other, p).unwrap();
            }),
        ];
        for len in [4096, PAGED_THRESHOLD as usize + 4096] {
            for (name, change) in changes {
                let dir = tempfile::tempdir().unwrap();
                let Some(path) = fixture(&dir, "UTF-8", len) else {
                    return;
                };
                let (opened, text) = Source::open_editor(&path).unwrap();
                change(&path);
                assert!(opened.changed().unwrap(), "{name}");
                assert!(opened.metadata_only_change().is_none(), "{name}");
                if opened.page().is_some() {
                    assert!(promote(&opened).is_err(), "{name}");
                } else {
                    let external = fs::read(&path).unwrap();
                    assert!(opened.clone().save(&text).is_err(), "{name}");
                    assert_eq!(fs::read(&path).unwrap(), external, "{name}");
                }
            }
        }
    }

    #[test]
    fn recovery_records_without_a_generation_still_load() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        fs::write(&path, "text").unwrap();
        let (source, _) = Source::open_editor(&path).unwrap();
        let mut value = serde_json::to_value(&source).unwrap();
        value.as_object_mut().unwrap().remove("generation");
        let old: Source = serde_json::from_value(value).unwrap();
        assert!(!old.changed().unwrap());
        assert!(old.metadata_only_change().is_none());
    }

    #[test]
    fn exports_cannot_replace_documents() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.pdf");
        write_new_export(&path, b"first").unwrap();
        assert!(write_new_export(&path, b"second").is_err());
        assert_eq!(fs::read(path).unwrap(), b"first");
    }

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
    fn recovery_preserves_the_full_editable_page_span() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("recover.txt");
        std::fs::write(&path, vec![b'a'; files::PAGE * 4]).unwrap();
        std::fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(129 << 20)
            .unwrap();
        let (file, _) = Source::open_editor(&path).unwrap();
        let (edit, _, _) = promote(&file.read_page(1).unwrap().0).unwrap();
        let restored: Source = serde_json::from_slice(&serde_json::to_vec(&edit).unwrap()).unwrap();
        assert_eq!(restored.page().unwrap().extra_pages, 2);
    }

    #[test]
    fn range_edits_above_128_mib_preserve_every_other_byte_and_rebase_jumps() {
        use std::io::{Read, Write};
        for name in ["UTF-8 BOM", "UTF-16 LE", "UTF-16 BE"] {
            let d = tempfile::tempdir().unwrap();
            let path = d.path().join("huge.txt");
            let mut writer = fs::File::create(&path).unwrap();
            let utf16 = name.starts_with("UTF-16");
            let unit = if utf16 { 2 } else { 1 };
            let bom = files::encode("", name).unwrap();
            writer.write_all(&bom).unwrap();
            let block = files::fragment(&"x".repeat(files::PAGE / unit), name).unwrap();
            for _ in 0..2048 {
                writer.write_all(&block).unwrap();
            }
            drop(writer);
            let (source, _) = Source::open_editor(&path).unwrap();
            let (middle, _) = source.read_page(1024).unwrap();
            let (mut editable, mut text, offset) = promote(&middle).unwrap();
            assert!(editable.editing_window());
            assert!(text.len() <= files::PAGE * 3);
            let at = 1024 * files::PAGE - unit;
            text.replace_range(offset - 1..offset + 1, "🦀\r\nY");
            let stale = editable.clone();
            editable.save(&text).unwrap();
            let mut stale = stale;
            assert!(stale.save("stale").is_err());
            let mut f = fs::File::open(&path).unwrap();
            let mut buf = vec![0; files::PAGE];
            f.read_exact(&mut buf[..bom.len()]).unwrap();
            assert_eq!(&buf[..bom.len()], &bom);
            let mut check = |mut len: usize| {
                while len > 0 {
                    let n = len.min(block.len());
                    f.read_exact(&mut buf[..n]).unwrap();
                    assert_eq!(&buf[..n], &block[..n]);
                    len -= n;
                }
            };
            check(at - bom.len());
            let bytes = files::fragment("🦀\r\nY", name).unwrap();
            f.read_exact(&mut buf[..bytes.len()]).unwrap();
            assert_eq!(&buf[..bytes.len()], bytes);
            let mut rest = LARGE_EDIT_LIMIT as usize + bom.len() - at - unit * 2;
            while rest > 0 {
                let n = rest.min(block.len());
                f.read_exact(&mut buf[..n]).unwrap();
                assert_eq!(&buf[..n], &block[..n]);
                rest -= n;
            }
            assert_eq!(f.read(&mut buf).unwrap(), 0);
            let reopened = Source::open_editor(&path).unwrap().0;
            let hit = reopened.line_hit(2, || false).unwrap();
            assert_eq!(hit.range.start, at + bytes.len() - unit);
            let m = editable.read_match(&hit).unwrap();
            assert!(m.text[m.range.start..].starts_with('Y'));
            assert_eq!(
                crate::page_lines::PageLines::default()
                    .first_line(&editable.read_page(1025).unwrap().0, || false),
                Some(2)
            );
        }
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
    fn utf16_pages_align_both_boundaries_and_keep_global_offsets() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("utf16.txt");
        let bytes_per_page = files::PAGE;
        let text = format!(
            "{}🦀{}\r\n\u{feff}東京\n{}\n",
            "a".repeat(bytes_per_page / 2 - 2),
            "b".repeat(bytes_per_page / 2 - 2),
            "c".repeat(3 * bytes_per_page),
        );
        for encoding in ["UTF-16 LE", "UTF-16 BE"] {
            let bytes = files::encode(&text, encoding).unwrap();
            fs::write(&path, &bytes).unwrap();
            let (source, _) = Source::open_editor(&path).unwrap();
            assert_eq!(source.encoding(), encoding);
            let parts = (0..source.page().unwrap().count)
                .map(|index| source.read_page(index).unwrap().1)
                .collect::<Vec<_>>();
            assert!(parts[0].ends_with('🦀'));
            assert!(parts[1].ends_with("\r\n"));
            assert!(parts[2].starts_with('\u{feff}'));
            assert_eq!(parts.concat(), text);
            for i in [0, 1, bytes_per_page - 1, bytes_per_page, 2 * bytes_per_page] {
                assert!(source.read_offset(i as u64).is_err(), "{i}");
            }
            for i in [
                2,
                bytes_per_page - 2,
                bytes_per_page + 2,
                2 * bytes_per_page + 2,
                bytes.len(),
            ] {
                assert!(source.read_offset(i as u64).is_ok(), "{i}");
            }
            let line = source.line_hit(2, || false).unwrap();
            assert_eq!(line.range.start, 2 * bytes_per_page + 2);
            let column = source.position_hit(2, 2).unwrap();
            let view = source.read_match(&column).unwrap();
            assert!(view.text[view.range.start..].starts_with("東京"));
            assert_eq!(
                source.line_hit(4, || false).unwrap().range.start,
                bytes.len()
            );
            assert!(source.line_hit(5, || false).is_err());
            assert!(source.line_hit(2, || true).is_err());
        }
    }

    #[test]
    fn editable_mode_is_opt_in_version_checked_and_bounded() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("editable.txt");
        let text = format!("{}🦀\r\n東京", "a".repeat(files::LONG_LINE / 2));
        let bytes = files::encode(&text, "UTF-16 BE").unwrap();
        // Explicit encoding hints support unmarked files without adding a BOM on save.
        fs::write(&path, &bytes[2..]).unwrap();
        let (source, _) = Source::open_with_hint(&path, "UTF-16 BE").unwrap();
        assert_eq!(source.page().unwrap().start, 0);
        assert!(!source.editable_large_file());
        let (source, chunk) = source.read_page(2).unwrap();
        let (mut editable, full, start) = promote(&source).unwrap();
        assert_eq!(full, text);
        assert!(full[start..].starts_with(&chunk));
        assert!(editable.editable_large_file());
        assert!(editable.page().is_none());
        editable.save(&text).unwrap();
        assert_eq!(fs::read(&path).unwrap(), &bytes[2..]);
        assert!(promote(&source).is_err());
        assert!(editable.reload("UTF-16 BE").unwrap().0.page().is_none());
        let stale_copy = editable.clone();
        fs::write(&path, "external edit").unwrap();
        assert!(editable.save(&text).is_err());
        assert!(stale_copy.changed().unwrap());
        assert_eq!(fs::read(&path).unwrap(), b"external edit");

        let mut too_big = fs::File::create(&path).unwrap();
        too_big.write_all(&vec![b'a'; files::PAGE]).unwrap();
        too_big.set_len(LARGE_EDIT_LIMIT + 1).unwrap();
        let (source, _) = Source::open_editor(&path).unwrap();
        assert!(promote(&source).unwrap_err().contains("NUL"));
    }

    #[test]
    fn opt_in_edit_saves_above_the_old_limit_and_still_rejects_stale_saves() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("editable.log");
        let len = 33 * 1024 * 1024;
        fs::write(&path, vec![b'x'; len]).unwrap();
        let (source, _) = Source::open_editor(&path).unwrap();
        let (mut editable, mut text, _) = promote(&source).unwrap();
        assert_eq!(text.len(), len);
        text.push('🦀');
        editable.save(&text).unwrap();
        assert_eq!(fs::read(&path).unwrap(), text.as_bytes());
        fs::write(&path, "other editor").unwrap();
        assert!(editable.save(&text).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"other editor");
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
    fn pieces_are_saved_like_the_whole_text() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("text.txt");
        // Longer than a block of the UTF-16 writer, with surrogate pairs across its end.
        let text = format!("İ{}\r\n{}é\n", "a🦀".repeat(3000), "東京 ".repeat(900));
        for encoding in ["UTF-8", "UTF-8 BOM", "UTF-16 LE", "UTF-16 BE"] {
            for (size, bom) in [(1, true), (3, false), (1021, true), (text.len(), false)] {
                let mut bytes = files::encode(&text, encoding).unwrap();
                let mark = files::detect(&bytes, "").1;
                fs::write(&path, &bytes[..mark]).unwrap();
                let (mut source, _) = Source::open_editor(&path).unwrap();
                // Without a BOM in the original, UTF-16 stays without one.
                if !bom && encoding.starts_with("UTF-16") {
                    source.bom = Some(0);
                    bytes.drain(..mark);
                }
                let pieces = (0..text.len()).step_by(size).map(|at| {
                    let [start, end] = [at, at + size].map(|i| text.floor_char_boundary(i));
                    &text[start..end]
                });
                source.save_pieces(pieces, encoding).unwrap();
                assert!(fs::read(&path).unwrap() == bytes, "{encoding} {size}");
                assert!(!source.changed().unwrap());
                let refused = source.save_pieces(["new", "\0"].into_iter(), encoding);
                assert_eq!(refused.unwrap_err(), "Embedded NUL");
                assert!(fs::read(&path).unwrap() == bytes, "{encoding} {size}");
                assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
            }
        }
        // An encoding that cannot take a piece refuses the whole text.
        let path = dir.path().join("legacy.txt");
        let mut source = Source::new_utf8(&path).unwrap();
        let mut save = |pieces: [&str; 2]| source.save_pieces(pieces.into_iter(), "Windows-1254");
        assert!(save(["a", "東"]).is_err());
        assert!(!path.exists());
        save(["ğ", "ü"]).unwrap();
        assert_eq!(fs::read(&path).unwrap(), [0xf0, 0xfc]);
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
                offset += self.character_bytes(ch);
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
