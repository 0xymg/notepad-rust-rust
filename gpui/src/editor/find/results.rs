//! Keep the last completed result set independent of the modeless Find dialog.
//! Row indices are stable across folds and still point to revision-checked hits.
use super::*;
use chrome::Colors;
use gpui_kit::component::{
    menu::{ContextMenuExt, PopupMenuItem},
    tooltip::Tooltip,
};
mod refine;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Entry {
    Search,
    File(usize),
    Hit(usize, usize),
}

struct Group {
    range: Range<usize>,
    folded: bool,
}

#[derive(Default)]
pub(in crate::editor) struct Results {
    pub(in crate::editor) visible: bool,
    rows: Vec<Row>,
    one_per_line: bool,
    groups: Vec<Group>,
    view: Vec<Entry>,
    current: Option<usize>,
    summary: String,
    limited: bool,
    previous: Option<Box<Results>>,
    folded: bool,
    scroll: UniformListScrollHandle,
}

impl Results {
    pub(super) fn new(
        rows: Vec<Row>,
        needle: String,
        limited: bool,
        scan_summary: &str,
        one_per_line: bool,
    ) -> Self {
        let mut groups = Vec::new();
        let mut start = 0;
        // Both the project search and tab search return contiguous file runs.
        for run in rows.chunk_by(|a, b| a.target == b.target) {
            groups.push(Group {
                range: start..start + run.len(),
                folded: false,
            });
            start += run.len();
        }
        let count = rows.len();
        let files = groups.len();
        let unit = if count == 1 { "hit" } else { "hits" };
        let more = if limited { " · limit reached" } else { "" };
        let suffix = if files == 1 { "" } else { "s" };
        let summary = format!(
            "Search “{}”  ({count} {unit} in {files} file{suffix}{more}{scan_summary})",
            needle.chars().take(160).collect::<String>()
        );
        let mut results = Self {
            rows,
            one_per_line,
            groups,
            summary,
            limited,
            visible: count > 0,
            ..Default::default()
        };
        results.rebuild();
        results
    }
    fn rebuild(&mut self) {
        self.view.clear();
        self.view.push(Entry::Search);
        if !self.folded {
            for (i, g) in self.groups.iter().enumerate() {
                self.view.push(Entry::File(i));
                if !g.folded {
                    let mut start = g.range.start;
                    while start < g.range.end {
                        let mut end = start + 1;
                        while self.one_per_line
                            && end < g.range.end
                            && self.rows[end].hit.line == self.rows[start].hit.line
                        {
                            end += 1;
                        }
                        self.view.push(Entry::Hit(start, end));
                        start = end;
                    }
                }
            }
        }
    }
    fn adjacent(&self, back: bool) -> Option<usize> {
        let n = self.rows.len();
        if n == 0 {
            return None;
        }
        Some(match (self.current, back) {
            (None, false) => 0,
            (None, true) => n - 1,
            (Some(i), true) => (i + n - 1) % n,
            (Some(i), false) => (i + 1) % n,
        })
    }
    pub(super) fn select(&mut self, index: usize) -> Option<Row> {
        let row = self.rows.get(index)?.clone();
        self.current = Some(index);
        self.visible = true;
        self.folded = false;
        self.groups
            .iter_mut()
            .find(|g| g.range.contains(&index))?
            .folded = false;
        self.rebuild();
        let pos = self
            .view
            .iter()
            .position(|&v| matches!(v,Entry::Hit(start,end) if (start..end).contains(&index)))?;
        self.scroll.scroll_to_item(pos, ScrollStrategy::Nearest);
        Some(row)
    }
}

impl Pad {
    pub(in crate::editor) fn toggle_results(&mut self, cx: &mut Context<Self>) {
        self.reveal_panels();
        self.restore_find_after_refine();
        self.results.visible = !self.results.visible;
        if !self.results.visible && self.find.as_ref().is_some_and(|p| p.collapsed) {
            self.close_search(cx);
        }
        cx.notify();
    }
    pub(in crate::editor) fn next_result(
        &mut self,
        back: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(i) = self.results.adjacent(back) {
            self.jump(i, w, cx);
        } else {
            self.status = i18n::labels(self.settings.prefs.turkish)("No search results").into();
            cx.notify();
        }
    }

    fn result_row(&self, i: usize, c: Colors, cx: &Context<Self>) -> AnyElement {
        let r = &self.results;
        let Some(&entry) = r.view.get(i) else {
            return div().into_any_element();
        };
        let base = div()
            .id(("result-entry", i))
            .w_full()
            .h(px(22.))
            .flex()
            .items_center()
            .role(Role::Button)
            .cursor_pointer()
            .gap_1()
            .pr_2()
            .hover(move |d| d.bg(rgb(c.line)));
        let (label, folded, indent) = match entry {
            Entry::Search => (r.summary.clone(), r.folded, 5.),
            Entry::File(group) => {
                let g = &r.groups[group];
                (
                    format!("{}  ({})", r.rows[g.range.start].label, g.range.len()),
                    g.folded,
                    21.,
                )
            }
            Entry::Hit(start, end) => {
                let current = r.current.filter(|i| (start..end).contains(i));
                let index = current.unwrap_or(start);
                let row = &r.rows[index];
                let selected = current.is_some();
                let suffix = if end - start > 1 {
                    format!(" ({}/{})", index - start + 1, end - start)
                } else {
                    String::new()
                };
                let next = if selected && index + 1 < end {
                    index + 1
                } else {
                    start
                };
                return base
                    .pl(px(40.))
                    .font_family(self.settings.prefs.font.name())
                    .aria_label(format!("{} line {}", row.label, row.hit.line))
                    .aria_selected(selected)
                    .when(selected, |s| s.bg(rgb(c.line)))
                    .child(
                        div()
                            .text_color(rgb(c.muted))
                            .child(format!("Line {}{suffix}: ", row.hit.line)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(row.hit.preview.clone()),
                    )
                    .on_click(cx.listener(move |p, _, w, cx| p.jump(next, w, cx)))
                    .into_any_element();
            }
        };
        base.aria_label(label.clone())
            .pl(px(indent))
            .when(entry == Entry::Search, |s| {
                s.bg(rgb(c.soft)).font_weight(FontWeight::SEMIBOLD)
            })
            .child(
                div()
                    .size(px(13.))
                    .border_1()
                    .rounded_sm()
                    .border_color(rgb(c.muted))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(if folded { "+" } else { "−" }),
            )
            .child(div().flex_1().truncate().child(label.clone()))
            .tooltip(move |w, cx| Tooltip::new(label.clone()).build(w, cx))
            .on_click(cx.listener(move |p, _, _, cx| {
                let r = &mut p.results;
                if let Entry::File(group) = entry {
                    if let Some(g) = r.groups.get_mut(group) {
                        g.folded = !g.folded;
                    }
                } else {
                    r.folded = !r.folded;
                }
                r.rebuild();
                cx.notify();
            }))
            .into_any_element()
    }
    pub(in crate::editor) fn find_results(
        &self,
        c: Colors,
        w: &Window,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let results = &self.results;
        if !results.visible {
            return None;
        }
        let tr = i18n::labels(self.settings.prefs.turkish);
        let target = cx.weak_entity();
        let action = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(tr(label))
                .cursor_pointer()
                .px_1()
                .hover(move |d| d.bg(rgb(c.line)))
                .child(tr(label))
        };
        let header = div()
            .flex()
            .items_center()
            .h(px(26.))
            .px_2()
            .gap_2()
            .border_b_1()
            .border_color(rgb(c.line))
            .bg(rgb(c.soft))
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::MEDIUM)
                    .min_w_0()
                    .truncate()
                    .child(tr("Search results")),
            )
            .when(results.previous.is_some(), |s| {
                s.child(
                    action("back-results", "Previous results")
                        .on_click(cx.listener(|p, _, _, cx| p.previous_results(cx))),
                )
            })
            .when(!results.rows.is_empty(), |s| {
                s.child(
                    action("find-results", "Find in results…")
                        .on_click(cx.listener(|p, _, w, cx| p.find_in_results(w, cx))),
                )
            })
            .when_some(
                self.find.as_ref().filter(|s| s.collapsed).map(|p| p.tab),
                |s, tab| {
                    s.child(
                        action("edit-search", "Edit search")
                            .on_click(cx.listener(move |p, _, w, cx| p.show_find(tab, w, cx))),
                    )
                },
            )
            .child(
                div()
                    .id("close-results")
                    .role(Role::Button)
                    .aria_label(tr("Close results"))
                    .cursor_pointer()
                    .px_1()
                    .hover(move |d| d.bg(rgb(c.line)))
                    .child("×")
                    .on_click(cx.listener(|p, _, _, cx| p.toggle_results(cx))),
            );
        let body = uniform_list(
            "search-results",
            results.view.len(),
            cx.processor(move |p, range: Range<usize>, _, cx| {
                range.map(|i| p.result_row(i, c, cx)).collect::<Vec<_>>()
            }),
        )
        .track_scroll(&results.scroll)
        .flex_1()
        .min_h_0()
        .w_full();
        Some(
            div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .h(px(201.).min(w.viewport_size().height * 0.29))
                .border_t_1()
                .border_color(rgb(c.line))
                .bg(rgb(c.bg))
                .child(header)
                .child(body)
                .context_menu(move |menu, _, _| {
                    let view = target.clone();
                    menu.item(
                        PopupMenuItem::new(tr("Find in these search results…")).on_click(
                            move |_, w, cx| {
                                let _ = view.update(cx, |pad, cx| pad.find_in_results(w, cx));
                            },
                        ),
                    )
                })
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Entry, Hit, Results, Row, Target};
    fn hit(path: &str) -> Row {
        Row {
            label: "file.txt".into(),
            target: Target::Disk(path.into()),
            hit: Hit {
                range: 0..1,
                line: 1,
                preview: "x".into(),
                stamp: None,
                disk_offsets: false,
                encoding_hint: None,
            },
        }
    }
    #[test]
    fn folders_with_equal_filenames_are_distinct_and_navigation_reveals_hits() {
        let mut r = Results::new(
            vec![hit("/a/file.txt"), hit("/a/file.txt"), hit("/b/file.txt")],
            "x".into(),
            false,
            " · skipped 1 unreadable or changed",
            true,
        );
        assert!(r.summary.contains("skipped 1 unreadable"));
        assert_eq!(r.groups.len(), 2);
        assert_eq!(r.adjacent(true), Some(2));
        r.folded = true;
        r.groups[1].folded = true;
        r.rebuild();
        assert_eq!(r.view, [Entry::Search]);
        assert!(r.select(2).is_some());
        assert_eq!(r.view.last(), Some(&Entry::Hit(2, 3)));
        assert_eq!(r.adjacent(false), Some(0));
        r.select(0);
        assert_eq!(r.adjacent(true), Some(2));
    }
    #[test]
    fn grouped_hits_preserve_forward_reverse_and_wrap() {
        let mut rows = vec![hit("file"); 3];
        for (i, row) in rows.iter_mut().enumerate() {
            row.hit.range = i * 4..i * 4 + 3;
        }
        let mut r = Results::new(rows, "abc".into(), false, "", true);
        assert_eq!(r.view.len(), 3);
        for (back, i) in [
            (false, 0),
            (false, 1),
            (false, 2),
            (false, 0),
            (true, 2),
            (true, 1),
        ] {
            let at = r.adjacent(back).unwrap();
            assert_eq!(r.select(at).unwrap().hit.range.start, i * 4);
            assert_eq!(r.view.last(), Some(&Entry::Hit(0, 3)));
        }
        r.one_per_line = false;
        r.rebuild();
        assert_eq!(r.view.len(), 5);
        assert_eq!(r.adjacent(true), Some(0));
    }
    #[test]
    fn no_hits_is_safe_in_either_direction() {
        let r = Results::default();
        assert!(r.adjacent(false).is_none());
        assert!(r.adjacent(true).is_none());
    }
}
