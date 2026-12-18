use super::*;
use input::{Input, InputState, RopeExt};
use rspad::search::{Hit, Mode, Query};
use std::ops::Range;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

const LIMIT: usize = 500;
#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Document,
    Page,
    Selection,
    Tabs,
    Folder,
}

#[derive(Clone)]
enum Target {
    Buffer(EntityId, u64, Option<(u64, bool)>),
    Paged(EntityId),
    Disk(PathBuf),
}

#[derive(Clone)]
struct Row {
    target: Target,
    label: String,
    hit: Hit,
}

pub(super) struct Panel {
    needle: Entity<InputState>,
    replacement: Entity<InputState>,
    scope: Scope,
    mode: Mode,
    case: bool,
    word: bool,
    folder: Option<PathBuf>,
    job: Option<Arc<AtomicBool>>,
    rows: Vec<Row>,
    message: String,
    _subscriptions: Vec<Subscription>,
}

impl Panel {
    fn reset(&mut self) {
        if let Some(flag) = self.job.take() {
            flag.store(true, Ordering::Relaxed);
        }
        self.rows.clear();
        self.message.clear();
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        self.reset();
    }
}

enum Output {
    Results(Vec<Row>, bool),
    Edit(EntityId, u64, Range<usize>, String, usize),
}

impl Pad {
    pub(super) fn show_find(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.dismiss_tools();
        self.library.close();
        if self.find.is_none() {
            let state = self.tabs[self.active].editor.read(cx);
            let selected = state.selected_range();
            let seed = if selected.len() <= 1024
                && !state.selected_text().to_string().contains(['\n', '\r'])
            {
                state.selected_text().to_string()
            } else {
                String::new()
            };
            let needle = cx.new(|cx| {
                InputState::new(w, cx)
                    .placeholder("Find")
                    .default_value(seed)
            });
            let replacement = cx.new(|cx| InputState::new(w, cx).placeholder("Replace with"));
            let on_query =
                cx.subscribe_in(
                    &needle,
                    w,
                    |pad, _, event: &InputEvent, w, cx| match event {
                        InputEvent::PressEnter { .. } => pad.search(false, w, cx),
                        InputEvent::Change => {
                            if let Some(panel) = &mut pad.find {
                                panel.reset();
                                cx.notify();
                            }
                        }
                        _ => {}
                    },
                );
            let on_replace = cx.subscribe(&replacement, |pad, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change)
                    && let Some(panel) = &mut pad.find
                    && panel.job.is_some()
                {
                    panel.reset();
                    cx.notify();
                }
            });
            self.find = Some(Panel {
                needle,
                replacement,
                scope: Scope::Document,
                mode: Mode::Literal,
                case: false,
                word: false,
                folder: None,
                job: None,
                rows: vec![],
                message: String::new(),
                _subscriptions: vec![on_query, on_replace],
            });
        }
        let field = &self.find.as_ref().unwrap().needle;
        field.update(cx, |state, cx| {
            state.focus(w, cx);
            state.select_all(w, cx);
        });
        cx.notify();
    }

    pub(super) fn hide_find(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.find = None;
        self.tabs[self.active].editor.focus_handle(cx).focus(w, cx);
        cx.notify();
    }

    fn folder_dialog(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Search Here".into()),
        });
        cx.spawn_in(w, async move |view, cx| {
            if let Ok(Ok(Some(paths))) = prompt.await
                && let Some(root) = paths.into_iter().next()
            {
                let _ = view.update_in(cx, |pad, w, cx| {
                    if let Some(panel) = &mut pad.find {
                        panel.reset();
                        panel.scope = Scope::Folder;
                        panel.folder = Some(root);
                        if !panel.needle.read(cx).value().is_empty() {
                            pad.search(false, w, cx);
                        }
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    fn search(&mut self, replace: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = &mut self.find else { return };
        panel.reset();
        cx.notify();
        let needle = panel.needle.read(cx).value().to_string();
        let mut scope = panel.scope;
        if scope == Scope::Page
            && self.tabs[self.active]
                .file
                .as_ref()
                .and_then(Source::page)
                .is_none()
        {
            scope = Scope::Document;
            panel.scope = scope;
        }
        let mode = panel.mode;
        let case = panel.case;
        let word = panel.word;
        let folder = panel.folder.clone();
        let replacement = panel.replacement.read(cx).value().to_string();
        let group = matches!(scope, Scope::Folder | Scope::Tabs);
        if replace
            && (group
                || self.tabs[self.active]
                    .file
                    .as_ref()
                    .and_then(Source::page)
                    .is_some())
        {
            panel.message = "Replace is limited to one editable document".into();
            return;
        }
        if needle.is_empty() {
            panel.message = "Enter a search term".into();
            return;
        }
        let mut buffers = vec![];
        if scope != Scope::Folder {
            for (i, t) in self.tabs.iter().enumerate() {
                if scope != Scope::Tabs && i != self.active {
                    continue;
                }
                let state = t.editor.read(cx);
                let range = if scope == Scope::Selection {
                    state.selected_range()
                } else {
                    0..state.text().len()
                };
                if scope == Scope::Selection && range.is_empty() {
                    panel.message = "Select text first".into();
                    return;
                }
                let page = t
                    .file
                    .as_ref()
                    .and_then(Source::page)
                    .map(|p| (p.index, p.extended));
                let stream = if page.is_some() && matches!(scope, Scope::Document | Scope::Tabs) {
                    t.file.clone()
                } else {
                    None
                };
                buffers.push((
                    t.editor.entity_id(),
                    t.revision,
                    page,
                    stream,
                    t.title.clone(),
                    state.text().clone(),
                    range,
                ));
            }
        }
        let stop = Arc::new(AtomicBool::new(false));
        panel.job = Some(stop.clone());
        panel.message = "Searching…".into();
        let check = stop.clone();
        let task = cx.background_spawn(async move {
            let query = Query::new(&needle, mode, case, word)?;
            let mut rows = vec![];
            let mut limited = false;
            if scope == Scope::Folder {
                let root = folder.ok_or("Choose a folder")?;
                let found = query.files(&root, || check.load(Ordering::Relaxed))?;
                limited = found.limited;
                for (path, hit) in found.rows {
                    let label = path
                        .strip_prefix(&root)
                        .unwrap_or(&path)
                        .display()
                        .to_string();
                    rows.push(Row {
                        target: Target::Disk(path),
                        label,
                        hit,
                    });
                }
            } else {
                for (id, revision, page, stream, label, rope, range) in buffers {
                    if check.load(Ordering::Relaxed) || rows.len() >= LIMIT {
                        break;
                    }
                    if let Some(source) = stream {
                        let found = query.paged(&source, LIMIT - rows.len(), || {
                            check.load(Ordering::Relaxed)
                        })?;
                        for hit in found {
                            rows.push(Row {
                                target: Target::Paged(id),
                                label: label.clone(),
                                hit,
                            });
                        }
                        continue;
                    }
                    let text = rope.to_string();
                    if replace {
                        let (output, count) = query.replace(&text[range.clone()], &replacement)?;
                        return Ok::<_, String>(Output::Edit(id, revision, range, output, count));
                    }
                    for hit in query.hits(&text, range, LIMIT - rows.len()) {
                        rows.push(Row {
                            target: Target::Buffer(id, revision, page),
                            label: label.clone(),
                            hit,
                        });
                    }
                }
            }
            Ok(Output::Results(rows, limited))
        });
        cx.spawn_in(w, async move |view, cx| {
            let outcome = task.await;
            let _ = view.update_in(cx, |pad, w, cx| {
                let Some(panel) = &mut pad.find else { return };
                if !panel
                    .job
                    .as_ref()
                    .is_some_and(|active| Arc::ptr_eq(active, &stop))
                {
                    return;
                }
                panel.job = None;
                panel.message = match outcome {
                    Err(e) => e.lines().next_back().unwrap_or("Search failed").into(),
                    Ok(Output::Results(rows, limited)) => {
                        let count = rows.len();
                        panel.rows = rows;
                        let unit = if scope == Scope::Folder {
                            "matching lines"
                        } else {
                            "matches"
                        };
                        format!(
                            "{count} {unit}{}",
                            if limited || count == LIMIT {
                                " · limit reached"
                            } else {
                                ""
                            }
                        )
                    }
                    Ok(Output::Edit(id, rev, range, output, count)) => {
                        let t = &pad.tabs[pad.active];
                        if t.editor.entity_id() != id
                            || t.revision != rev
                            || t.file.as_ref().and_then(Source::page).is_some()
                            || (scope == Scope::Selection
                                && t.editor.read(cx).selected_range() != range)
                        {
                            "Document or selection changed. Try again.".into()
                        } else {
                            if count > 0 {
                                let marks = t.marked_rows(cx);
                                let lines = t.editor.read(cx).text().lines_len();
                                t.editor.update(cx, |state, cx| {
                                    state.set_selected_range(range, cx);
                                    state.replace(output, w, cx);
                                    state.focus(w, cx);
                                });
                                if t.editor.read(cx).text().lines_len() == lines {
                                    t.set_marks(&marks, cx);
                                }
                            }
                            if count == 1 {
                                "1 replacement".into()
                            } else {
                                format!("{count} replacements")
                            }
                        }
                    }
                };
                cx.notify();
            });
        })
        .detach();
    }

    fn jump(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.find.as_ref().and_then(|s| s.rows.get(index)).cloned() else {
            return;
        };
        let destination = match row.target {
            Target::Paged(id) => {
                if let Some(i) = self.tabs.iter().position(|t| t.editor.entity_id() == id) {
                    self.select(i, w, cx);
                    self.load_page(None, Some(row.hit), w, cx);
                    return;
                }
                None
            }
            Target::Buffer(id, revision, page) => self.tabs.iter().position(|t| {
                t.editor.entity_id() == id
                    && t.revision == revision
                    && t.file
                        .as_ref()
                        .and_then(Source::page)
                        .map(|p| (p.index, p.extended))
                        == page
            }),
            Target::Disk(path) => {
                if let Some(i) = self
                    .tabs
                    .iter()
                    .position(|t| t.file.as_ref().is_some_and(|f| f.path() == path))
                {
                    Some(i)
                } else {
                    self.open_at(path, Some(row.hit), w, cx);
                    return;
                }
            }
        };
        if let Some(i) = destination {
            self.select(i, w, cx);
            self.highlight_hit(&row.hit, cx);
        } else {
            self.status = "Result changed. Run the search again.".into();
            cx.notify();
        }
    }

    pub(super) fn highlight_hit(&mut self, hit: &Hit, cx: &mut Context<Self>) {
        let t = &self.tabs[self.active];
        let text = t.editor.read(cx).text();
        if let Some(stamp) = &hit.stamp
            && (t.dirty() || t.file.as_ref().is_none_or(|file| file.stamp() != stamp))
        {
            self.status = "File changed. Search the open tab again.".into();
            cx.notify();
            return;
        }
        if hit.range.end <= text.len()
            && text.is_char_boundary(hit.range.start)
            && text.is_char_boundary(hit.range.end)
            && text.offset_to_position(hit.range.start).line as usize + 1 == hit.line
        {
            t.editor.update(cx, |state, cx| {
                state.set_selected_range(hit.range.clone(), cx)
            });
        } else {
            self.status = "Result moved or outside the current page".into();
        }
        cx.notify();
    }

    pub(super) fn find_panel(
        &self,
        soft: u32,
        line: u32,
        ink: u32,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let panel = self.find.as_ref()?;
        let button = |title: &'static str, selected: bool| {
            div()
                .id(title)
                .px_2()
                .py_1()
                .rounded_md()
                .flex_shrink_0()
                .cursor_pointer()
                .bg(rgb(if selected { ink } else { soft }))
                .text_color(rgb(if selected { soft } else { ink }))
                .hover(move |style| {
                    if selected {
                        style.opacity(0.85)
                    } else {
                        style.bg(rgb(line))
                    }
                })
                .child(title)
        };
        let group = matches!(panel.scope, Scope::Folder | Scope::Tabs);
        let paged = self.tabs[self.active]
            .file
            .as_ref()
            .and_then(Source::page)
            .is_some();
        let mut top = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .child(
                div().min_w(px(130.)).flex_1().child(
                    Input::new(&panel.needle)
                        .aria_label("Search pattern")
                        .cleanable(true),
                ),
            )
            .child(
                button("Case", panel.case).on_click(cx.listener(|p, _, _, cx| {
                    if let Some(s) = &mut p.find {
                        s.case = !s.case;
                        s.reset();
                        cx.notify();
                    }
                })),
            )
            .child(
                button("Word", panel.word).on_click(cx.listener(|p, _, _, cx| {
                    if let Some(s) = &mut p.find {
                        s.word = !s.word;
                        s.reset();
                        cx.notify();
                    }
                })),
            );
        for (name, mode) in [
            ("Literal", Mode::Literal),
            ("Escaped", Mode::Escaped),
            ("Regex", Mode::Regex),
        ] {
            top = top.child(button(name, panel.mode == mode).on_click(cx.listener(
                move |p, _, _, cx| {
                    if let Some(s) = &mut p.find {
                        s.mode = mode;
                        s.reset();
                        cx.notify();
                    }
                },
            )));
        }
        top = top
            .child(
                button(
                    if panel.job.is_some() {
                        "Stop"
                    } else {
                        "Find All"
                    },
                    true,
                )
                .on_click(cx.listener(|p, _, w, cx| {
                    if let Some(s) = &mut p.find
                        && s.job.is_some()
                    {
                        s.reset();
                        cx.notify();
                    } else {
                        p.search(false, w, cx);
                    }
                })),
            )
            .child(button("×", false).on_click(cx.listener(|p, _, w, cx| p.hide_find(w, cx))));
        let mut tools = div().flex().items_center().gap_1().flex_wrap();
        for (name, scope) in [
            (if paged { "All Pages" } else { "File" }, Scope::Document),
            ("Page", Scope::Page),
            ("Selection", Scope::Selection),
            ("Open Tabs", Scope::Tabs),
            ("Folder…", Scope::Folder),
        ] {
            if scope == Scope::Page && !paged {
                continue;
            }
            let active = panel.scope == scope
                || (!paged && panel.scope == Scope::Page && scope == Scope::Document);
            tools = tools.child(
                button(name, active).on_click(cx.listener(move |p, _, w, cx| {
                    if scope == Scope::Folder {
                        p.folder_dialog(w, cx);
                    } else if let Some(s) = &mut p.find {
                        s.reset();
                        s.scope = scope;
                        cx.notify();
                    }
                })),
            );
        }
        if !group && !paged {
            tools = tools
                .child(
                    div()
                        .flex_1()
                        .min_w(px(95.))
                        .child(Input::new(&panel.replacement).aria_label("Replace with")),
                )
                .child(
                    button("Replace All", false)
                        .on_click(cx.listener(|p, _, w, cx| p.search(true, w, cx))),
                );
        } else if panel.scope == Scope::Folder
            && let Some(path) = &panel.folder
        {
            tools = tools.child(div().flex_1().truncate().child(path.display().to_string()));
        }
        let mut body = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .bg(rgb(soft))
            .p_2()
            .gap_1()
            .border_b_1()
            .border_color(rgb(line))
            .child(top)
            .child(tools);
        if !panel.message.is_empty() {
            body = body.child(div().px_2().truncate().child(panel.message.clone()));
        }
        if !panel.rows.is_empty() {
            body = body.child(
                div()
                    .id("search-results")
                    .max_h(px(168.))
                    .overflow_y_scroll()
                    .children(panel.rows.iter().enumerate().map(|(i, row)| {
                        div()
                            .id(("search-result", i))
                            .px_2()
                            .py_1()
                            .truncate()
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(line)))
                            .child(format!(
                                "{}  ·  {}     {}",
                                row.label, row.hit.line, row.hit.preview
                            ))
                            .on_click(cx.listener(move |p, _, w, cx| p.jump(i, w, cx)))
                    })),
            );
        }
        Some(body)
    }
}
