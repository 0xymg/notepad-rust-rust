//! Open a document, edit it, undo and close it, again and again. The memory in
//! use after each round shows whether a closed document is released.
use super::*;

const ROUNDS: usize = 12;

/// Bytes in live heap allocations.
fn heap() -> usize {
    // SAFETY: the calls only read the counters of the allocator.
    #[cfg(target_os = "macos")]
    return unsafe { libc::mstats() }.bytes_used;
    #[cfg(target_os = "linux")]
    {
        let info = unsafe { libc::mallinfo2() };
        info.uordblks + info.hblkhd
    }
}

async fn wait(cx: &mut AsyncWindowContext, ready: impl Fn(&mut Window, &mut App) -> bool) -> bool {
    let started = Instant::now();
    while started.elapsed() < LIMIT {
        if cx.update(&ready).unwrap_or_default() {
            return true;
        }
        cx.background_executor()
            .timer(Duration::from_millis(5))
            .await;
    }
    false
}

// The length of the text and the heap with the document open and once it is
// closed, or the step that failed.
async fn round(run: &Run, cx: &mut AsyncWindowContext) -> Result<[usize; 3], &'static str> {
    let _ = cx.update(|w, cx| {
        if run.document(w, cx).is_none() {
            let path = run.path.clone();
            run.view.update(cx, |pad, cx| pad.open(path, w, cx));
        }
    });
    if !wait(cx, |w, cx| run.document(w, cx).is_some()).await {
        return Err("Timed out opening the document again");
    }
    // Does nothing unless the document is paged.
    let _ = cx.update(|w, cx| run.view.update(cx, |pad, cx| pad.edit_large_file(w, cx)));
    if !wait(cx, |w, cx| run.document(w, cx).is_some_and(|d| !d.0)).await {
        return Err("Timed out waiting for full editing");
    }
    let len = cx.update(|w, cx| run.document(w, cx).map_or(0, |d| d.1));
    let len = len.unwrap_or_default();
    let _ = cx.update(|w, cx| press("x", w, cx));
    if !wait(cx, |w, cx| run.document(w, cx) == Some((false, len + 1))).await {
        return Err("The document did not accept a key");
    }
    let open = heap();
    let _ = cx.update(|w, cx| press("cmd-z", w, cx));
    if !wait(cx, |w, cx| run.document(w, cx) == Some((false, len))).await {
        return Err("Undo did not restore the document");
    }
    let _ = cx.update(|w, cx| press("cmd-w", w, cx));
    if !wait(cx, |w, cx| run.document(w, cx).is_none()).await {
        return Err("The document did not close");
    }
    quiet(cx).await;
    Ok([len, open, heap()])
}

pub(super) fn start(mut run: Run, w: &mut Window, cx: &mut App) {
    w.spawn(cx, async move |cx| {
        let mut heaps = Vec::with_capacity(ROUNDS);
        let mut failed = None;
        while heaps.len() < ROUNDS && failed.is_none() {
            match round(&run, cx).await {
                Ok(heap) => heaps.push(heap),
                Err(step) => failed = Some(step),
            }
        }
        let _ = cx.update(|_, cx| {
            if let Some(step) = failed {
                return run.fail(step, cx);
            }
            run.mark("closed", json!({ "heaps": heaps }));
            run.save();
            cx.quit();
        });
    })
    .detach();
}
