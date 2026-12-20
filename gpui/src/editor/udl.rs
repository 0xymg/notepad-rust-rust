//! User-defined languages share detection, highlighting and local completion.
use super::*;
use input::{Input, InputState};
use rspad::recovery::preferences::{UserLanguageGrammar, UserNumbers};
use std::collections::HashSet;
use std::path::Path;

mod advanced;
#[cfg(feature = "syntax")]
pub(super) mod grammar;
mod xml;
#[cfg(test)]
use xml::parse as from_xml;

pub(super) fn id(def: &UserLanguage) -> SharedString {
    format!("udl:{}", def.name).into()
}
pub(super) fn find<'a>(defs: &'a [UserLanguage], id: &str) -> Option<&'a UserLanguage> {
    let name = id.strip_prefix("udl:")?;
    defs.iter().find(|d| d.name == name)
}
pub(super) fn resolve(
    defs: &[UserLanguage],
    path: Option<&Path>,
    header: &str,
    manual: Option<&str>,
    paged: bool,
) -> SharedString {
    if paged || !cfg!(feature = "syntax") {
        return languages::PLAIN.into();
    }
    if let Some(name) = manual.filter(|v| *v != languages::AUTO) {
        if let Some(def) = find(defs, name) {
            return id(def);
        }
        if languages::mode(name).is_some() {
            return languages::resolve(languages::PLAIN, Some(name), false).into();
        }
    }
    if let Some(ext) = path.and_then(Path::extension).and_then(|e| e.to_str())
        && let Some(def) = defs.iter().find(|d| {
            d.extensions
                .split_whitespace()
                .any(|e| e.eq_ignore_ascii_case(ext))
        })
    {
        return id(def);
    }
    languages::detect(path, header).into()
}

// A new built-in may have the same name as a previously saved udl: mode.
// Continue to validate stored data and reject new name collisions on edit.
pub(super) fn restore_all(defs: Vec<UserLanguage>) -> Result<Vec<UserLanguage>, String> {
    validate_all(defs, None)
}

fn validate_all(
    mut defs: Vec<UserLanguage>,
    previous: Option<&[UserLanguage]>,
) -> Result<Vec<UserLanguage>, String> {
    let mut names = HashSet::new();
    let mut extensions = HashSet::new();
    for d in &mut defs {
        d.name = d.name.trim().to_owned();
        if d.name.is_empty() || d.name.chars().count() > 48 || d.name.chars().any(char::is_control)
        {
            return Err("Use a language name of 1–48 characters.".into());
        }
        if !names.insert(d.name.to_lowercase())
            || previous.is_some_and(|saved| !saved.iter().any(|old| old.name == d.name))
                && languages::MODES.iter().any(|m| {
                    m.label.eq_ignore_ascii_case(&d.name) || m.id.eq_ignore_ascii_case(&d.name)
                })
        {
            return Err(format!("{} is already in use.", d.name));
        }
        let mut clean = vec![];
        for part in d
            .extensions
            .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
            .filter(|s| !s.is_empty())
        {
            let ext = part
                .trim_start_matches("*.")
                .trim_start_matches('.')
                .to_ascii_lowercase();
            if ext.is_empty()
                || ext.len() > 40
                || !ext
                    .chars()
                    .all(|c| c.is_alphanumeric() || "_+-".contains(c))
            {
                return Err(format!("Invalid extension {part}"));
            }
            if !extensions.insert(ext.clone()) {
                return Err(format!("Duplicate custom extension .{ext}"));
            }
            clean.push(ext);
        }
        d.extensions = clean.join(" ");
        if d.block_start.is_empty() != d.block_end.is_empty() {
            return Err("Enter both block comment markers.".into());
        }
        for v in [
            &d.line_comment,
            &d.block_start,
            &d.block_end,
            &d.function_word,
        ] {
            if v.len() > 40 || v.chars().any(char::is_whitespace) {
                return Err("Use a single token per marker, up to 40 bytes.".into());
            }
        }
        d.keywords = d.keywords.split_whitespace().collect::<Vec<_>>().join(" ");
        if d.keywords.len() > 32768 || d.keywords.split_whitespace().count() > 2048 {
            return Err("Use at most 2,048 keywords and 32 KiB.".into());
        }
        if let Some(numbers) = &d.numbers {
            let tokens = numbers.lists.iter().flatten();
            if tokens.clone().count() > 4096
                || tokens.clone().map(String::len).sum::<usize>() > 64 * 1024
                || tokens.clone().any(|s| {
                    s.is_empty()
                        || s.len() > 256
                        || s.contains('\0')
                        || s.chars().any(char::is_whitespace)
                })
            {
                return Err(
                    "Use up to 4,096 number tokens of 1–256 bytes each and 64 KiB total.".into(),
                );
            }
        }
        #[cfg(feature = "syntax")]
        lexical::validate(d)?;
    }
    defs.sort_by_cached_key(|d| d.name.to_lowercase());
    Ok(defs)
}

pub(super) struct Designer {
    page: usize,
    fields: [Entity<InputState>; 7],
    number_fields: [Entity<InputState>; 7],
    decimal_separator: u8,
    original: Option<String>,
    ignore_case: bool,
    advanced: Option<advanced::Advanced>,
    confirm: bool,
    message: String,
}
const LABELS: [&str; 7] = [
    "Language name",
    "Extensions",
    "Keywords",
    "Line comment",
    "Block start",
    "Block end",
    "Function keyword",
];
const HINTS: [&str; 7] = [
    "My language",
    "abc xyz",
    "if else return",
    "//",
    "/*",
    "*/",
    "function",
];

impl Designer {
    fn new(d: UserLanguage, editing: bool, w: &mut Window, cx: &mut App) -> Self {
        let original = editing.then(|| d.name.clone());
        let decimal_separator = d.decimal_separator();
        let number_fields = std::array::from_fn(|i| {
            let value = d
                .numbers
                .as_ref()
                .map(|n| n.lists[i].join(" "))
                .unwrap_or_default();
            cx.new(|cx| InputState::new(w, cx).default_value(value))
        });
        let mut values = [
            d.name,
            d.extensions,
            d.keywords,
            d.line_comment,
            d.block_start,
            d.block_end,
            d.function_word,
        ]
        .into_iter();
        let fields = std::array::from_fn(|i| {
            cx.new(|cx| {
                InputState::new(w, cx)
                    .placeholder(HINTS[i])
                    .default_value(values.next().unwrap())
            })
        });
        fields[0].focus_handle(cx).focus(w, cx);
        Self {
            fields,
            number_fields,
            decimal_separator,
            page: 0,
            original,
            ignore_case: d.ignore_case,
            advanced: d.grammar.map(|g| advanced::Advanced::new(g, w, cx)),
            confirm: false,
            message: String::new(),
        }
    }
    fn read(&self, cx: &App) -> Result<UserLanguage, String> {
        let [
            name,
            extensions,
            keywords,
            line_comment,
            block_start,
            block_end,
            function_word,
        ] = self
            .fields
            .each_ref()
            .map(|f| f.read(cx).value().trim().to_owned());
        let lists = self.number_fields.each_ref().map(|f| {
            f.read(cx)
                .value()
                .split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        });
        let numbers = (self.decimal_separator != 0 || lists.iter().any(|v| !v.is_empty()))
            .then_some(UserNumbers {
                lists,
                decimal_separator: self.decimal_separator,
            });
        let mut grammar = self.advanced.as_ref().map(|a| a.read(cx)).transpose()?;
        if let Some(g) = &mut grammar {
            g.decimal_separator = self.decimal_separator;
        }
        let mut d = UserLanguage {
            name,
            numbers,
            extensions,
            keywords,
            line_comment,
            block_start,
            block_end,
            function_word,
            ignore_case: self.ignore_case,
            grammar,
        };
        if let Some(g) = &d.grammar {
            d.keywords = g
                .keywords
                .iter()
                .flatten()
                .cloned()
                .collect::<Vec<_>>()
                .join(" ");
            let marker = |i: usize| {
                g.comments[i]
                    .first()
                    .filter(|s| !s.chars().any(char::is_whitespace))
                    .cloned()
                    .unwrap_or_default()
            };
            d.line_comment = marker(0);
            d.block_start = marker(3);
            d.block_end = marker(4);
            if d.block_start.is_empty() || d.block_end.is_empty() {
                d.block_start.clear();
                d.block_end.clear()
            }
        }
        Ok(d)
    }
}
impl Pad {
    fn export_language(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.designer.as_mut() else {
            return;
        };
        let result = form
            .read(cx)
            .and_then(|d| validate_all(vec![d], None))
            .and_then(|defs| xml::export(&defs[0]));
        let data = match result {
            Ok(data) => data,
            Err(e) => {
                form.message = e;
                cx.notify();
                return;
            }
        };
        let field = form.fields[0].clone();
        let folder = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        let save = cx.prompt_for_new_path(&folder, Some("language.xml"));
        cx.spawn_in(w, async move |view, cx| {
            let Ok(Ok(Some(path))) = save.await else {
                return;
            };
            let result = cx
                .background_spawn(async move {
                    rspad::document::write_new_export(&path, data.as_bytes())
                })
                .await;
            let _ = view.update(cx, |pad, cx| {
                if let Some(form) = pad.designer.as_mut().filter(|d| d.fields[0] == field) {
                    form.message = result
                        .map(|_| "Language exported.".to_string())
                        .unwrap_or_else(|e| format!("Export failed · {e}"));
                    cx.notify();
                }
            });
        })
        .detach();
    }
    pub(super) fn design_language(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !cfg!(feature = "syntax") {
            return;
        }
        self.begin_dialog(w, cx);
        let mode = self.tabs[self.active].editor.read(cx).language_name();
        let current = find(&self.definitions, &mode);
        let mut form = Designer::new(
            current.cloned().unwrap_or_default(),
            current.is_some(),
            w,
            cx,
        );
        if let Some(error) = &self.language_error {
            form.message = format!("Could not load languages · {error}");
        }
        self.designer = Some(form);
        cx.notify();
    }
    fn import_language(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let dialog = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import UDL XML".into()),
        });
        let Some(field) = self.designer.as_ref().map(|d| d.fields[0].clone()) else {
            return;
        };
        cx.spawn_in(w, async move |view, cx| {
            let Ok(Ok(Some(paths))) = dialog.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let result = cx
                .background_spawn(async move {
                    use std::io::Read;
                    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
                    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
                        return Err("Choose a regular file.".into());
                    }
                    let mut bytes = Vec::new();
                    file.take(1024 * 1024 + 1)
                        .read_to_end(&mut bytes)
                        .map_err(|e| e.to_string())?;
                    if bytes.len() > 1024 * 1024 {
                        return Err("Choose a UDL file under 1 MiB.".into());
                    }
                    xml::parse_bytes(&bytes)
                })
                .await;
            let _ = view.update_in(cx, |p, w, cx| {
                if let Some(d) = &mut p.designer
                    && d.fields[0] == field
                {
                    match result {
                        Ok(def) => {
                            let original = p
                                .definitions
                                .iter()
                                .find(|stored| stored.name.eq_ignore_ascii_case(def.name.trim()))
                                .map(|stored| stored.name.clone());
                            *d = Designer::new(def, false, w, cx);
                            d.original = original;
                            d.message =
                                "Review the imported language and save it to enable its rules."
                                    .into();
                        }
                        Err(e) => d.message = e,
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn apply_definitions(
        &mut self,
        defs: Vec<UserLanguage>,
        change: Option<(&str, Option<SharedString>)>,
        cx: &mut Context<Self>,
    ) {
        self.definitions = defs;
        for t in &mut self.tabs {
            if let Some((old, new)) = &change
                && t.manual_language.as_deref() == Some(*old)
            {
                t.manual_language = new.clone();
            }
            let custom = t.editor.read(cx).language_name().starts_with("udl:");
            t.refresh_language(&self.definitions, self.settings.prefs, custom, cx);
        }
        self.frame.dirty = true;
        if let Some(panel) = self.outline.as_mut() {
            panel.invalidate();
        }
        cx.notify();
    }
    fn save_language(&mut self, delete: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.designer.as_mut() else {
            return;
        };
        if delete && !form.confirm {
            form.confirm = true;
            form.message = "Remove this definition from every tab?".into();
            cx.notify();
            return;
        }
        let old = form.original.clone();
        let def = match form.read(cx) {
            Ok(d) => d,
            Err(_) if delete => Default::default(),
            Err(e) => {
                form.message = e;
                cx.notify();
                return;
            }
        };
        let mut next = self.definitions.clone();
        next.retain(|d| Some(&d.name) != old.as_ref());
        if !delete {
            next.push(def.clone())
        }
        let result = validate_all(next, Some(&self.definitions)).and_then(|next| {
            if let Some(error) = &self.language_error {
                return Err(format!("Existing language file unreadable · {error}"));
            }
            let store = self
                .recovery
                .store
                .as_ref()
                .ok_or("Local settings are unavailable.")?;
            store.save_languages(&next).map_err(|e| e.to_string())?;
            Ok(next)
        });
        match result {
            Err(e) => {
                form.message = e;
                form.confirm = false;
                cx.notify();
            }
            Ok(next) => {
                let old = old.map(|name| format!("udl:{name}"));
                let change = old.as_deref().map(|s| (s, (!delete).then(|| id(&def))));
                for peer in self.peers(cx) {
                    peer.update(cx, |p, cx| {
                        p.apply_definitions(next.clone(), change.clone(), cx)
                    });
                }
                self.apply_definitions(next, change, cx);
                self.schedule(cx);
                self.close_tools(w, cx);
                self.status = if delete {
                    "Definition removed".into()
                } else {
                    format!("Saved {} · choose it in Language → User Defined", def.name)
                };
            }
        }
    }
    pub(super) fn designer_panel(
        &self,
        colors: chrome::Colors,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let form = self.designer.as_ref()?;
        let chrome::Colors {
            line,
            soft,
            bg,
            ink,
            muted,
        } = colors;
        let tr = i18n::labels(self.settings.prefs.turkish);
        let button = |label: &'static str| {
            div()
                .id(label)
                .role(Role::Button)
                .cursor_pointer()
                .rounded_md()
                .border_1()
                .border_color(rgb(line))
                .px_3()
                .py_1()
                .hover(move |s| s.bg(rgb(soft)))
                .child(tr(label))
        };
        let field = |i: usize| {
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .w(px(108.))
                        .flex_shrink_0()
                        .text_right()
                        .child(tr(LABELS[i])),
                )
                .child(
                    Input::new(&form.fields[i])
                        .aria_label(tr(LABELS[i]))
                        .flex_1(),
                )
        };
        let number_field = |i: usize| {
            let label = tr([
                "Prefix 1", "Prefix 2", "Extras 1", "Extras 2", "Suffix 1", "Suffix 2", "Range",
            ][i]);
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap_2()
                .child(div().w(px(108.)).flex_shrink_0().text_right().child(label))
                .child(
                    Input::new(&form.number_fields[i])
                        .aria_label(label)
                        .flex_1(),
                )
        };
        let list = div().id("definitions").flex().flex_wrap().gap_1().children(
            self.definitions.iter().enumerate().map(|(i, d)| {
                div()
                    .id(("def", i))
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .when(form.original.as_ref() == Some(&d.name), |s| {
                        s.bg(rgb(soft)).font_weight(FontWeight::SEMIBOLD)
                    })
                    .hover(move |s| s.bg(rgb(line)))
                    .child(d.name.clone())
                    .on_click(cx.listener(move |p, _, w, cx| {
                        if let Some(d) = p.definitions.get(i) {
                            p.designer = Some(Designer::new(d.clone(), true, w, cx));
                            cx.notify();
                        }
                    }))
            }),
        );
        let case_label = if form.ignore_case {
            "✓ Ignore case"
        } else {
            "Ignore case"
        };
        let case_toggle = button(case_label).on_click(cx.listener(|p, _, _, cx| {
            if let Some(d) = &mut p.designer {
                d.ignore_case = !d.ignore_case;
                cx.notify();
            }
        }));
        let hint = "Separate words with spaces. Custom extensions override built-in detection.";
        let head = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(field(0))
            .child(button("Create new…").on_click(cx.listener(|p, _, w, cx| {
                p.designer = Some(Designer::new(Default::default(), false, w, cx));
                cx.notify();
            })))
            .child(
                button("Save language")
                    .bg(rgb(ink))
                    .text_color(rgb(bg))
                    .hover(move |s| s.bg(rgb(ink)).opacity(0.85))
                    .on_click(cx.listener(|p, _, w, cx| p.save_language(false, w, cx))),
            )
            .when(form.original.is_some(), |s| {
                s.child(
                    button(if form.confirm {
                        "Confirm delete"
                    } else {
                        "Delete"
                    })
                    .on_click(cx.listener(|p, _, w, cx| p.save_language(true, w, cx))),
                )
            });
        let tabs = div()
            .id("language-tabs")
            .role(Role::TabList)
            .flex()
            .flex_wrap()
            .gap_1()
            .border_b_1()
            .border_color(rgb(line))
            .children(
                [
                    ("Keywords Lists", 0),
                    ("Comment & Number", 1),
                    ("Folding", 2),
                    ("Delimiters", 3),
                    ("Styles & Nesting", 4),
                ]
                .map(|(name, page)| {
                    div()
                        .id(name)
                        .role(Role::Tab)
                        .aria_label(tr(name))
                        .aria_selected(form.page == page)
                        .px_3()
                        .py_2()
                        .rounded_t_md()
                        .cursor_pointer()
                        .when(form.page == page, |s| {
                            s.bg(rgb(soft)).font_weight(FontWeight::MEDIUM)
                        })
                        .hover(move |s| s.bg(rgb(soft)))
                        .child(tr(name))
                        .on_click(cx.listener(move |p, _, w, cx| {
                            if let Some(form) = &mut p.designer {
                                form.page = page;
                                if page < 2 && form.advanced.is_none() {
                                    form.fields[if page == 1 { 3 } else { 2 }]
                                        .focus_handle(cx)
                                        .focus(w, cx)
                                }
                                cx.notify();
                            }
                        }))
                }),
            );
        let content = div()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .child(head)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(
                        button("Import XML…")
                            .on_click(cx.listener(|p, _, w, cx| p.import_language(w, cx))),
                    )
                    .child(
                        button("Export XML…")
                            .on_click(cx.listener(|p, _, w, cx| p.export_language(w, cx))),
                    )
                    .child(case_toggle)
                    .child(field(1)),
            )
            .when(!self.definitions.is_empty(), |s| s.child(list))
            .child(tabs)
            .when_some(form.advanced.as_ref(), |s, a| {
                s.child(a.panel(form.page, colors, tr, cx))
            })
            .when(form.advanced.is_none(), |s| {
                s.child(
                    button("Enable advanced rules").on_click(cx.listener(|p, _, w, cx| {
                        if let Some(d) = &mut p.designer
                            && let Ok(def) = d.read(cx)
                        {
                            d.advanced = Some(advanced::Advanced::new(xml::expand(&def), w, cx));
                            cx.notify()
                        }
                    })),
                )
            })
            .when(form.page == 1, |s| {
                s.when(form.advanced.is_none(), |s| {
                    s.child(field(3))
                        .child(div().flex().gap_2().child(field(4)).child(field(5)))
                })
                .child(
                    div()
                        .border_t_1()
                        .border_color(rgb(line))
                        .pt_2()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(tr("Numbers")),
                )
                .children([0, 2, 4].map(|i| {
                    div()
                        .flex()
                        .gap_2()
                        .child(number_field(i))
                        .child(number_field(i + 1))
                }))
                .child(number_field(6))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_wrap()
                        .gap_2()
                        .child(tr("Decimal separator"))
                        .children(
                            [("Dot", 0), ("Comma", 1), ("Both", 2)].map(|(label, index)| {
                                button(label)
                                    .when(form.decimal_separator == index, |el| {
                                        el.bg(rgb(soft)).font_weight(FontWeight::SEMIBOLD)
                                    })
                                    .on_click(cx.listener(move |p, _, _, cx| {
                                        if let Some(form) = &mut p.designer {
                                            form.decimal_separator = index;
                                            cx.notify();
                                        }
                                    }))
                            }),
                        ),
                )
                .child(
                    div()
                        .text_color(rgb(muted))
                        .child(tr("Separate number tokens with spaces.")),
                )
            })
            .when(form.page == 0, |s| {
                s.when(form.advanced.is_none(), |s| s.child(field(2)))
                    .child(field(6))
                    .child(div().text_color(rgb(muted)).child(tr(hint)))
            });
        let body = div()
            .id("language-form")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(content);
        let actions = div()
            .flex()
            .justify_end()
            .p_3()
            .border_t_1()
            .border_color(rgb(line))
            .child(button("Close").on_click(cx.listener(|p, _, w, cx| p.close_tools(w, cx))));
        let card = div()
            .flex()
            .flex_col()
            .w(px(736.))
            .max_w_full()
            .h(px(610.))
            .max_h_full()
            .rounded_lg()
            .shadow_lg()
            .bg(rgb(bg))
            .border_1()
            .border_color(rgb(line))
            .child(
                div()
                    .px_4()
                    .py_3()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(14.))
                    .border_b_1()
                    .border_color(rgb(line))
                    .child(tr("User Defined Language")),
            )
            .child(body)
            .when(!form.message.is_empty(), |el| {
                el.child(
                    div()
                        .px_4()
                        .py_2()
                        .bg(rgb(soft))
                        .child(i18n::message(&form.message, self.settings.prefs.turkish)),
                )
            })
            .child(actions);
        Some(self.dialog(card, cx))
    }
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "syntax")]
    use super::{Path, resolve};
    use super::{UserLanguage, from_xml};
    fn validate_all(defs: Vec<UserLanguage>) -> Result<Vec<UserLanguage>, String> {
        super::validate_all(defs, Some(&[]))
    }

    #[cfg(feature = "syntax")]
    #[test]
    fn new_builtin_preserves_existing_custom_modes() {
        let saved = vec![
            UserLanguage {
                name: "Scheme".into(),
                extensions: "scm".into(),
                ..Default::default()
            },
            UserLanguage {
                name: "Local".into(),
                extensions: "local".into(),
                ..Default::default()
            },
        ];
        assert!(validate_all(saved.clone()).is_err());
        let defs = super::restore_all(saved).unwrap();
        assert_eq!(defs.len(), 2);
        let path = Some(std::path::Path::new("source.scm"));
        assert_eq!(
            super::resolve(&defs, path, "", None, false).as_ref(),
            "udl:Scheme"
        );
        assert_eq!(
            super::resolve(&defs, path, "", Some("scheme"), false).as_ref(),
            "scheme"
        );
        assert!(super::validate_all(defs.clone(), Some(&defs)).is_ok());
        assert!(super::restore_all(vec![defs[0].clone(), defs[0].clone()]).is_err());
    }

    #[test]
    fn xml_conversion_and_conflicts() {
        let xml = r#"<NotepadPlus><UserLang name="TestLang" ext=".demo *.other"><Settings><Global caseIgnored="yes"/></Settings><KeywordLists><Keywords name="Comments">00// 01 02 03/* 04*/</Keywords><Keywords name="Keywords1">begin end</Keywords><Keywords name="Keywords2">true</Keywords></KeywordLists></UserLang></NotepadPlus>"#;
        let defs = validate_all(vec![from_xml(xml).unwrap()]).unwrap();
        let d = &defs[0];
        assert_eq!(d.extensions, "demo other");
        assert_eq!(d.keywords, "begin end true");
        assert_eq!(d.line_comment, "//");
        assert_eq!((&*d.block_start, &*d.block_end), ("/*", "*/"));
        assert!(d.ignore_case);
        assert!(
            validate_all(vec![
                d.clone(),
                UserLanguage {
                    name: "Also".into(),
                    extensions: "DEMO".into(),
                    ..Default::default()
                }
            ])
            .is_err()
        );
        assert!(from_xml("<NotepadPlus/>").is_err());
        assert!(from_xml("<N><UserLang/><UserLang/></N>").is_err());
        assert!(
            validate_all(vec![UserLanguage {
                name: "Rust".into(),
                ..Default::default()
            }])
            .is_err()
        );
    }

    #[test]
    fn bom_marked_utf16_preserves_non_ascii_keywords() {
        let xml = r#"<UserLang name="Exemple" ext="ex"><KeywordLists><Keywords name="Keywords1">début</Keywords></KeywordLists></UserLang>"#;
        let mut bytes = vec![0xff, 0xfe];
        bytes.extend(xml.encode_utf16().flat_map(u16::to_le_bytes));
        let def = super::xml::parse_bytes(&bytes).unwrap();
        assert_eq!(def.grammar.unwrap().keywords[0], ["début"]);
        bytes.push(0);
        assert!(super::xml::parse_bytes(&bytes).is_err());
    }
    #[cfg(feature = "syntax")]
    #[test]
    fn custom_detection_manual_priority_and_read_only() {
        let defs = vec![UserLanguage {
            name: "Demo".into(),
            extensions: "rs".into(),
            ..Default::default()
        }];
        let path = Some(Path::new("MAIN.RS"));
        assert_eq!(resolve(&defs, path, "", None, false).as_ref(), "udl:Demo");
        assert_eq!(
            resolve(&defs, path, "", Some("rust"), false).as_ref(),
            "rust"
        );
        assert_eq!(
            resolve(&defs, path, "", Some("text"), false).as_ref(),
            "text"
        );
        assert_eq!(
            resolve(&defs, None, "", Some("udl:Demo"), false).as_ref(),
            "udl:Demo"
        );
        assert_eq!(
            resolve(&defs, path, "", Some("udl:Demo"), true).as_ref(),
            "text"
        );
        assert_eq!(
            resolve(&[], path, "", Some("udl:Demo"), false).as_ref(),
            "rust"
        );
    }
}
