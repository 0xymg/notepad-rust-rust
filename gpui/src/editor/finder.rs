//! Queue Launch Services deliveries across startup, session restore and multi-file opens.
use super::*;
use async_channel::Receiver;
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

pub(super) fn extension_enabled() -> bool {
    #[cfg(target_os = "macos")]
    // SAFETY: the Finder Sync status query runs on the AppKit main thread.
    unsafe {
        nrr_finder_enabled() != 0
    }
    #[cfg(not(target_os = "macos"))]
    false
}

pub(super) fn manage_extension() {
    #[cfg(target_os = "macos")]
    // SAFETY: settings actions run on the AppKit main thread.
    unsafe {
        nrr_manage_finder()
    }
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

pub(super) fn manage_associations(definitions: &[UserLanguage]) {
    #[cfg(target_os = "macos")]
    {
        let data = serde_json::to_vec(&associations(definitions)).expect("string map");
        // SAFETY: the AppKit sheet decodes the JSON synchronously on the main
        // thread and retains only its own dictionary.
        unsafe { nrr_manage_associations(data.as_ptr(), data.len()) }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = definitions;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Template {
    Text,
    Rich,
    Blank,
}

impl Template {
    fn name(self) -> &'static str {
        match self {
            Self::Text => "Untitled.txt",
            Self::Rich => "Untitled.rtf",
            Self::Blank => "Untitled",
        }
    }

    fn create(self, mut path: PathBuf) -> std::io::Result<PathBuf> {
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
    Open(PathBuf),
    New(Template, PathBuf),
}

fn parse(raw: &str) -> Option<Request> {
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
        "file" if url.host().is_none() => Request::Open(url.to_file_path().ok()?),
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
    let (Request::Open(path) | Request::New(_, path)) = &request;
    (path.is_absolute() && !path.as_os_str().as_encoded_bytes().contains(&0)).then_some(request)
}

// Resolve the one-use request on the AppKit thread before waiting for session
// restore. Standalone nrr-open links never supply a path to the editor.
#[cfg(target_os = "macos")]
fn selection(raw: &str) -> Vec<Request> {
    use std::ffi::{CStr, CString, OsStr, c_char, c_void};
    use std::os::unix::ffi::OsStrExt;

    extern "C" fn receive(context: *mut c_void, path: *const c_char) {
        // SAFETY: nrr_take_selection calls us synchronously with a borrowed,
        // NUL-terminated UTF-8 path and our original vector.
        let (requests, bytes) = unsafe {
            (
                &mut *context.cast::<Vec<Request>>(),
                CStr::from_ptr(path).to_bytes(),
            )
        };
        let path = PathBuf::from(OsStr::from_bytes(bytes));
        if path.is_absolute() {
            requests.push(Request::Open(path));
        }
    }

    let mut requests = Vec::<Request>::new();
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

pub(crate) fn listen(app: &Application) -> Receiver<Request> {
    let (sender, receiver) = async_channel::unbounded();
    for arg in std::env::args_os()
        .skip(1)
        .filter(|s| !s.to_string_lossy().starts_with('-'))
    {
        let _ = sender.try_send(Request::Open(PathBuf::from(arg)));
    }
    app.on_open_urls(move |urls| {
        for raw in urls {
            if let Some(request) = parse(&raw) {
                let _ = sender.try_send(request);
            }
            #[cfg(target_os = "macos")]
            if raw.starts_with("nrr-open://selection/") {
                for request in selection(&raw) {
                    let _ = sender.try_send(request);
                }
            }
        }
    });
    receiver
}

impl Pad {
    pub(crate) fn receive_files(requests: Receiver<Request>, w: &Window, cx: &mut Context<Self>) {
        cx.spawn_in(w, async move |view, cx| {
            while let Ok(request) = requests.recv().await {
                let path = match request {
                    Request::Open(path) => path,
                    Request::New(template, directory) => {
                        // A URL is only a suggestion. The user must choose a destination.
                        let Ok(dialog) = view.update_in(cx, |_, _, cx| {
                            cx.prompt_for_new_path(&directory, Some(template.name()))
                        }) else {
                            break;
                        };
                        let Ok(Ok(Some(target))) = dialog.await else {
                            continue;
                        };
                        match cx
                            .background_spawn(async move { template.create(target) })
                            .await
                        {
                            Ok(path) if template == Template::Rich => {
                                let _ = view.update(cx, |_, cx| cx.open_with_system(&path));
                                continue;
                            }
                            Ok(path) => path,
                            Err(error) => {
                                let _ = view.update(cx, |pad, cx| {
                                    pad.status = format!("Could not create file · {error}");
                                    cx.notify();
                                });
                                continue;
                            }
                        }
                    }
                };
                // Opening before restore could duplicate a recovered draft. Starting
                // the next read too early would invalidate the previous open_request.
                loop {
                    match view.update_in(cx, |pad, w, cx| {
                        if pad.loading() || pad.replacing(cx) {
                            return None;
                        }
                        if let Some(index) = pad.tabs.iter().position(|tab| {
                            tab.file.as_ref().is_some_and(|file| file.path() == path)
                        }) {
                            pad.select(index, w, cx);
                            return Some(Task::ready(()));
                        }
                        Some(pad.load_task(
                            path.clone(),
                            OpenMode::Text(String::new()),
                            None,
                            w,
                            cx,
                        ))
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

#[cfg(test)]
mod tests {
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

    #[test]
    fn local_paths_decode_once() {
        assert_eq!(
            parse("file:///tmp/%C4%B0zmir%20%23%2520%2B.txt"),
            Some(Request::Open(PathBuf::from("/tmp/İzmir #%20+.txt")))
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
