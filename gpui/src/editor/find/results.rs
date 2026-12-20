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
    next: Option<Box<Results>>,
    needle: String,
    scan_summary: String,
    cursor: usize,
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
            needle,
            scan_summary: scan_summary.into(),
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
        self.cursor = pos;
        self.scroll.scroll_to_item(pos, ScrollStrategy::Nearest);
        Some(row)
    }
}

impl Results {
    fn history(&mut self, back: bool) {
        let Some(mut page) = (if back {
            self.previous.take()
        } else {
            self.next.take()
        }) else {
            return;
        };
        let old = Box::new(std::mem::take(self));
        if back {
            page.next = Some(old)
        } else {
            page.previous = Some(old)
        }
        page.visible = true;
        *self = *page;
    }

    fn set_collapsed(&mut self, folded: bool) {
        self.folded = false;
        for g in &mut self.groups {
            g.folded = folded
        }
        self.cursor = 0;
        self.rebuild();
    }

    fn scope(&self) -> Range<usize> {
        match self.view.get(self.cursor) {
            Some(Entry::File(i)) => self.groups[*i].range.clone(),
            Some(Entry::Hit(a, b)) => *a..*b,
            _ => 0..self.rows.len(),
        }
    }

    fn copy_text(&self, all: bool) -> String {
        use std::fmt::Write;
        let range = if all {
            0..self.rows.len()
        } else {
            self.scope()
        };
        let mut out = String::new();
        let mut last = None;
        for row in &self.rows[range] {
            let key = (&row.target, row.hit.line);
            if self.one_per_line && last == Some(key) {
                continue;
            }
            last = Some(key);
            let _ = writeln!(out, "{}:{}: {}", row.label, row.hit.line, row.hit.preview);
        }
        out
    }

    fn remove_selection(&mut self) {
        if self.cursor == 0 {
            let (prev, next) = (self.previous.take(), self.next.take());
            if let Some(mut page) = prev {
                page.next = next;
                *self = *page
            } else if let Some(page) = next {
                *self = *page
            } else {
                *self = Self::default()
            }
            self.visible = true;
            return;
        }
        let removed = self.scope();
        let folded: std::collections::HashSet<_> = self
            .groups
            .iter()
            .filter(|g| g.folded)
            .map(|g| self.rows[g.range.start].target.clone())
            .collect();
        let mut rows = std::mem::take(&mut self.rows);
        rows.drain(removed.clone());
        let mut updated = Self::new(
            rows,
            std::mem::take(&mut self.needle),
            self.limited,
            &self.scan_summary,
            self.one_per_line,
        );
        updated.previous = self.previous.take();
        updated.next = self.next.take();
        updated.visible = true;
        updated.current = self.current.and_then(|i| {
            if i < removed.start {
                Some(i)
            } else if i >= removed.end {
                Some(i - removed.len())
            } else {
                None
            }
        });
        for g in &mut updated.groups {
            g.folded = folded.contains(&updated.rows[g.range.start].target)
        }
        updated.rebuild();
        updated.cursor = self.cursor.min(updated.view.len() - 1);
        updated
            .scroll
            .scroll_to_item(updated.cursor, ScrollStrategy::Nearest);
        *self = updated;
    }
}

impl Pad {
    fn results_command(&mut self, command: &str, w: &mut Window, cx: &mut Context<Self>) {
        self.restore_find_after_refine();
        let r = &mut self.results;
        match command {
            "copy" | "copy-all" => {
                let text = r.copy_text(command == "copy-all");
                if !text.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(text))
                }
            }
            "delete" => r.remove_selection(),
            "collapse" | "expand" => r.set_collapsed(command == "collapse"),
            "back" | "forward" => r.history(command == "back"),
            "close" => {
                self.toggle_results(w, cx);
                return;
            }
            "up" | "down" | "home" | "end" => {
                let last = r.view.len().saturating_sub(1);
                r.cursor = match command {
                    "up" => r.cursor.saturating_sub(1),
                    "down" => (r.cursor + 1).min(last),
                    "end" => last,
                    _ => 0,
                };
                r.scroll.scroll_to_item(r.cursor, ScrollStrategy::Nearest)
            }
            "enter" | "left" | "right" => match r.view.get(r.cursor).copied() {
                Some(Entry::Hit(a, _)) if command == "enter" => {
                    self.jump(a, w, cx);
                    return;
                }
                Some(Entry::Hit(a, _)) => {
                    if let Some(pos) = r.view[..r.cursor]
                        .iter()
                        .rposition(|v| matches!(v, Entry::File(_)))
                    {
                        r.cursor = pos;
                    }
                    r.current = Some(a);
                }
                Some(entry) => {
                    let flag = match entry {
                        Entry::File(i) => &mut r.groups[i].folded,
                        _ => &mut r.folded,
                    };
                    *flag = if command == "enter" {
                        !*flag
                    } else {
                        command == "left"
                    };
                    r.rebuild();
                }
                None => {}
            },
            _ => return,
        }
        self.results_focus.focus(w, cx);
        cx.notify()
    }

    fn results_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let command = match e.keystroke.key.as_str() {
            "c" if e.keystroke.modifiers.platform => "copy",
            "delete" | "backspace" => "delete",
            "escape" => "close",
            k @ ("up" | "down" | "home" | "end" | "left" | "right" | "enter") => k,
            _ => return,
        };
        w.prevent_default();
        cx.stop_propagation();
        self.results_command(command, w, cx)
    }

    pub(in crate::editor) fn toggle_results(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.reveal_panels();
        self.restore_find_after_refine();
        self.results.visible = !self.results.visible;
        if !self.results.visible && self.find.as_ref().is_some_and(|p| p.collapsed) {
            self.close_search(cx);
        }
        if self.results.visible {
            self.results_focus.focus(w, cx)
        } else if let Some(tab) = self.tabs.get(self.active) {
            tab.editor.focus_handle(cx).focus(w, cx)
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
        let line = i18n::labels(self.settings.prefs.turkish)("Line");
        let Some(&entry) = r.view.get(i) else {
            return div().into_any_element();
        };
        let base = div()
            .id(("result-entry", i))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |p, _, w, cx| {
                    p.results.cursor = i;
                    p.results_focus.focus(w, cx);
                    cx.notify()
                }),
            )
            .when(i == r.cursor, |s| s.bg(rgb(c.line)))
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
            Entry::Search => {
                let summary = if self.settings.prefs.turkish {
                    let limit = if r.limited {
                        " · sınıra ulaşıldı"
                    } else {
                        ""
                    };
                    format!(
                        "Ara “{}”  ({} dosyada {} eşleşme{limit}{})",
                        r.needle.chars().take(160).collect::<String>(),
                        r.groups.len(),
                        r.rows.len(),
                        r.scan_summary
                    )
                } else {
                    r.summary.clone()
                };
                (summary, r.folded, 5.)
            }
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
                    .aria_label(format!("{} {line} {}", row.label, row.hit.line))
                    .aria_selected(selected)
                    .when(selected, |s| s.bg(rgb(c.line)))
                    .child(
                        div()
                            .text_color(rgb(c.muted))
                            .child(format!("{line} {}{suffix}: ", row.hit.line)),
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
            .on_click(cx.listener(move |p, _, w, cx| {
                p.results_focus.focus(w, cx);
                let r = &mut p.results;
                r.cursor = i;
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
                .child(match (w.viewport_size().width < px(600.), id) {
                    (true, "back-results") => "‹",
                    (true, "forward-results") => "›",
                    _ => tr(label),
                })
        };
        let header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .min_h(px(26.))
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
                    action("back-results", "Previous results").on_click(cx.listener(
                        |p, _, w, cx| {
                            p.previous_results(cx);
                            p.results_focus.focus(w, cx)
                        },
                    )),
                )
            })
            .when(results.next.is_some(), |s| {
                s.child(
                    action("forward-results", "Next results")
                        .on_click(cx.listener(|p, _, w, cx| p.results_command("forward", w, cx))),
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
                    .on_click(cx.listener(|p, _, w, cx| p.toggle_results(w, cx))),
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
                .id("results-panel")
                .track_focus(&self.results_focus)
                .on_key_down(cx.listener(Self::results_key))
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
                    let menu = [
                        ("Copy", "copy"),
                        ("Copy all results", "copy-all"),
                        ("Delete from results", "delete"),
                        ("Collapse all", "collapse"),
                        ("Expand all", "expand"),
                    ]
                    .into_iter()
                    .fold(menu, |menu, (name, command)| {
                        let target = target.clone();
                        menu.item(PopupMenuItem::new(tr(name)).on_click(move |_, w, cx| {
                            let _ = target.update(cx, |p, cx| p.results_command(command, w, cx));
                        }))
                    });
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
    fn result_history_copies_deletes_and_restores_folded_groups() {
        let mut r = Results::new(
            vec![hit("a"), hit("a"), hit("b")],
            "first".into(),
            false,
            "",
            true,
        );
        r.select(0);
        assert_eq!(r.copy_text(false), "file.txt:1: x\n");
        assert_eq!(r.copy_text(true).lines().count(), 2);
        r.remove_selection();
        assert_eq!(r.rows.len(), 1);
        r.set_collapsed(true);
        r.push_search(Results::new(
            vec![hit("c")],
            "second".into(),
            false,
            "",
            false,
        ));
        r.history(true);
        assert_eq!(r.view.len(), 2);
        r.history(false);
        assert_eq!(r.needle, "second");
        r.remove_selection();
        assert_eq!(r.needle, "first");
        assert!(r.next.is_none());
        r.set_collapsed(false);
        assert_eq!(r.view.len(), 3);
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
