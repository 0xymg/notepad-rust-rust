use super::*;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SaveMode {
    Save,
    As,
    Copy,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Output {
    Pdf,
    PdfSelection,
    Print,
    PrintSelection,
    Immediate,
}

#[derive(Action, Clone, Copy, Debug, PartialEq)]
#[action(namespace=rspad,no_json)]
pub(super) enum Location {
    Finder,
    Folder,
    Workspace,
    Backups,
}

pub(super) enum SaveResult {
    Document(Source),
    Copy(PathBuf),
}

impl SaveMode {
    pub(super) fn write(
        self,
        mut target: Source,
        text: &input::Rope,
        classic_mac: bool,
        encoding: &str,
    ) -> Result<SaveResult, String> {
        if classic_mac {
            let text = endings::for_disk(text.to_string(), true);
            target.save_as_encoding(&text, encoding)?;
        } else {
            target.save_pieces(text.chunks(), encoding)?;
        }
        Ok(if self == Self::Copy {
            SaveResult::Copy(target.path().to_owned())
        } else {
            SaveResult::Document(target)
        })
    }

    pub(super) fn suggestion(self, title: &str) -> String {
        if self != Self::Copy {
            return title.to_owned();
        }
        let path = Path::new(title);
        let stem = path.file_stem().and_then(|v| v.to_str()).unwrap_or(title);
        match path.extension().and_then(|v| v.to_str()) {
            Some(ext) => format!("{stem} copy.{ext}"),
            None => format!("{title} copy"),
        }
    }
}

impl Tab {
    fn can_change_lock(&self) -> bool {
        !self.saving
            && !self.reading
            && self.monitor.is_none()
            && self.file.as_ref().and_then(Source::page).is_none()
    }

    fn set_lock(&mut self, locked: bool, cx: &mut App) {
        self.read_only = locked;
        self.editor
            .update(cx, |state, cx| state.set_readonly(locked, cx));
    }

    pub(super) fn output_folder(&self) -> PathBuf {
        self.file
            .as_ref()
            .and_then(|s| s.path().parent())
            .map(Path::to_owned)
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .unwrap_or_default()
    }
}

#[repr(C)]
#[derive(Debug, PartialEq, Eq)]
pub(super) struct PrintRun {
    pub(super) start: u32,
    pub(super) length: u32,
    pub(super) rgb: u32,
}

#[cfg(any(feature = "syntax", test))]
fn print_runs(
    text: &input::Rope,
    selection: Option<&[std::ops::Range<usize>]>,
    mut styles: impl FnMut(std::ops::Range<usize>) -> Vec<(std::ops::Range<usize>, HighlightStyle)>,
) -> Vec<PrintRun> {
    use input::RopeExt;
    let mut out = vec![];
    let mut pos = 0;
    let mut newline = false;
    let all = 0..text.len();
    for range in selection.unwrap_or(std::slice::from_ref(&all)) {
        if range.is_empty() {
            continue;
        }
        if newline {
            pos += 1
        }
        let base = text.offset_to_offset_utf16(range.start);
        for (r, style) in styles(range.clone()) {
            let Some(color) = style.color else { continue };
            let start = r.start.max(range.start);
            let end = r.end.min(range.end);
            if start >= end || !text.is_char_boundary(start) || !text.is_char_boundary(end) {
                continue;
            }
            let a = text.offset_to_offset_utf16(start);
            let b = text.offset_to_offset_utf16(end);
            out.push(PrintRun {
                start: (pos + a - base) as u32,
                length: (b - a) as u32,
                rgb: u32::from(color.to_rgb()) >> 8,
            });
        }
        pos += text.offset_to_offset_utf16(range.end) - base;
        newline = !matches!(text.byte(range.end - 1), b'\r' | b'\n');
    }
    out
}

#[cfg(target_os = "linux")]
use linux::print as native;

#[cfg(target_os = "macos")]
mod native {
    use std::ffi::{CStr, CString, c_char, c_void};
    unsafe extern "C" {
        fn nrr_rename_dialog(
            title: *const c_char,
            context: *mut c_void,
            reply: extern "C" fn(*mut c_void, *const c_char),
        );
        fn nrr_make_pdf(
            bytes: *const u8,
            len: usize,
            path: *const c_char,
            settings: *const u8,
            face: u8,
            templates: *const *const c_char,
            runs: *const super::PrintRun,
            run_count: usize,
            context: *mut c_void,
            reply: extern "C" fn(*mut c_void, *const u8, usize),
        );
        fn nrr_print_pdf(
            bytes: *const u8,
            len: usize,
            title: *const c_char,
            direct: i32,
        ) -> std::ffi::c_int;
    }

    pub fn rename_dialog(title: &str) -> async_channel::Receiver<Option<String>> {
        type Sender = async_channel::Sender<Option<String>>;
        extern "C" fn reply(context: *mut c_void, name: *const c_char) {
            // SAFETY: AppKit calls this once, even on cancel, with a borrowed UTF-8 name.
            let sender = unsafe { Box::from_raw(context.cast::<Sender>()) };
            let name = (!name.is_null()).then(|| {
                // SAFETY: the name remains valid until the callback returns.
                unsafe { CStr::from_ptr(name) }
                    .to_string_lossy()
                    .into_owned()
            });
            let _ = sender.try_send(name);
        }
        let (sender, receiver) = async_channel::bounded::<Option<String>>(1);
        let title = CString::new(title).expect("filename without NUL");
        // SAFETY: called on the main thread. The dialog copies the title and owns the sender.
        unsafe {
            nrr_rename_dialog(
                title.as_ptr(),
                Box::into_raw(Box::new(sender)).cast(),
                reply,
            )
        };
        receiver
    }

    pub fn pdf(
        text: &str,
        path: &str,
        settings: rspad::recovery::preferences::PrintSettings,
        palette: (u32, u32),
        templates: &[String; 6],
        runs: &[super::PrintRun],
    ) -> Result<Vec<u8>, String> {
        let path = CString::new(path).map_err(|_| "Invalid document path")?;
        let options = settings.render_options(palette.0, palette.1);
        let labels = templates
            .iter()
            .map(|s| CString::new(s.as_str()))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| "Invalid print label")?;
        let labels_ptr: Vec<_> = labels.iter().map(|s| s.as_ptr()).collect();
        extern "C" fn reply(context: *mut c_void, bytes: *const u8, count: usize) {
            if !bytes.is_null() && count > 0 {
                // SAFETY: synchronous callback with the original vector and live NSData.
                unsafe {
                    (*context.cast::<Vec<u8>>())
                        .extend_from_slice(std::slice::from_raw_parts(bytes, count))
                }
            }
        }
        let mut data = Vec::<u8>::new();
        // SAFETY: the renderer retains neither reference beyond this call.
        unsafe {
            nrr_make_pdf(
                text.as_ptr(),
                text.len(),
                path.as_ptr(),
                options.as_ptr(),
                settings.font,
                labels_ptr.as_ptr(),
                runs.as_ptr(),
                runs.len(),
                std::ptr::from_mut(&mut data).cast(),
                reply,
            )
        };
        if data.is_empty() {
            Err("Could not lay out the document".into())
        } else {
            Ok(data)
        }
    }

    pub fn print(data: &[u8], title: &str, direct: bool) -> bool {
        let title = CString::new(title).expect("filename without NUL");
        // SAFETY: AppKit copies the PDF bytes and title before returning.
        unsafe { nrr_print_pdf(data.as_ptr(), data.len(), title.as_ptr(), i32::from(direct)) != 0 }
    }
}

impl Pad {
    pub(super) fn rename_file(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let peer_busy = self.peer_busy(cx);
        let tab = &mut self.tabs[self.active];
        if tab.read_only {
            self.status = "Unlock this tab before renaming".into();
            cx.notify();
            return;
        }
        if tab.monitor.is_some() {
            self.status = "Stop monitoring before renaming".into();
            cx.notify();
            return;
        }
        let Some(mut file) = tab.file.clone() else {
            return self.save(SaveMode::As, w, cx);
        };
        if tab.saving
            || tab.reading
            || peer_busy
            || self.writing_files
            || self.projects.slots.iter().any(|s| s.busy)
        {
            self.status = "Wait for file operations to finish".into();
            cx.notify();
            return;
        }
        let original = file.path().to_owned();
        #[cfg(not(target_os = "linux"))]
        let dialog = native::rename_dialog(&tab.title);
        #[cfg(target_os = "linux")]
        let dialog = linux::rename(&tab.title, self.settings.prefs.turkish, w, cx);
        let editor = tab.editor.clone();
        tab.saving = true;
        self.writing_files = true;
        self.open_request += 1;
        cx.notify();
        cx.spawn_in(w, async move |view, cx| {
            let result = if let Ok(Some(name)) = dialog.recv().await {
                let target = original.with_file_name(&name);
                let in_use = view
                    .read_with(cx, |p, cx| {
                        let uses_path = |pad: &Pad| {
                            pad.tabs.iter().any(|t| {
                                t.editor != editor
                                    && t.file.as_ref().is_some_and(|s| s.path() == target)
                            })
                        };
                        uses_path(p) || p.peers(cx).iter().any(|peer| uses_path(peer.read(cx)))
                    })
                    .unwrap_or(true);
                if in_use {
                    Some(Err("Another tab already uses this path.".into()))
                } else {
                    Some(
                        cx.background_spawn(async move {
                            file.rename(&name)?;
                            Ok::<_, String>(file)
                        })
                        .await,
                    )
                }
            } else {
                None
            };
            let _ = view.update_in(cx, |p, w, cx| {
                p.writing_files = false;
                let Some(i) = p.tabs.iter().position(|t| t.editor == editor) else {
                    return;
                };
                let tab = &mut p.tabs[i];
                tab.saving = false;
                match result {
                    Some(Ok(file)) if file.path() != original => {
                        let recent = Recent::from(&file);
                        tab.title = file
                            .path()
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned();
                        tab.file = Some(file.clone());
                        tab.external = None;
                        tab.refresh_language(&p.definitions, p.settings.prefs, false, cx);
                        p.frame.dirty = true;
                        p.workspace.recent.retain(|r| r.path != original);
                        p.workspace.closed.retain(|r| r.path != original);
                        p.remember(recent, cx);
                        p.relink_renamed_file(&original, &file, cx);
                        for peer in p.peers(cx) {
                            let (old, new) = (original.clone(), file.clone());
                            cx.defer(move |cx| {
                                peer.update(cx, |peer, cx| {
                                    for entry in peer
                                        .workspace
                                        .recent
                                        .iter_mut()
                                        .chain(&mut peer.workspace.closed)
                                    {
                                        if entry.path == old {
                                            *entry = Recent::from(&new);
                                        }
                                    }
                                    peer.relink_renamed_file(&old, &new, cx);
                                    cx.notify();
                                })
                            });
                        }
                        if p.active == i {
                            p.select(i, w, cx);
                        }
                        p.status = format!("Renamed to {}", p.tabs[i].title);
                        p.write_later(true, cx);
                    }
                    Some(Err(e)) => {
                        let _reply =
                            w.prompt(PromptLevel::Warning, "Rename failed", Some(&e), &["OK"], cx);
                    }
                    _ => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn output_document(
        &mut self,
        output: Output,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tab = &mut self.tabs[self.active];
        if tab.saving || tab.reading || self.writing_files {
            return;
        }
        if tab.file.as_ref().and_then(Source::page).is_some() {
            self.status = "Printing and PDF export require an editable document".into();
            cx.notify();
            return;
        }
        let editor = tab.editor.clone();
        let state = editor.read(cx);
        let snapshot = state.text().clone();
        let selections = if matches!(output, Output::PdfSelection | Output::PrintSelection) {
            let mut selected: Vec<_> = state
                .selections()
                .into_iter()
                .map(|(r, _)| r)
                .filter(|r| !r.is_empty())
                .collect();
            if selected.is_empty() {
                self.status = "Select text to print or export".into();
                cx.notify();
                return;
            }
            selected.sort_by_key(|r| r.start);
            Some(selected)
        } else {
            None
        };
        let title = tab.title.clone();
        let document_path = tab
            .file
            .as_ref()
            .map(|file| file.path().display().to_string())
            .unwrap_or_else(|| title.clone());
        let printing = self.settings.prefs.printing;
        let theme = gpui_kit::component::Theme::global(cx);
        let palette = (
            u32::from(theme.foreground.to_rgb()) >> 8,
            u32::from(theme.background.to_rgb()) >> 8,
        );
        let templates = self.settings.extra.print_templates.clone();
        #[allow(unused_mut)]
        let mut runs = Vec::new();
        #[cfg(feature = "syntax")]
        if printing.color != rspad::recovery::preferences::PrintColor::BlackOnWhite {
            use rspad::recovery::preferences::PrintColor;
            let theme = if printing.color == PrintColor::NoBackground {
                gpui_kit::component::highlighter::HighlightTheme::default_light()
            } else {
                theme.highlight_theme.clone()
            };
            runs = print_runs(&snapshot, selections.as_deref(), |r| {
                state.nrr_runs(r, theme.as_ref())
            });
            for run in &mut runs {
                run.rgb = printing.color.foreground(run.rgb);
            }
        }
        let dialog = matches!(output, Output::Pdf | Output::PdfSelection).then(|| {
            let name = Path::new(&title).with_extension("pdf");
            cx.prompt_for_new_path(&tab.output_folder(), name.to_str())
        });
        tab.saving = true;
        self.status = "Preparing document…".into();
        cx.notify();
        cx.spawn_in(w, async move |view, cx| {
            let target = match dialog {
                None => Ok(None),
                Some(dialog) => match dialog.await {
                    Ok(Ok(Some(mut path))) => {
                        if !path
                            .extension()
                            .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
                        {
                            path.as_mut_os_string().push(".pdf");
                        }
                        Ok(Some(path))
                    }
                    Ok(Ok(None)) => Err(None),
                    _ => Err(Some("Save dialog unavailable".to_string())),
                },
            };
            let result = match target {
                Ok(path) => {
                    cx.background_spawn(async move {
                        let text = output_text(&snapshot, selections);
                        let bytes = native::pdf(
                            &text,
                            &document_path,
                            printing,
                            palette,
                            &templates,
                            &runs,
                        )
                        .map_err(Some)?;
                        if let Some(path) = path {
                            rspad::document::write_new_export(&path, &bytes).map_err(Some)?;
                            Ok(None)
                        } else {
                            Ok(Some(bytes))
                        }
                    })
                    .await
                }
                Err(error) => Err(error),
            };
            let _ = view.update_in(cx, |p, w, cx| {
                if let Some(tab) = p.tabs.iter_mut().find(|t| t.editor == editor) {
                    tab.saving = false;
                }
                p.status.clear();
                let error = match result {
                    Ok(Some(_))
                        if !w.is_window_active()
                            || p.tabs.get(p.active).is_none_or(|tab| tab.editor != editor) =>
                    {
                        Some("Printing cancelled because the active document changed.".into())
                    }
                    #[cfg(target_os = "linux")]
                    Ok(Some(data)) => {
                        native::print(data, title.clone(), output == Output::Immediate, w, cx);
                        None
                    }
                    #[cfg(not(target_os = "linux"))]
                    Ok(Some(data))
                        if !native::print(&data, &title, output == Output::Immediate) =>
                    {
                        Some(
                            if output == Output::Immediate {
                                "Could not start printing. Check the default printer."
                            } else {
                                "Could not open the print panel."
                            }
                            .into(),
                        )
                    }
                    Ok(None) => {
                        p.status = "PDF exported".into();
                        None
                    }
                    Err(error) => error,
                    #[cfg(not(target_os = "linux"))]
                    Ok(Some(_)) => None,
                };
                if let Some(error) = error {
                    let _reply = w.prompt(
                        PromptLevel::Warning,
                        "Document output failed",
                        Some(&error),
                        &["OK"],
                        cx,
                    );
                }
                cx.notify();
            });
        })
        .detach();
    }
}

fn output_text(text: &input::Rope, selection: Option<Vec<std::ops::Range<usize>>>) -> String {
    use std::fmt::Write;
    let Some(ranges) = selection else {
        return text.to_string();
    };
    let mut output = String::new();
    for range in ranges {
        if !output.is_empty() && !output.ends_with(['\r', '\n']) {
            output.push('\n');
        }
        write!(output, "{}", text.slice(range)).unwrap();
    }
    output
}

impl Pad {
    pub(super) fn file_location(&mut self, location: Location, cx: &mut Context<Self>) {
        let Some(file) = self.tabs.get(self.active).and_then(|tab| tab.file.as_ref()) else {
            self.status = "Save this document first".into();
            cx.notify();
            return;
        };
        let path = file.path().to_owned();
        match location {
            Location::Finder => cx.reveal_path(&path),
            Location::Folder => {
                if let Some(folder) = path.parent() {
                    cx.open_with_system(folder);
                }
            }
            Location::Workspace => self.show_containing_folder(path, cx),
            Location::Backups => {
                let Some(store) = self.recovery.store.clone() else {
                    self.status = "Backup folder unavailable".into();
                    cx.notify();
                    return;
                };
                let custom = self.settings.extra.backups.clone();
                let task = cx.background_spawn(async move {
                    store.document_backups_in(custom.as_deref(), &path)
                });
                cx.spawn(async move |view, cx| {
                    let result = task.await;
                    let _ = view.update(cx, |p, cx| match result {
                        Ok(folder) => cx.open_with_system(&folder),
                        Err(error) => {
                            p.status = if error.kind() == std::io::ErrorKind::NotFound {
                                "No backups for this file yet".into()
                            } else {
                                format!("Could not open backups · {error}")
                            };
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
        }
    }

    pub(super) fn show_backups(&mut self, cx: &mut Context<Self>) {
        match self
            .recovery
            .store
            .as_ref()
            .map(|s| s.backups_in(self.settings.extra.backups.as_deref()))
        {
            Some(Ok(path)) => cx.open_with_system(&path),
            Some(Err(e)) => self.status = format!("Could not open backups · {e}"),
            None => self.status = "Backup folder unavailable".into(),
        }
        cx.notify();
    }

    pub(super) fn all_read_only(&mut self, locked: bool, cx: &mut Context<Self>) {
        self.stop_recording();
        let (mut changed, mut skipped) = (0, 0);
        for tab in &mut self.tabs {
            if !tab.can_change_lock() {
                skipped += 1;
            } else if tab.read_only != locked {
                tab.set_lock(locked, cx);
                changed += 1;
            }
        }
        if changed != 0 {
            self.schedule(cx);
            self.frame.dirty = true;
        }
        let verb = if locked { "Locked" } else { "Unlocked" };
        self.status = format!("{verb} {changed} · skipped {skipped} busy, monitored or paged tabs");
        cx.notify();
    }

    pub(super) fn toggle_read_only(&mut self, cx: &mut Context<Self>) {
        let t = &self.tabs[self.active];
        if !t.can_change_lock() {
            self.status = "Use an editable tab after file operations finish".into();
        } else {
            self.stop_recording();
            let t = &mut self.tabs[self.active];
            t.set_lock(!t.read_only, cx);
            self.status = if t.read_only {
                "Read only · editing locked"
            } else {
                "Editing enabled"
            }
            .into();
            self.schedule(cx);
            self.frame.dirty = true;
        }
        cx.notify();
    }

    pub(super) fn trash_file(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let tab = &self.tabs[self.active];
        if tab.read_only
            || tab.dirty()
            || tab.monitor.is_some()
            || self.loading()
            || self.busy()
            || self.peer_busy(cx)
            || self.panes.comparing()
        {
            self.status = "Save edits, unlock the tab and finish file operations first".into();
            cx.notify();
            return;
        }
        let Some(file) = tab.file.clone() else {
            self.status = "This tab has no file on disk".into();
            cx.notify();
            return;
        };
        let path = file.path().to_owned();
        let editor = tab.editor.clone();
        let revision = tab.revision;
        let answer = w.prompt(
            PromptLevel::Warning,
            "Move this file to the Trash?",
            Some(&path.display().to_string()),
            &["Cancel", "Move to Trash"],
            cx,
        );
        cx.spawn_in(w, async move |view, cx| {
            if !matches!(answer.await, Ok(1)) {
                return;
            }
            let ready = view.update_in(cx, |p, _, cx| {
                let t = p.tabs.get(p.active);
                if p.busy()
                    || p.peer_busy(cx)
                    || p.loading()
                    || p.panes.comparing()
                    || t.is_none_or(|t| {
                        t.editor != editor
                            || t.revision != revision
                            || t.dirty()
                            || t.read_only
                            || t.monitor.is_some()
                            || t.file
                                .as_ref()
                                .is_none_or(|f| f.path() != path || f.stamp() != file.stamp())
                    })
                {
                    p.status = "Move cancelled because the document changed".into();
                    cx.notify();
                    return false;
                }
                p.stop_recording();
                p.writing_files = true;
                p.open_request += 1;
                p.tabs[p.active].saving = true;
                p.tabs[p.active].read_only = true;
                editor.update(cx, |state, cx| state.set_readonly(true, cx));
                cx.notify();
                true
            });
            if !matches!(ready, Ok(true)) {
                return;
            }
            let result = cx
                .background_spawn(async move { move_to_trash(&file) })
                .await;
            let _ = view.update_in(cx, |p, w, cx| {
                p.writing_files = false;
                let Some(i) = p.tabs.iter().position(|t| t.editor == editor) else {
                    return;
                };
                let tab = &mut p.tabs[i];
                tab.saving = false;
                tab.read_only = false;
                let readonly = tab.file.as_ref().is_some_and(Source::read_only_page);
                editor.update(cx, |state, cx| state.set_readonly(readonly, cx));
                if let Err(message) = result {
                    p.status = message;
                } else {
                    if tab.revision == revision && !tab.dirty() {
                        p.remove(i, w, cx);
                        p.status = "Moved to Trash".into();
                    } else {
                        tab.file = None;
                        tab.savepoint.unsaved(&mut tab.revision);
                        p.status = "Moved to Trash · new edits kept in this tab".into();
                    }
                    p.workspace.recent.retain(|entry| entry.path != path);
                    p.workspace.closed.retain(|entry| entry.path != path);
                    p.write_later(true, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }
}

fn move_to_trash(file: &Source) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt;
    let meta = file.path().symlink_metadata().map_err(|e| e.to_string())?;
    if !meta.is_file()
        || meta.nlink() != 1
        || meta.permissions().readonly()
        || file.changed().map_err(|e| e.to_string())?
    {
        return Err("File changed or protected. Nothing moved.".into());
    }
    #[cfg(target_os = "linux")]
    return rspad::linux::trash::put(file.path(), &meta);
    #[cfg(not(target_os = "linux"))]
    put_in_trash(file.path(), &meta)
}

#[cfg(not(target_os = "linux"))]
fn put_in_trash(path: &Path, meta: &std::fs::Metadata) -> Result<(), String> {
    use std::{
        ffi::{CString, c_char},
        os::unix::{ffi::OsStrExt, fs::MetadataExt},
    };
    unsafe extern "C" {
        fn nrr_trash_file(
            path: *const c_char,
            device: u64,
            inode: u64,
            seconds: i64,
            nanos: i64,
        ) -> i32;
    }
    let path = CString::new(path.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    // SAFETY: path lives for the full coordinated call and is never retained.
    match unsafe {
        nrr_trash_file(
            path.as_ptr(),
            meta.dev(),
            meta.ino(),
            meta.ctime(),
            meta.ctime_nsec(),
        )
    } {
        1 => Ok(()),
        -1 => Err("File changed. Nothing moved.".into()),
        _ => Err("macOS could not move this file to the Trash.".into()),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn print_selection_offsets_follow_utf16_and_joined_lines() {
        let text = crate::editor::input::Rope::from("a🦀bcd\nİz");
        let sel = [1..5, 6..9, 9..11];
        let runs = super::print_runs(&text, Some(&sel), |r| {
            vec![(
                r,
                crate::editor::HighlightStyle {
                    color: Some(gpui_kit::rgb(0xff0000).into()),
                    ..Default::default()
                },
            )]
        });
        assert_eq!(
            runs.iter()
                .map(|r| (r.start, r.length, r.rgb))
                .collect::<Vec<_>>(),
            [(0, 2, 0xff0000), (3, 3, 0xff0000), (6, 1, 0xff0000)]
        );
    }
    use super::{SaveMode, native};
    #[test]
    fn trash_rejects_stale_or_linked_files() {
        let dir = std::env::temp_dir().join(format!("nrr-trash-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let original = dir.join("sample.txt");
        std::fs::write(&original, b"saved").unwrap();
        let (source, _) = super::Source::open(&original).unwrap();
        std::fs::write(&original, b"changed").unwrap();
        assert!(super::move_to_trash(&source).is_err());
        let alias = dir.join("alias.txt");
        std::fs::hard_link(&original, &alias).unwrap();
        let (source, _) = super::Source::open(&original).unwrap();
        assert!(super::move_to_trash(&source).is_err());
        assert_eq!(std::fs::read(&original).unwrap(), b"changed");
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn save_copy_writes_current_text_without_rebinding_the_original() {
        use super::{SaveResult, Source};
        let dir = std::env::temp_dir().join(format!("nrr-copy-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let original = dir.join("original.txt");
        std::fs::write(&original, b"saved").unwrap();
        let (source, _) = Source::open(&original).unwrap();
        let path = dir.join("copy.txt");
        let copy = Source::new_utf8(&path).unwrap();
        let text = crate::editor::input::Rope::from("Çığ\r\n");
        let result = SaveMode::Copy
            .write(copy, &text, false, "UTF-16 LE")
            .unwrap();
        assert!(matches!(result, SaveResult::Copy(p) if p == path));
        let (saved, text) = Source::open(&path).unwrap();
        assert_eq!(saved.encoding(), "UTF-16 LE");
        assert_eq!(text, "Çığ\r\n");
        assert!(!source.changed().unwrap());
        assert_eq!(std::fs::read(&original).unwrap(), b"saved");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn copy_names_preserve_extensions_and_hidden_names() {
        for (name, copy) in [
            ("test.rs", "test copy.rs"),
            ("logs.1.txt", "logs.1 copy.txt"),
            (".env", ".env copy"),
            ("Makefile", "Makefile copy"),
        ] {
            assert_eq!(SaveMode::Copy.suggestion(name), copy);
            assert_eq!(SaveMode::As.suggestion(name), name);
        }
    }

    #[test]
    fn output_does_not_leak_unselected_text() {
        let text = super::input::Rope::from("aİzmir\r\nskip🦀 end");
        let selected = super::output_text(&text, Some(vec![1..9, 13..17, 18..21]));
        assert_eq!(selected, "İzmir\r\n🦀\nend");
        assert_eq!(super::output_text(&text, None), text.to_string());
    }

    #[test]
    fn creates_pdf_from_unsaved_text() {
        let data = native::pdf(
            "İstanbul 🦀\nnew text",
            "test.txt",
            Default::default(),
            (0, 0xffffff),
            &Default::default(),
            &[],
        )
        .unwrap();
        assert!(data.starts_with(b"%PDF-"));
    }
}
