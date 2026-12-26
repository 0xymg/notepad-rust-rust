//! Diagnostic-only first edit in a scratch profile. No events are sent to
//! other applications. A sample is valid only if the editor received the key.
use super::*;
mod open;
mod workload;
use std::time::{Duration, Instant};

// These counters describe UI-thread work, including any redraw GPUI has
// to perform synchronously to resolve the key's current dispatch path.
thread_local! {
    static RENDERS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static MENUS: std::cell::Cell<(u32, u128)> = const { std::cell::Cell::new((0, 0)) };
}

pub(super) fn rendered() {
    RENDERS.set(RENDERS.get() + 1);
}

pub(super) fn menu_installed(elapsed: Duration) {
    let (n, us) = MENUS.get();
    MENUS.set((n + 1, us + elapsed.as_micros()));
}

pub(crate) fn first_input(view: Entity<Pad>, window: &mut Window, cx: &mut App, started: Instant) {
    // A directly launched executable can have a focused GPUI editor while
    // Terminal remains the foreground application. Request activation once,
    // then record the OS state separately from GPUI event delivery.
    if std::env::args_os().any(|arg| arg == "--probe-open")
        && !crate::test_dir().join("active-window").is_file()
    {
        // These runs take longer. Leave the keyboard to whoever is using the
        // desktop and stay above other windows, because frames stop when covered.
        views::window_level(window, true);
    } else if !window.is_window_active() {
        cx.activate(true);
        window.activate_window();
    }
    await_session(view, window, cx, started);
}

/// Switch a document that opens as pages to full editing as soon as it is there.
/// Other editors always load the whole file, so this makes them comparable from outside.
pub(crate) fn full_edit(view: Entity<Pad>, w: &mut Window, cx: &mut App) {
    let pad = view.read(cx);
    let tab = pad.tabs.get(pad.active).filter(|tab| !tab.reading);
    match tab.and_then(|tab| tab.file.as_ref()) {
        Some(file) if file.read_only_page() => {
            view.update(cx, |pad, cx| pad.edit_large_file(w, cx));
        }
        Some(_) => {}
        None => w.on_next_frame(move |w, cx| full_edit(view, w, cx)),
    }
}

// A fixed name keeps the path out of the argument list, where any other
// argument would be treated as a document to open.
fn document_path() -> PathBuf {
    let name = std::fs::read_to_string(crate::test_dir().join("open-path"));
    name.expect("read the fixture path").trim().into()
}

fn await_session(view: Entity<Pad>, window: &mut Window, cx: &mut App, started: Instant) {
    if view.read(cx).loading() {
        if started.elapsed() > Duration::from_secs(8) {
            eprintln!("Timed out waiting for session restore");
            cx.quit();
            return;
        }
        // on_next_frame schedules a frame itself. A forced refresh would
        // discard reusable views and charge the full repaint to the key.
        window.on_next_frame(move |w, cx| await_session(view, w, cx, started));
        return;
    }
    if open::restore::requested() {
        let path = document_path();
        return open::restore::start(view, path, started, window, cx);
    }
    if !view.read(cx).blank() || view.read(cx).recovery.store.is_none() {
        eprintln!("The probe requires a blank document in a fresh, writable profile");
        cx.quit();
        return;
    }
    if std::env::args_os().any(|arg| arg == "--probe-open") {
        open::start(view, document_path(), started, window);
        return;
    }
    if std::env::args_os().any(|arg| arg == "--probe-workload") {
        workload::start(view, window);
        return;
    }
    window.on_next_frame(move |w, cx| await_focus(view, w, cx, started, 0));
}

fn await_focus(view: Entity<Pad>, w: &mut Window, cx: &mut App, started: Instant, waited: u32) {
    let pad = view.read(cx);
    let Some(tab) = pad.tabs.get(pad.active) else {
        eprintln!("Missing scratch tab");
        cx.quit();
        return;
    };
    let editor = tab.editor.clone();
    if editor.read(cx).text().len() != 0 {
        eprintln!("Scratch editor was not empty");
        cx.quit();
        return;
    }
    // Cocoa can finish activating a fresh process after the tab is created.
    // Wait for real editor focus, keep the wait in key_start_ms and never
    // inject a second key or override the user's focus.
    if !editor.focus_handle(cx).is_focused(w) {
        if started.elapsed() > Duration::from_secs(3) || waited >= 30 {
            eprintln!(
                "No scratch editor focus after {waited} frames, active={}",
                w.is_window_active()
            );
            cx.quit();
            return;
        }
        w.on_next_frame(move |w, cx| await_focus(view, w, cx, started, waited + 1));
        return;
    }
    // GPUI's synthetic keystroke bypasses native layout lookup. Charge
    // both variants for resolving the real layout before dispatch so a
    // first-frame win cannot hide a slower first edit.
    let layout_probe = std::env::args_os().any(|a| a == "--probe-layout").then(|| {
        let start = Instant::now();
        let layout = cx.keyboard_layout();
        let valid = !layout.id().is_empty() && !layout.name().is_empty();
        std::hint::black_box(cx.keyboard_mapper().get_key_equivalents());
        (start.elapsed().as_micros(), valid)
    });
    let key = Keystroke::parse("x").expect("literal diagnostic key");
    let active = w.is_window_active();
    let renders = RENDERS.get();
    let menus = MENUS.get();
    let before = Instant::now();
    let handled = w.dispatch_keystroke(key, cx);
    let dispatch = before.elapsed().as_micros();
    let sync_renders = RENDERS.get() - renders;
    let received = handled && *editor.read(cx).text() == "x";
    w.on_next_frame(move |w, cx| {
        let frame = before.elapsed().as_micros();
        if received && editor.focus_handle(cx).is_focused(w) && *editor.read(cx).text() == "x" {
            if let Some((us, valid)) = layout_probe {
                eprintln!("nrr layout_probe_us={us} valid={valid}");
            }
            let (installs, menu_us) = MENUS.get();
            std::fs::write(
                crate::test_dir().join("ui-work.tsv"),
                format!(
                    "{renders}\t{sync_renders}\t{}\t{installs}\t{menu_us}\t{}\tnatural\t{waited}\n",
                    RENDERS.get() - renders,
                    menu_us - menus.1,
                ),
            )
            .expect("write UI work counters");
            std::fs::write(
                crate::test_dir().join("first-input.tsv"),
                format!(
                    "{}\t{dispatch}\t{frame}\t{active}\n",
                    before.duration_since(started).as_micros()
                ),
            )
            .expect("write input probe");
        } else {
            eprintln!("The editor did not retain the first keystroke");
        }
        cx.quit();
    });
}
