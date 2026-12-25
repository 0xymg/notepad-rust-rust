use super::*;

/// The editor cursor uses UTF-8 bytes. Paged navigation and status both
/// report physical file bytes, including any BOM counted in the page start.
pub(super) fn disk_position(text: &input::Rope, cursor: usize, encoding: &str, start: u64) -> u64 {
    start
        + match encoding {
            "UTF-16 LE" | "UTF-16 BE" => text.byte_to_utf16_idx(cursor) as u64 * 2,
            "Windows-1252" | "Windows-1254" => text.byte_to_char_idx(cursor) as u64,
            _ => cursor as u64,
        }
}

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

#[cfg(test)]
mod position_tests {
    use super::{disk_position, input};
    #[test]
    fn go_to_and_status_use_physical_bytes_after_a_bom_and_surrogates() {
        let s = "İ🦀\r\n";
        let text = input::Rope::from(s);
        for enc in ["UTF-16 LE", "UTF-16 BE"] {
            assert_eq!(disk_position(&text, 0, enc, 2), 2);
            assert_eq!(disk_position(&text, s.len(), enc, 2), 12);
        }
        assert_eq!(disk_position(&text, s.len(), "UTF-8 BOM", 3), 11);
        let text = input::Rope::from("Şğ");
        assert_eq!(disk_position(&text, 4, "Windows-1254", 65536), 65538);
    }
}
