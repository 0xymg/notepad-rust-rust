//! Keep the original file as the backing store. Window coordinates always
//! refer to the same disk revision until Save commits all changes together.
use super::{Page, Source, files};
use std::{ops::Range, os::unix::fs::FileExt, sync::Arc};

const WINDOW: usize = 4 << 20;
const DRAFT_BYTES: usize = 16 << 20;
const DRAFT_COUNT: usize = 128;
const FULL: &str = "Pending edit limit reached. Save before changing ranges.";
const INVALID: &str = "Invalid or overlapping edit ranges";
const CHANGED: &str = "File changed on disk. Your edits have been kept.";

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Draft {
    range: Range<u64>,
    text: Arc<str>,
    line_delta: i64,
}

#[derive(Clone, Copy)]
pub enum EditJump {
    Page(u64),
    Previous,
    Next,
    Last,
}

pub struct EditWindow {
    pub source: Source,
    /// Reinstall the disk version first so the user can undo a revisited edit.
    pub original: String,
    pub edited: Option<Arc<str>>,
    pub cursor: usize,
}

fn check_range(range: &Range<u64>, start: u64, size: u64) -> Result<(), String> {
    if range.start < start
        || range.end > size
        || range.start > range.end
        || range.end - range.start > WINDOW as u64
    {
        return Err(INVALID.into());
    }
    Ok(())
}

fn read(file: &std::fs::File, range: Range<u64>, encoding: &str) -> Result<String, String> {
    let mut bytes = vec![0; (range.end - range.start) as usize];
    file.read_exact_at(&mut bytes, range.start)
        .map_err(|e| e.to_string())?;
    files::decode_body(&bytes, encoding).map_err(|e| e.to_string())
}

fn encoded(text: &str, encoding: &str) -> Result<Vec<u8>, String> {
    if text.len() <= WINDOW {
        let bytes = files::fragment(text, encoding).map_err(|e| e.to_string())?;
        if bytes.len() <= WINDOW {
            return Ok(bytes);
        }
    }
    Err("The edited window exceeds 4 MiB".into())
}

fn span(page: &mut Page, range: Range<u64>) {
    page.start = range.start;
    page.index = (range.start / files::PAGE as u64).min(page.count - 1);
    page.extra_pages =
        (range.end.saturating_sub(1) / files::PAGE as u64).saturating_sub(page.index);
}

impl Source {
    pub fn can_go_back(&self) -> bool {
        self.page
            .is_some_and(|p| p.start > self.content_start() as u64)
    }

    pub fn can_go_forward(&self) -> bool {
        self.page.is_some_and(|p| {
            self.edit_end
                .map_or_else(|| p.index + p.extra_pages + 1 < p.count, |end| end < p.size)
        })
    }

    pub fn pending_ranges(&self) -> usize {
        self.drafts.len()
    }

    pub fn preceding_line_delta(&self) -> i64 {
        let Some(page) = self.page else { return 0 };
        self.drafts
            .iter()
            .take_while(|d| d.range.end <= page.start)
            .fold(0i64, |sum, d| sum.saturating_add(d.line_delta))
    }

    fn edit_bounds(&self) -> Result<(Page, Range<u64>), String> {
        let page = self.page.ok_or(INVALID)?;
        let range = page.start..self.edit_end.ok_or("Paged files are read-only")?;
        if page.count == 0
            || !matches!(
                self.encoding(),
                "UTF-8" | "UTF-8 BOM" | "UTF-16 LE" | "UTF-16 BE"
            )
        {
            return Err(INVALID.into());
        }
        let mut start = self.content_start() as u64;
        check_range(&range, start, page.size)?;
        let mut total = 0;
        for draft in &self.drafts {
            check_range(&draft.range, start, page.size)?;
            if draft.range.start < range.end && draft.range.end > range.start
                || draft.range.is_empty()
                || draft.text.len() > WINDOW
            {
                return Err(INVALID.into());
            }
            total += draft.text.len();
            start = draft.range.end;
        }
        if self.drafts.len() > DRAFT_COUNT || total > DRAFT_BYTES {
            return Err(FULL.into());
        }
        Ok((page, range))
    }

    /// Build a replacement snapshot in isolation. No partial staging or disk
    /// writes on a stale file, failed decode or exhausted draft budget.
    pub fn move_edit_window(
        &self,
        current: &str,
        jump: EditJump,
    ) -> Result<Option<EditWindow>, String> {
        if let Some(latest) = self.metadata_only_change() {
            return latest.move_edit_window(current, jump);
        }
        let (mut page, active) = self.edit_bounds()?;
        let first = self.content_start() as u64;
        let size = page.size;
        let target = match jump {
            EditJump::Next if active.end < size => active.end,
            EditJump::Previous if active.start > first => active.start - 1,
            EditJump::Last => size.saturating_sub(1),
            EditJump::Page(i) if i < page.count => self.read_page(i)?.0.page.ok_or(INVALID)?.start,
            EditJump::Page(_) => return Err("Page out of bounds".into()),
            _ => return Ok(None),
        };
        if active.contains(&target) || target >= size {
            return Ok(None);
        }
        let file = files::open_regular(self.path()).map_err(|e| e.to_string())?;
        let verify = || {
            files::verify_open(&file, self.path(), self.stamp(), CHANGED).map_err(|e| e.to_string())
        };
        verify()?;
        let old = read(&file, active.clone(), self.encoding())?;
        let mut source = self.clone();
        let drafts = &mut source.drafts;
        let staged = drafts
            .iter()
            .position(|d| d.range.contains(&target))
            .map(|i| drafts.remove(i));
        if old != current {
            encoded(current, self.encoding())?;
            if drafts.len() >= DRAFT_COUNT
                || current.len() + drafts.iter().map(|d| d.text.len()).sum::<usize>() > DRAFT_BYTES
            {
                return Err(FULL.into());
            }
            if active.is_empty() {
                return Err("Save the inserted text before leaving this empty range".into());
            }
            let lines = |s: &str| files::line_ends(s.as_bytes(), None).count() as i64;
            let at = drafts.partition_point(|d| d.range.start < active.start);
            drafts.insert(
                at,
                Draft {
                    range: active,
                    text: Arc::from(current),
                    line_delta: lines(current) - lines(&old),
                },
            );
        }

        let (range, edited) = if let Some(draft) = staged {
            (draft.range, Some(draft.text))
        } else {
            // Keep a page of context on each side, clipping at existing edits.
            let i = target / files::PAGE as u64;
            let start = self
                .read_page(i.saturating_sub(1))?
                .0
                .page
                .ok_or(INVALID)?
                .start;
            let end = if i + 2 < page.count {
                self.read_page(i + 2)?.0.page.ok_or(INVALID)?.start
            } else {
                size
            };
            let mut range = start..end;
            for d in drafts.iter() {
                if d.range.end <= target {
                    range.start = range.start.max(d.range.end);
                }
                if d.range.start > target {
                    range.end = range.end.min(d.range.start);
                    break;
                }
            }
            (range, None)
        };
        check_range(&range, first, size)?;
        if !range.contains(&target) {
            return Err(INVALID.into());
        }
        let original = read(&file, range.clone(), self.encoding())?;
        verify()?;
        span(&mut page, range.clone());
        source.page = Some(page);
        source.edit_end = Some(range.end);
        let cursor = match jump {
            EditJump::Previous | EditJump::Last => edited.as_deref().unwrap_or(&original).len(),
            EditJump::Page(_) if edited.is_none() => source.text_offset(&original, target)?,
            _ => 0,
        };
        Ok(Some(EditWindow {
            source,
            original,
            edited,
            cursor,
        }))
    }

    pub(super) fn save_window(&mut self, text: &str, encoding: &str) -> Result<(), String> {
        let (mut page, active) = self.edit_bounds()?;
        if encoding != self.encoding() {
            return Err("Cannot change encoding during range editing".into());
        }
        let bytes = encoded(text, encoding)?;
        let mut size = page.size - (active.end - active.start) + bytes.len() as u64;
        let mut start = active.start;
        let mut patches = Vec::with_capacity(self.drafts.len() + 1);
        for d in &self.drafts {
            let bytes = encoded(&d.text, encoding)?;
            let remove = d.range.end - d.range.start;
            size = size - remove + bytes.len() as u64;
            if d.range.end <= active.start {
                start = start - remove + bytes.len() as u64;
            }
            patches.push(files::Patch {
                range: d.range.clone(),
                bytes,
            });
        }
        let end = start + bytes.len() as u64;
        let i = patches.partition_point(|p| p.range.start < active.start);
        patches.insert(
            i,
            files::Patch {
                range: active,
                bytes,
            },
        );
        let info =
            files::save_patches(self.path(), self.stamp(), &patches).map_err(|e| e.to_string())?;
        self.adopt_saved(&info)?;
        self.drafts.clear();
        page.size = size;
        page.count = size.div_ceil(files::PAGE as u64).max(1);
        span(&mut page, start..end);
        self.page = Some(page);
        self.edit_end = Some(end);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{EditJump::*, Source, files};
    use std::{
        fs::File,
        io::{Read, Write},
        os::unix::fs::FileExt,
    };

    fn fixture(
        d: tempfile::TempDir,
        mib: usize,
        codec: &str,
    ) -> (tempfile::TempDir, Source, String) {
        let path = d.path().join("log.txt");
        let mut f = File::create(&path).unwrap();
        let block = files::fragment(
            &"x".repeat(if codec.starts_with("UTF-16") {
                1 << 19
            } else {
                1 << 20
            }),
            codec,
        )
        .unwrap();
        f.write_all(&files::encode("", codec).unwrap()).unwrap();
        for _ in 0..mib {
            f.write_all(&block).unwrap();
        }
        drop(f);
        let source = Source::open_editor(&path).unwrap().0;
        let (file, text, _) = source.edit_large_file().unwrap();
        (d, file, text)
    }

    fn round_trip(mib: usize, codec: &str) {
        round_trip_in(tempfile::tempdir().unwrap(), mib, codec, false);
    }

    fn digest(path: &std::path::Path) -> u64 {
        use std::hash::Hasher;
        let mut file = File::open(path).unwrap();
        let mut hasher = std::hash::DefaultHasher::new();
        let mut buf = vec![0; 1 << 20];
        loop {
            let n = file.read(&mut buf).unwrap();
            if n == 0 {
                return hasher.finish();
            }
            hasher.write(&buf[..n]);
        }
    }

    /// Save while the volume has no room for the replacement file. The file and both
    /// pending ranges have to stay as they were, with nothing left behind.
    fn save_without_room(source: &mut Source, body: &str, dir: &std::path::Path) {
        let path = source.path().to_owned();
        let stamp = source.stamp().to_string();
        let before = digest(&path);
        let filler = files::fill(dir, 16 << 20);
        let error = source.save(body).unwrap_err();
        assert!(error.contains("os error 28"), "{error}");
        assert_eq!(source.pending_ranges(), 2);
        assert_eq!(files::version(&std::fs::metadata(&path).unwrap()), stamp);
        assert_eq!(digest(&path), before);
        let mut names: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        names.sort();
        assert_eq!(names, ["filler.bin", "log.txt"]);
        // What a checkpoint stores after the failure still restores both ranges.
        let snapshot = serde_json::to_vec(&(&*source, body)).unwrap();
        let (restored, body): (Source, String) = serde_json::from_slice(&snapshot).unwrap();
        assert_eq!(restored.pending_ranges(), 2);
        let first = restored.move_edit_window(&body, Page(0)).unwrap().unwrap();
        let text = first.edited.as_deref().unwrap();
        assert!(text.contains("🦀\r\n!"));
        let last = first.source.move_edit_window(text, Last).unwrap().unwrap();
        assert!(last.edited.is_some_and(|text| text.ends_with('İ')));
        std::fs::remove_file(filler).unwrap();
    }

    fn round_trip_in(dir: tempfile::TempDir, mib: usize, codec: &str, full: bool) {
        let (d, first, mut text) = fixture(dir, mib, codec);
        let unit = if codec.starts_with("UTF-16") { 2 } else { 1 };
        let bom = files::encode("", codec).unwrap();
        let seam = (files::PAGE - bom.len()) / unit;
        text.replace_range(seam - 1..seam + 1, "🦀\r\n!");
        let tail = first.move_edit_window(&text, Last).unwrap().unwrap();
        assert_eq!(tail.source.preceding_line_delta(), 1);
        assert!(tail.source.page().unwrap().extra_pages < 3);
        let end = format!("{}İ", tail.original);
        let middle = tail
            .source
            .move_edit_window(&end, Page(1000))
            .unwrap()
            .unwrap();
        assert_eq!(middle.source.pending_ranges(), 2);
        let pos = middle.source.page().unwrap().start;
        let body = format!("a\n{}", &middle.original[1..]);
        let before = File::open(first.path()).unwrap();
        assert_eq!(
            before.metadata().unwrap().len(),
            (mib << 20) as u64 + bom.len() as u64
        );
        let mut around = [0; 2];
        before
            .read_exact_at(&mut around, (files::PAGE - unit) as u64)
            .unwrap();
        assert_eq!(around[0], b'x');
        let snapshot = serde_json::to_vec(&(middle.source, body)).unwrap();
        assert!(snapshot.len() < 2 << 20);
        let (restored, body): (Source, String) = serde_json::from_slice(&snapshot).unwrap();
        let revisit = restored.move_edit_window(&body, Page(0)).unwrap().unwrap();
        assert_eq!(revisit.edited.as_deref(), Some(text.as_str()));
        assert_eq!(&revisit.original[seam - 1..seam + 1], "xx");
        // Simulate Undo on return, then navigate away. The undone edit must disappear.
        let undo = revisit
            .source
            .move_edit_window(&revisit.original, Last)
            .unwrap()
            .unwrap();
        assert_eq!(undo.source.pending_ranges(), 1);
        assert_eq!(undo.edited.as_deref(), Some(end.as_str()));
        assert_eq!(undo.source.preceding_line_delta(), 1);
        let mut committed = restored;
        if full {
            save_without_room(&mut committed, &body, d.path());
        }
        committed.save(&body).unwrap();
        assert_eq!(committed.pending_ranges(), 0);
        let replacement = files::fragment("🦀\r\n!", codec).unwrap();
        let delta = replacement.len() - 2 * unit;
        assert_eq!(committed.page().unwrap().start, pos + delta as u64);
        let mut saved = File::open(first.path()).unwrap();
        let mut buf = vec![0; 1 << 20];
        let block = files::fragment(&"x".repeat((1 << 20) / unit), codec).unwrap();
        let mut check = |n: usize, after: &[u8]| {
            let mut left = n;
            while left != 0 {
                let part = left.min(buf.len());
                saved.read_exact(&mut buf[..part]).unwrap();
                assert_eq!(&buf[..part], &block[..part]);
                left -= part;
            }
            saved.read_exact(&mut buf[..after.len()]).unwrap();
            assert_eq!(&buf[..after.len()], after);
        };
        check(0, &bom);
        check(files::PAGE - unit - bom.len(), &replacement);
        check(
            pos as usize - files::PAGE - unit,
            &files::fragment("a\n", codec).unwrap(),
        );
        check(
            (mib << 20) + bom.len() - pos as usize - unit,
            &files::fragment("İ", codec).unwrap(),
        );
        assert_eq!(saved.read(&mut buf).unwrap(), 0);
        assert_eq!(
            committed.page().unwrap().size,
            saved.metadata().unwrap().len()
        );
        // A subsequent save must patch the rebased byte range, not the old address.
        let next = committed.move_edit_window(&body, Next).unwrap().unwrap();
        assert_eq!(next.source.pending_ranges(), 0);
    }

    #[test]
    fn multi_range_utf16_recovery_undo_and_atomic_save() {
        round_trip(129, "UTF-16 LE");
    }

    #[test]
    #[ignore = "writes and verifies a 1 GiB fixture and its temporary replacement"]
    fn multi_range_one_gib_utf8() {
        round_trip(1024, "UTF-8 BOM");
    }

    #[test]
    #[ignore = "fills the volume that NRR_SMALL_VOLUME names"]
    fn save_without_room_keeps_the_file_and_both_ranges() {
        round_trip_in(files::small_volume(), 129, "UTF-16 LE", true);
    }

    #[test]
    fn draft_limits_and_overlaps_are_checked_before_writes() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("sparse.txt");
        std::fs::write(&path, vec![b'a'; files::PAGE * 10]).unwrap();
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(129 << 20)
            .unwrap();
        let (mut source, _, _) = Source::open_editor(&path)
            .unwrap()
            .0
            .edit_large_file()
            .unwrap();
        let draft = |start, text: std::sync::Arc<str>| super::Draft {
            range: start..start + 1,
            text,
            line_delta: 0,
        };
        let stamp = source.stamp().to_string();
        source.drafts.push(draft(0, "overlap".into()));
        assert!(source.save("active").is_err());
        let end = source.editing_window_end().unwrap();
        let text: std::sync::Arc<str> = "a".repeat(super::WINDOW).into();
        source.drafts = (0..4).map(|i| draft(end + i, text.clone())).collect();
        assert_eq!(
            source.move_edit_window("more", Page(5)).err().as_deref(),
            Some(super::FULL)
        );
        source.drafts = (0..super::DRAFT_COUNT as u64)
            .map(|i| draft(end + i, "x".into()))
            .collect();
        assert_eq!(
            source.move_edit_window("more", Page(5)).err().as_deref(),
            Some(super::FULL)
        );
        assert_eq!(files::version(&std::fs::metadata(path).unwrap()), stamp);
    }

    #[test]
    fn adjacent_windows_do_not_overlap_and_stale_sources_keep_drafts() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("sparse.txt");
        std::fs::write(&path, vec![b'a'; files::PAGE * 10]).unwrap();
        let f = File::options().write(true).open(&path).unwrap();
        f.set_len(129 << 20).unwrap();
        let (file, text, _) = Source::open_editor(&path)
            .unwrap()
            .0
            .edit_large_file()
            .unwrap();
        let second = file
            .move_edit_window(&format!("one{text}"), Next)
            .unwrap()
            .unwrap();
        assert_eq!(
            file.editing_window_end(),
            Some(second.source.page().unwrap().start)
        );
        let back = second
            .source
            .move_edit_window("two", Previous)
            .unwrap()
            .unwrap();
        assert_eq!(back.edited.as_deref(), Some(format!("one{text}").as_str()));
        let mut source = back.source;
        assert!(
            source
                .move_edit_window(&"x".repeat(super::WINDOW + 1), Next)
                .is_err()
        );
        assert_eq!(source.pending_ranges(), 1);
        f.write_all_at(b"external", 10).unwrap();
        // Linux stamps a file with the time of the last tick, up to 10 ms ago. A write in
        // the tick of the change before it leaves the stamp alone and goes unnoticed, as
        // it did here in one run of fifteen. A later time stands in for a later write.
        f.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(2))
            .unwrap();
        assert!(source.move_edit_window("new", Next).is_err());
        assert!(source.save("new").is_err());
        assert_eq!(source.pending_ranges(), 1);
        let mut buf = [0; 8];
        File::open(path)
            .unwrap()
            .read_exact_at(&mut buf, 10)
            .unwrap();
        assert_eq!(&buf, b"external");
    }
}
