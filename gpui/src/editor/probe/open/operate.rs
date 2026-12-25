//! Work on a whole document: search, replace, large edits, many cursors and a
//! save. Each operation starts once the process is idle and ends after the frame
//! that shows its result. Undo brings the original back after every edit but the
//! last replacement, which is saved for the caller to compare with its own.
use super::*;
use find::probe::Search;
use input::{EditorState, RopeExt as _};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

const TICK: Duration = Duration::from_millis(1);
const PASTED: usize = 10 * 1024 * 1024;
const CURSORS: usize = 1000;
const PAGES: usize = 60;

#[cfg(target_os = "macos")]
fn forget_peak() {
    unsafe extern "C" {
        fn proc_reset_footprint_interval(pid: libc::pid_t) -> libc::c_int;
    }
    // SAFETY: only resets a counter of this process.
    assert_eq!(unsafe { proc_reset_footprint_interval(libc::getpid()) }, 0);
}

/// The highest footprint since `forget_peak`.
#[cfg(target_os = "macos")]
fn peak() -> u64 {
    // SAFETY: the call initializes the structure it is given on success.
    unsafe {
        let mut info: libc::rusage_info_v4 = std::mem::zeroed();
        let status =
            libc::proc_pid_rusage(libc::getpid(), libc::RUSAGE_INFO_V4, (&raw mut info).cast());
        assert_eq!(status, 0, "process usage");
        info.ri_interval_max_phys_footprint
    }
}

#[cfg(target_os = "linux")]
fn forget_peak() {
    std::fs::write("/proc/self/clear_refs", "5").expect("reset the peak");
}

#[cfg(target_os = "linux")]
fn peak() -> u64 {
    usage().peak_footprint
}

struct Work {
    run: Run,
    editor: Entity<EditorState>,
    original: input::Rope,
    failed: Option<&'static str>,
}

impl Work {
    // `start` runs the operation. `check` returns nothing while it is under way
    // and then whether the result is right.
    async fn step(
        &mut self,
        name: &'static str,
        cx: &mut AsyncWindowContext,
        start: impl FnOnce(&mut Window, &mut App),
        check: impl Fn(&App) -> Option<bool>,
    ) {
        if self.failed.is_some() {
            return;
        }
        quiet(cx).await;
        forget_peak();
        self.run.restart();
        let _ = cx.update(start);
        let dispatch = self.run.stage.elapsed();
        let (mut stall, mut result) = (dispatch, None);
        let shown = Rc::new(Cell::new(false));
        while !shown.get() && self.run.stage.elapsed() < LIMIT {
            let tick = Instant::now();
            cx.background_executor().timer(TICK).await;
            let _ = cx.update(|w, cx| {
                if result.is_none() {
                    result = check(cx);
                    if result.is_some() {
                        // The first callback comes before the draw it waits for.
                        let shown = shown.clone();
                        w.on_next_frame(move |w, _| w.on_next_frame(move |_, _| shown.set(true)));
                    }
                }
            });
            stall = stall.max(tick.elapsed().saturating_sub(TICK));
        }
        let ms = |time: Duration| time.as_secs_f64() * 1000.0;
        self.run.mark(
            name,
            json!({
                "dispatch_ms": ms(dispatch),
                "stall_ms": ms(stall),
                "extra_peak": peak().saturating_sub(self.run.before.footprint),
            }),
        );
        let described = !requested("accessibility")
            || cx
                .update(|w, cx| accessible::matches(&self.editor, w, cx))
                .unwrap_or_default();
        if result != Some(true) || !described {
            self.failed = Some(name);
        }
    }

    async fn search(&mut self, name: &'static str, cx: &mut AsyncWindowContext, search: Search) {
        let (view, seen) = (self.run.view.clone(), self.run.view.clone());
        let editor = self.editor.clone();
        let expected = search.expected.clone();
        self.step(
            name,
            cx,
            move |w, cx| view.update(cx, |pad, cx| pad.probe_search(&search, w, cx)),
            move |cx| {
                let message = seen.read(cx).probe_message()?;
                let state = editor.read(cx);
                let found = state.nrr_found().map(|range| state.text().slice(range));
                Some(message == expected || found.is_some_and(|text| text == *expected))
            },
        )
        .await;
    }

    // Change the selection or the text, then wait for a document of `len` bytes.
    async fn edit(
        &mut self,
        name: &'static str,
        cx: &mut AsyncWindowContext,
        change: impl FnOnce(&mut EditorState, &mut Window, &mut Context<EditorState>),
        len: usize,
    ) {
        let (editor, changed) = (self.editor.clone(), self.editor.clone());
        self.step(
            name,
            cx,
            move |w, cx| editor.update(cx, |state, cx| change(state, w, cx)),
            move |cx| (changed.read(cx).text().len() == len).then_some(true),
        )
        .await;
    }

    async fn press(
        &mut self,
        name: &'static str,
        key: &'static str,
        cx: &mut AsyncWindowContext,
        select: impl FnOnce(&mut EditorState, &mut Context<EditorState>),
        len: usize,
    ) {
        let editor = self.editor.clone();
        let _ = cx.update(|w, cx| {
            editor.focus_handle(cx).focus(w, cx);
            editor.update(cx, select);
        });
        self.step(
            name,
            cx,
            move |w, cx| {
                press(key, w, cx);
            },
            move |cx| (editor.read(cx).text().len() == len).then_some(true),
        )
        .await;
    }

    async fn undo(&mut self, name: &'static str, cx: &mut AsyncWindowContext) {
        let len = self.original.len();
        self.press(name, "cmd-z", cx, |_, _| {}, len).await;
        let same = cx.update(|_, cx| *self.editor.read(cx).text() == self.original);
        if !same.unwrap_or_default() {
            self.failed.get_or_insert(name);
        }
    }

    async fn all(&mut self, cx: &mut AsyncWindowContext) {
        let len = self.original.len();
        // The lines are numbered and otherwise the same.
        let rows = self.original.lines_len() - 1;
        let line = len / rows;
        let last = format!("{:09} ", rows - 1);
        self.search("find_last", cx, Search::next(&last)).await;
        let near = Search::next("0123456789abcdef");
        self.search("find_next", cx, near.clone()).await;
        self.search("find_previous", cx, near.backward()).await;
        let count = Search::count("9abcdef 0123", 3 * rows);
        self.search("count", cx, count).await;
        let sevens = (0..rows).filter(|row| row % 10 == 7).count();
        let count = Search::count(r"^\d{8}7 ", sevens).regex();
        self.search("count_regex", cx, count).await;
        self.search("find_all", cx, Search::all(&last)).await;

        let middle = rows / 2 * line;
        for (name, at) in [("go_to_end", len), ("go_to_middle", middle)] {
            let go =
                move |state: &mut EditorState, _: &mut Window, cx: &mut Context<EditorState>| {
                    state.set_selected_range(at..at, cx);
                };
            self.edit(name, cx, go, len).await;
        }
        self.pages(cx).await;

        let pasted = self.original.slice(0..PASTED.min(len) / line * line);
        let pasted = pasted.to_string();
        let grown = len + pasted.len();
        let paste =
            move |state: &mut EditorState, w: &mut Window, cx: &mut Context<EditorState>| {
                state.set_selected_range(middle..middle, cx);
                state.replace(pasted, w, cx);
            };
        self.edit("insert_10_mib", cx, paste, grown).await;
        self.undo("undo_insert", cx).await;

        let half = rows / 4 * line..rows / 4 * 3 * line;
        let left = len - half.len();
        let select = move |state: &mut EditorState, cx: &mut Context<EditorState>| {
            state.set_selected_range(half, cx);
        };
        self.press("delete_half", "backspace", cx, select, left)
            .await;
        self.undo("undo_delete", cx).await;

        let place = move |state: &mut EditorState, cx: &mut Context<EditorState>| {
            state.set_selected_range(0..0, cx);
            for i in 1..CURSORS {
                let at = rows / CURSORS * i * line;
                state.add_selection(at..at, cx);
            }
        };
        self.press("type_at_1000", "x", cx, place, len + CURSORS)
            .await;
        self.undo("undo_1000", cx).await;

        let _ = cx.update(|_, cx| {
            self.editor
                .update(cx, |state, cx| state.set_selected_range(0..0, cx))
        });
        self.search("find_again", cx, Search::next(&last)).await;
        let replace = Search::replace_one(&last, "replaced ");
        self.search("replace_one", cx, replace).await;
        self.undo("undo_one", cx).await;
        let (needle, replacement) = ("00 0123456789abcdef", "00 replaced");
        let hundreds = rows.div_ceil(100);
        let replace = Search::replace_all(needle, replacement, hundreds);
        self.search("replace_all", cx, replace).await;
        self.undo("undo_all", cx).await;
        let shorter = len - hundreds * (needle.len() - replacement.len());
        self.press("redo_all", "cmd-shift-z", cx, |_, _| {}, shorter)
            .await;

        let (view, saved) = (self.run.view.clone(), self.run.view.clone());
        self.step(
            "save",
            cx,
            move |w, cx| view.update(cx, |pad, cx| pad.save(SaveMode::Save, w, cx)),
            move |cx| {
                let pad = saved.read(cx);
                let tab = &pad.tabs[pad.active];
                (!tab.saving).then(|| !tab.dirty())
            },
        )
        .await;
    }

    // Move through the text page by page, as fast as the frames come.
    async fn pages(&mut self, cx: &mut AsyncWindowContext) {
        type Frames = Rc<RefCell<Vec<(u128, u128)>>>;
        fn turn(frames: Frames, w: &mut Window, cx: &mut App) {
            if frames.borrow().len() == PAGES {
                return;
            }
            let before = Instant::now();
            press("pagedown", w, cx);
            let dispatch = before.elapsed().as_micros();
            w.on_next_frame(move |w, cx| {
                let frame = before.elapsed().as_micros();
                frames.borrow_mut().push((dispatch, frame));
                turn(frames, w, cx);
            });
        }
        let frames = Frames::default();
        let (first, seen) = (frames.clone(), frames.clone());
        let _ = cx.update(|w, cx| self.editor.focus_handle(cx).focus(w, cx));
        self.step(
            "60_pages",
            cx,
            move |w, cx| turn(first, w, cx),
            move |_| (seen.borrow().len() == PAGES).then_some(true),
        )
        .await;
        if let Some(row) = self.run.rows.last_mut() {
            row["extra"]["keys_us"] = json!(*frames.borrow());
        }
    }
}

pub(super) fn start(run: Run, w: &mut Window, cx: &mut App) {
    let pad = run.view.read(cx);
    let editor = pad.tabs[pad.active].editor.clone();
    let original = editor.read(cx).text().clone();
    let mut work = Work {
        run,
        editor,
        original,
        failed: None,
    };
    w.spawn(cx, async move |cx| {
        work.all(cx).await;
        let _ = cx.update(|_, cx| {
            if let Some(name) = work.failed {
                return work.run.fail(&format!("Wrong result of {name}"), cx);
            }
            work.run.save();
            cx.quit();
        });
    })
    .detach();
}
