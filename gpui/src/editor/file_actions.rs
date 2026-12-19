use super::*;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SaveMode {
    Save,
    As,
    Copy,
}

pub(super) enum SaveResult {
    Document(Source),
    Copy(PathBuf),
}

impl SaveMode {
    pub(super) fn write(
        self,
        mut target: Source,
        text: &str,
        encoding: &str,
    ) -> Result<SaveResult, String> {
        target.save_as_encoding(text, encoding)?;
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
    pub(super) fn output_folder(&self) -> PathBuf {
        self.file
            .as_ref()
            .and_then(|s| s.path().parent())
            .map(Path::to_owned)
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .unwrap_or_default()
    }
}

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
            context: *mut c_void,
            reply: extern "C" fn(*mut c_void, *const u8, usize),
        );
        fn nrr_print_pdf(bytes: *const u8, len: usize, title: *const c_char) -> std::ffi::c_int;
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

    pub fn pdf(text: &str) -> Result<Vec<u8>, String> {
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

    pub fn print(data: &[u8], title: &str) -> bool {
        let title = CString::new(title).expect("filename without NUL");
        // SAFETY: AppKit copies the PDF bytes and title before returning.
        unsafe { nrr_print_pdf(data.as_ptr(), data.len(), title.as_ptr()) != 0 }
    }
}

impl Pad {
    #[cfg(target_os = "macos")]
    pub(super) fn rename_file(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let peer_busy = self.peer_busy(cx);
        let tab = &mut self.tabs[self.active];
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
        let dialog = native::rename_dialog(&tab.title);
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

    #[cfg(target_os = "macos")]
    pub(super) fn output_document(&mut self, export: bool, w: &mut Window, cx: &mut Context<Self>) {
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
        let snapshot = editor.read(cx).text().clone();
        let title = tab.title.clone();
        let dialog = export.then(|| {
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
                        let bytes = native::pdf(&snapshot.to_string()).map_err(Some)?;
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
                    Ok(Some(data)) if !native::print(&data, &title) => {
                        Some("Could not open the print panel.".into())
                    }
                    Ok(None) => {
                        p.status = "PDF exported".into();
                        None
                    }
                    Err(error) => error,
                    _ => None,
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

#[cfg(test)]
mod tests {
    use super::SaveMode;
    #[cfg(target_os = "macos")]
    use super::native;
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
        let result = SaveMode::Copy.write(copy, "Çığ\r\n", "UTF-16 LE").unwrap();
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

    #[cfg(target_os = "macos")]
    #[test]
    fn creates_pdf_from_unsaved_text() {
        let data = native::pdf("İstanbul 🦀\nnew text").unwrap();
        assert!(data.starts_with(b"%PDF-"));
    }
}
