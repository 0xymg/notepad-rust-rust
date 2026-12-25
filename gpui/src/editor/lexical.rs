//! Lightweight highlighting for formats without a bundled syntax tree.
//! An edit invalidates only the multiline state after the first changed row.
//! Tokens are resolved for the requested lines using the active editor theme.
use super::{
    Context, HighlightStyle, SharedString, Window,
    input::{
        EditorState, FoldRange, HighlightStyleResolver, InputEdit, InputHighlighter,
        InputHighlighterFactory, Rope, RopeExt,
    },
    languages,
};
use super::{UserLanguage, udl};
use regex::Regex;
use std::borrow::Cow;
use std::{cell::RefCell, ops::Range, rc::Rc};

mod rules;
// Used by the staged highlighter.
#[cfg(test)]
mod shared;
pub(super) mod structure;
mod styled;

fn custom(def: &UserLanguage) -> Result<Rules, regex::Error> {
    let line = format!("{}.*", regex::escape(&def.line_comment));
    let words = def
        .keywords
        .split_whitespace()
        .chain(def.function_word.split_whitespace())
        .map(|word| {
            let first = if word.starts_with(|c: char| c.is_alphanumeric() || c == '_') {
                r"\b"
            } else {
                ""
            };
            let last = if word.ends_with(|c: char| c.is_alphanumeric() || c == '_') {
                r"\b"
            } else {
                ""
            };
            format!("{first}{}{last}", regex::escape(word))
        })
        .collect::<Vec<_>>()
        .join("|");
    let keys = if def.ignore_case && !words.is_empty() {
        format!("(?i:{words})")
    } else {
        words
    };
    let mut patterns = vec![];
    if !def.line_comment.is_empty() {
        patterns.push(("comment", line.as_str()));
    }
    patterns.push((
        "string",
        r#""(?:[^"\\]|\\.)*(?:"|$)|'(?:[^'\\]|\\.)*(?:'|$)"#,
    ));
    if !keys.is_empty() {
        patterns.push(("keyword", keys.as_str()));
    }
    let mut numbers = udl::grammar::number_pattern(def);
    if def.ignore_case {
        numbers = format!("(?i:{numbers})");
    }
    patterns.push(("number", &numbers));
    let block =
        (!def.block_start.is_empty()).then_some((def.block_start.as_str(), def.block_end.as_str()));
    Rules::compile(block, &patterns)
}

pub(super) fn validate(def: &UserLanguage) -> Result<(), String> {
    if def.grammar.is_some() {
        return udl::grammar::validate(def);
    }
    custom(def)
        .map(|_| ())
        .map_err(|_| "The keyword list is too complex. Try fewer words.".to_string())
}

pub(super) fn for_language(defs: &[UserLanguage], id: &str) -> InputHighlighterFactory {
    let Some(def) = udl::find(defs, id) else {
        return styled::wrap(factory());
    };
    if def.grammar.is_some() {
        return udl::grammar::factory(def);
    }
    let name = udl::id(def);
    let rules = custom(def).ok();
    Rc::new(move |id| {
        if id != name.as_ref() {
            return None;
        }
        Some(Box::new(Lexer {
            id: name.clone(),
            rules: Cow::Owned(rules.clone()?),
            text: Rope::new(),
            ends: RefCell::default(),
            folds: RefCell::default(),
        }))
    })
}

pub(super) fn factory() -> InputHighlighterFactory {
    use gpui_kit::component::highlighter::{syntect_factory, tree_sitter_factory};
    use languages::Engine;
    let tree = tree_sitter_factory();
    let syntect = syntect_factory();
    Rc::new(move |id| {
        let mode = languages::mode(id)?;
        match mode.engine {
            Engine::Plain => None,
            Engine::Tree => tree(id),
            Engine::Syntect => syntect(id),
            Engine::Lexical => Some(Box::new(Lexer::new(mode.id, rules::get(id)?))),
        }
    })
}

#[cfg(test)]
mod syntect_tests;

type Class = &'static str;
type Block = (&'static str, &'static str);

#[derive(Clone)]
struct Rules {
    tokens: Regex,
    classes: Vec<Class>,
    block: Option<(String, String)>,
}

impl Rules {
    fn new(block: Option<Block>, patterns: &[(Class, &str)]) -> Self {
        Self::compile(block, patterns).expect("invalid built-in token pattern")
    }

    fn compile(
        block: Option<(&str, &str)>,
        patterns: &[(Class, &str)],
    ) -> Result<Self, regex::Error> {
        let mut classes = Vec::new();
        let mut options = Vec::new();
        if let Some((open, _)) = block {
            classes.push("block");
            options.push(format!("({})", regex::escape(open)));
        }
        for &(class, pattern) in patterns {
            classes.push(class);
            options.push(format!("({pattern})"));
        }
        let tokens = Regex::new(&options.join("|"))?;
        assert_eq!(
            tokens.captures_len(),
            classes.len() + 1,
            "use non-capturing groups"
        );
        assert!(!tokens.is_match(""));
        Ok(Self {
            tokens,
            classes,
            block: block.map(|(a, b)| (a.into(), b.into())),
        })
    }

    fn line(
        &self,
        line: &str,
        mut in_block: bool,
        mut emit: impl FnMut(Range<usize>, Class),
    ) -> bool {
        let mut pos = 0;
        while pos < line.len() {
            if in_block {
                let (_, end) = self.block.as_ref().expect("block delimiter");
                let Some(i) = line[pos..].find(end) else {
                    emit(pos..line.len(), "comment");
                    return true;
                };
                let next = pos + i + end.len();
                emit(pos..next, "comment");
                pos = next;
                in_block = false;
                continue;
            }
            let Some(found) = self.tokens.captures_at(line, pos) else {
                break;
            };
            let span = found.get(0).unwrap().range();
            let class = self.classes[found.iter().skip(1).position(|m| m.is_some()).unwrap()];
            if span.is_empty() {
                break;
            }
            pos = span.end;
            if class == "block" {
                in_block = true;
                emit(span, "comment");
            } else {
                emit(span, class);
            }
        }
        in_block
    }
}

struct Lexer {
    id: SharedString,
    rules: Cow<'static, Rules>,
    text: Rope,
    // State at the end of each visited line. No token data retained for hidden rows.
    ends: RefCell<Vec<bool>>,
    folds: RefCell<Option<Vec<FoldRange>>>,
}

impl Lexer {
    fn new(id: &'static str, rules: &'static Rules) -> Self {
        Self {
            id: id.into(),
            rules: Cow::Borrowed(rules),
            text: Rope::new(),
            ends: RefCell::default(),
            folds: RefCell::default(),
        }
    }

    fn reset(&mut self, text: &Rope, from: usize) {
        self.text = text.clone();
        self.ends.get_mut().truncate(from);
        self.folds.get_mut().take();
    }

    fn line(&self, line: &str, in_block: bool, mut emit: impl FnMut(Range<usize>, Class)) -> bool {
        if self.id.as_ref() == "autoit" {
            let (comment, next) = structure::autoit_comment(line, in_block);
            if comment {
                emit(0..line.len(), "comment");
                return next;
            }
        } else if self.id.as_ref() == "ihex"
            && let Some(record) = languages::hex_record(line)
        {
            let start = line.len() - line.trim_start().len() + 1;
            let checksum = record.len() - 2;
            for (range, kind) in [
                (start - 1..start, "operator"),
                (start..start + 2, "number"),
                (start + 2..start + 6, "property"),
                (start + 6..start + 8, "keyword"),
                (start + 8..start + checksum, "string"),
                (start + checksum..start + record.len(), "constant"),
            ] {
                if !range.is_empty() {
                    emit(range, kind);
                }
            }
            return false;
        }
        self.rules.line(line, in_block, emit)
    }

    fn visit(&self, range: &Range<usize>, mut emit: impl FnMut(Range<usize>, Class)) {
        if range.is_empty() || range.start >= self.text.len() {
            return;
        }
        let first = self.text.offset_to_point(range.start).row;
        let last = self
            .text
            .offset_to_point(range.end.min(self.text.len()) - 1)
            .row;
        let mut ends = self.ends.borrow_mut();
        let autoit = self.id.as_ref() == "autoit";
        let multiline = autoit || self.rules.block.is_some();
        let begin = if multiline {
            first.min(ends.len())
        } else {
            first
        };
        let mut in_block = begin
            .checked_sub(1)
            .and_then(|i| ends.get(i))
            .copied()
            .unwrap_or(false);
        for row in begin..=last {
            let slice = self.text.slice_line(row);
            let owned;
            let line = match slice.as_str() {
                Some(s) => s,
                None => {
                    owned = slice.to_string();
                    &owned
                }
            };
            if row < first {
                if autoit {
                    in_block = structure::autoit_comment(line, in_block).1;
                } else if let Some((open, close)) = &self.rules.block
                    && line.contains(if in_block { close } else { open })
                {
                    in_block = self.rules.line(line, in_block, |_, _| {});
                }
            } else {
                let offset = self.text.line_start_offset(row);
                in_block = self.line(line, in_block, |span, class| {
                    let hit =
                        (offset + span.start).max(range.start)..(offset + span.end).min(range.end);
                    if !hit.is_empty() {
                        emit(hit, class);
                    }
                });
            }
            if multiline && row == ends.len() {
                ends.push(in_block);
            }
        }
    }
}

impl InputHighlighter for Lexer {
    fn language(&self) -> SharedString {
        self.id.clone()
    }
    fn update(
        &mut self,
        edit: Option<InputEdit>,
        text: &Rope,
        _: bool,
        _: &mut Window,
        _: &mut Context<EditorState>,
    ) {
        self.reset(text, edit.map_or(0, |e| e.start_position.row));
    }
    fn styles(
        &self,
        range: &Range<usize>,
        theme: &dyn HighlightStyleResolver,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        let mut runs = Vec::new();
        let mut cursor = range.start;
        self.visit(range, |span, class| {
            if span.start > cursor {
                runs.push((cursor..span.start, HighlightStyle::default()));
            }
            cursor = span.end;
            // Both built-in themes omit some semantic token names.
            let fallback = match class {
                "label" => "function",
                "operator" => "constant",
                _ => "keyword",
            };
            let style = theme
                .style(class)
                .filter(|s| s.color.is_some())
                .or_else(|| theme.style(fallback))
                .unwrap_or_default();
            runs.push((span, style));
        });
        if cursor < range.end {
            runs.push((cursor..range.end, HighlightStyle::default()));
        }
        runs
    }
    fn fold_ranges(&self, text: &Rope) -> Vec<FoldRange> {
        if text.len() > structure::MAX_BYTES || !structure::supports(&self.id) {
            return Vec::new();
        }
        self.folds
            .borrow_mut()
            .get_or_insert_with(|| {
                structure::analyze(&self.id, &text.to_string(), 0)
                    .unwrap()
                    .folds
            })
            .clone()
    }
}

#[cfg(test)]
mod tests;

// Keep byte indices stable so a navigation result still points into the
// unmodified rope. This runs on the transform worker, never on a keystroke.
pub(super) fn brace_input(text: &Rope, id: &str) -> Rope {
    use gpui_kit::component::highlighter::{LanguageRegistry, syntect_code};
    use languages::Engine;
    let Some(mode) = languages::mode(id) else {
        return text.clone();
    };
    if mode.engine == Engine::Plain {
        return text.clone();
    }
    let source = text.to_string();
    if mode.engine == Engine::Syntect {
        return syntect_code(id, &source).map_or_else(|| text.clone(), |s| Rope::from(s.as_str()));
    }
    let mut bytes = source.as_bytes().to_vec();
    let mut mask = |span: Range<usize>| {
        for b in &mut bytes[span] {
            if matches!(*b, b'{' | b'}' | b'(' | b')' | b'[' | b']') {
                *b = b' '
            }
        }
    };
    if mode.engine == Engine::Lexical {
        if let Some(rules) = rules::get(mode.id) {
            let mut lexer = Lexer::new(mode.id, rules);
            lexer.reset(text, 0);
            lexer.visit(&(0..text.len()), |r, class| {
                if matches!(class, "comment" | "string" | "character") {
                    mask(r)
                }
            });
        }
    } else if let Some(lang) = LanguageRegistry::singleton()
        .language(id)
        .and_then(|l| l.language)
    {
        let mut parser = tree_sitter::Parser::new();
        if parser.set_language(&lang).is_err() {
            return text.clone();
        }
        let Some(tree) = parser.parse(&source, None) else {
            return text.clone();
        };
        let mut cursor = tree.walk();
        loop {
            let node = cursor.node();
            let kind = node.kind();
            if kind.contains("comment")
                || kind.contains("string")
                || matches!(kind, "char_literal" | "character_literal" | "regex")
            {
                mask(node.byte_range());
            } else if cursor.goto_first_child() {
                continue;
            }
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    return Rope::from(std::str::from_utf8(&bytes).unwrap());
                }
            }
        }
    }
    Rope::from(std::str::from_utf8(&bytes).unwrap())
}
