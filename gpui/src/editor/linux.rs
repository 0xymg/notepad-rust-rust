//! What AppKit does for the editor on a Mac, for Linux desktops.
use super::*;
use rspad::recovery::preferences::Typeface;

mod about;
pub(super) mod clipboard;
mod date;
mod dialogs;
#[cfg(not(feature = "diagnostics"))]
mod download;
pub(super) mod print;
mod programs;
mod start;
pub(super) mod text;
mod window;

pub(super) use about::{about, debug_info};
pub(super) use date::stamp;
pub(super) use dialogs::rename;
#[cfg(not(feature = "diagnostics"))]
pub(super) use download::download;
pub(super) use programs::{choose, launch};
pub(crate) use start::{Start, start};
pub(super) use start::{listen, receive};
pub(super) use window::{Side, controls_width, set_floating};

actions!(rspad, [ToggleFullScreen]);

// Ctrl takes the place of Command. None for keys that never reach a window.
pub(super) fn adapted(mac: &Keystroke) -> Option<Keystroke> {
    let mut stroke = mac.clone();
    let modifiers = &mut stroke.modifiers;
    if std::mem::take(&mut modifiers.platform) {
        modifiers.control = true;
    }
    if modifiers.control && modifiers.alt {
        match stroke.key.as_str() {
            // Desktops lock the screen and show their background with these.
            "l" | "d" => modifiers.shift = true,
            // Here they change the workspace.
            "up" | "down" => {
                modifiers.alt = false;
                modifiers.shift = true;
            }
            // And here a text console takes over the screen.
            key if key.len() > 1 && key.starts_with('f') => return None,
            _ => {}
        }
    }
    Some(stroke)
}

/// The keys of a Mac as a Linux desktop has them.
pub(super) fn keys(bindings: impl IntoIterator<Item = KeyBinding>, cx: &App) -> Vec<KeyBinding> {
    bindings
        .into_iter()
        .filter_map(|binding| {
            let [stroke] = binding.keystrokes() else {
                return Some(binding);
            };
            let key = adapted(stroke.inner())?.unparse(cx.platform_info().os);
            let action = binding.action().boxed_clone();
            Some(
                KeyBinding::load(&key, action, binding.predicate(), false, None, cx)
                    .expect("a valid key"),
            )
        })
        .collect()
}

pub(super) fn register(cx: &mut App) {
    dialogs::message_boxes(cx);
    let field = Some("Input");
    // Menus show the last key of a command.
    cx.bind_keys([
        KeyBinding::new("ctrl-shift-z", input::Redo, field),
        KeyBinding::new("ctrl-y", input::Redo, field),
        KeyBinding::new("shift-delete", input::Cut, field),
        KeyBinding::new("ctrl-x", input::Cut, field),
        KeyBinding::new("ctrl-insert", input::Copy, field),
        KeyBinding::new("ctrl-c", input::Copy, field),
        KeyBinding::new("shift-insert", input::Paste, field),
        KeyBinding::new("ctrl-v", input::Paste, field),
        KeyBinding::new("f11", ToggleFullScreen, None),
    ]);
    cx.on_action(|_: &ToggleFullScreen, cx| {
        // The window is busy with this very action.
        cx.defer(|cx| {
            if let Some(window) = cx.active_window() {
                let _ = window.update(cx, |_, w, _| w.toggle_fullscreen());
            }
        });
    });
}

/// Whether this computer has the font. GPUI panics when it draws with a missing one.
pub(super) fn installed(name: &'static str, cx: &App) -> bool {
    let family = |name: &'static str| cx.text_system().resolve_font(&font(name));
    family(name) != family("no font has this name")
}

/// The family for the text of documents. The one of the desktop replaces a missing one.
pub(super) fn typeface(face: Typeface, cx: &App) -> SharedString {
    if installed(face.name(), cx) {
        face.name().into()
    } else {
        gpui_kit::component::Theme::global(cx)
            .mono_font_family
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use super::{Keystroke, adapted};

    #[test]
    fn keys_of_a_mac_become_keys_of_a_linux_desktop() {
        for (mac, linux) in [
            ("cmd-s", Some("ctrl-s")),
            ("cmd-shift-l", Some("ctrl-shift-l")),
            ("cmd-alt-s", Some("ctrl-alt-s")),
            ("cmd-alt-l", Some("ctrl-alt-shift-l")),
            ("cmd-alt-d", Some("ctrl-alt-shift-d")),
            ("cmd-alt-up", Some("ctrl-shift-up")),
            ("ctrl-tab", Some("ctrl-tab")),
            ("ctrl-f3", Some("ctrl-f3")),
            ("ctrl-alt-f3", None),
            ("ctrl-alt-shift-f3", None),
            ("alt-up", Some("alt-up")),
            ("cmd-alt-f", Some("ctrl-alt-f")),
            ("f12", Some("f12")),
        ] {
            assert_eq!(
                adapted(&Keystroke::parse(mac).unwrap()),
                linux.map(|key| Keystroke::parse(key).unwrap()),
                "{mac}"
            );
        }
    }
}
