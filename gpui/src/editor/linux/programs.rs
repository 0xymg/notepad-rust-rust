//! Other programs: file dialogs and viewers.
use super::*;
use external::Viewer;
use std::{
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const ID: &str = "me.ymg.notepadrr.desktop";

/// Ask for a file to open.
pub(in crate::editor) fn choose(
    directory: Option<&Path>,
    cx: &mut Context<Pad>,
) -> async_channel::Receiver<Option<PathBuf>> {
    let (sender, receiver) = async_channel::bounded(1);
    gpui_platform_linux::nrr::start_in(directory.map(Path::to_owned));
    let dialog = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: None,
    });
    cx.spawn(async move |view, cx| {
        let path = match dialog.await {
            Ok(Ok(paths)) => paths.and_then(|paths| paths.into_iter().next()),
            Ok(Err(error)) => {
                let _ = view.update(cx, |pad, cx| {
                    pad.status = format!("Open dialog unavailable · {error}");
                    cx.notify();
                });
                None
            }
            Err(_) => None,
        };
        let _ = sender.send(path).await;
    })
    .detach();
    receiver
}

pub(super) fn quiet(program: &str) -> Command {
    let mut command = Command::new(program);
    command.stdin(Stdio::null());
    command
}

fn line(command: &mut Command) -> Option<String> {
    let output = command.stderr(Stdio::null()).output().ok()?;
    let line = String::from_utf8(output.stdout).ok()?.trim().to_owned();
    (output.status.success() && !line.is_empty()).then_some(line)
}

// Commands from distributions and the vendors, then the Flatpak.
fn browser(viewer: Viewer) -> Option<(&'static [&'static str], &'static str)> {
    Some(match viewer {
        Viewer::Default => return None,
        Viewer::Chromium => (&["chromium", "chromium-browser"], "org.chromium.Chromium"),
        Viewer::Chrome => (
            &["google-chrome", "google-chrome-stable"],
            "com.google.Chrome",
        ),
        Viewer::Firefox => (&["firefox", "firefox-esr"], "org.mozilla.firefox"),
        Viewer::Edge => (
            &["microsoft-edge", "microsoft-edge-stable"],
            "com.microsoft.Edge",
        ),
        Viewer::Brave => (
            &["brave-browser", "brave", "brave-browser-stable"],
            "com.brave.Browser",
        ),
    })
}

fn installed(program: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|folder| folder.join(program))
        .find(|path| {
            path.metadata()
                .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        })
}

fn command(viewer: Viewer, path: &Path) -> Result<Command, i32> {
    let Some((programs, flatpak)) = browser(viewer) else {
        // Opening a file with ourselves would only bring its tab to the front.
        let kind = line(quiet("xdg-mime").args(["query", "filetype"]).arg(path));
        if let Some(kind) = kind {
            match line(quiet("xdg-mime").args(["query", "default", &kind])).as_deref() {
                Some(ID) => return Err(2),
                None => return Err(1),
                Some(_) => {}
            }
        }
        let mut command = quiet("xdg-open");
        command.arg(path);
        return Ok(command);
    };
    if let Some(program) = programs.iter().find_map(|name| installed(name)) {
        let mut command = Command::new(program);
        command.stdin(Stdio::null()).arg(path);
        return Ok(command);
    }
    line(quiet("flatpak").args(["info", "--show-ref", flatpak])).ok_or(1)?;
    let mut command = quiet("flatpak");
    // The marks let the browser read this one file.
    command
        .args(["run", "--file-forwarding", flatpak, "@@"])
        .arg(path)
        .arg("@@");
    Ok(command)
}

// Some viewers stay until their window closes. Only an early error counts.
fn begin(command: &mut Command) -> i32 {
    use std::os::unix::process::CommandExt;
    let child = command
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn();
    let Ok(mut child) = child else {
        return 3;
    };
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(3) {
        match child.try_wait() {
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Ok(Some(status)) if status.success() => return 0,
            _ => return 3,
        }
    }
    std::thread::spawn(move || child.wait());
    0
}

/// Show a file in another program. Replies with the codes of the Mac version: 0 for success,
/// 1 when there is none, 2 when it is this editor and 3 when it did not start.
pub(in crate::editor) fn launch(
    viewer: Viewer,
    path: PathBuf,
    cx: &App,
) -> async_channel::Receiver<i32> {
    let (sender, receiver) = async_channel::bounded(1);
    cx.background_spawn(async move {
        let status = command(viewer, &path).map_or_else(|code| code, |mut c| begin(&mut c));
        let _ = sender.send(status).await;
    })
    .detach();
    receiver
}

#[cfg(test)]
mod tests {
    use super::{Viewer, begin, browser, quiet};

    #[test]
    fn only_the_default_viewer_has_no_browser() {
        assert!(browser(Viewer::Default).is_none());
        assert!(browser(Viewer::Firefox).unwrap().0.contains(&"firefox"));
        assert_eq!(begin(&mut quiet("true")), 0);
        assert_eq!(begin(&mut quiet("false")), 3);
        assert_eq!(begin(&mut quiet("/nonexistent/browser")), 3);
    }
}
