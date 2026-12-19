use super::*;
use gpui_kit::component::diff::{Diff, DiffFile, DiffMode, DiffState};
use similar::TextDiff;
use std::time::Duration;

const MAX_BYTES: usize = 2 * 1024 * 1024;
const MAX_LINES: usize = 50_000;

#[derive(Default)]
pub(super) struct Panes {
    pair: Option<[EntityId; 2]>,
    pub review: Option<Entity<DiffState>>,
    pending: Option<Task<()>>,
}

impl Panes {
    pub fn select(&mut self, old: EntityId, next: EntityId) {
        self.review = None;
        self.pending = None;
        if let Some(pair) = &mut self.pair
            && !pair.contains(&next)
        {
            let slot = usize::from(pair[1] == old);
            pair[slot] = next;
        }
    }

    pub fn comparing(&self) -> bool {
        self.pending.is_some() || self.review.is_some()
    }

    pub fn split(&self) -> bool {
        self.pair.is_some()
    }

    pub fn remove(&mut self, id: EntityId) -> Option<EntityId> {
        self.review = None;
        self.pending = None;
        let [left, right] = self.pair?;
        if left != id && right != id {
            return None;
        }
        self.pair = None;
        Some(if left == id { right } else { left })
    }
}

fn differences(left: &str, right: &str) -> Result<Vec<DiffFile>, String> {
    if left == right {
        return Ok(Vec::new());
    }
    if [left, right]
        .iter()
        .any(|text| text.len() > MAX_BYTES || text.lines().take(MAX_LINES + 1).count() > MAX_LINES)
    {
        return Err("Comparison is limited to 2 MiB and 50,000 lines per tab.".into());
    }
    // Unified patch writers normalize CRLF. Make carriage returns visible,
    // escaping literal markers as well, so line-ending changes survive.
    let visible = |s: &str| s.replace('␛', "␛␛").replace('␍', "␛␍").replace('\r', "␍");
    let (left, right) = (visible(left), visible(right));
    let diff = TextDiff::configure()
        .timeout(Duration::from_secs(2))
        .diff_lines(&left, &right);
    // Keep user-provided filenames out of patch syntax, show them in the toolbar.
    let patch = diff
        .unified_diff()
        .context_radius(3)
        .header("a/document", "b/document")
        .to_string();
    DiffFile::parse(&patch).map_err(|e| e.to_string())
}

impl Pad {
    pub(super) fn pane_indices(&self) -> Option<[usize; 2]> {
        let [left, right] = self.panes.pair?;
        let locate = |id| self.tabs.iter().position(|t| t.editor.entity_id() == id);
        Some([locate(left)?, locate(right)?])
    }

    pub(super) fn split(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.panes.split() {
            self.panes = Panes::default();
            self.select(self.active, w, cx);
            return;
        }
        if self.tabs.len() == 1 {
            self.insert(None, String::new(), w, cx);
        }
        let other = self.active.checked_sub(1).unwrap_or(1);
        let pair = if self.active == 0 {
            [0, other]
        } else {
            [other, self.active]
        };
        self.panes.pair = Some(pair.map(|i| self.tabs[i].editor.entity_id()));
        self.select(self.active, w, cx);
    }

    pub(super) fn focus_other(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some([a, b]) = self.pane_indices() {
            self.select(if self.active == a { b } else { a }, w, cx);
        }
    }

    pub(super) fn exit_review(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.select(self.active, w, cx);
    }

    pub(super) fn compare(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.dismiss_tools();
        self.library.close();
        if self.panes.comparing() {
            self.exit_review(w, cx);
            return;
        }
        if self.tabs.len() < 2 {
            self.status = "Open two tabs to compare".into();
            cx.notify();
            return;
        }
        if !self.panes.split() {
            self.split(w, cx);
        }
        let Some(pair) = self.pane_indices() else {
            return;
        };
        if pair
            .iter()
            .any(|&i| self.tabs[i].file.as_ref().and_then(Source::page).is_some())
        {
            self.status = "Comparison requires two editable tabs".into();
            cx.notify();
            return;
        }
        if self.map.take().is_some() {
            self.frame.dirty = true;
        }
        self.stop_recording();
        self.find = None;
        let revisions = pair.map(|i| self.tabs[i].revision);
        let [left, right] = pair.map(|i| self.tabs[i].editor.read(cx).text().clone());
        self.status = "Comparing…".into();
        let task = cx.background_spawn(async move {
            if left.len() > MAX_BYTES || right.len() > MAX_BYTES {
                return Err("Comparison is limited to 2 MiB per tab.".into());
            }
            differences(&left.to_string(), &right.to_string())
        });
        self.panes.pending = Some(cx.spawn_in(w, async move |view, cx| {
            let result = task.await;
            let _ = view.update_in(cx, |p, w, cx| {
                p.panes.pending = None;
                if p.pane_indices() != Some(pair) || pair.map(|i| p.tabs[i].revision) != revisions {
                    p.status = "Tabs changed. Compare again.".into();
                } else {
                    p.status = match result {
                        Err(e) => e,
                        Ok(files) if files.is_empty() => "No text differences".into(),
                        Ok(files) => {
                            let summary = format!(
                                "+{}   −{}    Read only",
                                files[0].additions(),
                                files[0].deletions()
                            );
                            let state =
                                cx.new(|cx| DiffState::new(files, cx).with_mode(DiffMode::Split));
                            state.focus_handle(cx).focus(w, cx);
                            p.panes.review = Some(state);
                            summary
                        }
                    };
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn content(
        &self,
        line: u32,
        soft: u32,
        muted: u32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let editor = |i: usize| {
            let tab = &self.tabs[i];
            Editor::new(&tab.editor)
                .readonly(tab.file.as_ref().and_then(Source::page).is_some())
                .bordered(false)
                .aria_label(if i == self.active {
                    "Document text"
                } else {
                    "Other document"
                })
                .font_family(self.settings.prefs.font.name())
                .text_size(px(self.settings.prefs.size.into()))
                .flex_1()
        };
        let Some(pair) = self.pane_indices() else {
            return editor(self.active).into_any_element();
        };
        if let Some(state) = &self.panes.review {
            let split = state.read(cx).mode() == DiffMode::Split;
            let button = |id: &'static str| {
                div()
                    .id(id)
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(move |style| style.bg(rgb(line)))
                    .child(id)
            };
            let name = |i: usize| self.tabs[i].title.as_str();
            return div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .px_2()
                        .h(px(32.))
                        .gap_1()
                        .bg(rgb(soft))
                        .child(div().flex_1().truncate().child(format!(
                            "{}    →    {}",
                            name(pair[0]),
                            name(pair[1])
                        )))
                        .child(button("Previous").on_click(cx.listener(|p, _, _, cx| {
                            if let Some(diff) = &p.panes.review {
                                diff.update(cx, |d, cx| d.previous_change(cx));
                            }
                        })))
                        .child(button("Next").on_click(cx.listener(|p, _, _, cx| {
                            if let Some(diff) = &p.panes.review {
                                diff.update(cx, |d, cx| d.next_change(cx));
                            }
                        })))
                        .child(
                            button(if split { "Unified" } else { "Side by side" }).on_click(
                                cx.listener(move |p, _, _, cx| {
                                    if let Some(diff) = &p.panes.review {
                                        diff.update(cx, |d, cx| {
                                            d.set_mode(
                                                if split {
                                                    DiffMode::Unified
                                                } else {
                                                    DiffMode::Split
                                                },
                                                cx,
                                            )
                                        });
                                    }
                                    cx.notify();
                                }),
                            ),
                        )
                        .child(
                            button("Done")
                                .on_click(cx.listener(|p, _, w, cx| p.exit_review(w, cx))),
                        ),
                )
                .child(
                    Diff::new(state)
                        .header_visible(false)
                        .syntax_highlight(false)
                        .flex_1()
                        .min_h_0(),
                )
                .into_any_element();
        }
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .children(pair.into_iter().enumerate().map(|(side, i)| {
                let tab = &self.tabs[i];
                let title = format!(
                    "{}{}{}",
                    if tab.dirty() { "●  " } else { "" },
                    tab.title,
                    if tab.file.as_ref().and_then(Source::page).is_some() {
                        "  ·  Read only"
                    } else {
                        ""
                    }
                );
                let mut pane = div()
                    .id(("pane", side))
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden();
                if side == 1 {
                    pane = pane.border_l_1().border_color(rgb(line));
                }
                let mut label = div()
                    .id(("pane-title", side))
                    .flex()
                    .items_center()
                    .h(px(27.))
                    .px_3()
                    .border_b_1()
                    .border_color(rgb(line))
                    .cursor_pointer()
                    .on_click(cx.listener(move |p, _, w, cx| p.select(i, w, cx)));
                if i != self.active {
                    label = label.text_color(rgb(muted)).bg(rgb(soft));
                }
                pane.child(label.child(div().truncate().child(title)))
                    .child(editor(i))
            }))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::differences;
    #[test]
    fn identical_and_empty() {
        assert!(differences("a", "a").unwrap().is_empty());
        let patch = differences("", "new").unwrap();
        assert_eq!((patch[0].additions(), patch[0].deletions()), (1, 0));
    }
    #[test]
    fn line_endings_and_patch_headers() {
        for (a, b) in [
            ("ab\r\n", "ab\n"),
            ("ab␍\n", "ab\r\n"),
            ("-- before\n", "++ after\n"),
            ("end", "end\n"),
        ] {
            let patch = differences(a, b).unwrap();
            assert_eq!(patch.len(), 1);
            assert_eq!((patch[0].additions(), patch[0].deletions()), (1, 1));
        }
    }

    #[test]
    fn unicode_and_multiple_changes() {
        let patch = differences("İzmir\na\nb\n🦀\n", "東京\na\nb\n!\n").unwrap();
        assert_eq!((patch[0].additions(), patch[0].deletions()), (2, 2));
        assert!(differences(&"x\n".repeat(50001), "a").is_err());
    }
}
