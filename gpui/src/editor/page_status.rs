use super::*;
use rspad::page_lines::PageLines;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[derive(Default)]
pub(super) struct Status {
    index: PageLines,
    key: Option<(EntityId, String, u64, i64)>,
    pub first: Option<u64>,
    cancel: Option<Arc<AtomicBool>>,
}

impl Status {
    fn stop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
    }
}

impl Drop for Status {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Pad {
    pub(super) fn refresh_page_line(&mut self, cx: &mut Context<Self>) {
        let source = self
            .tabs
            .get(self.active)
            .filter(|tab| !tab.following())
            .and_then(|tab| tab.file.as_ref())
            .filter(|source| source.page().is_some());
        let Some(tab) = self.tabs.get(self.active) else {
            self.page_status.stop();
            self.page_status.key = None;
            return;
        };
        let editor = tab.editor.clone();
        let next = source.map(|f| {
            (
                editor.entity_id(),
                f.stamp().to_owned(),
                f.page().unwrap().start,
                f.preceding_line_delta(),
            )
        });
        if self.page_status.key == next {
            return;
        }
        self.page_status.stop();
        self.page_status.key = next;
        self.page_status.first = None;
        editor.update(cx, |state, cx| state.nrr_line_base(0, cx));
        let Some(file) = source.cloned() else { return };
        if file.page().unwrap().index == 0 && file.page().unwrap().start <= 3 {
            self.page_status.first = Some(1);
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.page_status.cancel = Some(stop.clone());
        let mut index = self.page_status.index.clone();
        let delay = cx
            .background_executor()
            .timer(std::time::Duration::from_millis(300));
        cx.spawn(async move |view, cx| {
            delay.await;
            if stop.load(Ordering::Relaxed) {
                return;
            }
            let cancelled = stop.clone();
            let (first, index) = cx
                .background_spawn(async move {
                    let first = index
                        .first_line(&file, || cancelled.load(Ordering::Relaxed))
                        .map(|n| n.saturating_add_signed(file.preceding_line_delta()).max(1));
                    (first, index)
                })
                .await;
            if stop.load(Ordering::Relaxed) {
                return;
            }
            let _ = view.update(cx, |pad, cx| {
                if let Some(first) = first {
                    editor.update(cx, |state, cx| {
                        state.nrr_line_base(first.saturating_sub(1) as usize, cx)
                    });
                    pad.page_status.first = Some(first);
                    pad.page_status.index = index;
                    cx.notify();
                }
            });
        })
        .detach();
    }
}
