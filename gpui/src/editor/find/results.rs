//! Keep the last completed result set independent of the modeless Find dialog.
//! Row indices are stable across folds and still point to revision-checked hits.
use super::*;
use chrome::Colors;
use gpui_kit::component::{
    menu::{ContextMenuExt, PopupMenuItem},
    tooltip::Tooltip,
};
mod clipboard;
mod paths;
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
    wrapped: Option<ListState>,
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
        if let Some(state) = &self.wrapped {
            if state.item_count() != self.view.len() {
                state.reset(self.view.len());
            }
        } else {
            self.wrapped = Some(ListState::new(
                self.view.len(),
                ListAlignment::Top,
                px(120.),
            ));
        }
    }
    fn reveal_cursor(&self) {
        self.scroll
            .scroll_to_item(self.cursor, ScrollStrategy::Nearest);
        if let Some(state) = &self.wrapped
            && !self.view.is_empty()
        {
            state.scroll_to_reveal_item(self.cursor)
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
        self.reveal_cursor();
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

    fn copy_rows(&self, all: bool) -> Vec<Row> {
        let range = if all {
            0..self.rows.len()
        } else {
            self.scope()
        };
        let mut rows = self.rows[range].to_vec();
        if self.one_per_line {
            rows.dedup_by(|a, b| a.target == b.target && a.hit.line == b.hit.line);
        }
        rows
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
        updated.reveal_cursor();
        *self = updated;
    }
}

impl Pad {
    fn results_command(&mut self, command: &str, w: &mut Window, cx: &mut Context<Self>) {
        self.restore_find_after_refine();
        let r = &mut self.results;
        match command {
            "copy" | "copy-all" | "lines" => {
                let rows = r.copy_rows(command == "copy-all");
                self.copy_results(rows, command == "lines", cx);
            }
            "paths" | "open-paths" => self.result_paths(command == "open-paths", w, cx),
            "clear" => {
                self.result_copy = None;
                *r = Results {
                    visible: true,
                    ..Default::default()
                };
            }
            "purge" => self.change_settings(
                settings::Change::PurgeResults(!self.settings.prefs.purge_results),
                w,
                cx,
            ),
            "wrap" => self.change_settings(
                settings::Change::WrapResults(!self.settings.prefs.wrap_results),
                w,
                cx,
            ),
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
                r.reveal_cursor()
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
            "c" if e.keystroke.modifiers.secondary(cx) => "copy",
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
        let wrap = self.settings.prefs.wrap_results && matches!(entry, Entry::Hit(..));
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
            .min_h(px(22.))
            .when(!wrap, |s| s.h(px(22.)))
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
                    .font_family(chrome::typeface(self.settings.prefs.font, cx))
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
                            .when(!wrap, |d| d.truncate())
                            .when(wrap, |d| d.whitespace_normal())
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
                .child(match (chrome::viewport(w).width < px(600.), id) {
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
        let wrap = self.settings.prefs.wrap_results;
        let purge = self.settings.prefs.purge_results;
        let body = if let Some(state) = results.wrapped.as_ref().filter(|_| wrap) {
            gpui::list(
                state.clone(),
                cx.processor(move |p, i: usize, _, cx| p.result_row(i, c, cx)),
            )
            .flex_1()
            .min_h_0()
            .w_full()
            .into_any_element()
        } else {
            uniform_list(
                "search-results",
                results.view.len(),
                cx.processor(move |p, range: Range<usize>, _, cx| {
                    range.map(|i| p.result_row(i, c, cx)).collect::<Vec<_>>()
                }),
            )
            .track_scroll(&results.scroll)
            .flex_1()
            .min_h_0()
            .w_full()
            .into_any_element()
        };
        Some(
            div()
                .id("results-panel")
                .track_focus(&self.results_focus)
                .on_key_down(cx.listener(Self::results_key))
                .flex()
                .flex_col()
                .flex_shrink_0()
                .h(px(201.).min(chrome::viewport(w).height * 0.29))
                .border_t_1()
                .border_color(rgb(c.line))
                .bg(rgb(c.bg))
                .child(header)
                .child(body)
                .context_menu(move |menu, _, _| {
                    let view = target.clone();
                    let menu = [
                        ("Copy", "copy"),
                        ("Copy Selected Line(s)", "lines"),
                        ("Copy all results", "copy-all"),
                        ("Copy Selected Pathname(s)", "paths"),
                        ("Open Selected Pathname(s)", "open-paths"),
                        ("Delete from results", "delete"),
                        ("Clear all results", "clear"),
                        ("Purge for every search", "purge"),
                        ("Word wrap long lines in results", "wrap"),
                        ("Collapse all", "collapse"),
                        ("Expand all", "expand"),
                    ]
                    .into_iter()
                    .fold(menu, |menu, (name, command)| {
                        let target = target.clone();
                        let item = PopupMenuItem::new(tr(name));
                        let item = match command {
                            "wrap" => item.checked(wrap),
                            "purge" => item.checked(purge),
                            _ => item,
                        };
                        menu.item(item.on_click(move |_, w, cx| {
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
    pub(super) fn hit(path: &str) -> Row {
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
    fn copy_uses_whole_line_not_trimmed_search_preview() {
        let line = format!("  {} trailing  ", "🦀".repeat(220));
        let path = std::env::temp_dir().join(format!("nrr-copy-{}.txt", std::process::id()));
        std::fs::write(&path, format!("first\r\n{line}\r\nlast")).unwrap();
        let (source, text) = super::Source::open(&path).unwrap();
        let mut row = hit(path.to_str().unwrap());
        let query = super::Query::new("🦀", super::Mode::Literal, true, false).unwrap();
        row.hit = query.hits(&text, 0..text.len(), 1).pop().unwrap();
        assert!(row.hit.preview.len() < line.len());
        row.hit.stamp = Some(source.stamp().into());
        let r = Results::new(vec![row], "🦀".into(), false, "", true);
        let rows = r.copy_rows(false);
        let copy =
            || super::clipboard::format_rows(&rows, vec![super::refine::Contents::Disk], false);
        let copied = copy().unwrap();
        std::fs::write(&path, "changed").unwrap();
        assert!(copy().is_err());
        std::fs::remove_file(path).unwrap();
        assert_eq!(copied, format!("file.txt:2: {line}\n"));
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
        assert_eq!(r.copy_rows(false).len(), 1);
        assert_eq!(r.copy_rows(true).len(), 2);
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
    fn purge_detaches_both_history_directions() {
        let page = |name: &str| Results::new(vec![hit(name)], name.into(), false, "", true);
        let mut r = page("one");
        r.start_search(page("two"), false);
        r.history(true);
        assert!(r.next.is_some());
        r.start_search(page("three"), true);
        assert!(r.next.is_none() && r.previous.is_none());
        assert_eq!(r.needle, "three");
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
