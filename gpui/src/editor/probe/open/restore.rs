//! Start again after the application was killed while a document had one unsaved
//! key. The tab has to come back with that key and the text of the file.
use super::*;

/// Whether the caller has killed an earlier process of this profile.
pub(in crate::editor::probe) fn requested() -> bool {
    super::requested("killed")
}

// The unsaved text is the key and then the file.
fn restored(run: &Run, cx: &App) -> bool {
    let pad = run.view.read(cx);
    let tab = &pad.tabs[pad.active];
    let file = std::fs::read(&run.path).expect("read the document");
    let mut rest = file.as_slice();
    let mut text = tab.editor.read(cx).text().chunks();
    let key = text.next().and_then(|chunk| chunk.strip_prefix('z'));
    tab.dirty()
        && key.into_iter().chain(text).all(|chunk| {
            let same = rest.starts_with(chunk.as_bytes());
            rest = rest.get(chunk.len()..).unwrap_or_default();
            same
        })
        // A range of a large file is all that its tab holds.
        && (rest.is_empty() || tab.file.as_ref().is_some_and(Source::editing_window))
}

pub(in crate::editor::probe) fn start(
    view: Entity<Pad>,
    path: PathBuf,
    process: Instant,
    w: &mut Window,
    cx: &mut App,
) {
    // Everything since the launch counts.
    let nothing = Usage {
        cpu_ms: 0.0,
        instructions: 0,
        footprint: 0,
        peak_footprint: 0,
        peak_rss: 0,
    };
    let run = Run {
        view,
        path,
        process,
        stage: process,
        before: nothing,
        len: 0,
        promoted: false,
        rows: vec![],
    };
    wait(run, w, cx);
}

fn wait(mut run: Run, w: &mut Window, cx: &mut App) {
    if run.stage.elapsed() > LIMIT {
        return run.fail("Timed out waiting for the unsaved document", cx);
    }
    if run.document(w, cx).is_none() {
        return w.on_next_frame(move |w, cx| wait(run, w, cx));
    }
    run.mark("restored", json!({}));
    let same = restored(&run, cx);
    run.rows[0]["extra"] = json!({ "restored": same });
    run.save();
    cx.quit();
}
