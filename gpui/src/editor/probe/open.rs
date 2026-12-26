//! Open one document, edit it, undo, then repeat after full-edit promotion.
//! Finish with one unsaved key, so the recovery write is measured as well.
//! A document Syntect colors is typed into with pauses too, and its colors and
//! folds are compared with a parse of the whole text.
//! Each stage ends only once the focused editor holds the expected contents.
//! Callbacks are not display presentation.
use super::*;
mod accessible;
mod operate;
mod reopen;
pub(super) mod restore;
use serde_json::{Value, json};
use std::time::SystemTime;

const KEYS: usize = 60;
const PAUSES: usize = 10;
const LIMIT: Duration = Duration::from_secs(30);

/// What this process has used so far. Unlike the time, the instructions hardly
/// depend on what else the computer does.
#[derive(Clone, Copy)]
pub(super) struct Usage {
    cpu_ms: f64,
    pub(super) instructions: u64,
    // Bytes, now and at most.
    footprint: u64,
    peak_footprint: u64,
    peak_rss: u64,
}

#[cfg(target_os = "macos")]
pub(super) fn usage() -> Usage {
    // SAFETY: both calls initialize the structure they are given on success.
    unsafe {
        let mut info: libc::rusage_info_v4 = std::mem::zeroed();
        let status =
            libc::proc_pid_rusage(libc::getpid(), libc::RUSAGE_INFO_V4, (&raw mut info).cast());
        assert_eq!(status, 0, "process usage");
        let mut r: libc::rusage = std::mem::zeroed();
        assert_eq!(libc::getrusage(libc::RUSAGE_SELF, &mut r), 0);
        let ms = |t: libc::timeval| t.tv_sec as f64 * 1000.0 + t.tv_usec as f64 / 1000.0;
        Usage {
            cpu_ms: ms(r.ru_utime) + ms(r.ru_stime),
            instructions: info.ri_instructions,
            footprint: info.ri_phys_footprint,
            peak_footprint: info.ri_lifetime_max_phys_footprint,
            peak_rss: r.ru_maxrss as u64,
        }
    }
}

// The kernel counts instructions only for programs with extra rights, so they stay zero.
#[cfg(target_os = "linux")]
pub(super) fn usage() -> Usage {
    let status = std::fs::read_to_string("/proc/self/status").expect("process status");
    let size = |name: &str| {
        let line = status.lines().find_map(|line| line.strip_prefix(name));
        let size = line.and_then(|line| line.trim_end_matches("kB").trim().parse::<u64>().ok());
        size.unwrap_or_default() * 1024
    };
    // SAFETY: the call initializes the structure it is given on success.
    let r = unsafe {
        let mut r: libc::rusage = std::mem::zeroed();
        assert_eq!(libc::getrusage(libc::RUSAGE_SELF, &mut r), 0);
        r
    };
    let ms = |t: libc::timeval| t.tv_sec as f64 * 1000.0 + t.tv_usec as f64 / 1000.0;
    Usage {
        cpu_ms: ms(r.ru_utime) + ms(r.ru_stime),
        instructions: 0,
        footprint: size("RssAnon:") + size("RssShmem:") + size("VmSwap:"),
        peak_footprint: size("VmHWM:"),
        peak_rss: size("VmHWM:"),
    }
}

fn requested(name: &str) -> bool {
    crate::test_dir().join(name).is_file()
}

fn press(key: &'static str, w: &mut Window, cx: &mut App) -> bool {
    let key = Keystroke::parse(key).expect("key");
    #[cfg(target_os = "linux")]
    let key = linux::adapted(&key).expect("a key of this system");
    w.dispatch_keystroke(key, cx)
}

// Wait until the process uses next to no CPU, so no parse is left running.
async fn quiet(cx: &mut AsyncWindowContext) {
    let started = Instant::now();
    loop {
        let before = usage().cpu_ms;
        cx.background_executor().timer(Duration::from_secs(1)).await;
        if usage().cpu_ms - before < 50.0 || started.elapsed() > LIMIT {
            return;
        }
    }
}

struct Run {
    view: Entity<Pad>,
    path: PathBuf,
    process: Instant,
    stage: Instant,
    before: Usage,
    len: usize,
    promoted: bool,
    rows: Vec<Value>,
}

pub(super) fn start(view: Entity<Pad>, path: PathBuf, process: Instant, w: &Window) {
    w.on_next_frame(move |w, cx| {
        let (before, stage) = (usage(), Instant::now());
        view.update(cx, |pad, cx| pad.open(path.clone(), w, cx));
        let run = Run {
            view,
            path,
            process,
            stage,
            before,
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

    fn restart(&mut self) {
        (self.before, self.stage) = (usage(), Instant::now());
    }

    fn mark(&mut self, name: &str, extra: Value) {
        let now = usage();
        self.rows.push(json!({
            "stage": name,
            "ms": self.stage.elapsed().as_secs_f64() * 1000.0,
            "process_ms": self.process.elapsed().as_secs_f64() * 1000.0,
            "cpu_ms": now.cpu_ms - self.before.cpu_ms,
            "process_cpu_ms": now.cpu_ms,
            "instructions": now.instructions - self.before.instructions,
            "footprint": now.footprint,
            "peak_footprint": now.peak_footprint,
            "peak_rss": now.peak_rss,
            "extra": extra,
        }));
    }

    // Whether the document is a read-only page and the length of its text, once it is
    // active and focused. A file above the limit for full editing is edited in ranges.
    fn document(&self, w: &Window, cx: &App) -> Option<(bool, usize)> {
        let pad = self.view.read(cx);
        let tab = pad.tabs.get(pad.active)?;
        let source = tab.file.as_ref()?;
        let wanted = source.path() == self.path && !tab.reading;
        let focused = tab.editor.focus_handle(cx).is_focused(w);
        (wanted && focused).then(|| (source.read_only_page(), tab.editor.read(cx).text().len()))
    }

    // Wait for the document to become active, focused and editable (or paged).
    fn ready(mut self, w: &mut Window, cx: &mut App) {
        if self.stage.elapsed() > LIMIT {
            return self.fail("Timed out waiting for the document", cx);
        }
        match self.document(w, cx) {
            Some((paged, len)) if !(self.promoted && paged) => {
                self.len = len;
                let name = if self.promoted { "promoted" } else { "opened" };
                self.mark(name, json!({"paged": paged, "bytes": len}));
                // The caller changes the file on disk only from here on.
                std::fs::write(crate::test_dir().join("opened"), "").expect("tell the caller");
                if requested("accessibility") {
                    accessible::text(w);
                }
                if requested("reopen") {
                    reopen::start(self, w, cx)
                } else if requested("operations") {
                    if paged {
                        self.promote(w, cx)
                    } else {
                        operate::start(self, w, cx)
                    }
                } else if paged {
                    self.settle(w, cx)
                } else if requested("wrap") {
                    // People turn it on in a document they see, beside its line numbers.
                    w.on_next_frame(move |w, cx| self.wrap(w, cx))
                } else {
                    self.edit(w, cx)
                }
            }
            _ => w.on_next_frame(move |w, cx| self.ready(w, cx)),
        }
    }

    fn promote(mut self, w: &mut Window, cx: &mut App) {
        self.promoted = true;
        self.restart();
        self.view.update(cx, |pad, cx| pad.edit_large_file(w, cx));
        self.ready(w, cx);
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
        let (start, before) = (usage().instructions, Instant::now());
        let handled = press("x", w, cx);
        let dispatch = before.elapsed().as_micros();
        let instructions = usage().instructions - start;
        let renders = RENDERS.get() - renders;
        let text = editor.read(cx).text();
        if !handled || text.len() != self.len + 1 || text.byte(0) != b'x' {
            return self.fail("The document did not accept the first key", cx);
        }
        w.on_next_frame(move |w, cx| {
            self.mark(
                "edited",
                json!({
                    "dispatch_us": dispatch,
                    "dispatch_instructions": instructions,
                    "renders": renders,
                }),
            );
            self.typing(Vec::with_capacity(KEYS), RENDERS.get(), w, cx);
        });
    }

    // Keep the time until a key is handled and until its callback, and the
    // instructions it took to handle it. One key needs one redraw.
    fn typing(
        mut self,
        mut keys: Vec<(u128, u128, u64)>,
        renders: u32,
        w: &mut Window,
        cx: &mut App,
    ) {
        let wanted = std::env::var("NRR_PROBE_KEYS")
            .ok()
            .and_then(|n| n.parse().ok());
        if keys.len() == wanted.unwrap_or(KEYS) {
            let renders = RENDERS.get() - renders;
            self.mark("typed", json!({"keys_us": keys, "renders": renders}));
            return self.undo(0, w, cx);
        }
        let (start, before) = (usage().instructions, Instant::now());
        press("y", w, cx);
        let dispatch = before.elapsed().as_micros();
        let instructions = usage().instructions - start;
        w.on_next_frame(move |w, cx| {
            keys.push((dispatch, before.elapsed().as_micros(), instructions));
            self.typing(keys, renders, w, cx);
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
        press("cmd-z", w, cx);
        w.on_next_frame(move |w, cx| self.undo(count + 1, w, cx));
    }

    // The watcher polls every two seconds. Include its verdict and any
    // background syntax work, recovery writes and memory released meanwhile.
    fn settle(mut self, w: &mut Window, cx: &mut App) {
        let wait = if requested("quick") { 300 } else { 5_000 };
        let task = cx.background_executor().timer(Duration::from_millis(wait));
        w.spawn(cx, async move |cx| {
            task.await;
            if requested("syntax") {
                quiet(cx).await;
            }
            let _ = cx.update(|w, cx| {
                let pad = self.view.read(cx);
                let Some(tab) = pad.tabs.get(pad.active) else {
                    return self.fail("The document was closed during the probe", cx);
                };
                let warning = tab.external;
                let paged = tab.file.as_ref().is_some_and(Source::read_only_page);
                let described =
                    requested("accessibility").then(|| accessible::matches(&tab.editor, w, cx));
                self.mark(
                    "settled",
                    json!({"warning": warning, "described": described}),
                );
                self.save();
                if paged && !self.promoted {
                    return self.promote(w, cx);
                }
                if requested("syntax") {
                    return self.pauses(w, cx);
                }
                self.draft(w, cx);
            });
        })
        .detach();
    }

    // Stop after every key for long enough that a deferred parse starts.
    fn pauses(mut self, w: &mut Window, cx: &mut App) {
        self.restart();
        w.spawn(cx, async move |cx| {
            for _ in 0..PAUSES {
                let _ = cx.update(|w, cx| press("p", w, cx));
                cx.background_executor()
                    .timer(Duration::from_millis(300))
                    .await;
            }
            quiet(cx).await;
            let _ = cx.update(|w, cx| {
                self.mark("paused", json!({}));
                self.draft(w, cx);
            });
        })
        .detach();
    }

    // Leave the document unsaved until a recovery file with its text is on disk.
    fn draft(mut self, w: &mut Window, cx: &mut App) {
        let file = rspad::paths::data_in(&crate::test_dir()).join("session-v1.json");
        let edited = SystemTime::now();
        press("z", w, cx);
        self.restart();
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
            let _ = cx.update(|w, cx| {
                if !written(self.len) {
                    return self.fail("Recovery did not save the draft", cx);
                }
                self.mark("draft", json!({}));
                self.save();
                if requested("restore") {
                    // The caller kills this process and starts another one.
                    return;
                }
                #[cfg(feature = "syntax")]
                if requested("syntax") {
                    return self.verify(w, cx);
                }
                if requested("accessibility") {
                    return accessible::start(self, w, cx);
                }
                let pad = self.view.read(cx);
                let file = pad.tabs[pad.active].file.as_ref();
                if file.is_some_and(Source::editing_window) {
                    return self.ranges(w, cx);
                }
                cx.quit();
            });
        })
        .detach();
    }

    // Files above the limit for full editing are edited in ranges. Change the last
    // one as well and save both. The caller changes its copy in the same way.
    fn ranges(mut self, w: &mut Window, cx: &mut App) {
        self.view
            .update(cx, |pad, cx| pad.navigate(paging::Direction::Last, w, cx));
        w.spawn(cx, async move |cx| {
            self.unoccupied(cx).await;
            let _ = cx.update(|w, cx| {
                let end = ["cmd-down", "ctrl-end"][usize::from(cfg!(target_os = "linux"))];
                press(end, w, cx);
                press("w", w, cx);
                self.restart();
                self.view
                    .update(cx, |pad, cx| pad.save(SaveMode::Save, w, cx));
            });
            self.unoccupied(cx).await;
            let _ = cx.update(|_, cx| {
                let pad = self.view.read(cx);
                if pad.tabs[pad.active].dirty() {
                    return self.fail("The ranges were not saved", cx);
                }
                self.mark("saved", json!({}));
                self.save();
                cx.quit();
            });
        })
        .detach();
    }

    // Wait until the active document is neither read nor saved.
    async fn unoccupied(&self, cx: &mut AsyncWindowContext) {
        let started = Instant::now();
        while started.elapsed() < LIMIT {
            cx.background_executor()
                .timer(Duration::from_millis(5))
                .await;
            let busy = cx.update(|_, cx| {
                let pad = self.view.read(cx);
                let tab = &pad.tabs[pad.active];
                tab.reading || tab.saving
            });
            if !busy.unwrap_or(true) {
                return;
            }
        }
    }

    // Close a block, type a comment above it and compare the result with a
    // parse of the whole text. The block is hidden while the comment is open.
    #[cfg(feature = "syntax")]
    fn verify(mut self, w: &mut Window, cx: &mut App) {
        use gpui_kit::component::highlighter::{syntect_code, syntect_folds, syntect_styles};
        let pad = self.view.read(cx);
        let editor = pad.tabs[pad.active].editor.clone();
        let id = self.path.extension().and_then(|e| e.to_str());
        let id = id.expect("a language").to_owned();
        self.stage = Instant::now();
        w.spawn(cx, async move |cx| {
            quiet(cx).await;
            let row = cx.update(|_, cx| {
                editor.update(cx, |state, cx| {
                    let row = state.fold_candidates().first()?.start_line;
                    state.set_folded(row, true, cx).then_some(row)
                })
            });
            let row = row.ok().flatten();
            let mut kept = row.is_some();
            for keys in [["/", "*"], ["*", "/"]] {
                let _ = cx.update(|w, cx| keys.map(|key| press(key, w, cx)));
                quiet(cx).await;
                kept &= cx
                    .update(|_, cx| {
                        let map = editor.read(cx).display_map();
                        row.is_some_and(|row| map.is_folded_at(row))
                    })
                    .unwrap_or_default();
            }
            let _ = cx.update(|_, cx| {
                let state = editor.read(cx);
                let theme = &gpui_kit::component::Theme::global(cx).highlight_theme;
                let text = state.text().to_string();
                let colors = state.nrr_runs(0..text.len(), theme.as_ref())
                    == syntect_styles(&id, &text, theme.as_ref());
                let folds = syntect_code(&id, &text)
                    .is_some_and(|code| state.fold_candidates() == syntect_folds(&code));
                let typed = text.lines().next().is_some_and(|l| l.contains("/**/"));
                self.mark(
                    "verified",
                    json!({"typed": typed, "kept": kept, "colors": colors, "folds": folds}),
                );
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
