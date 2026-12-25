//! Open one document, edit it, undo, then repeat after full-edit promotion.
//! Finish with one unsaved key, so the recovery write is measured as well.
//! Each stage ends only once the focused editor holds the expected contents.
//! Callbacks are not display presentation.
use super::*;
use serde_json::{Value, json};
use std::time::SystemTime;

const KEYS: usize = 60;
const LIMIT: Duration = Duration::from_secs(30);

/// CPU time in milliseconds, then current and lifetime peak footprint and
/// peak resident size in bytes.
fn usage() -> (f64, u64, u64, u64) {
    // SAFETY: both calls initialize the structure they are given on success.
    unsafe {
        let mut info: libc::rusage_info_v4 = std::mem::zeroed();
        let status =
            libc::proc_pid_rusage(libc::getpid(), libc::RUSAGE_INFO_V4, (&raw mut info).cast());
        assert_eq!(status, 0, "process usage");
        let mut r: libc::rusage = std::mem::zeroed();
        assert_eq!(libc::getrusage(libc::RUSAGE_SELF, &mut r), 0);
        let ms = |t: libc::timeval| t.tv_sec as f64 * 1000.0 + t.tv_usec as f64 / 1000.0;
        (
            ms(r.ru_utime) + ms(r.ru_stime),
            info.ri_phys_footprint,
            info.ri_lifetime_max_phys_footprint,
            r.ru_maxrss as u64,
        )
    }
}

struct Run {
    view: Entity<Pad>,
    path: PathBuf,
    process: Instant,
    stage: Instant,
    cpu: f64,
    len: usize,
    promoted: bool,
    rows: Vec<Value>,
}

pub(super) fn start(view: Entity<Pad>, path: PathBuf, process: Instant, w: &Window) {
    w.on_next_frame(move |w, cx| {
        let (cpu, ..) = usage();
        let stage = Instant::now();
        view.update(cx, |pad, cx| pad.open(path.clone(), w, cx));
        let run = Run {
            view,
            path,
            process,
            stage,
            cpu,
            len: 0,
            promoted: false,
            rows: vec![],
        };
        run.ready(w, cx);
    });
}

impl Run {
    fn fail(&self, message: &str, cx: &mut App) {
        eprintln!("{message}: {}", self.view.read(cx).status);
        let _ = std::fs::remove_file(crate::test_dir().join("open.json"));
        cx.quit();
    }

    fn mark(&mut self, name: &str, extra: Value) {
        let (cpu, footprint, peak_footprint, peak_rss) = usage();
        self.rows.push(json!({
            "stage": name,
            "ms": self.stage.elapsed().as_secs_f64() * 1000.0,
            "process_ms": self.process.elapsed().as_secs_f64() * 1000.0,
            "cpu_ms": cpu - self.cpu,
            "process_cpu_ms": cpu,
            "footprint": footprint,
            "peak_footprint": peak_footprint,
            "peak_rss": peak_rss,
            "extra": extra,
        }));
    }

    // Wait for the document to become active, focused and editable (or paged).
    fn ready(mut self, w: &mut Window, cx: &mut App) {
        if self.stage.elapsed() > LIMIT {
            return self.fail("Timed out waiting for the document", cx);
        }
        let pad = self.view.read(cx);
        let found = pad.tabs.get(pad.active).and_then(|tab| {
            let source = tab.file.as_ref()?;
            let wanted = source.path() == self.path && !tab.reading;
            let focused = tab.editor.focus_handle(cx).is_focused(w);
            (wanted && focused).then(|| (source.page().is_some(), tab.editor.read(cx).text().len()))
        });
        match found {
            Some((paged, len)) if !(self.promoted && paged) => {
                self.len = len;
                let name = if self.promoted { "promoted" } else { "opened" };
                self.mark(name, json!({"paged": paged, "bytes": len}));
                // The caller changes the file on disk only from here on.
                std::fs::write(crate::test_dir().join("opened"), "").expect("tell the caller");
                if paged {
                    self.settle(w, cx)
                } else if crate::test_dir().join("wrap").is_file() {
                    self.wrap(w, cx)
                } else {
                    self.edit(w, cx)
                }
            }
            _ => w.on_next_frame(move |w, cx| self.ready(w, cx)),
        }
    }

    // Break long lines into rows, which every line record has to keep.
    fn wrap(mut self, w: &mut Window, cx: &mut App) {
        self.view.update(cx, |pad, cx| pad.toggle_wrap(w, cx));
        w.on_next_frame(move |w, cx| {
            let pad = self.view.read(cx);
            let map = pad.tabs[pad.active].editor.read(cx).display_map();
            let rows = map.display_row_count();
            self.mark("wrapped", json!({"rows": rows}));
            self.edit(w, cx);
        });
    }

    // Insert at the start, where every later row and offset has to move.
    fn edit(mut self, w: &mut Window, cx: &mut App) {
        let pad = self.view.read(cx);
        let editor = pad.tabs[pad.active].editor.clone();
        // A pending redraw is flushed before the key is resolved. Count it, so a
        // slow frame is not mistaken for slow input handling.
        let renders = RENDERS.get();
        let before = Instant::now();
        let handled = w.dispatch_keystroke(Keystroke::parse("x").expect("key"), cx);
        let dispatch = before.elapsed().as_micros();
        let renders = RENDERS.get() - renders;
        let text = editor.read(cx).text();
        if !handled || text.len() != self.len + 1 || text.byte(0) != b'x' {
            return self.fail("The document did not accept the first key", cx);
        }
        w.on_next_frame(move |w, cx| {
            self.mark(
                "edited",
                json!({"dispatch_us": dispatch, "renders": renders}),
            );
            self.typing(Vec::with_capacity(KEYS), w, cx);
        });
    }

    fn typing(mut self, mut keys: Vec<(u128, u128)>, w: &mut Window, cx: &mut App) {
        let wanted = std::env::var("NRR_PROBE_KEYS")
            .ok()
            .and_then(|n| n.parse().ok());
        if keys.len() == wanted.unwrap_or(KEYS) {
            self.mark("typed", json!({ "keys_us": keys }));
            return self.undo(0, w, cx);
        }
        let before = Instant::now();
        w.dispatch_keystroke(Keystroke::parse("y").expect("key"), cx);
        let dispatch = before.elapsed().as_micros();
        w.on_next_frame(move |w, cx| {
            keys.push((dispatch, before.elapsed().as_micros()));
            self.typing(keys, w, cx);
        });
    }

    fn undo(mut self, count: usize, w: &mut Window, cx: &mut App) {
        let pad = self.view.read(cx);
        let tab = &pad.tabs[pad.active];
        let text = tab.editor.read(cx).text();
        if text.len() == self.len {
            let clean = !tab.dirty();
            self.mark("undone", json!({"steps": count, "clean": clean}));
            return self.settle(w, cx);
        }
        if self.stage.elapsed() > LIMIT {
            return self.fail("Undo did not restore the document length", cx);
        }
        w.dispatch_keystroke(Keystroke::parse("cmd-z").expect("key"), cx);
        w.on_next_frame(move |w, cx| self.undo(count + 1, w, cx));
    }

    // The watcher polls every two seconds. Include its verdict and any
    // background syntax work, recovery writes and memory released meanwhile.
    fn settle(mut self, w: &mut Window, cx: &mut App) {
        let task = cx.background_executor().timer(Duration::from_secs(5));
        w.spawn(cx, async move |cx| {
            task.await;
            let _ = cx.update(|w, cx| {
                let pad = self.view.read(cx);
                let Some(tab) = pad.tabs.get(pad.active) else {
                    return self.fail("The document was closed during the probe", cx);
                };
                let warning = tab.external;
                let paged = tab.file.as_ref().is_some_and(|f| f.page().is_some());
                self.mark("settled", json!({ "warning": warning }));
                self.save();
                if paged && !self.promoted {
                    self.promoted = true;
                    self.stage = Instant::now();
                    self.cpu = usage().0;
                    self.view.update(cx, |pad, cx| pad.edit_large_file(w, cx));
                    return self.ready(w, cx);
                }
                self.draft(w, cx);
            });
        })
        .detach();
    }

    // Leave the document unsaved until a recovery file with its text is on disk.
    fn draft(mut self, w: &mut Window, cx: &mut App) {
        let file =
            crate::test_dir().join("Library/Application Support/me.ymg.notepadrr/session-v1.json");
        let edited = SystemTime::now();
        w.dispatch_keystroke(Keystroke::parse("z").expect("key"), cx);
        self.stage = Instant::now();
        self.cpu = usage().0;
        let written = move |len: usize| {
            std::fs::metadata(&file).is_ok_and(|m| {
                m.len() > len as u64 && m.modified().is_ok_and(|time| time >= edited)
            })
        };
        w.spawn(cx, async move |cx| {
            while !written(self.len) && self.stage.elapsed() < LIMIT {
                cx.background_executor()
                    .timer(Duration::from_millis(20))
                    .await;
            }
            let _ = cx.update(|_, cx| {
                if !written(self.len) {
                    return self.fail("Recovery did not save the draft", cx);
                }
                self.mark("draft", json!({}));
                self.save();
                cx.quit();
            });
        })
        .detach();
    }

    // A caller may stop at any settled stage, so each one is published.
    fn save(&self) {
        let output = serde_json::to_vec(&self.rows).expect("JSON values");
        let folder = crate::test_dir();
        std::fs::write(folder.join("open.tmp"), output).expect("write timings");
        std::fs::rename(folder.join("open.tmp"), folder.join("open.json"))
            .expect("publish timings");
    }
}
