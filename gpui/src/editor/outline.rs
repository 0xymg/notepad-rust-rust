//! A document-local, revision-checked function list. Work is scheduled only
//! while the panel is open. An edit supersedes any pending scan.
use super::*;
pub(super) mod custom;
use input::{Input, InputState, RopeExt};
use regex::Regex;
use std::sync::LazyLock;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Symbol {
    name: String,
    kind: &'static str,
    offset: usize,
    line: usize,
}
const MAX_BYTES: usize = 2 * 1024 * 1024;
const MAX_SYMBOLS: usize = 2000;
type Key = (EntityId, u64, SharedString);

pub(super) struct Panel {
    filter: Entity<InputState>,
    _subscription: Subscription,
    key: Option<Key>,
    task: Option<Task<()>>,
    symbols: Vec<Symbol>,
    note: &'static str,
    alphabetical: bool,
    scroll: ScrollHandle,
}
impl Panel {
    pub fn invalidate(&mut self) {
        self.key = None;
        self.task = None;
        self.symbols.clear()
    }
    fn visible(&self, cx: &App) -> Vec<&Symbol> {
        let q = self.filter.read(cx).value().trim().to_lowercase();
        let mut items = self
            .symbols
            .iter()
            .filter(|s| q.is_empty() || s.name.to_lowercase().contains(&q))
            .collect::<Vec<_>>();
        if self.alphabetical {
            items.sort_by_cached_key(|s| s.name.to_lowercase());
        }
        items
    }
}
#[cfg(feature = "syntax")]
fn from_tree(name: &str, text: &str) -> Option<Vec<Symbol>> {
    use gpui_kit::component::highlighter::LanguageRegistry;
    if languages::mode(name)?.engine != languages::Engine::Tree {
        return None;
    }
    let lang = LanguageRegistry::singleton().language(name)?.language?;
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&lang).ok()?;
    let tree = parser.parse(text, None)?;
    let mut cursor = tree.walk();
    let mut symbols = vec![];
    loop {
        let node = cursor.node();
        let kind = match node.kind() {
            "function_item"
            | "function_signature_item"
            | "function_definition"
            | "function_declaration"
            | "generator_function_declaration"
            | "local_function_statement"
            | "function_statement"
            | "function_def"
            | "function_definition_statement"
            | "function_declarator_definition"
            | "function_definition_item"
            | "function_signature"
            | "function_definition_expression"
            | "function" => Some("fn"),
            "method"
            | "singleton_method"
            | "method_definition"
            | "method_declaration"
            | "method_signature"
            | "constructor_declaration"
            | "constructor_definition" => Some("method"),
            "class_definition" | "class_declaration" | "class" | "class_specifier"
            | "class_item" => Some("class"),
            "struct_item"
            | "struct_specifier"
            | "struct_declaration"
            | "enum_item"
            | "enum_declaration"
            | "trait_item"
            | "interface_declaration"
            | "type_alias_declaration"
            | "type_spec"
            | "object_definition" => Some("type"),
            "variable_declarator"
                if node.child_by_field_name("value").is_some_and(|v| {
                    matches!(
                        v.kind(),
                        "arrow_function" | "function_expression" | "function"
                    )
                }) =>
            {
                Some("fn")
            }
            _ => None,
        };
        if let Some(kind) = kind {
            let mut candidate = node.child_by_field_name("name");
            if candidate.is_none() && node.kind() == "function_definition" {
                let mut d = node.child_by_field_name("declarator");
                while let Some(part) = d {
                    if let Some(next) = part.child_by_field_name("declarator") {
                        d = Some(next)
                    } else {
                        break;
                    }
                }
                candidate = d;
            }
            if let Some(n) = candidate
                && n.end_byte() > n.start_byte()
                && n.end_byte() - n.start_byte() <= 200
                && let Some(s) = text.get(n.byte_range())
                && !s.contains('\n')
            {
                symbols.push(Symbol {
                    name: s.to_owned(),
                    kind,
                    offset: n.start_byte(),
                    line: n.start_position().row + 1,
                });
                if symbols.len() == MAX_SYMBOLS {
                    break;
                }
            }
        }
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return Some(symbols);
            }
        }
    }
    Some(symbols)
}

fn scan_with_import(
    id: &str,
    text: &str,
    def: Option<&UserLanguage>,
    xml: Option<&str>,
) -> Vec<Symbol> {
    if let Some(xml) = xml
        && let Ok(parsed) = custom::parse(xml).and_then(|p| p.symbols(text))
        && !parsed.is_empty()
    {
        return parsed;
    }
    scan(id, text, def)
}

fn scan(id: &str, text: &str, custom: Option<&UserLanguage>) -> Vec<Symbol> {
    #[cfg(feature = "syntax")]
    if let Some(parsed) = lexical::structure::analyze(id, text, MAX_SYMBOLS) {
        return parsed
            .symbols
            .into_iter()
            .map(|symbol| Symbol {
                name: symbol.name,
                kind: symbol.kind,
                offset: symbol.offset,
                line: symbol.line,
            })
            .collect();
    }
    #[cfg(feature = "syntax")]
    if let Some(items) = from_tree(id, text)
        && (!items.is_empty()
            || matches!(
                id,
                "rust"
                    | "python"
                    | "javascript"
                    | "typescript"
                    | "tsx"
                    | "java"
                    | "c"
                    | "cpp"
                    | "go"
                    | "csharp"
                    | "ruby"
                    | "php"
                    | "bash"
            ))
    {
        return items;
    }
    #[cfg(feature = "syntax")]
    let masked = languages::mode(id)
        .filter(|m| m.engine == languages::Engine::Syntect)
        .and_then(|_| gpui_kit::component::highlighter::syntect_code(id, text));
    #[cfg(feature = "syntax")]
    let text = masked.as_deref().unwrap_or(text);
    static DECL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^\s*(?:(?:pub|export|public|private|static|async|local|override|final|protected|open|abstract|default)\s+)*(fn|function|func|fun|def|defp|defmodule|class|struct|trait|enum|interface|sub|procedure|proc|module|task|macro|contract|model|service|message)\s+([\pL_$][\w$.:!?-]*)").unwrap()
    });
    static HEADING: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\s*(#{1,6})\s+(.+?)\s*$").unwrap());
    static SECTION: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\s*(\[+)\s*([^\]]+)\]").unwrap());
    static R: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\s*()([\w.]+)\s*(?:<-|=)\s*function\s*\(").unwrap());
    static SQL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)^\s*create\s+(?:or\s+replace\s+)?(function|procedure|table|view|trigger)\s+([\w."]+)"#).unwrap()
    });
    let custom_regex = custom
        .filter(|d| !d.function_word.is_empty())
        .and_then(|d| {
            regex::RegexBuilder::new(&format!(
                r"^\s*({})\s+([\pL_$][\w$.-]*)",
                regex::escape(&d.function_word)
            ))
            .case_insensitive(d.ignore_case)
            .build()
            .ok()
        });
    let (rx, kind): (&Regex, &str) = match id {
        "markdown" => (&HEADING, "h"),
        "ini" | "toml" => (&SECTION, "section"),
        "r" => (&R, "fn"),
        "sql" => (&SQL, "sql"),
        "text" | "csv" | "json" | "json5" | "tsv" => return vec![],
        _ => (custom_regex.as_ref().unwrap_or(&DECL), "def"),
    };
    let mut offset = 0;
    let mut block = false;
    let mut out = vec![];
    for (row, line) in text.split_inclusive('\n').enumerate() {
        let start = offset;
        offset += line.len();
        if let Some(d) = custom {
            let l = line.trim_start();
            if !d.block_start.is_empty() && (block || l.starts_with(&d.block_start)) {
                block = !l.contains(&d.block_end);
                continue;
            }
            if !d.line_comment.is_empty() && l.starts_with(&d.line_comment) {
                continue;
            }
        }
        if let Some(c) = rx.captures(line)
            && let Some(m) = c.get(2)
        {
            out.push(Symbol {
                name: m.as_str().chars().take(160).collect(),
                kind,
                offset: start + m.start(),
                line: row + 1,
            });
            if out.len() == MAX_SYMBOLS {
                break;
            }
        }
    }
    out
}

impl Pad {
    pub(super) fn toggle_outline(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.reveal_panels();
        self.close_tools(w, cx);
        self.frame.dirty = true;
        if self.outline.take().is_none() {
            self.map = None;
            if self.panes.comparing() {
                self.exit_review(w, cx);
            }
            let filter = cx.new(|cx| {
                InputState::new(w, cx)
                    .placeholder(i18n::labels(self.settings.prefs.turkish)("Filter symbols"))
            });
            let sub = cx.subscribe_in(&filter, w, |p, _, ev: &InputEvent, w, cx| {
                if let Some(panel) = &p.outline {
                    if matches!(ev, InputEvent::PressEnter { .. })
                        && let Some(s) = panel.visible(cx).first()
                    {
                        p.visit_symbol(s.offset, w, cx);
                    } else if matches!(ev, InputEvent::Change) {
                        panel.scroll.scroll_to_item(0);
                        cx.notify();
                    }
                }
            });
            self.outline = Some(Panel {
                filter,
                _subscription: sub,
                key: None,
                task: None,
                symbols: vec![],
                note: "",
                alphabetical: false,
                scroll: ScrollHandle::new(),
            });
        }
        cx.notify();
    }
    pub(super) fn refresh_outline(&mut self, cx: &mut Context<Self>) {
        let Some(panel) = &mut self.outline else {
            return;
        };
        if self.panes.comparing() {
            panel.invalidate();
            return;
        }
        let tab = &self.tabs[self.active];
        let state = tab.editor.read(cx);
        let key = (tab.editor.entity_id(), tab.revision, state.language_name());
        if panel.key.as_ref() == Some(&key) {
            return;
        }
        let debounce = panel.key.as_ref().is_some_and(|k| k.0 == key.0);
        panel.invalidate();
        panel.key = Some(key.clone());
        panel.scroll.scroll_to_item(0);
        if tab.file.as_ref().and_then(Source::page).is_some() || state.text().len() > MAX_BYTES {
            panel.note = "Available for editable files up to 2 MiB.";
            return;
        }
        let rope = state.text().clone();
        let lang = key.2.clone();
        let def = udl::find(&self.definitions, &lang).cloned();
        let parser = definitions::functions(&lang);
        panel.note = "Indexing…";
        panel.task = Some(cx.spawn(async move |view, cx| {
            if debounce {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(180))
                    .await;
            }
            let symbols = cx
                .background_spawn(async move {
                    let text = rope.to_string();
                    scan_with_import(&lang, &text, def.as_ref(), parser.as_deref())
                })
                .await;
            let _ = view.update(cx, |p, cx| {
                if let Some(panel) = &mut p.outline
                    && panel.key.as_ref() == Some(&key)
                {
                    panel.note = if symbols.is_empty() {
                        "No symbols found"
                    } else if symbols.len() == MAX_SYMBOLS {
                        "First 2,000 symbols"
                    } else {
                        ""
                    };
                    panel.symbols = symbols;
                    cx.notify();
                }
            });
        }));
    }
    fn visit_symbol(&mut self, offset: usize, w: &mut Window, cx: &mut Context<Self>) {
        let t = &self.tabs[self.active];
        let Some(key) = self.outline.as_ref().and_then(|p| p.key.as_ref()) else {
            return;
        };
        if *key
            != (
                t.editor.entity_id(),
                t.revision,
                t.editor.read(cx).language_name(),
            )
        {
            return;
        }
        t.editor.update(cx, |s, cx| {
            if offset <= s.text().len() && s.text().is_char_boundary(offset) {
                s.set_cursor_position(s.text().offset_to_position(offset), w, cx);
                s.focus(w, cx);
            }
        });
    }
    pub(super) fn outline_panel(
        &self,
        colors: chrome::Colors,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let panel = self.outline.as_ref()?;
        if self.panes.comparing() {
            return None;
        }
        let chrome::Colors {
            line,
            muted,
            soft,
            bg,
            ..
        } = colors;
        let items = panel.visible(cx);
        let cursor = self.tabs[self.active].editor.read(cx).cursor();
        let current = panel
            .symbols
            .iter()
            .rev()
            .find(|s| s.offset <= cursor)
            .map(|s| s.offset);
        let button = |name: &'static str| {
            div()
                .id(name)
                .role(Role::Button)
                .cursor_pointer()
                .px_1()
                .py_1()
                .rounded_sm()
                .hover(move |s| s.bg(rgb(line)))
                .child(name)
        };
        let head = div()
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .py_1()
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(i18n::labels(self.settings.prefs.turkish)("Function List")),
            )
            .child(
                button(if panel.alphabetical { "A–Z" } else { "1–9" }).on_click(cx.listener(
                    |p, _, _, cx| {
                        if let Some(panel) = &mut p.outline {
                            panel.alphabetical = !panel.alphabetical;
                            panel.scroll.scroll_to_item(0);
                            cx.notify();
                        }
                    },
                )),
            )
            .child(
                button("×")
                    .aria_label(i18n::labels(self.settings.prefs.turkish)(
                        "Close function list",
                    ))
                    .on_click(cx.listener(|p, _, w, cx| p.toggle_outline(w, cx))),
            );
        let note = if items.is_empty() && !panel.symbols.is_empty() {
            "No matching symbols"
        } else {
            panel.note
        };
        let count = items.len();
        let list = div()
            .id("function-results")
            .flex_1()
            .min_h_0()
            .bg(rgb(bg))
            .track_scroll(&panel.scroll)
            .overflow_y_scroll()
            .children(items.into_iter().map(|symbol| {
                let offset = symbol.offset;
                div()
                    .id(("symbol", offset))
                    .flex()
                    .items_center()
                    .h(px(25.))
                    .px_2()
                    .gap_2()
                    .cursor_pointer()
                    .when(current == Some(offset), |s| s.bg(rgb(soft)))
                    .hover(move |s| s.bg(rgb(line)))
                    .child(
                        div()
                            .text_size(px(10.))
                            .text_color(rgb(muted))
                            .child(symbol.kind),
                    )
                    .child(div().flex_1().truncate().child(symbol.name.clone()))
                    .child(
                        div()
                            .text_size(px(10.))
                            .text_color(rgb(muted))
                            .child(symbol.line.to_string()),
                    )
                    .on_click(cx.listener(move |p, _, w, cx| p.visit_symbol(offset, w, cx)))
            }));
        Some(
            div()
                .flex()
                .flex_col()
                .w((chrome::viewport(w).width * 0.32).clamp(px(168.), px(255.)))
                .flex_shrink_0()
                .bg(rgb(soft))
                .border_l_1()
                .border_color(rgb(line))
                .child(head)
                .child(
                    div()
                        .px_2()
                        .pb_2()
                        .child(Input::new(&panel.filter).aria_label(i18n::labels(
                            self.settings.prefs.turkish,
                        )(
                            "Filter symbols"
                        ))),
                )
                .child(list)
                .child(
                    div()
                        .text_color(rgb(muted))
                        .px_2()
                        .py_1()
                        .child(if note.is_empty() {
                            format!("{count} symbols")
                        } else {
                            note.into()
                        }),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{UserLanguage, scan};

    #[cfg(feature = "syntax")]
    #[test]
    fn invalid_or_empty_import_keeps_builtin_navigation() {
        for xml in [
            "<invalid>",
            r#"<NotepadPlus><functionList><parser><function mainExpr="["/></parser></functionList></NotepadPlus>"#,
            r#"<NotepadPlus><functionList><parser><function mainExpr="absent"/></parser></functionList></NotepadPlus>"#,
        ] {
            let code = "// ç\nfn here() {}";
            let items = super::scan_with_import("rust", code, None, Some(xml));
            assert_eq!(items[0].name, "here");
            assert_eq!(items[0].offset, code.find("here").unwrap());
        }
    }

    #[test]
    fn xml_ranges_keep_nested_symbol_offsets_after_unicode_comments() {
        let xml = r#"<NotepadPlus><functionList><parser commentExpr="//[^\n]*"><classRange mainExpr="class\s+\w+" openSymbole="\{" closeSymbole="\}"><className><nameExpr expr="\w+$"/></className><function mainExpr="fn\s+\w+"><functionName><funcNameExpr expr="\w+$"/></functionName></function></classRange><function mainExpr="fn\s+\w+"><functionName><nameExpr expr="\w+$"/></functionName></function></parser></functionList></NotepadPlus>"#;
        let s = "// ç fn fake\nclass A { fn one {} class B { fn iç {} } }\nfn top";
        let result = super::custom::parse(xml).unwrap().symbols(s).unwrap();
        assert_eq!(
            result.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
            ["A", "A › one", "A › B", "A › B › iç", "top"]
        );
        assert_eq!(result[3].offset, s.find("iç").unwrap());
        assert_eq!(result[4].line, 3);
        assert!(super::custom::parse("<parser/>").is_err());
    }
    #[cfg(feature = "syntax")]
    #[test]
    fn line_oriented_symbols_link_to_their_declarations() {
        type Expected = (&'static str, usize, &'static str);
        type Case = (&'static str, &'static str, &'static [Expected]);
        let cases: &[Case] = &[
            (
                "autoit",
                "#CS\r\nFunc Hidden()\r\n#CE\r\n#Region UI\r\nFunc Window()\r\nEndFunc\r\n#EndRegion",
                &[("UI", 4, "UI"), ("Window", 5, "Window")],
            ),
            (
                "cobol",
                "000100 IDENTIFICATION DIVISION.\n000200 PROGRAM-ID. DEMO.\n000300*FAKE SECTION.\n000400 PROCEDURE DIVISION.\n000500 GO-AHEAD.\n000600     GOBACK.",
                &[
                    ("IDENTIFICATION DIVISION", 1, "IDENTIFICATION DIVISION"),
                    ("DEMO", 2, "DEMO"),
                    ("PROCEDURE DIVISION", 4, "PROCEDURE DIVISION"),
                    ("GO-AHEAD", 5, "GO-AHEAD"),
                ],
            ),
            (
                "inno",
                "[Setup]\nAppName=Demo\n[Code]\n{\nprocedure Hidden;\n}\nprocedure Start;\nbegin\nend;",
                &[
                    ("Setup", 1, "Setup"),
                    ("Code", 3, "Code"),
                    ("Start", 7, "Start"),
                ],
            ),
            (
                "ihex",
                ":020000040001F9\n:0100100001EE\n:020000021234B6\n:00000001FF",
                &[("0x00010000", 1, "0001"), ("0x00012340", 3, "1234")],
            ),
            (
                "vhdl",
                "-- entity Hidden is\nentity Demo is\nend Demo;\narchitecture RTL of Demo is\nbegin\n  tick: process(clock)\n  begin\n  end process;\nend RTL;",
                &[("Demo", 2, "Demo"), ("RTL", 4, "RTL"), ("tick", 6, "tick")],
            ),
        ];
        for &(id, text, expected) in cases {
            let items = scan(id, text, None);
            assert_eq!(items.len(), expected.len(), "{id}");
            for (item, &(name, row, source)) in items.iter().zip(expected) {
                assert_eq!((item.name.as_str(), item.line), (name, row), "{id}");
                assert!(text[item.offset..].starts_with(source), "{id}");
            }
        }
    }

    #[test]
    fn headings_and_user_defined_symbols() {
        let text = "# İçerik\r\n\n## Başlık\n";
        let items = scan("markdown", text, None);
        assert_eq!(items.len(), 2);
        assert_eq!(items[1].name, "Başlık");
        assert_eq!(items[1].line, 3);
        assert_eq!(items[1].offset, text.find("Başlık").unwrap());
        let d = UserLanguage {
            function_word: "task".into(),
            ignore_case: true,
            block_start: "/*".into(),
            block_end: "*/".into(),
            ..Default::default()
        };
        let result = scan("udl:Demo", "/*\ntask ignored\n*/\nTASK run\n", Some(&d));
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].name, "run");
    }
    #[cfg(feature = "syntax")]
    #[test]
    fn multiline_comments_hide_declarations_in_three_engines() {
        for (id, source) in [
            (
                "rust",
                "/* ç\nfn hidden() {}\n*/\nfn visible() {\n  display();\n}\n",
            ),
            (
                "actionscript",
                "/* ç\nfunction hidden() {}\n*/\nfunction visible() {\n  display();\n}\n",
            ),
            (
                "autoit",
                "#cs ç\nFunc hidden()\n#ce\nFunc visible()\n  display()\nEndFunc\n",
            ),
        ] {
            let items = scan(id, source, None);
            assert_eq!(items.len(), 1, "{id} {items:?}");
            assert_eq!(items[0].name, "visible", "{id}");
            assert_eq!(items[0].offset, source.find("visible").unwrap());
        }
    }

    #[cfg(feature = "syntax")]
    #[test]
    fn parsed_symbols_ignore_comments_and_strings() {
        for (lang, code, expected) in [
            (
                "rust",
                "// fn fake() {}\nstruct Demo; impl Demo { fn şehir() {} }",
                vec!["Demo", "şehir"],
            ),
            (
                "python",
                "class Example:\n    def run(self):\n        return 'def hidden()'\n",
                vec!["Example", "run"],
            ),
            (
                "javascript",
                "const show = () => 1; function main() {}",
                vec!["show", "main"],
            ),
            ("c", "int main(void) {return 1;}", vec!["main"]),
            ("go", "package main\nfunc hello() {}\n", vec!["hello"]),
            ("java", "class Demo { void run() {} }", vec!["Demo", "run"]),
        ] {
            let items = scan(lang, code, None);
            assert_eq!(
                items.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
                expected,
                "{lang}"
            );
            for item in items {
                assert!(code[item.offset..].starts_with(&item.name));
            }
        }
    }
}
