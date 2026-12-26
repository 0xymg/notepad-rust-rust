//! Window buttons, the stacking order and the end of the start-up feedback.
use super::*;
use chrome::{Colors, Hint as _};
use gpui_kit::component::{Icon, IconName, Sizable as _};
use x11rb::{
    connection::Connection as _,
    protocol::xproto::{Atom, AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask},
    rust_connection::RustConnection,
};

const BUTTON: Pixels = px(34.);

#[derive(Clone, Copy)]
pub(in crate::editor) enum Side {
    Left,
    Right,
}

// The desktop decides on which side each button is.
fn buttons(side: Side, w: &Window, cx: &App) -> impl Iterator<Item = WindowButton> {
    let layout = cx
        .button_layout()
        .unwrap_or_else(WindowButtonLayout::linux_default);
    // Without a compositor the window manager draws a title bar of its own.
    let ours = matches!(w.window_decorations(), Decorations::Client { .. });
    let supported = w.window_controls();
    match side {
        Side::Left => layout.left,
        Side::Right => layout.right,
    }
    .into_iter()
    .flatten()
    .filter(move |button| {
        ours && match button {
            WindowButton::Minimize => supported.minimize,
            WindowButton::Maximize => supported.maximize,
            WindowButton::Close => true,
        }
    })
}

/// The width that the buttons take from the menus.
pub(in crate::editor) fn controls_width(w: &Window, cx: &App) -> Pixels {
    let count = [Side::Left, Side::Right].map(|side| buttons(side, w, cx).count());
    BUTTON * (count[0] + count[1]) as f32
}

impl Pad {
    pub(in crate::editor) fn window_controls(
        &self,
        side: Side,
        colors: Colors,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let tr = i18n::labels(self.settings.prefs.turkish);
        let fullscreen = w.is_fullscreen();
        let large = fullscreen || w.is_maximized();
        let buttons: Vec<_> = buttons(side, w, cx).collect();
        div()
            .flex()
            .flex_shrink_0()
            .h_full()
            .children(buttons.into_iter().map(|button| {
                let (label, icon) = match button {
                    WindowButton::Minimize => ("Minimize", IconName::WindowMinimize),
                    WindowButton::Maximize if fullscreen => {
                        ("Exit full screen", IconName::WindowRestore)
                    }
                    WindowButton::Maximize if large => ("Restore", IconName::WindowRestore),
                    WindowButton::Maximize => ("Maximize", IconName::WindowMaximize),
                    WindowButton::Close => ("Close window", IconName::WindowClose),
                };
                let close = button == WindowButton::Close;
                div()
                    .id(label)
                    .role(Role::Button)
                    .aria_label(tr(label))
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(BUTTON)
                    .h_full()
                    .text_color(rgb(colors.ink))
                    .hover(move |s| {
                        if close {
                            s.bg(rgb(0xc42b1c)).text_color(rgb(0xffffff))
                        } else {
                            s.bg(rgb(colors.line))
                        }
                    })
                    .on_mouse_down(MouseButton::Left, |_, w, cx| {
                        w.prevent_default();
                        cx.stop_propagation();
                    })
                    .hint(tr(label))
                    .child(Icon::new(icon).small())
                    .on_click(cx.listener(move |p, _, w, cx| match button {
                        WindowButton::Minimize => w.minimize_window(),
                        WindowButton::Maximize if w.is_fullscreen() => w.toggle_fullscreen(),
                        WindowButton::Maximize => w.zoom_window(),
                        WindowButton::Close => {
                            if p.confirm_close(w, cx) {
                                w.remove_window();
                            }
                        }
                    }))
            }))
    }
}

type Reply<T> = Result<T, Box<dyn std::error::Error>>;

struct Display {
    server: RustConnection,
    root: u32,
}

impl Display {
    fn open() -> Reply<Self> {
        let (server, screen) = x11rb::connect(None)?;
        let root = server.setup().roots[screen].root;
        Ok(Self { server, root })
    }

    fn atom(&self, name: &str) -> Reply<Atom> {
        Ok(self
            .server
            .intern_atom(false, name.as_bytes())?
            .reply()?
            .atom)
    }

    fn supports(&self, atom: Atom) -> Reply<bool> {
        let list = self.atom("_NET_SUPPORTED")?;
        let reply = self
            .server
            .get_property(false, self.root, list, AtomEnum::ATOM, 0, 4096)?
            .reply()?;
        Ok(reply
            .value32()
            .is_some_and(|mut atoms| atoms.any(|a| a == atom)))
    }

    fn above(&self, window: u32, floating: bool) -> Reply<bool> {
        let above = self.atom("_NET_WM_STATE_ABOVE")?;
        if !self.supports(above)? {
            return Ok(false);
        }
        let state = self.atom("_NET_WM_STATE")?;
        // An ordinary application asks to add or remove the state.
        let data = [u32::from(floating), above, 0, 1, 0];
        self.server
            .send_event(
                false,
                self.root,
                EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
                ClientMessageEvent::new(32, window, state, data),
            )?
            .check()?;
        Ok(true)
    }

    // See the Startup Notification Protocol of freedesktop.org.
    fn finish_startup(&self, id: &str) -> Reply<()> {
        let kinds = ["_NET_STARTUP_INFO_BEGIN", "_NET_STARTUP_INFO"];
        let [first, next] = [self.atom(kinds[0])?, self.atom(kinds[1])?];
        let window = self.server.generate_id()?;
        self.server
            .create_window(
                x11rb::COPY_DEPTH_FROM_PARENT,
                window,
                self.root,
                -1,
                -1,
                1,
                1,
                0,
                x11rb::protocol::xproto::WindowClass::INPUT_OUTPUT,
                x11rb::COPY_FROM_PARENT,
                &Default::default(),
            )?
            .check()?;
        for (index, part) in startup_message(id).chunks(20).enumerate() {
            let mut data = [0; 20];
            data[..part.len()].copy_from_slice(part);
            let kind = if index == 0 { first } else { next };
            self.server.send_event(
                false,
                self.root,
                EventMask::PROPERTY_CHANGE,
                ClientMessageEvent::new(8, window, kind, data),
            )?;
        }
        // A round trip proves that the server has everything before the connection closes.
        self.server.get_input_focus()?.reply()?;
        Ok(())
    }
}

// Quotes and backslashes in the value need a backslash. The message ends with a zero.
fn startup_message(id: &str) -> Vec<u8> {
    let mut out = b"remove: ID=\"".to_vec();
    for byte in id.bytes() {
        if matches!(byte, b'"' | b'\\') {
            out.push(b'\\');
        }
        out.push(byte);
    }
    out.extend(b"\"\0");
    out
}

/// Keep the window above the others. Wayland has no way to ask for it.
pub(in crate::editor) fn set_floating(w: &Window, floating: bool) -> bool {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let window = match HasWindowHandle::window_handle(w).map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Xcb(handle)) => handle.window.get(),
        _ => return false,
    };
    Display::open()
        .and_then(|display| display.above(window, floating))
        .unwrap_or(false)
}

/// The window is there, so the desktop can stop showing that the editor starts.
pub(super) fn finish_startup(id: String) {
    std::thread::spawn(move || {
        let _ = Display::open().and_then(|display| display.finish_startup(&id));
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn startup_message_is_quoted_and_terminated() {
        assert_eq!(
            super::startup_message(r#"a "b"\_TIME5"#),
            b"remove: ID=\"a \\\"b\\\"\\\\_TIME5\"\0"
        );
    }
}
