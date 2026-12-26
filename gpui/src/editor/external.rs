//! Explicit editor commands. File names never go through a shell.
use super::*;
use input::Rope;
use rspad::recovery::preferences::desktop::Engine;
#[cfg(not(target_os = "linux"))]
use std::ffi::{CStr, c_char, c_void};
use std::ffi::{CString, OsStr};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use url::Url;

#[derive(Clone, Copy, PartialEq, Debug, Action)]
#[action(namespace=rspad,no_json)]
pub(super) enum Viewer {
    Default,
    #[cfg(not(target_os = "linux"))]
    Safari,
    #[cfg(target_os = "linux")]
    Chromium,
    Chrome,
    Firefox,
    Edge,
    Brave,
}
#[cfg(not(target_os = "linux"))]
impl Viewer {
    fn bundle(self) -> Option<&'static CStr> {
        Some(match self {
            Self::Default => return None,
            Self::Safari => c"com.apple.Safari",
            Self::Chrome => c"com.google.Chrome",
            Self::Firefox => c"org.mozilla.firefox",
            Self::Edge => c"com.microsoft.edgemac",
            Self::Brave => c"com.brave.Browser",
        })
    }
}
pub(super) fn browsers() -> MenuItem {
    MenuItem::submenu(Menu::new("Launch in Browser").items([
        #[cfg(not(target_os = "linux"))]
        MenuItem::action("Safari", Viewer::Safari),
        #[cfg(target_os = "linux")]
        MenuItem::action("Chromium", Viewer::Chromium),
        MenuItem::action("Google Chrome", Viewer::Chrome),
        MenuItem::action("Firefox", Viewer::Firefox),
        MenuItem::action("Microsoft Edge", Viewer::Edge),
        MenuItem::action("Brave", Viewer::Brave),
    ]))
}

#[cfg(not(target_os = "linux"))]
unsafe extern "C" {
    fn nrr_launch_document(
        path: *const c_char,
        browser: *const c_char,
        context: *mut c_void,
        reply: extern "C" fn(*mut c_void, i32),
    );
    fn nrr_choose_document(
        directory: *const c_char,
        context: *mut c_void,
        reply: extern "C" fn(*mut c_void, *const c_char),
    );
}
#[cfg(not(target_os = "linux"))]
pub(super) fn choose(directory: Option<&Path>) -> async_channel::Receiver<Option<PathBuf>> {
    extern "C" fn reply(context: *mut c_void, path: *const c_char) {
        // AppKit replies exactly once. Copy the file system bytes before returning.
        let sender =
            unsafe { Box::from_raw(context.cast::<async_channel::Sender<Option<PathBuf>>>()) };
        let result = (!path.is_null()).then(|| {
            PathBuf::from(OsStr::from_bytes(
                unsafe { CStr::from_ptr(path) }.to_bytes(),
            ))
        });
        let _ = sender.try_send(result);
    }
    let path = directory.and_then(|p| CString::new(p.as_os_str().as_bytes()).ok());
    let (tx, rx) = async_channel::bounded(1);
    unsafe {
        nrr_choose_document(
            path.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()),
            Box::into_raw(Box::new(tx)).cast(),
            reply,
        )
    };
    rx
}
#[cfg(not(target_os = "linux"))]
fn launch(viewer: Viewer, path: CString) -> async_channel::Receiver<i32> {
    extern "C" fn reply(context: *mut c_void, status: i32) {
        // The workspace completion owns this sender, including early exits.
        let sender = unsafe { Box::from_raw(context.cast::<async_channel::Sender<i32>>()) };
        let _ = sender.try_send(status);
    }
    let (tx, rx) = async_channel::bounded::<i32>(1);
    unsafe {
        nrr_launch_document(
            path.as_ptr(),
            viewer.bundle().map_or(std::ptr::null(), CStr::as_ptr),
            Box::into_raw(Box::new(tx)).cast(),
            reply,
        )
    }
    rx
}
fn disk_path(path: Option<&Path>, dirty: bool) -> Result<CString, &'static str> {
    let path = path.ok_or("Save the document first")?;
    if dirty {
        return Err("Save your changes before opening another application");
    }
    CString::new(path.as_os_str().as_bytes()).map_err(|_| "Invalid file name")
}
const TOKEN: &str = "$(CURRENT_WORD)";
pub(super) fn query(engine: &Engine, text: &str) -> Result<String, &'static str> {
    if text.trim().is_empty() || text.len() > 4096 {
        return Err("Select a word or up to 4096 bytes of text");
    }
    let template = match engine {
        Engine::DuckDuckGo => "https://duckduckgo.com/?q=$(CURRENT_WORD)",
        Engine::Google => "https://www.google.com/search?q=$(CURRENT_WORD)",
        Engine::Yahoo => "https://search.yahoo.com/search?p=$(CURRENT_WORD)",
        Engine::StackOverflow => "https://stackoverflow.com/search?q=$(CURRENT_WORD)",
        Engine::Custom(s) => s.as_str(),
    };
    let invalid = "Use an HTTPS search URL with one $(CURRENT_WORD) in the query";
    let url = Url::parse(template).map_err(|_| invalid)?;
    if template.len() > 2048
        || template.matches(TOKEN).count() != 1
        || url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || !url.query().is_some_and(|q| q.contains(TOKEN))
    {
        return Err(invalid);
    }
    let encoded = url::form_urlencoded::byte_serialize(text.as_bytes()).collect::<String>();
    Ok(url.as_str().replace(TOKEN, &encoded))
}
fn word(s: &str, at: usize, extra: &str) -> std::ops::Range<usize> {
    let part = |c: char| c.is_alphanumeric() || c == '_' || extra.contains(c);
    let start = s[..at]
        .rfind(|c| !part(c))
        .map_or(0, |i| i + s[i..].chars().next().unwrap().len_utf8());
    let end = at + s[at..].find(|c| !part(c)).unwrap_or(s.len() - at);
    start..end
}
fn inside(
    s: &str,
    at: usize,
    [left, right]: [char; 2],
    multi: bool,
) -> Option<std::ops::Range<usize>> {
    let mut depth = 0;
    let mut start = None;
    for (i, c) in s[..at].char_indices().rev() {
        if !multi && matches!(c, '\n' | '\r') {
            return None;
        }
        if c == left {
            if depth == 0 {
                start = Some(i + c.len_utf8());
                break;
            }
            depth -= 1;
        } else if c == right {
            depth += 1;
        }
    }
    let start = start?;
    for (i, c) in s[at..].char_indices() {
        if !multi && matches!(c, '\n' | '\r') {
            return None;
        }
        if c == right {
            if depth == 0 {
                return Some(start..at + i);
            }
            depth -= 1;
        } else if c == left {
            depth += 1
        }
    }
    None
}
fn link(s: &str, at: usize) -> Option<Url> {
    let delim = |c: char| c.is_whitespace() || "<>\"'".contains(c);
    let start = s[..at]
        .rfind(delim)
        .map_or(0, |i| i + s[i..].chars().next().unwrap().len_utf8());
    let end = at + s[at..].find(delim).unwrap_or(s.len() - at);
    // Remove surrounding prose without breaking balanced URL paths or IPv6 hosts.
    let mut raw = s[start..end].trim_start_matches(['(', '[', '.', ',', ';']);
    let mut parens = raw
        .matches(')')
        .count()
        .saturating_sub(raw.matches('(').count());
    let mut brackets = raw
        .matches(']')
        .count()
        .saturating_sub(raw.matches('[').count());
    loop {
        raw = raw.trim_end_matches(['.', ',', ';']);
        if raw.ends_with(')') && parens > 0 {
            parens -= 1;
        } else if raw.ends_with(']') && brackets > 0 {
            brackets -= 1;
        } else {
            break;
        }
        raw = &raw[..raw.len() - 1];
    }
    let url = Url::parse(raw).ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}
// Keep mouse and word lookup costs bounded even on very long lines.
fn nearby(text: &Rope, at: usize, limit: usize) -> (usize, String) {
    let mut start = at.saturating_sub(limit);
    let mut stop = (at + limit).min(text.len());
    while start < at && text.get_byte(start).is_some_and(|b| b & 192 == 128) {
        start += 1
    }
    while stop > at && text.get_byte(stop).is_some_and(|b| b & 192 == 128) {
        stop -= 1
    }
    (start, text.slice(start..stop).to_string())
}

impl Pad {
    pub(super) fn launch_viewer(&mut self, viewer: Viewer, cx: &mut Context<Self>) {
        let Some(t) = self.tabs.get(self.active) else {
            return;
        };
        let path = match disk_path(t.file.as_ref().map(Source::path), t.dirty()) {
            Ok(path) => path,
            Err(msg) => {
                self.status = msg.into();
                cx.notify();
                return;
            }
        };
        #[cfg(not(target_os = "linux"))]
        let rx = launch(viewer, path);
        #[cfg(target_os = "linux")]
        let rx = linux::launch(viewer, OsStr::from_bytes(path.to_bytes()).into(), cx);
        cx.spawn(async move |view, cx| {
            let result = rx.recv().await;
            let _ = view.update(cx, |p, cx| {
                p.status = match result {
                    Ok(0) => "Opened in another application",
                    Ok(1) if viewer == Viewer::Default => "No default viewer for this file",
                    Ok(1) => "Browser not installed",
                    Ok(2) => "NotepadRR is the default viewer for this file",
                    _ => "Could not open this file in another application",
                }
                .into();
                cx.notify()
            });
        })
        .detach()
    }
    pub(super) fn web_search(&mut self, cx: &mut Context<Self>) {
        let Some(t) = self.tabs.get(self.active) else {
            return;
        };
        let state = t.editor.read(cx);
        let selected = state.selected_range();
        let text = if selected.is_empty() {
            let (base, s) = nearby(state.text(), selected.start, 4097);
            s[word(&s, selected.start - base, &self.settings.extra.word_chars)].to_owned()
        } else if selected.len() <= 4096 {
            state.text().slice(selected).to_string()
        } else {
            String::new()
        };
        match query(&self.settings.extra.engine, &text) {
            Ok(url) => cx.open_url(&url),
            Err(msg) => {
                self.status = msg.into();
                cx.notify()
            }
        }
    }
    pub(super) fn text_gesture(
        &mut self,
        e: &MouseDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let opts = &self.settings.extra;
        if e.button != MouseButton::Left
            || !(e.click_count == 2 || (e.modifiers.secondary(cx) && opts.links))
        {
            return;
        }
        let Some(t) = self.tabs.get(self.active) else {
            return;
        };
        let editor = t.editor.clone();
        let state = editor.read(cx);
        let Some(hit) = state.hit_test(e.position) else {
            return;
        };
        let input::InputHitArea::Text { offset, .. } = hit.area else {
            return;
        };
        if hit.spacer {
            return;
        }
        if e.modifiers.secondary(cx) && e.click_count == 1 && opts.links {
            let (base, s) = nearby(state.text(), offset, 8192);
            if let Some(url) = link(&s, offset - base).filter(|u| u.as_str().len() <= 8192) {
                w.prevent_default();
                cx.stop_propagation();
                cx.open_url(url.as_str());
            }
            return;
        }
        let delimiter = e.modifiers.alt || e.modifiers.control;
        if !delimiter && opts.word_chars.is_empty() {
            return;
        }
        let (base, s) = nearby(state.text(), offset, 65536);
        let range = if delimiter {
            inside(&s, offset - base, opts.pair, opts.multiline)
        } else {
            Some(word(&s, offset - base, &opts.word_chars))
        };
        if let Some(r) = range.filter(|r| !r.is_empty()) {
            w.prevent_default();
            cx.stop_propagation();
            editor.update(cx, |s, cx| {
                s.set_selected_range(base + r.start..base + r.end, cx);
                s.focus(w, cx);
            });
        }
    }
}
#[cfg(test)]
mod tests {
    use super::{Engine, OsStrExt, Path, Url, disk_path, inside, link, query, word};
    #[test]
    fn internet_search_encodes_one_query_only() {
        let text = "çığ + #&p=1? /🦀";
        for engine in [
            Engine::Google,
            Engine::Yahoo,
            Engine::StackOverflow,
            Engine::DuckDuckGo,
            Engine::Custom("https://example.org/?q=$(CURRENT_WORD)".into()),
        ] {
            let u = Url::parse(&query(&engine, text).unwrap()).unwrap();
            assert_eq!(u.query_pairs().count(), 1);
            assert_eq!(u.query_pairs().next().unwrap().1, text);
            assert!(u.fragment().is_none());
        }
        for bad in [
            "file:///tmp?q=$(CURRENT_WORD)",
            "https://$(CURRENT_WORD).test",
            "https://example.org?q=$(CURRENT_WORD)$(CURRENT_WORD)",
            "http://example.org/?q=$(CURRENT_WORD)",
        ] {
            assert!(query(&Engine::Custom(bad.into()), text).is_err())
        }
        assert!(query(&Engine::Google, "").is_err());
    }
    #[test]
    fn viewer_paths_are_literal_and_require_saved_documents() {
        let path = Path::new("/tmp/Çığ #1 + ?&.html");
        assert_eq!(
            disk_path(Some(path), false).unwrap().to_bytes(),
            path.as_os_str().as_bytes()
        );
        assert!(disk_path(None, false).is_err() && disk_path(Some(path), true).is_err());
        #[cfg(not(target_os = "linux"))]
        {
            use super::Viewer;
            assert!(Viewer::Default.bundle().is_none());
            assert_eq!(Viewer::Safari.bundle(), Some(c"com.apple.Safari"));
        }
    }
    #[test]
    fn clickable_links_keep_balanced_punctuation() {
        for (text, expected) in [
            (
                "(https://example.org/Rust_(language)).",
                "https://example.org/Rust_(language)",
            ),
            ("[https://example.org/a[b]]", "https://example.org/a[b]"),
            ("http://[::1]", "http://[::1]/"),
            (
                "https://example.org/?q=(a(b))",
                "https://example.org/?q=(a(b))",
            ),
        ] {
            assert_eq!(link(text, 5).unwrap().as_str(), expected);
        }
    }

    #[test]
    fn nested_delimiters_words_and_safe_links() {
        let s = "«ab«x» cd\nü»";
        assert_eq!(&s[inside(s, 3, ['«', '»'], true).unwrap()], "ab«x» cd\nü");
        assert!(inside(s, 3, ['«', '»'], false).is_none());
        assert_eq!(&"a-β"[word("a-β", 2, "-")], "a-β");
        assert_eq!(&"a-β"[word("a-β", 2, "")], "β");
        assert!(link("file:///tmp/test", 5).is_none());
        assert!(link(" https://example.org/z ", 8).is_some());
    }
}
