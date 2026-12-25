//! Commands shared by the native menu, window menu and Shortcut Mapper.
use super::*;
use rspad::encoding::markup;
use rspad::search::{Mode, Query, Text};
use std::ops::Range;
use std::path::Path;

pub(super) fn insert_menu() -> Menu {
    Menu::new("Insert").items([
        MenuItem::action("Date Time (short)", ShortDate),
        MenuItem::action("Date Time (long)", LongDate),
        MenuItem::action("Date Time (customized)", CustomDate),
    ])
}

pub(super) fn paths_menu() -> Menu {
    Menu::new("Copy to Clipboard").items([
        MenuItem::action("Copy Current Full File Path", CopyFilePath),
        MenuItem::action("Copy Current Filename", CopyFileName),
        MenuItem::action("Copy Current Dir. Path", CopyDirectory),
        MenuItem::Separator,
        MenuItem::action("Copy All Filenames", CopyAllNames),
        MenuItem::action("Copy All File Paths", CopyAllPaths),
    ])
}

pub(super) fn special_menu() -> Menu {
    Menu::new("Paste Special").items([
        MenuItem::action("Paste HTML Content", PasteHtml),
        MenuItem::action("Paste RTF Content", PasteRtf),
        MenuItem::Separator,
        MenuItem::action("Copy Binary Content", CopyBinary),
        MenuItem::action("Cut Binary Content", CutBinary),
        MenuItem::action("Paste Binary Content", PasteBinary),
        MenuItem::action("Paste Binary as Hex", PasteBinaryHex),
        MenuItem::action("Copy Hex as Binary", CopyHexBinary),
    ])
}

pub(super) fn lock_menu(locked: bool) -> Menu {
    Menu::new("Read-Only in NotepadRR").items([
        MenuItem::action("Read-Only on Current Document", ToggleReadOnly).checked(locked),
        MenuItem::action("Read-Only for All Documents", LockAllTabs),
        MenuItem::action("Clear Read-Only for All Documents", UnlockAllTabs),
    ])
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Paths {
    Current,
    Name,
    Directory,
    Names,
    All,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Binary {
    Copy,
    Cut,
    Hex,
}

#[repr(i32)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Format {
    Html,
    Rtf,
    Binary,
    Hex,
}

#[repr(i32)]
#[derive(Clone, Copy)]
pub(super) enum Stamp {
    Short,
    Long,
    Custom,
}

const MAX_BYTES: usize = 16 * 1024 * 1024;

fn path_list<'a>(
    files: impl Iterator<Item = (usize, &'a str, Option<&'a Path>)>,
    active: usize,
    kind: Paths,
) -> String {
    files
        .filter_map(|(i, title, path)| {
            if i != active && !matches!(kind, Paths::All | Paths::Names) {
                return None;
            }
            match kind {
                Paths::Names | Paths::Name => Some(
                    path.and_then(Path::file_name)
                        .and_then(|v| v.to_str())
                        .unwrap_or(title),
                ),
                Paths::Directory => path?.parent()?.to_str(),
                Paths::Current | Paths::All => path?.to_str(),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn selection_match(
    text: &(impl Text + ?Sized),
    selected: Range<usize>,
    backward: bool,
    (case, word, wrap): (bool, bool, bool),
) -> Result<Option<Range<usize>>, String> {
    if !text.covers(&selected) {
        return Err("Selection changed".into());
    }
    let mut needle = String::new();
    let needle = text.read(selected.clone(), &mut needle);
    let query = Query::new(needle, Mode::Literal, case, word)?;
    Ok(query
        .step(text, selected.clone(), backward, wrap, false, || false)?
        .filter(|m| *m != selected))
}

// Reserve an explicit data URL for bytes that cannot live in a UTF-8
// buffer. A literal URL on the pasteboard is wrapped once to avoid ambiguity.
// Undo, recovery and edits use the ordinary text transaction.
const PREFIX: &str = "data:application/octet-stream;base64,";
const MAX_FRAME: usize = PREFIX.len() + MAX_BYTES.div_ceil(3) * 4;

fn selected_bytes(content: String, op: Binary) -> Result<Vec<u8>, &'static str> {
    use base64::{Engine, prelude::BASE64_STANDARD};
    if op == Binary::Hex {
        return decode_hex(&content);
    }
    if let Some(payload) = content.strip_prefix(PREFIX) {
        return BASE64_STANDARD
            .decode(payload)
            .ok()
            .filter(|b| !b.is_empty() && b.len() <= MAX_BYTES)
            .ok_or("Select a complete binary data URL");
    }
    if content.len() > MAX_BYTES {
        return Err("Select up to 16 MiB");
    }
    Ok(content.into_bytes())
}

fn paste_value(data: Vec<u8>, format: Format) -> Result<(String, bool), &'static str> {
    if data.is_empty() || data.len() > MAX_BYTES {
        return Err("Clipboard format unavailable or larger than 16 MiB");
    }
    let source = match format {
        Format::Html => Some(markup::html(&data)),
        Format::Rtf => Some(markup::rtf(&data)),
        Format::Binary | Format::Hex => None,
    };
    if let Some(source) = source {
        let source = source.ok_or("Unsupported or malformed clipboard source. Nothing pasted.")?;
        if source.is_empty() || source.len() > MAX_BYTES {
            return Err("Decoded source is empty or larger than 16 MiB");
        }
        return Ok((source, false));
    }
    if format == Format::Binary {
        use base64::{Engine, prelude::BASE64_STANDARD};
        if !data.contains(&0)
            && !data.contains(&b'\r')
            && !data.starts_with(PREFIX.as_bytes())
            && std::str::from_utf8(&data).is_ok()
        {
            return Ok((String::from_utf8(data).unwrap(), false));
        }
        let mut frame = String::from(PREFIX);
        BASE64_STANDARD.encode_string(data, &mut frame);
        return Ok((frame, true));
    }
    if data.len() > MAX_BYTES / 2 {
        return Err("Hex output would exceed 16 MiB");
    }
    let mut result = String::with_capacity(data.len() * 2);
    for b in data {
        use std::fmt::Write;
        write!(result, "{b:02X}").unwrap();
    }
    Ok((result, true))
}

fn decode_hex(s: &str) -> Result<Vec<u8>, &'static str> {
    let mut out = Vec::new();
    let mut high = None;
    for c in s.chars().filter(|c| !c.is_ascii_whitespace()) {
        let digit = c
            .to_digit(16)
            .ok_or("Select only hexadecimal pairs and whitespace")? as u8;
        if let Some(h) = high.take() {
            out.push(h * 16 + digit);
        } else {
            high = Some(digit);
        }
    }
    if high.is_some() || out.is_empty() {
        return Err("Select complete hexadecimal byte pairs");
    }
    Ok(out)
}

impl Pad {
    pub(super) fn copy_paths(&mut self, kind: Paths, cx: &mut Context<Self>) {
        let value = path_list(
            self.tabs
                .iter()
                .enumerate()
                .map(|(i, t)| (i, t.title.as_str(), t.file.as_ref().map(Source::path))),
            self.active,
            kind,
        );
        if value.is_empty() {
            self.status = "Save a document before copying its path".into();
        } else {
            panels::remember_clipboard(&value, cx);
            cx.write_to_clipboard(ClipboardItem::new_string(value));
            self.status = "Copied to clipboard".into();
        }
        cx.notify();
    }

    pub(super) fn find_selection(
        &mut self,
        backward: bool,
        update: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(t) = self.tabs.get(self.active) else {
            return;
        };
        let state = t.editor.read(cx);
        let original = state.selected_range();
        let selected = if update && original.is_empty() {
            find::seed_range(state.text(), original.clone(), state.cursor(), true, true)
                .unwrap_or_default()
        } else {
            original.clone()
        };
        if selected.is_empty() || selected.len() > 8192 || state.selections().len() != 1 {
            self.status = i18n::labels(self.settings.prefs.turkish)(if update {
                "Select text or place the caret on a word"
            } else {
                "Select one text range of 1–8192 bytes to find"
            })
            .into();
            cx.notify();
            return;
        }
        let editor = t.editor.clone();
        let revision = t.revision;
        let text = state.text().clone();
        let options = if update {
            self.set_selection_search(&text.slice(selected.clone()).to_string(), w, cx)
        } else {
            (false, false, true)
        };
        let job = cx.background_spawn(async move {
            selection_match(&find::Buffer(text), selected, backward, options)
        });
        cx.spawn_in(w, async move |view, cx| {
            let result = job.await;
            let _ = view.update_in(cx, |pad, w, cx| {
                let Some(t) = pad.tabs.get_mut(pad.active) else {
                    return;
                };
                if t.editor != editor
                    || t.revision != revision
                    || editor.read(cx).selected_range() != original
                    || editor.read(cx).selections().len() != 1
                {
                    return;
                }
                match result {
                    Ok(Some(range)) => {
                        if let Some(monitor) = t.monitor.as_mut() {
                            monitor.navigated();
                        }
                        let wrapped = if backward {
                            range.start > original.start
                        } else {
                            range.start < original.start
                        };
                        editor.update(cx, |state, cx| {
                            state.nrr_select_found(range, backward, cx);
                            state.focus(w, cx);
                        });
                        pad.status = if wrapped {
                            "Selection found · wrapped"
                        } else {
                            "Selection found"
                        }
                        .into();
                    }
                    Ok(None) => pad.status = "No other match for this selection".into(),
                    Err(err) => pad.status = err,
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn can_insert_once(&self, cx: &App) -> bool {
        self.utility_editable(cx) && {
            let tab = &self.tabs[self.active];
            let state = tab.editor.read(cx);
            !tab.saving
                && tab.monitor.is_none()
                && !state.is_composing()
                && state.selections().len() == 1
        }
    }

    pub(super) fn stamp(&mut self, kind: Stamp, w: &mut Window, cx: &mut Context<Self>) {
        if !self.can_insert_once(cx) {
            self.status = "Use one selection in an editable document".into();
            cx.notify();
            return;
        }
        let tab = &self.tabs[self.active];
        let editor = tab.editor.clone();
        let rev = tab.revision;
        let range = editor.read(cx).selected_range();
        let prefs = self.settings.prefs;
        #[cfg(not(target_os = "linux"))]
        let response = native::stamp(kind, prefs.reverse_date);
        #[cfg(target_os = "linux")]
        let response = linux::stamp(kind, prefs.reverse_date, prefs.turkish, w, cx);
        cx.spawn_in(w, async move |view, cx| {
            let Ok(Some(value)) = response.recv().await else {
                return;
            };
            let _ = view.update_in(cx, |pad, w, cx| {
                if value.is_empty() {
                    pad.status = "Invalid date and time format".into();
                } else if !pad.can_insert_once(cx)
                    || pad.tabs[pad.active].editor != editor
                    || pad.tabs[pad.active].revision != rev
                    || editor.read(cx).selected_range() != range
                {
                    pad.status = "Document or selection changed. Insert the date again.".into();
                } else {
                    pad.insert_utility_text(value, w, cx);
                    pad.status = "Date and time inserted".into();
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn paste_format(&mut self, format: Format, w: &mut Window, cx: &mut Context<Self>) {
        if !self.can_insert_once(cx) {
            self.status = "Use one selection in an editable document".into();
        } else {
            match paste_value(native::read(format, cx), format) {
                Err(msg) => self.status = msg.into(),
                Ok((text, hex)) => {
                    self.insert_utility_text(text, w, cx);
                    self.status=if hex && format==Format::Binary {"Select the entire data URL to copy or cut the original bytes"}else if hex {"Pasted binary as hex · select it and use Copy Hex as Binary to restore bytes"} else {"Pasted clipboard source"}.into();
                }
            }
        }
        cx.notify();
    }

    pub(super) fn binary_copy(&mut self, op: Binary, w: &mut Window, cx: &mut Context<Self>) {
        let state = self.tabs[self.active].editor.read(cx);
        let range = state.selected_range();
        if range.is_empty()
            || range.len() > MAX_FRAME
            || !state.is_copyable()
            || state.selections().len() != 1
            || (op == Binary::Cut && !self.can_insert_once(cx))
        {
            self.status =
                "Select one range up to 16 MiB. Cutting requires an editable document.".into();
            cx.notify();
            return;
        }
        let content = state.text().slice(range).to_string();
        let bytes = selected_bytes(content, op);
        match bytes {
            Err(msg) => self.status = msg.into(),
            Ok(data) if native::copy(&data, cx) => {
                if op == Binary::Cut {
                    self.insert_utility_text("", w, cx);
                }
                self.status = format!("Copied {} bytes", data.len());
            }
            Ok(_) => self.status = "Clipboard write failed. Text left unchanged.".into(),
        }
        cx.notify();
    }
}

#[cfg(target_os = "linux")]
use linux::clipboard as native;

#[cfg(not(target_os = "linux"))]
mod native {
    use super::{App, Format, Stamp};
    use std::ffi::{CStr, c_char, c_void};
    unsafe extern "C" {
        fn nrr_copy_binary(bytes: *const u8, count: usize) -> i32;
        fn nrr_paste_source(
            kind: i32,
            context: *mut c_void,
            reply: extern "C" fn(*mut c_void, *const u8, usize),
        );
        fn nrr_insert_date(
            kind: i32,
            context: *mut c_void,
            reply: extern "C" fn(*mut c_void, *const c_char),
        );
    }

    pub(super) fn copy(bytes: &[u8], _: &mut App) -> bool {
        // AppKit copies bytes before returning.
        unsafe { nrr_copy_binary(bytes.as_ptr(), bytes.len()) != 0 }
    }

    pub(super) fn read(format: Format, _: &App) -> Vec<u8> {
        extern "C" fn reply(context: *mut c_void, data: *const u8, len: usize) {
            if !data.is_null() && len <= super::MAX_BYTES {
                // Both the vector and the pasteboard data live through this synchronous callback.
                unsafe {
                    (*context.cast::<Vec<u8>>())
                        .extend_from_slice(std::slice::from_raw_parts(data, len));
                }
            }
        }
        let mut out = Vec::<u8>::new();
        // nrr_paste_source neither retains the pointer nor calls back asynchronously.
        unsafe {
            nrr_paste_source(format as i32, (&mut out as *mut Vec<u8>).cast(), reply);
        }
        out
    }

    pub(super) fn stamp(kind: Stamp, reverse: bool) -> async_channel::Receiver<Option<String>> {
        type Sender = async_channel::Sender<Option<String>>;
        extern "C" fn reply(context: *mut c_void, text: *const c_char) {
            // The sheet returns the boxed sender exactly once, including cancellation.
            let sender = unsafe { Box::from_raw(context.cast::<Sender>()) };
            let value = (!text.is_null()).then(|| {
                unsafe { CStr::from_ptr(text) }
                    .to_string_lossy()
                    .into_owned()
            });
            let _ = sender.try_send(value);
        }
        let (sender, receiver) = async_channel::bounded::<Option<String>>(1);
        // Ownership moves to the reply callback on the main thread.
        unsafe {
            nrr_insert_date(
                if reverse && !matches!(kind, Stamp::Custom) {
                    kind as i32 + 3
                } else {
                    kind as i32
                },
                Box::into_raw(Box::new(sender)).cast(),
                reply,
            );
        }
        receiver
    }
}

#[cfg(test)]
mod tests {
    use super::{Format, Path, Paths, decode_hex, paste_value, path_list, selection_match};

    #[test]
    fn path_commands_preserve_tab_order_spaces_and_equal_basenames() {
        let files = [
            (0, "a", Some(Path::new("/first dir/å.md"))),
            (1, "Untitled 3", None),
            (2, "b", Some(Path::new("/second/å.md"))),
        ];
        let paths = |i, kind| path_list(files.into_iter(), i, kind);
        assert_eq!(paths(0, Paths::Directory), "/first dir");
        assert_eq!(paths(2, Paths::Current), "/second/å.md");
        assert_eq!(paths(1, Paths::Names), "å.md\nUntitled 3\nå.md");
        assert_eq!(paths(1, Paths::All), "/first dir/å.md\n/second/å.md");
        assert_eq!(paths(1, Paths::Name), "Untitled 3");
        assert_eq!(paths(1, Paths::Directory), "");
        assert_eq!(paths(1, Paths::Current), "");
    }

    #[test]
    fn volatile_search_wraps_both_directions_with_literal_case_insensitive_selection() {
        let volatile_match =
            |text: &str, r, back| selection_match(text, r, back, (false, false, true));
        let text = "a.* 🦀 A.*a.*";
        let step = |r, back| volatile_match(text, r, back).unwrap().unwrap();
        assert_eq!(step(0..3, false), 9..12);
        assert_eq!(step(0..3, true), 12..15);
        assert_eq!(step(12..15, false), 0..3);
        assert_eq!(step(12..15, true), 9..12);
        assert_eq!(volatile_match("å\nÅ", 0..2, false).unwrap(), Some(3..5));
        assert_eq!(volatile_match("abc", 0..3, true).unwrap(), None);
        assert!(volatile_match("abc", 1..1, false).is_err());
    }

    #[test]
    fn select_find_skips_current_word_and_respects_direction_case_and_wrap() {
        let text = "çay Çay çaylık çay";
        let rope = super::input::Rope::from(text);
        let range = super::find::seed_range(&rope, 2..2, 2, true, true).unwrap();
        assert_eq!(&text[range.clone()], "çay");
        let last = text.rfind("çay").unwrap();
        let opts = (true, true, true);
        for back in [false, true] {
            assert_eq!(
                selection_match(text, range.clone(), back, opts).unwrap(),
                Some(last..text.len())
            );
        }
        assert_eq!(
            selection_match(text, range.clone(), true, (true, true, false)).unwrap(),
            None
        );
        assert_eq!(
            selection_match(text, range, false, (false, true, true)).unwrap(),
            Some(5..9)
        );
    }
    #[test]
    fn markup_is_inserted_as_source_and_never_rendered() {
        for (f, s) in [
            (Format::Html, "<b>İzmir</b>"),
            (Format::Rtf, r"{\rtf1 test}"),
        ] {
            assert_eq!(
                paste_value(s.as_bytes().to_vec(), f).unwrap(),
                (s.into(), false)
            );
            assert!(paste_value(vec![], f).is_err());
            assert!(paste_value(vec![255], f).is_err());
            assert!(paste_value(vec![0], f).is_err());
        }
    }

    #[test]
    fn special_paste_handles_unicode_and_legacy_source_without_changing_binary() {
        let bytes = b"\xff\xfe<\0b\0>\0".to_vec();
        assert_eq!(
            paste_value(bytes.clone(), Format::Html).unwrap(),
            ("<b>".into(), false)
        );
        assert_eq!(
            paste_value(bytes, Format::Hex).unwrap(),
            ("FFFE3C0062003E00".into(), true)
        );
        assert_eq!(
            paste_value(b"{\\rtf1\\ansi\\ansicpg1254 \xdd}".to_vec(), Format::Rtf).unwrap(),
            (r"{\rtf1\ansi\ansicpg1254 İ}".into(), false)
        );
        assert!(paste_value(vec![0xff, 0xfe], Format::Html).is_err());
    }

    #[test]
    fn binary_round_trip_is_exact_even_for_nul_and_invalid_utf8() {
        let bytes = (0..=255).collect::<Vec<u8>>();
        for data in [
            bytes.clone(),
            vec![0, 255, 1],
            b"a\r\nb".to_vec(),
            super::PREFIX.as_bytes().to_vec(),
            "🦀".as_bytes().to_vec(),
        ] {
            let (pasted, _) = paste_value(data.clone(), Format::Binary).unwrap();
            for op in [super::Binary::Copy, super::Binary::Cut] {
                assert_eq!(super::selected_bytes(pasted.clone(), op).unwrap(), data)
            }
        }
        assert!(super::selected_bytes(format!("{}!", super::PREFIX), super::Binary::Cut).is_err());
        let (hex, is_hex) = paste_value(bytes.clone(), Format::Hex).unwrap();
        assert!(is_hex);
        assert_eq!(decode_hex(&hex).unwrap(), bytes);
        assert_eq!(decode_hex("00 fe\nFf").unwrap(), [0, 254, 255]);
        for bad in ["", " ", "F", "0!", "aa 0", "😅"] {
            assert!(decode_hex(bad).is_err());
        }
        assert_eq!(
            paste_value("☃".as_bytes().to_vec(), Format::Binary).unwrap(),
            ("☃".into(), false)
        );
    }
}
