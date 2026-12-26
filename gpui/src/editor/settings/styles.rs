//! Share applied styles across windows. Keep edits and imports local to the
//! open dialog until Apply, so cancellation does not overwrite the profile.
use super::*;
use input::{Input, InputState};
pub(super) use rspad::recovery::styles::{Palette, TokenStyle};
use std::cell::RefCell;
use std::rc::Rc;

thread_local! {
    static APPLIED: RefCell<Rc<Palette>> = RefCell::default();
}

pub(in crate::editor) fn applied() -> Rc<Palette> {
    APPLIED.with(|v| Rc::clone(&v.borrow()))
}

fn install(styles: Rc<Palette>) {
    APPLIED.with(|v| *v.borrow_mut() = styles);
}

const CLASSES: &[(&str, &str, &str)] = &[
    ("", "Default Style", "sample text"),
    ("keyword", "Keyword", "return"),
    ("comment", "Comment", "// example"),
    ("string", "String", "\"İstanbul\""),
    ("number", "Number", "42"),
    ("constant", "Constant", "TRUE"),
    ("function", "Function", "read_file"),
    ("type", "Type", "String"),
    ("variable", "Variable", "city"),
    ("operator", "Operator", "=="),
    ("property", "Property", "name"),
    ("attribute", "Attribute", "href"),
    ("tag", "Tag", "<span>"),
    ("punctuation", "Punctuation", "();"),
    ("label", "Label", "start:"),
    ("preproc", "Preprocessor", "#include"),
    ("regex", "Regular expression", "[a-z]+"),
    ("title", "Heading", "# Title"),
    ("@caret", "Caret colour", "┃"),
    ("@selection", "Selected text colour", "Selected text"),
    ("@line", "Current line background colour", "Current line"),
    ("@invisible", "White space symbol", "· →"),
    ("@margin", "Line number margin", "123"),
    ("@saved", "Change History saved", "▌"),
    ("@modified", "Change History modified", "▌"),
    ("@edge", "Edge colour", "│"),
    ("@smart", "Smart Highlighting", "occurrence"),
];

pub(super) fn channels(key: &str) -> u8 {
    match key {
        "@selection" | "@line" | "@smart" => 2,
        "@caret" | "@saved" | "@modified" | "@edge" | "@invisible" => 1,
        _ => 3,
    }
}

pub(super) fn widget(name: &str) -> Option<&'static str> {
    CLASSES
        .iter()
        .find(|(k, label, _)| k.starts_with('@') && label.eq_ignore_ascii_case(name))
        .map(|t| t.0)
}
pub(in crate::editor) fn widget_colors() -> [Option<u32>; 9] {
    let p = applied();
    let get = |key| p.get("", key);
    [
        get("@caret").foreground,
        get("@selection").background,
        get("@line").background,
        get("@invisible").foreground,
        get("@margin").foreground,
        get("@margin").background,
        get("@saved").foreground,
        get("@modified").foreground,
        get("@edge").foreground,
    ]
}

fn decorate<T: Styled + FluentBuilder>(item: T, style: TokenStyle) -> T {
    let flags = style.font.unwrap_or(0);
    item.when_some(style.foreground, |s, v| s.text_color(rgb(v)))
        .when_some(style.background, |s, v| s.bg(rgb(v)))
        .when(flags & 1 != 0, |s| s.font_weight(FontWeight::BOLD))
        .when(flags & 2 != 0, |s| s.italic())
        .when(flags & 4 != 0, |s| s.underline())
        .when(flags & 8 != 0, |s| s.line_through())
}

impl Settings {
    pub(in crate::editor) fn style_editor(&self, editor: Editor, id: &str) -> Editor {
        decorate(editor, applied().effective(id, ""))
    }
}

pub(in crate::editor) fn parse_color(value: &str) -> Result<Option<u32>, ()> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    let color = value.strip_prefix('#').unwrap_or(value);
    if color.len() != 6 || !color.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(());
    }
    u32::from_str_radix(color, 16).map(Some).map_err(|_| ())
}

pub(super) struct Designer {
    skipped: Vec<String>,
    report_page: usize,
    original: Rc<Palette>,
    draft: Palette,
    language: &'static str,
    token: usize,
    fields: [Entity<InputState>; 2],
    font: Option<u8>,
    message: &'static str,
    _subs: Vec<Subscription>,
}

impl Designer {
    fn key(&self) -> &'static str {
        CLASSES[self.token].0
    }
    fn read(&self, cx: &App) -> Result<TokenStyle, ()> {
        let [fg, bg] = &self.fields;
        Ok(TokenStyle {
            foreground: parse_color(&fg.read(cx).value())?,
            background: parse_color(&bg.read(cx).value())?,
            font: self.font,
        })
    }

    fn flush(&mut self, cx: &App) -> bool {
        if let Ok(style) = self.read(cx) {
            self.draft.set(self.language, self.key(), style);
            self.message = "";
            true
        } else {
            self.message = "Enter six hex digits or leave blank.";
            false
        }
    }

    fn refresh(&mut self, w: &mut Window, cx: &mut App) {
        let s = self.draft.get(self.language, self.key());
        self.font = s.font;
        for (f, v) in self.fields.iter().zip([s.foreground, s.background]) {
            let value = v.map(|v| format!("#{v:06X}")).unwrap_or_default();
            f.update(cx, |field, cx| field.set_value(value, w, cx));
        }
    }

    fn select(&mut self, language: &'static str, token: usize, w: &mut Window, cx: &mut App) {
        if self.flush(cx) {
            self.language = language;
            self.token = token;
            self.refresh(w, cx);
        }
    }

    fn preview(&self, cx: &App) -> TokenStyle {
        let own = self.read(cx).unwrap_or_default();
        let base = if self.language.is_empty() {
            TokenStyle::default()
        } else {
            self.draft.get("", self.key())
        };
        let default = if self.key().is_empty() {
            TokenStyle::default()
        } else {
            self.draft.effective(self.language, "")
        };
        default.overlay(base).overlay(own)
    }
}

impl Pad {
    pub(super) fn restore_styles(&mut self) {
        if let Some(store) = &self.recovery.store {
            match store.styles() {
                Ok(palette) => {
                    if *applied() != palette {
                        install(Rc::new(palette));
                    }
                }
                Err(_) => self.status = "Could not read syntax styles".into(),
            }
        }
    }
    pub(super) fn open_styles(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let fields =
            std::array::from_fn(|_| cx.new(|cx| InputState::new(w, cx).placeholder("#RRGGBB")));
        let subs = fields
            .iter()
            .map(|field| cx.subscribe(field, |_, _, _: &InputEvent, cx| cx.notify()))
            .collect();
        let original = applied();
        let mut designer = Designer {
            skipped: vec![],
            report_page: 0,
            draft: (*original).clone(),
            original,
            language: "",
            token: 0,
            fields,
            font: None,
            message: "",
            _subs: subs,
        };
        designer.refresh(w, cx);
        self.settings.designer = Some(designer);
    }

    fn apply_styles(&mut self, cx: &mut Context<Self>) {
        let Some(form) = self.settings.designer.as_mut() else {
            return;
        };
        cx.notify();
        if !form.flush(cx) {
            return;
        }
        if form.original != applied() {
            form.message = "Styles changed in another window. Reopen this dialog.";
            return;
        }
        let Some(store) = self.recovery.store.as_ref() else {
            form.message = "Could not save styles.";
            return;
        };
        if !matches!(store.styles(), Ok(old) if old==*form.original)
            || store.save_styles(&form.draft).is_err()
        {
            form.message = "Could not save styles.";
            return;
        }
        form.original = Rc::new(form.draft.clone());
        install(form.original.clone());
        form.message = "Styles saved.";
        cx.refresh_windows();
    }

    fn import_styles(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.settings.designer.as_ref() else {
            return;
        };
        let field = form.fields[0].clone();
        let dialog = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(i18n::labels(self.settings.prefs.turkish)("Import theme XML…").into()),
        });
        cx.spawn_in(w, async move |view, cx| {
            let Ok(Ok(Some(paths))) = dialog.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let result = cx
                .background_spawn(async move { super::theme_xml::read(&path) })
                .await;
            let _ = view.update_in(cx, |p, w, cx| {
                let Some(form) = p
                    .settings
                    .designer
                    .as_mut()
                    .filter(|s| s.fields[0] == field)
                else {
                    return;
                };
                match result {
                    Ok((theme, skipped)) => {
                        form.skipped = skipped;
                        form.report_page = 0;
                        form.draft = theme;
                        form.refresh(w, cx);
                        form.message = "Theme imported. Apply to replace saved styles.";
                    }
                    Err(error) => form.message = error,
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn token_panel(
        &self,
        c: chrome::Colors,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(form) = self.settings.designer.as_ref() else {
            return div().into_any_element();
        };
        let prefs = self.settings.prefs;
        let tr = i18n::labels(prefs.turkish);
        let button = |label: &'static str, active: bool| {
            div()
                .id(label)
                .role(Role::Button)
                .aria_label(tr(label))
                .cursor_pointer()
                .rounded_md()
                .px_2()
                .py_1()
                .border_1()
                .border_color(rgb(c.line))
                .when(active, |s| s.bg(rgb(c.ink)).text_color(rgb(c.bg)))
                .when(!active, |s| s.hover(move |s| s.bg(rgb(c.soft))))
                .child(tr(label))
        };
        let item = |id, active: bool, label: &'static str| {
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(label)
                .aria_selected(active)
                .cursor_pointer()
                .px_2()
                .py_1()
                .rounded_sm()
                .flex_shrink_0()
                .child(label)
                .when(active, |s| s.bg(rgb(c.ink)).text_color(rgb(c.bg)))
                .when(!active, |s| s.hover(move |s| s.bg(rgb(c.line))))
        };
        let list = |label: &'static str, width| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .when(compact, |s| s.flex_1().min_w_0())
                .when(!compact, |s| s.w(px(width)))
                .child(div().text_color(rgb(c.muted)).child(tr(label)))
        };
        let scroll = |id: &'static str| {
            div()
                .id(id)
                .h(px(if compact { 123. } else { 254. }))
                .p_1()
                .border_1()
                .border_color(rgb(c.line))
                .rounded_md()
                .flex()
                .flex_col()
                .overflow_y_scroll()
        };
        let languages = std::iter::once(("", tr("Global Styles")))
            .chain(languages::MODES[1..].iter().map(|m| (m.id, m.label)));
        let left = list("Language", 160.).child(scroll("style-languages").children(
            languages.enumerate().map(|(i, (id, label))| {
                item(("theme-language", i), form.language == id, label).on_click(cx.listener(
                    move |p, _, w, cx| {
                        if let Some(s) = p.settings.designer.as_mut() {
                            s.select(
                                id,
                                if id == languages::PLAIN || s.key().starts_with('@') {
                                    0
                                } else {
                                    s.token
                                },
                                w,
                                cx,
                            );
                        }
                        cx.notify();
                    },
                ))
            }),
        ));
        let middle = list("Style", 145.).child(
            scroll("style-classes").children(
                CLASSES
                    .iter()
                    .take_while(|t| form.language.is_empty() || !t.0.starts_with('@'))
                    .enumerate()
                    .take(if form.language == languages::PLAIN {
                        1
                    } else {
                        CLASSES.len()
                    })
                    .map(|(i, (_, label, _))| {
                        item(("theme-class", i), form.token == i, tr(label)).on_click(cx.listener(
                            move |p, _, w, cx| {
                                if let Some(s) = p.settings.designer.as_mut() {
                                    s.select(s.language, i, w, cx);
                                }
                                cx.notify();
                            },
                        ))
                    }),
            ),
        );
        let row = || div().flex().gap_2().flex_wrap().items_center();
        let preview = form.preview(cx);
        let flags = preview.font.unwrap_or_default();
        let right = div()
            .id("style-details")
            .when(!compact, |s| {
                s.max_h(px(280.))
                    .overflow_y_scroll()
                    .flex_1()
                    .min_w(px(280.))
            })
            .when(compact, |s| s.w_full().flex_shrink_0())
            .flex()
            .flex_col()
            .gap_2()
            .child(
                row().children(
                    ["Foreground", "Background"]
                        .into_iter()
                        .enumerate()
                        .filter(|(i, _)| channels(form.key()) & (1 << i) != 0)
                        .map(|(i, label)| {
                            let color = if i == 0 {
                                preview.foreground.unwrap_or(c.ink)
                            } else {
                                preview.background.unwrap_or(c.bg)
                            };
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .gap_1()
                                .child(tr(label))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .child(
                                            div()
                                                .size(px(21.))
                                                .rounded_sm()
                                                .border_1()
                                                .border_color(rgb(c.line))
                                                .bg(rgb(color)),
                                        )
                                        .child(
                                            Input::new(&form.fields[i])
                                                .aria_label(tr(label))
                                                .flex_1(),
                                        ),
                                )
                        }),
                ),
            )
            .when(!form.key().starts_with('@'), |el| {
                el.child(
                    row().children(
                        [
                            ("Bold", 1u8),
                            ("Italic", 2u8),
                            ("Underline", 4u8),
                            ("Strike", 8u8),
                        ]
                        .map(|(label, bit)| {
                            button(label, flags & bit != 0).on_click(cx.listener(
                                move |p, _, _, cx| {
                                    if let Some(s) = p.settings.designer.as_mut() {
                                        s.font = Some(flags ^ bit);
                                        s.message = "";
                                    }
                                    cx.notify();
                                },
                            ))
                        }),
                    ),
                )
            })
            .child(tr("Preview"))
            .child(decorate(
                div()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .bg(rgb(c.soft))
                    .font_family(chrome::typeface(prefs.font, cx))
                    .text_size(px(prefs.size.into()))
                    .child(CLASSES[form.token].2),
                preview,
            ))
            .child(
                row()
                    .child(
                        button("Reset style", false).on_click(cx.listener(|p, _, w, cx| {
                            if let Some(s) = p.settings.designer.as_mut() {
                                s.draft.set(s.language, s.key(), TokenStyle::default());
                                s.refresh(w, cx);
                                s.message = "";
                            }
                            cx.notify();
                        })),
                    )
                    .child(button("Reset all styles", false).on_click(cx.listener(
                        |p, _, w, cx| {
                            if let Some(s) = p.settings.designer.as_mut() {
                                s.draft = Palette::default();
                                s.skipped.clear();
                                s.report_page = 0;
                                s.refresh(w, cx);
                                s.message = "Apply to restore built-in colors.";
                            }
                            cx.notify();
                        },
                    ))),
            )
            .child(
                row()
                    .child(
                        button("Import theme XML…", false)
                            .on_click(cx.listener(|p, _, w, cx| p.import_styles(w, cx))),
                    )
                    .child(
                        button("Apply styles", true)
                            .on_click(cx.listener(|p, _, _, cx| p.apply_styles(cx))),
                    ),
            )
            .child(
                div()
                    .text_color(rgb(c.muted))
                    .child(tr(if form.read(cx).is_err() {
                        "Enter six hex digits or leave blank."
                    } else if form.message.is_empty() {
                        "Blank colors inherit the theme."
                    } else {
                        form.message
                    })),
            )
            .when(!form.skipped.is_empty(), |el| {
                let pages = form.skipped.len().div_ceil(20);
                el.child(
                    row()
                        .child(format!(
                            "{} ({}) · {} / {}",
                            tr("Unmapped or merged"),
                            form.skipped.len(),
                            form.report_page + 1,
                            pages
                        ))
                        .children([("Previous", -1isize), ("Next", 1)].map(|(label, step)| {
                            button(label, false).on_click(cx.listener(move |p, _, _, cx| {
                                if let Some(s) = p.settings.designer.as_mut() {
                                    s.report_page =
                                        s.report_page.saturating_add_signed(step).min(pages - 1);
                                    cx.notify()
                                }
                            }))
                        })),
                )
                .children(
                    form.skipped
                        .iter()
                        .skip(20 * form.report_page)
                        .take(20)
                        .map(|name| {
                            div()
                                .flex_shrink_0()
                                .child(name.chars().take(180).collect::<String>())
                        }),
                )
            });
        div()
            .flex()
            .gap_2()
            .items_start()
            .when(compact, |s| s.flex_col())
            .child(
                div()
                    .flex()
                    .gap_2()
                    .flex_shrink_0()
                    .when(compact, |s| s.w_full())
                    .child(left)
                    .child(middle),
            )
            .child(right)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn widget_preview_stays_local_until_apply() {
        use super::*;
        let initial = applied();
        let mut draft = (*initial).clone();
        let before = widget_colors();
        for (i, key) in [
            "@caret",
            "@selection",
            "@line",
            "@invisible",
            "@margin",
            "@saved",
            "@modified",
            "@edge",
        ]
        .iter()
        .enumerate()
        {
            draft.set(
                "",
                key,
                TokenStyle {
                    foreground: Some(i as u32),
                    background: Some(i as u32 + 10),
                    font: None,
                },
            );
        }
        assert_eq!(widget_colors(), before);
        install(Rc::new(draft));
        assert_eq!(widget_colors(), [0, 11, 12, 3, 4, 14, 5, 6, 7].map(Some));
        install(initial);
        assert_eq!(widget_colors(), before);
    }

    #[test]
    fn hex_fields_require_six_digits_or_inherit() {
        assert_eq!(super::parse_color(" #abcDef "), Ok(Some(0xabcdef)));
        assert_eq!(super::parse_color(""), Ok(None));
        for s in ["#abc", "gggggg", "12345678", "+12345"] {
            assert!(super::parse_color(s).is_err());
        }
    }
}
