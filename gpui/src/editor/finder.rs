//! Queue Launch Services deliveries across startup, session restore and multi-file opens.
use super::*;
use async_channel::Receiver;
use rspad::cli::Item;
#[cfg(not(target_os = "linux"))]
use url::Url;

#[cfg(target_os = "macos")]
unsafe extern "C" {
    #[cfg(not(feature = "diagnostics"))]
    fn nrr_startup_check();
    fn nrr_manage_finder();
    fn nrr_finder_enabled() -> std::ffi::c_int;
    fn nrr_manage_associations(data: *const u8, size: usize);
    fn nrr_take_selection(
        request: *const std::ffi::c_char,
        context: *mut std::ffi::c_void,
        receive: extern "C" fn(*mut std::ffi::c_void, *const std::ffi::c_char),
    );
}

#[cfg(all(target_os = "macos", not(feature = "diagnostics")))]
pub(crate) fn startup_check() {
    // SAFETY: GPUI runs the first frame callback on the AppKit main thread.
    unsafe { nrr_startup_check() }
}

#[cfg(target_os = "macos")]
pub(super) fn extension_enabled() -> bool {
    // SAFETY: the Finder Sync status query runs on the AppKit main thread.
    unsafe { nrr_finder_enabled() != 0 }
}

#[cfg(target_os = "macos")]
pub(super) fn manage_extension() {
    // SAFETY: settings actions run on the AppKit main thread.
    unsafe { nrr_manage_finder() }
}

// Packaging and Preferences share the same registry. The user's language
// definitions override built-in labels exactly as they do during detection.
pub(crate) fn associations(definitions: &[UserLanguage]) -> std::collections::BTreeMap<&str, &str> {
    let mut entries = std::collections::BTreeMap::new();
    for mode in languages::MODES {
        for &ext in mode.extensions {
            entries.entry(ext).or_insert(mode.label);
        }
    }
    for definition in definitions {
        for ext in definition.extensions.split_whitespace() {
            entries.insert(ext, definition.name.as_str());
        }
    }
    entries
}

#[cfg(target_os = "macos")]
pub(super) fn manage_associations(definitions: &[UserLanguage]) {
    let data = serde_json::to_vec(&associations(definitions)).expect("string map");
    // SAFETY: the AppKit sheet decodes the JSON synchronously on the main
    // thread and retains only its own dictionary.
    unsafe { nrr_manage_associations(data.as_ptr(), data.len()) }
}

#[cfg(not(target_os = "linux"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Template {
    Text,
    Rich,
    Blank,
}

#[cfg(not(target_os = "linux"))]
impl Template {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Text => "Untitled.txt",
            Self::Rich => "Untitled.rtf",
            Self::Blank => "Untitled",
        }
    }

    pub(super) fn create(self, mut path: PathBuf) -> std::io::Result<PathBuf> {
        use std::io::Write;
        if self == Self::Rich
            && !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("rtf"))
        {
            path.as_mut_os_string().push(".rtf");
        }
        let mut file = std::fs::File::create_new(&path)?;
        if self == Self::Rich {
            file.write_all(br"{\rtf1\ansi\deff0{\fonttbl{\f0 Helvetica;}}\f0\fs24 }")?;
        }
        Ok(path)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Request {
    #[cfg(not(target_os = "linux"))]
    Cli(String),
    #[cfg(not(target_os = "linux"))]
    Open(Vec<PathBuf>),
    #[cfg(not(target_os = "linux"))]
    New(Template, PathBuf),
    // What this process was started for, and what later ones were.
    #[cfg(target_os = "linux")]
    Start(rspad::linux::instance::Message),
    #[cfg(target_os = "linux")]
    Delivery(rspad::linux::instance::Delivery),
}

#[cfg(not(target_os = "linux"))]
fn parse(raw: &str) -> Option<Request> {
    if let Some(id) = raw.strip_prefix("nrr-open://cli/") {
        return rspad::cli::valid_id(id).then(|| Request::Cli(id.to_owned()));
    }
    let url = Url::parse(raw).ok()?;
    if url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return None;
    }
    let request = match url.scheme() {
        "file" if url.host().is_none() => Request::Open(vec![url.to_file_path().ok()?]),
        "nrr-new" => {
            let template = match url.host_str()? {
                "text" => Template::Text,
                "rich" => Template::Rich,
                "blank" => Template::Blank,
                _ => return None,
            };
            let folder = Url::parse(&format!("file://{}", url.path()))
                .ok()?
                .to_file_path()
                .ok()?;
            Request::New(template, folder)
        }
        _ => return None,
    };
    let path = match &request {
        Request::Open(files) => files.first()?,
        Request::New(_, path) => path,
        Request::Cli(_) => return None,
    };
    (path.is_absolute() && !path.as_os_str().as_encoded_bytes().contains(&0)).then_some(request)
}

// Batch only within one Launch Services delivery. Never combine independent
// gestures, new-file prompts or CLI invocations.
#[cfg(not(target_os = "linux"))]
fn deliveries(requests: impl IntoIterator<Item = Request>) -> Vec<Request> {
    let mut groups = Vec::new();
    for request in requests {
        match request {
            Request::Open(files) if files.is_empty() => continue,
            Request::Open(files) => match groups.last_mut() {
                Some(Request::Open(group)) => group.extend(files),
                _ => groups.push(Request::Open(files)),
            },
            other => groups.push(other),
        }
    }
    groups
}

// Resolve the one-use request on the AppKit thread before waiting for session
// restore. Standalone nrr-open links never supply a path to the editor.
#[cfg(target_os = "macos")]
fn selection(raw: &str) -> Vec<PathBuf> {
    use std::ffi::{CStr, CString, OsStr, c_char, c_void};
    use std::os::unix::ffi::OsStrExt;

    extern "C" fn receive(context: *mut c_void, path: *const c_char) {
        // SAFETY: nrr_take_selection calls us synchronously with a borrowed,
        // NUL-terminated UTF-8 path and our original vector.
        let (requests, bytes) = unsafe {
            (
                &mut *context.cast::<Vec<PathBuf>>(),
                CStr::from_ptr(path).to_bytes(),
            )
        };
        let path = PathBuf::from(OsStr::from_bytes(bytes));
        if path.is_absolute() {
            requests.push(path);
        }
    }

    let mut requests = Vec::<PathBuf>::new();
    if let Ok(request) = CString::new(raw) {
        // SAFETY: neither pointer escapes the synchronous call.
        unsafe {
            nrr_take_selection(
                request.as_ptr(),
                std::ptr::from_mut(&mut requests).cast(),
                receive,
            );
        }
    }
    requests
}

#[cfg(target_os = "linux")]
pub(crate) fn listen(start: linux::Start) -> Receiver<Request> {
    let (sender, receiver) = async_channel::unbounded();
    linux::listen(start, sender);
    receiver
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn listen(app: &Application) -> Receiver<Request> {
    let (sender, receiver) = async_channel::unbounded();
    let files: Vec<_> = std::env::args_os()
        .skip(1)
        .filter(|s| !s.to_string_lossy().starts_with('-'))
        .map(PathBuf::from)
        .collect();
    if !files.is_empty() {
        let _ = sender.try_send(Request::Open(files));
    }
    app.on_open_urls(move |urls| {
        let incoming = urls.into_iter().filter_map(|raw| {
            #[cfg(target_os = "macos")]
            if raw.starts_with("nrr-open://selection/") {
                return Some(Request::Open(selection(&raw)));
            }
            parse(&raw)
        });
        for request in deliveries(incoming) {
            let _ = sender.try_send(request);
        }
    });
    receiver
}

impl Pad {
    pub(crate) fn receive_files(requests: Receiver<Item>, w: &Window, cx: &mut Context<Self>) {
        cx.spawn_in(w, async move |view, cx| {
            while let Ok(item) = requests.recv().await {
                // Opening before restore could duplicate a recovered draft. Starting
                // the next read too early would invalidate the previous open_request.
                let mut pending = Some(item);
                loop {
                    match view.update_in(cx, |pad, w, cx| {
                        if pad.loading() || pad.replacing(cx) {
                            return None;
                        }
                        w.activate_window();
                        Some(pad.receive_item(pending.take().unwrap(), w, cx))
                    }) {
                        Ok(Some(task)) => {
                            task.await;
                            break;
                        }
                        Ok(None) => {
                            cx.background_executor()
                                .timer(std::time::Duration::from_millis(25))
                                .await
                        }
                        Err(_) => return,
                    }
                }
            }
        })
        .detach();
    }
}

impl Pad {
    pub(super) fn install_cli(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let prompt=w.prompt(PromptLevel::Info,"Install the nrr command?",
            Some("Create a link in ~/.local/bin to this copy of NotepadRR. Your shell settings and existing commands will stay unchanged."),
            &["Cancel","Install"],cx);
        cx.spawn_in(w, async move |view, cx| {
            if let Ok(1) = prompt.await {
                let result = cx.background_spawn(async { rspad::cli::install() }).await;
                let _ = view.update_in(cx, |_, w, cx| {
                    let (level, title, message) = match result {
                        Ok(path) => (
                            PromptLevel::Info,
                            "nrr installed",
                            format!(
                                "{}\nInclude ~/.local/bin in your PATH, then run nrr --help.",
                                path.display()
                            ),
                        ),
                        Err(e) => (PromptLevel::Warning, "Could not install nrr", e.to_string()),
                    };
                    let _dialog = w.prompt(level, title, Some(&message), &["OK"], cx);
                });
            }
        })
        .detach();
    }

    fn receive_item(&mut self, item: Item, w: &mut Window, cx: &mut Context<Self>) -> Task<()> {
        match item {
            Item::Text(text) => {
                self.insert(None, text, w, cx);
                let tab = &mut self.tabs[self.active];
                tab.savepoint.unsaved(&mut tab.revision);
                self.schedule(cx);
                cx.notify();
            }
            Item::Folder(path) => self.open_workspace_folder(path, cx),
            Item::Session(path) => return self.load_session(path, w, cx),
            Item::File(path, pos) => {
                if let Some(i) = self
                    .tabs
                    .iter()
                    .position(|t| t.file.as_ref().is_some_and(|s| s.path() == path))
                {
                    self.remember_directory(&path, cx);
                    self.select(i, w, cx);
                    if let Some(pos) = pos {
                        self.terminal_goto(pos, w, cx);
                    }
                } else {
                    let mode = pos.map_or_else(|| OpenMode::Text(String::new()), OpenMode::GoTo);
                    return self.load_task(path, mode, None, w, cx);
                }
            }
            Item::Log(path) => {
                if let Some(i) = self
                    .tabs
                    .iter()
                    .position(|t| t.file.as_ref().is_some_and(|s| s.path() == path))
                {
                    self.remember_directory(&path, cx);
                    self.select(i, w, cx);
                    if self.tabs[i].monitor.is_none() {
                        self.toggle_monitor(w, cx);
                    }
                } else {
                    return self.load_task(path, OpenMode::Log, None, w, cx);
                }
            }
        }
        Task::ready(())
    }

    pub(super) fn terminal_goto(
        &mut self,
        (line, column): (u32, u32),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use input::RopeExt;
        self.pause_monitor(cx);
        let tab = &self.tabs[self.active];
        let editor = tab.editor.clone();
        if let Some(file) = tab.file.clone().filter(|s| s.page().is_some()) {
            let job = cx.background_spawn(async move { file.position_hit(line, column) });
            cx.spawn_in(w, async move |view, cx| {
                let result = job.await;
                let _ = view.update_in(cx, |pad, w, cx| {
                    if pad.tabs.get(pad.active).is_none_or(|t| t.editor != editor) {
                        return;
                    }
                    match result {
                        Ok(hit) => pad.load_page(None, Some(hit), w, cx),
                        Err(e) => {
                            pad.status = e;
                            cx.notify();
                        }
                    }
                });
            })
            .detach();
        } else if line as usize > editor.read(cx).text().lines_len() {
            self.status = "Line outside the file".into();
            cx.notify();
        } else {
            editor.update(cx, |state, cx| {
                let pos = input::Position::new(line - 1, column - 1);
                let text = state.text();
                let mut offset = text
                    .position_to_offset(&pos)
                    .min(text.line_end_offset(pos.line as usize));
                if offset > 0
                    && text.char_at(offset - 1) == Some('\r')
                    && text.char_at(offset) == Some('\n')
                {
                    offset -= 1;
                }
                state.set_selected_range(offset..offset, cx);
                state.focus(w, cx);
            });
            self.schedule(cx);
        }
    }
}

#[cfg(test)]
mod tests {
    #[cfg(not(target_os = "linux"))]
    use super::{PathBuf, Request, Template, parse};
    #[test]
    fn file_associations_follow_language_detection() {
        let entries = super::associations(&[]);
        for mode in super::languages::MODES {
            for &ext in mode.extensions {
                assert!(entries.contains_key(ext));
            }
        }
        assert_eq!(entries["txt"], "Plain Text");
        assert_eq!(entries["conf"], "INI");
        assert_eq!(entries["c++"], "C++");
        assert_eq!(entries["json"], "JSON");
        assert!(!entries.contains_key(""));
        let custom = [super::UserLanguage {
            name: "Custom".into(),
            extensions: "rs custom-ext".into(),
            ..Default::default()
        }];
        let updated = super::associations(&custom);
        assert_eq!(updated.len(), entries.len() + 1);
        assert_eq!(updated["rs"], "Custom");
        assert_eq!(updated["custom-ext"], "Custom");
    }

    #[cfg(not(target_os = "linux"))]
    #[test]
    fn cli_urls_only_accept_request_ids() {
        let id = "request-0123456789ABCDEFGHIJKLMN";
        assert_eq!(
            parse(&format!("nrr-open://cli/{id}")),
            Some(Request::Cli(id.into()))
        );
        for bad in [
            "../path",
            "/tmp/notes",
            "request-0123456789ABCDEFGHIJKLMN?file=bad",
        ] {
            assert!(parse(&format!("nrr-open://cli/{bad}")).is_none());
        }
    }
    #[cfg(not(target_os = "linux"))]
    #[test]
    fn local_paths_decode_once() {
        assert_eq!(
            parse("file:///tmp/%C4%B0zmir%20%23%2520%2B.txt"),
            Some(Request::Open(vec![PathBuf::from("/tmp/İzmir #%20+.txt")]))
        );
        assert_eq!(
            parse("nrr-new://text/Users/a%20b/%23notes"),
            Some(Request::New(
                Template::Text,
                PathBuf::from("/Users/a b/#notes")
            ))
        );
        for url in [
            "https://example.com/",
            "file://server/path",
            "nrr-new://run/tmp",
            "nrr-open://selection/tmp/sample.csv",
            "nrr-open://file/Users/sample.txt",
            "nrr-new://rich/tmp?x=y",
            "file:///tmp/%00",
            "nrr-new://blank/tmp#x",
        ] {
            assert_eq!(parse(url), None);
        }
    }
    #[cfg(not(target_os = "linux"))]
    #[test]
    fn finder_batches_keep_order_and_respect_command_boundaries() {
        let open = |paths: &[&str]| Request::Open(paths.iter().map(PathBuf::from).collect());
        let new = || Request::New(Template::Text, "/tmp".into());
        let cli = || Request::Cli("separate".into());
        assert_eq!(
            super::deliveries([
                open(&["a"]),
                open(&["b", "c"]),
                new(),
                open(&["d"]),
                cli(),
                open(&["e"])
            ]),
            [
                open(&["a", "b", "c"]),
                new(),
                open(&["d"]),
                cli(),
                open(&["e"])
            ]
        );
        assert!(super::deliveries([open(&[])]).is_empty());
    }
    #[cfg(not(target_os = "linux"))]
    #[test]
    fn new_files_never_replace_existing_content() {
        let dir = std::env::temp_dir().join(format!("nrr-templates-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        for kind in [Template::Text, Template::Blank, Template::Rich] {
            let path = kind.create(dir.join(kind.name())).unwrap();
            let bytes = std::fs::read(&path).unwrap();
            if kind == Template::Rich {
                assert!(bytes.starts_with(br"{\rtf1"));
            } else {
                assert!(bytes.is_empty());
            }
            std::fs::write(&path, "keep").unwrap();
            assert!(kind.create(path.clone()).is_err());
            assert_eq!(std::fs::read(&path).unwrap(), b"keep");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
