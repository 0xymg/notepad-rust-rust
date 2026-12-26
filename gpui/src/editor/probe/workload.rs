//! One synthetic input per GPUI callback. This times event handling and
//! callback cadence, not display presentation or hardware input latency.
use super::*;
use serde_json::json;

const EVENTS: usize = 120;
const TABS: usize = 20;

#[cfg(target_os = "macos")]
fn resident_bytes() -> Option<u64> {
    let mut info = std::mem::MaybeUninit::<libc::proc_taskinfo>::uninit();
    let size = std::mem::size_of_val(&info) as libc::c_int;
    // SAFETY: proc_pidinfo writes at most size bytes to the supplied buffer.
    // Read the structure only after a full PROC_PIDTASKINFO result.
    unsafe {
        let n = libc::proc_pidinfo(
            libc::getpid(),
            libc::PROC_PIDTASKINFO,
            0,
            info.as_mut_ptr().cast(),
            size,
        );
        (n == size).then(|| info.assume_init().pti_resident_size)
    }
}

#[cfg(target_os = "linux")]
fn resident_bytes() -> Option<u64> {
    let pages = std::fs::read_to_string("/proc/self/statm").ok()?;
    let pages: u64 = pages.split(' ').nth(1)?.parse().ok()?;
    // SAFETY: the call has no preconditions.
    Some(pages * u64::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }).ok()?)
}

fn settle(w: &Window, frames: usize, next: impl FnOnce(&mut Window, &mut App) + 'static) {
    w.on_next_frame(move |w, cx| {
        if frames > 1 {
            settle(w, frames - 1, next);
        } else {
            next(w, cx);
        }
    });
}

pub(super) fn start(view: Entity<Pad>, w: &Window) {
    settle(w, 30, move |w, cx| {
        if !view.read(cx).blank() || !w.is_window_active() {
            eprintln!("Expected an active window with a blank document");
            return cx.quit();
        }
        let idle = resident_bytes();
        let run = Run {
            view,
            rss: vec![idle],
            expected: String::with_capacity(EVENTS),
            typing: Vec::with_capacity(EVENTS),
            scroll: Vec::with_capacity(EVENTS),
            work: vec![],
        };
        settle(w, 5, move |w, cx| run.type_key(w, cx));
    });
}

// Timings in microseconds. The second column includes the first.
struct Run {
    view: Entity<Pad>,
    rss: Vec<Option<u64>>,
    expected: String,
    typing: Vec<(u128, u128)>,
    scroll: Vec<(u128, u128, f64)>,
    // Instructions and redraws of the process at both ends of each series of events.
    work: Vec<(u64, u32)>,
}

impl Run {
    fn count(&mut self) {
        self.work.push((open::usage().instructions, RENDERS.get()));
    }

    fn type_key(mut self, w: &mut Window, cx: &mut App) {
        let pad = self.view.read(cx);
        let editor = pad.tabs[pad.active].editor.clone();
        if !w.is_window_active()
            || !editor.focus_handle(cx).is_focused(w)
            || pad.tabs.len() != 1
            || *editor.read(cx).text() != self.expected
        {
            eprintln!(
                "Lost focus or unexpected editor contents after {} keys",
                self.typing.len()
            );
            return cx.quit();
        }
        if self.typing.is_empty() {
            self.count();
        }
        if self.typing.len() == EVENTS {
            self.count();
            self.rss.push(resident_bytes());
            self.view.update(cx, |pad, cx| {
                for _ in 1..TABS {
                    pad.insert(None, "0123456789abcde\n".repeat(256), w, cx);
                }
            });
            return settle(w, 15, move |w, cx| {
                self.rss.push(resident_bytes());
                let path = crate::test_dir().join("scroll.txt");
                let started = Instant::now();
                self.view.update(cx, |pad, cx| pad.open(path, w, cx));
                self.await_file(started, w, cx);
            });
        }
        const KEYS: &str = "abcdefghijklmnopqrstuvwxyz";
        let i = self.typing.len() % KEYS.len();
        let letter = &KEYS[i..i + 1];
        self.expected.push_str(letter);
        let key = Keystroke::parse(letter).expect("ASCII key");
        let start = Instant::now();
        if !w.dispatch_keystroke(key, cx) {
            eprintln!("Unhandled scratch key");
            return cx.quit();
        }
        let dispatch = start.elapsed().as_micros();
        w.on_next_frame(move |w, cx| {
            self.typing.push((dispatch, start.elapsed().as_micros()));
            self.type_key(w, cx);
        });
    }

    fn await_file(mut self, start: Instant, w: &mut Window, cx: &mut App) {
        let pad = self.view.read(cx);
        if start.elapsed() > Duration::from_secs(10) {
            eprintln!("Missing large scratch document");
            return cx.quit();
        }
        if pad.tabs.len() == TABS + 1
            && pad.tabs[pad.active].file.as_ref().is_some_and(|s| {
                s.page().is_some() && s.path() == crate::test_dir().join("scroll.txt")
            })
        {
            let open_us = start.elapsed().as_micros();
            return settle(w, 15, move |w, cx| {
                self.rss.push(resident_bytes());
                self.scroll_step(open_us, w, cx);
            });
        }
        w.on_next_frame(move |w, cx| self.await_file(start, w, cx));
    }

    fn scroll_step(mut self, open_us: u128, w: &mut Window, cx: &mut App) {
        let pad = self.view.read(cx);
        let editor = pad.tabs[pad.active].editor.clone();
        if !w.is_window_active()
            || !editor.focus_handle(cx).is_focused(w)
            || pad.tabs.len() != TABS + 1
            || pad.active != TABS
        {
            eprintln!("Lost large document focus");
            return cx.quit();
        }
        if self.scroll.is_empty() {
            self.count();
        }
        if self.scroll.len() == EVENTS {
            self.count();
            self.rss.push(resident_bytes());
            let result = json!({
                "rss_bytes":self.rss, "tabs_before_file": TABS, "work": self.work,
                "file_ready_us":open_us, "typing":self.typing, "scroll":self.scroll,
            });
            std::fs::write(crate::test_dir().join("workload.json"), result.to_string())
                .expect("write scratch measurements");
            return cx.quit();
        }
        let size = w.viewport_size();
        let event = PlatformInput::Scroll(ScrollEvent {
            position: point(size.width / 2., size.height / 2.),
            delta: ScrollDelta::Pixels(point(px(0.), px(-48.))),
            ..Default::default()
        });
        let y = editor.read(cx).scroll_y_f64();
        let start = Instant::now();
        w.dispatch_event(event, cx);
        let dispatch = start.elapsed().as_micros();
        w.on_next_frame(move |w, cx| {
            let interval = start.elapsed().as_micros();
            self.scroll
                .push((dispatch, interval, y - editor.read(cx).scroll_y_f64()));
            self.scroll_step(open_us, w, cx);
        });
    }
}
