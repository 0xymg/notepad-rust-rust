//! Independent P0 executable. The regular bundle keeps its AppKit front end.
extern crate gpui_kit as gpui;
use gpui_kit::*;
#[cfg(feature = "editor")]
mod editor;

actions!(rspad, [Quit]);

#[cfg(not(feature = "editor"))]
struct Shell;

#[cfg(not(feature = "editor"))]
impl Render for Shell {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full()
    }
}

#[cfg(feature = "diagnostics")]
fn test_dir() -> std::path::PathBuf {
    let exe = std::env::current_exe().expect("test executable path");
    let dir = exe.ancestors().nth(4).expect("run the diagnostic bundle");
    assert!(
        dir.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("test-gpui-")
    );
    dir.to_owned()
}

fn window_options(cx: &App) -> WindowOptions {
    let width = px(1000.);
    #[cfg(feature = "diagnostics")]
    let width = if test_dir().join("narrow-window").is_file() {
        px(440.)
    } else {
        width
    };
    let bounds = Bounds::centered(None, size(width, px(685.)), cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        #[cfg(feature = "editor")]
        titlebar: Some(TitlebarOptions {
            appears_transparent: true,
            ..Default::default()
        }),
        #[cfg(feature = "editor")]
        app_owns_titlebar_drag: true,
        #[cfg(feature = "editor")]
        window_min_size: Some(size(px(440.), px(320.))),
        // The desktop finds the name and the icon through this file name.
        #[cfg(target_os = "linux")]
        app_id: Some("me.ymg.notepadrr".into()),
        #[cfg(target_os = "linux")]
        window_decorations: Some(WindowDecorations::Client),
        ..Default::default()
    }
}

fn main() {
    #[cfg(feature = "editor")]
    {
        let mut args = std::env::args_os();
        let command = args.next();
        #[cfg(target_os = "linux")]
        let command = rspad::cli::called(command);
        let via_link = command.is_some_and(|p| {
            std::path::Path::new(&p)
                .file_name()
                .is_some_and(|n| n == "nrr")
        });
        let mut args = args.peekable();
        let explicit = args.peek().is_some_and(|a| a == "--cli");
        if explicit {
            args.next();
        }
        if via_link
            || explicit
            || args
                .peek()
                .is_some_and(|a| a == "--help" || a == "--version")
        {
            let parsed = args
                .map(|s| {
                    s.into_string()
                        .map_err(|_| "Expected UTF-8 arguments".to_string())
                })
                .collect::<Result<Vec<_>, _>>();
            if let Err(e) = parsed.and_then(|args| rspad::cli::run(args, env!("CARGO_PKG_VERSION")))
            {
                eprintln!("nrr: {e}");
                std::process::exit(1);
            }
            return;
        }
    }
    // Let the packager enumerate supported extensions without launching GPUI.
    #[cfg(feature = "editor")]
    if std::env::args_os().nth(1).as_deref()
        == Some(std::ffi::OsStr::new("--list-file-associations"))
    {
        println!(
            "{}",
            serde_json::to_string(&editor::finder::associations(&[])).expect("string map")
        );
        return;
    }
    #[cfg(feature = "diagnostics")]
    let started = std::time::Instant::now();
    #[cfg(all(feature = "editor", target_os = "linux"))]
    let start = editor::linux::start();
    let application = gpui_kit::application();
    #[cfg(feature = "diagnostics")]
    let application_us = started.elapsed().as_micros();
    #[cfg(feature = "editor")]
    let application = application.with_assets(editor::EditorAssets);
    // Finder can send its initial open event before the first window exists.
    #[cfg(all(feature = "editor", not(target_os = "linux")))]
    let requests = editor::finder::listen(&application);
    #[cfg(all(feature = "editor", target_os = "linux"))]
    let requests = editor::finder::listen(start);
    // Compare overlapping the single recovery read with AppKit launch against
    // starting it in the launch callback. Never open a second recovery store.
    #[cfg(all(feature = "editor", feature = "diagnostics"))]
    let early = std::env::args_os()
        .any(|a| a == "--probe-prefetch")
        .then(|| editor::prepare_startup(&application.background_executor()));
    #[cfg(feature = "diagnostics")]
    let launch_us = started.elapsed().as_micros();
    application.run(move |cx| {
        #[cfg(feature = "diagnostics")]
        let run_us = started.elapsed().as_micros();
        #[cfg(all(feature = "editor", feature = "diagnostics"))]
        let startup = early.unwrap_or_else(|| editor::prepare_startup(cx.background_executor()));
        #[cfg(all(feature = "editor", not(feature = "diagnostics")))]
        let startup = editor::prepare_startup(cx.background_executor());
        #[cfg(feature = "diagnostics")]
        let prepare_us = started.elapsed().as_micros();
        gpui_kit::init(cx);
        #[cfg(feature = "diagnostics")]
        let kit_us = started.elapsed().as_micros();
        #[cfg(not(feature = "editor"))]
        cx.on_action(|_: &Quit, cx| cx.quit());
        #[cfg(not(target_os = "linux"))]
        let quit = "cmd-q";
        #[cfg(target_os = "linux")]
        let quit = "ctrl-q";
        cx.bind_keys([KeyBinding::new(quit, Quit, None)]);
        #[cfg(feature = "editor")]
        editor::register(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        #[cfg(feature = "editor")]
        editor::route_files(requests, cx);
        #[cfg(feature = "diagnostics")]
        let registered_us = started.elapsed().as_micros();
        let options = window_options(cx);
        #[cfg(feature = "diagnostics")]
        let options_us = started.elapsed().as_micros();
        let window = gpui_kit::open_window(options, cx, move |window, cx| {
            #[cfg(feature = "diagnostics")]
            let window_us = started.elapsed().as_micros();
            #[cfg(feature = "editor")]
            let view = cx.new(|cx| editor::Pad::new(window, cx, startup));
            #[cfg(all(feature = "editor", target_os = "macos", not(feature = "diagnostics")))]
            window.on_next_frame(|_, cx| {
                cx.background_spawn(async {
                    if let Err(error) = rspad::cli::install_on_first_launch() {
                        eprintln!("Could not set up nrr: {error}");
                    }
                })
                .detach();
                editor::finder::startup_check();
            });
            #[cfg(not(feature = "editor"))]
            let view = cx.new(|_| Shell);
            #[cfg(feature = "diagnostics")]
            {
                #[cfg(feature = "editor")]
                let probe_view = view.clone();
                let init_us = started.elapsed().as_micros();
                let init_focus = window.focused(cx).is_some();
                window.on_next_frame(move |w, cx| {
                    let elapsed = started.elapsed().as_micros();
                    let focused = w.focused(cx).is_some();
                    use std::io::Write;
                    let dir = test_dir();
                    for (name, row) in [
                        ("startup-detail.tsv", format!("{application_us}\t{launch_us}\t{prepare_us}\t{registered_us}\t{options_us}")),
                        ("frames.tsv", format!("{elapsed}\t{focused}")),
                        ("init.tsv", format!("{init_us}\t{init_focus}")),
                        ("stages.tsv", format!("{run_us}\t{kit_us}\t{window_us}")),
                    ] {
                        let mut file = std::fs::OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(dir.join(name))
                            .unwrap();
                        writeln!(file, "{row}").unwrap();
                    }
                    #[cfg(feature = "editor")]
                    if dir.join("full-edit").is_file() {
                        editor::probe::full_edit(probe_view.clone(), w, cx);
                    }
                    if std::env::args_os().any(|arg| arg == "--probe-quit") {
                        #[cfg(feature = "editor")]
                        if std::env::args_os().any(|arg| arg == "--probe-input") {
                            editor::probe::first_input(probe_view, w, cx, started);
                            return;
                        }
                        cx.quit();
                    }
                });
            }
            #[cfg(not(any(feature = "editor", feature = "diagnostics")))]
            let _ = window;
            view
        });
        #[cfg(not(target_os = "linux"))]
        window.detach_and_log_err(cx);
        // Without a window the process would only keep others from starting.
        #[cfg(target_os = "linux")]
        cx.spawn(async move |_| {
            if let Err(error) = window.await {
                eprintln!("notepadrr: Could not open a window: {error:#}");
                std::process::exit(1);
            }
        })
        .detach();
    });
}
