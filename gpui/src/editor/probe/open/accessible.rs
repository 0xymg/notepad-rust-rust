//! Read the document as an assistive tool does and compare it with the editor,
//! also after each of many random keys. The platform is sent only the lines that
//! changed, so a line that was left out would be wrong from then on.
use super::*;
use input::EditorState;

const STEPS: u32 = 300;
/// Longer documents are described around the caret.
const WHOLE: usize = 1024 * 1024;
const KEYS: [&str; 24] = [
    "x",
    "ü",
    "space",
    "enter",
    "enter",
    "backspace",
    "delete",
    "tab",
    "left",
    "right",
    "up",
    "down",
    "cmd-left",
    "cmd-right",
    "cmd-up",
    "cmd-down",
    "shift-right",
    "shift-up",
    "shift-down",
    "shift-cmd-left",
    "shift-cmd-down",
    "cmd-a",
    "cmd-z",
    "shift-cmd-z",
];

/// The text an assistive tool gets and the selected bytes of it. The first call
/// makes the window describe itself from the next frame on.
#[cfg(target_os = "macos")]
pub(super) fn text(w: &Window) -> Option<(String, std::ops::Range<usize>)> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::ffi::{CStr, c_char, c_void};
    unsafe extern "C" {
        fn nrr_described_text(view: *mut c_void, selection: *mut usize) -> *mut c_char;
    }
    let handle = HasWindowHandle::window_handle(w).ok()?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return None;
    };
    let mut selection = [0; 2];
    // SAFETY: the view belongs to this live window. The text ends with a zero
    // and is freed once it is copied.
    let text = unsafe {
        let text = nrr_described_text(handle.ns_view.as_ptr(), selection.as_mut_ptr());
        if text.is_null() {
            return None;
        }
        let copy = CStr::from_ptr(text).to_string_lossy().into_owned();
        libc::free(text.cast());
        copy
    };
    let bytes = |units: usize| {
        let mut before = 0;
        let mut ends = text.char_indices().skip_while(|(_, c)| {
            before += c.len_utf16();
            before <= units
        });
        ends.next().map_or(text.len(), |(at, _)| at)
    };
    let selection = bytes(selection[0])..bytes(selection[1]);
    Some((text, selection))
}

/// Such a tool uses a connection of its own on Linux, so only another program can look.
#[cfg(target_os = "linux")]
pub(super) fn text(_: &Window) -> Option<(String, std::ops::Range<usize>)> {
    None
}

/// Whether an assistive tool gets the document and the selection, or the part
/// of a long document around the caret.
pub(super) fn matches(editor: &Entity<EditorState>, w: &Window, cx: &App) -> bool {
    let Some((described, selection)) = text(w) else {
        return false;
    };
    let state = editor.read(cx);
    let text = state.text();
    if text.len() <= WHOLE {
        return *text == described.as_str() && selection == state.selected_range();
    }
    let caret = if state.is_selection_reversed() {
        selection.start
    } else {
        selection.end
    };
    let start = state.cursor().checked_sub(caret);
    start.is_some_and(|start| {
        let end = start + described.len();
        !described.is_empty() && end <= text.len() && text.slice(start..end) == described.as_str()
    })
}

pub(super) fn start(mut run: Run, w: &mut Window, cx: &mut App) {
    run.restart();
    let pad = run.view.read(cx);
    let editor = pad.tabs[pad.active].editor.clone();
    step(run, editor, 0, 0x9e37_79b9, w, cx);
}

fn step(
    mut run: Run,
    editor: Entity<EditorState>,
    steps: u32,
    mut random: u32,
    w: &mut Window,
    cx: &mut App,
) {
    if steps == STEPS {
        run.mark("described", json!({ "steps": steps, "described": true }));
        run.save();
        return cx.quit();
    }
    random ^= random << 13;
    random ^= random >> 17;
    random ^= random << 5;
    let key = KEYS[random as usize % KEYS.len()];
    press(key, w, cx);
    // The first callback comes before the draw it waits for.
    w.on_next_frame(move |w, _| {
        w.on_next_frame(move |w, cx| {
            if !matches(&editor, w, cx) {
                eprintln!("Step {steps}, {key}");
                return run.fail("An assistive tool gets another text", cx);
            }
            step(run, editor, steps + 1, random, w, cx);
        });
    });
}
