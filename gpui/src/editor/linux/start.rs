//! One editor for each user. Later starts hand their files to the first one.
use super::*;
use async_channel::Sender;
use finder::Request;
use rspad::{
    cli::{Item, Launch},
    linux::instance::{self, Instance, Message},
};
use std::path::absolute;
use url::Url;

// The desktop passes paths. Programs that know no other form pass addresses.
fn item(argument: std::ffi::OsString) -> Option<Item> {
    let path = argument
        .to_str()
        .filter(|text| text.starts_with("file://"))
        .and_then(|text| Url::parse(text).ok()?.to_file_path().ok())
        .unwrap_or_else(|| argument.into());
    let path = absolute(path).ok()?;
    Some(if path.is_dir() {
        Item::Folder(path)
    } else {
        Item::File(path, None)
    })
}

fn fail(message: &str) -> ! {
    eprintln!("notepadrr: {message}");
    std::process::exit(1)
}

pub(crate) struct Start {
    instance: Instance,
    message: Message,
}

/// Become the running editor. Hands the files to it and leaves when there is one already.
pub(crate) fn start() -> Start {
    if ["WAYLAND_DISPLAY", "WAYLAND_SOCKET", "DISPLAY"]
        .iter()
        .all(|name| std::env::var_os(name).is_none_or(|value| value.is_empty()))
    {
        fail("No graphical session found. Set WAYLAND_DISPLAY or DISPLAY.");
    }
    let new_window = std::env::args_os()
        .skip(1)
        .any(|argument| argument == "--new-window");
    let mut items: Vec<_> = std::env::args_os()
        .skip(1)
        .filter(|argument| !argument.to_string_lossy().starts_with('-'))
        .filter_map(item)
        .collect();
    if items.len() > 256 {
        eprintln!("notepadrr: Opening the first 256 of {} items.", items.len());
        items.truncate(256);
    }
    let message =
        Message::new((new_window || !items.is_empty()).then_some(Launch { new_window, items }));
    // Programs that the editor starts have nothing to do with this one.
    // SAFETY: no other thread runs yet.
    unsafe { std::env::remove_var("DESKTOP_STARTUP_ID") };
    match session::folder().and_then(|folder| instance::start(&folder, &message)) {
        Ok(Some(instance)) => Start { instance, message },
        Ok(None) => std::process::exit(0),
        Err(error) => fail(&error.to_string()),
    }
}

/// Send what this start and later ones ask for.
pub(in crate::editor) fn listen(start: Start, requests: Sender<Request>) {
    let Start { instance, message } = start;
    let _ = requests.try_send(Request::Start(message));
    std::thread::Builder::new()
        .name("requests".into())
        .spawn(move || {
            loop {
                match instance.next() {
                    Ok(delivery) => {
                        if requests.send_blocking(Request::Delivery(delivery)).is_err() {
                            return;
                        }
                    }
                    // Most likely out of file descriptors. Do not spin.
                    Err(_) => std::thread::sleep(std::time::Duration::from_millis(20)),
                }
            }
        })
        .expect("request thread");
}

/// What a start asks to open. One without files brings the window to the front.
pub(in crate::editor) fn receive(request: Request, cx: &mut AsyncApp) -> Option<Launch> {
    let (message, later) = match request {
        Request::Start(message) => (message, false),
        Request::Delivery(delivery) => (delivery.accept(), true),
    };
    // With the token of the desktop the next window to be shown may take the focus.
    if let Some(token) = message.token {
        // The X server gives such an identifier to every start and waits for its end.
        if token.contains("_TIME") {
            window::finish_startup(token.clone());
        }
        gpui_platform_linux::nrr::allow_activation(Some(token));
    }
    if later && message.launch.is_none() {
        cx.update(|cx| {
            let window = cx.active_window().or_else(|| cx.windows().last().copied());
            if let Some(window) = window {
                let _ = window.update(cx, |_, w, _| w.activate_window());
            }
        });
    }
    message.launch
}

#[cfg(test)]
mod tests {
    use super::{Item, Url, item};

    #[test]
    fn arguments_become_absolute_paths() {
        let folder = std::env::temp_dir().canonicalize().unwrap();
        let address = Url::from_file_path(folder.join("İzmir #1.txt")).unwrap();
        assert_eq!(
            item(address.as_str().into()),
            Some(Item::File(folder.join("İzmir #1.txt"), None))
        );
        assert_eq!(item(folder.clone().into()), Some(Item::Folder(folder)));
        let here = std::env::current_dir().unwrap();
        assert_eq!(item("a b".into()), Some(Item::File(here.join("a b"), None)));
    }
}
