//! Literal UDL rules compiled into one matcher for each nesting context.
use super::super::*;
use input::{
    FoldRange, HighlightStyleResolver, InputEdit, InputHighlighter, InputHighlighterFactory, Rope,
    RopeExt,
};
use regex::{Regex, RegexBuilder};
use rspad::recovery::preferences::{UserLanguageGrammar, UserTokenStyle};
use std::{cell::RefCell, ops::Range, rc::Rc};

const BLOCK: usize = 0;
const LINE: usize = 1;
const KEYWORDS: [&str; 8] = [
    "KEYWORDS1",
    "KEYWORDS2",
    "KEYWORDS3",
    "KEYWORDS4",
    "KEYWORDS5",
    "KEYWORDS6",
    "KEYWORDS7",
    "KEYWORDS8",
];
const DELIMITERS: [&str; 8] = [
    "DELIMITERS1",
    "DELIMITERS2",
    "DELIMITERS3",
    "DELIMITERS4",
    "DELIMITERS5",
    "DELIMITERS6",
    "DELIMITERS7",
    "DELIMITERS8",
];
const FOLDERS: [&str; 3] = ["FOLDER IN CODE1", "FOLDER IN CODE2", "FOLDER IN COMMENT"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Class {
    Default,
    Comment,
    LineComment,
    Delimiter(usize),
    Keyword(usize),
    Operator,
    Number,
    Folder(usize),
}

impl Class {
    fn colors(self) -> (&'static str, &'static str) {
        match self {
            Self::Default => ("DEFAULT", ""),
            Self::Comment => ("COMMENTS", "comment"),
            Self::LineComment => ("LINE COMMENTS", "comment"),
            Self::Delimiter(i) => (DELIMITERS[i], "string"),
            Self::Keyword(i) => (
                KEYWORDS[i],
                [
                    "keyword",
                    "type",
                    "function",
                    "constant",
                    "variable",
                    "property",
                    "attribute",
                    "keyword",
                ][i],
            ),
            Self::Operator => ("OPERATORS", "operator"),
            Self::Number => ("NUMBERS", "number"),
            Self::Folder(i) => (FOLDERS[i], "keyword"),
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Token {
    Open(usize),
    Close,
    Escape,
    Styled(Class),
    Fold(usize, usize),
}

struct Region {
    class: Class,
    open: Vec<String>,
    close: Vec<String>,
    escape: Vec<String>,
    nesting: u32,
    eol: bool,
}

impl Region {
    fn new(
        class: Class,
        open: &[String],
        close: &[String],
        escape: &[String],
        grammar: &UserLanguageGrammar,
    ) -> Self {
        Self {
            class,
            open: open.to_vec(),
            close: close.to_vec(),
            escape: escape.to_vec(),
            nesting: grammar
                .styles
                .get(class.colors().0)
                .map_or(0, |s| s.nesting),
            eol: close.iter().any(|s| s == "\n") || class == Class::LineComment,
        }
    }
}

struct Matcher {
    regex: Option<Regex>,
    tokens: Vec<Token>,
}

fn alternatives(words: &[String], word_boundaries: bool, prefix: bool) -> String {
    let mut sorted: Vec<_> = words
        .iter()
        .filter(|s| !s.is_empty() && *s != "\n")
        .collect();
    sorted.sort_by_key(|s| std::cmp::Reverse(s.len()));
    sorted
        .into_iter()
        .map(|word| {
            let first = if word_boundaries && word.starts_with(is_word) {
                r"\b"
            } else {
                ""
            };
            let last = if word_boundaries && !prefix && word.ends_with(is_word) {
                r"\b"
            } else {
                ""
            };
            let phrase = word
                .split([' ', '\t'])
                .map(regex::escape)
                .collect::<Vec<_>>()
                .join(r"[\t ]+");
            if prefix {
                format!(r"{first}{phrase}\w*")
            } else {
                format!("{first}{phrase}{last}")
            }
        })
        .collect::<Vec<_>>()
        .join("|")
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

// Every subexpression is non-capturing. The scanner uses capture indexes
// to identify tokens, even when punctuation appears in a user-defined prefix.
pub(in crate::editor) fn number_pattern(def: &UserLanguage) -> String {
    let separator = match def.decimal_separator() {
        1 => ",",
        2 => "[.,]",
        _ => r"\.",
    };
    let decimal = format!(r"[0-9]+(?:{separator}[0-9]+)?");
    let Some(numbers) = def.numbers.as_ref() else {
        return format!(r"\b{decimal}\b");
    };
    let [prefix1, prefix2, extras1, extras2, suffix1, suffix2, ranges] = &numbers.lists;
    let affix = |list: &[String], prefix: bool| {
        let mut words: Vec<_> = list.iter().filter(|w| !w.is_empty()).collect();
        words.sort_by_key(|word| std::cmp::Reverse(word.len()));
        words
            .into_iter()
            .map(|word| {
                let text = regex::escape(word);
                if prefix && word.starts_with(is_word) {
                    format!(r"\b{text}")
                } else if !prefix && word.ends_with(is_word) {
                    format!(r"{text}\b")
                } else {
                    text
                }
            })
            .collect::<Vec<_>>()
            .join("|")
    };
    let extended = |list: &[String]| {
        let extras = alternatives(list, false, false);
        if extras.is_empty() {
            "[0-9]+".to_owned()
        } else {
            format!("(?:[0-9]|{extras})+")
        }
    };
    let mut branches = Vec::new();
    for (list, digits) in [(prefix2, extended(extras1)), (prefix1, decimal.clone())] {
        let pattern = affix(list, true);
        if !pattern.is_empty() {
            branches.push(format!(r"(?:{pattern}){digits}\b"));
        }
    }
    for (list, digits) in [(suffix1, extended(extras2)), (suffix2, decimal.clone())] {
        let pattern = affix(list, false);
        if !pattern.is_empty() {
            branches.push(format!(r"\b{digits}(?:{pattern})"));
        }
    }
    branches.push(format!(r"\b{decimal}\b"));
    let number = format!("(?:{})", branches.join("|"));
    let range = alternatives(ranges, false, false);
    if range.is_empty() {
        number
    } else {
        format!("{number}(?:(?:{range}){number})?")
    }
}

struct Grammar {
    regions: Vec<Region>,
    matchers: Vec<Matcher>,
    styles: std::collections::BTreeMap<String, UserTokenStyle>,
    continuation: Vec<String>,
    pure_line_comment: u8,
    fold_comments: bool,
    fold_compact: bool,
    has_folds: bool,
    multiline: bool,
    phrases: Vec<(Regex, usize)>,
}

impl Grammar {
    fn compile(def: &UserLanguage, grammar: &UserLanguageGrammar) -> Result<Self, String> {
        let tokens: Vec<_> = grammar
            .keywords
            .iter()
            .chain(&grammar.operators)
            .chain(def.numbers.iter().flat_map(|n| &n.lists))
            .chain(&grammar.comments)
            .chain(grammar.delimiters.iter().flatten())
            .chain(grammar.folders.iter().flatten())
            .flatten()
            .collect();
        if tokens.len() > 4096
            || tokens.iter().map(|s| s.len()).sum::<usize>() > 64 * 1024
            || tokens.iter().any(|s| s.len() > 256 || s.contains('\0'))
            || grammar.styles.len() > 48
        {
            return Err("The UDL contains too many or oversized tokens or styles.".into());
        }
        let mut regions = vec![
            Region::new(
                Class::Comment,
                &grammar.comments[3],
                &grammar.comments[4],
                &[],
                grammar,
            ),
            Region::new(
                Class::LineComment,
                &grammar.comments[0],
                &grammar.comments[2],
                &[],
                grammar,
            ),
        ];
        for (i, [open, escape, close]) in grammar.delimiters.iter().enumerate() {
            if grammar.paired_delimiters[i] && open.len() == close.len() && open.len() > 1 {
                if regions.len() + open.len() > 34 {
                    return Err("Too many paired UDL delimiters.".into());
                }
                let mut pairs: Vec<_> = open.iter().zip(close).enumerate().collect();
                pairs.sort_by_key(|(_, (opener, _))| std::cmp::Reverse(opener.len()));
                for (j, (opener, closer)) in pairs {
                    let escape = if escape.len() == open.len() {
                        &escape[j..=j]
                    } else {
                        escape.as_slice()
                    };
                    regions.push(Region::new(
                        Class::Delimiter(i),
                        std::slice::from_ref(opener),
                        std::slice::from_ref(closer),
                        escape,
                        grammar,
                    ));
                }
            } else {
                regions.push(Region::new(
                    Class::Delimiter(i),
                    open,
                    close,
                    escape,
                    grammar,
                ));
            }
        }
        let numbers = number_pattern(def);
        let mut matchers = Vec::new();
        for context in std::iter::once(None).chain(regions.iter().map(Some)) {
            let mask = context.map_or(u32::MAX, |region| region.nesting);
            let allows = |bit| mask & (1u32 << bit) != 0;
            let mut pieces = Vec::new();
            let mut tokens = Vec::new();
            let mut add = |token, pattern: String| {
                if !pattern.is_empty() {
                    pieces.push(format!("({pattern})"));
                    tokens.push(token);
                }
            };
            if let Some(region) = context {
                add(Token::Close, alternatives(&region.close, false, false));
                let escape = alternatives(&region.escape, false, false);
                if !escape.is_empty() {
                    add(Token::Escape, format!(r"(?:{escape}).?"));
                }
            }
            for (i, region) in regions.iter().enumerate() {
                let bit = if let Class::Delimiter(group) = region.class {
                    group
                } else {
                    i + 8
                };
                if allows(bit) {
                    add(Token::Open(i), alternatives(&region.open, false, false));
                }
            }
            for (i, group) in grammar.folders.iter().enumerate() {
                if i == 2 && !grammar.fold_comments {
                    continue;
                }
                for (j, words) in group.iter().enumerate() {
                    if (i == 0 && context.is_none())
                        || (i == 1 && allows(18 + j))
                        || (i == 2
                            && context.is_some_and(|r| {
                                matches!(r.class, Class::Comment | Class::LineComment)
                            })
                            && allows(21 + j))
                    {
                        add(Token::Fold(i, j), alternatives(words, i != 0, false));
                    }
                }
            }
            for (i, words) in grammar.keywords.iter().enumerate() {
                if allows(10 + i) {
                    add(
                        Token::Styled(Class::Keyword(i)),
                        alternatives(words, true, grammar.prefix[i]),
                    );
                }
            }
            if context.is_none() && !def.function_word.is_empty() {
                add(
                    Token::Styled(Class::Keyword(0)),
                    alternatives(std::slice::from_ref(&def.function_word), true, false),
                );
            }
            if allows(26) {
                add(Token::Styled(Class::Number), numbers.clone());
            }
            for (i, words) in grammar.operators.iter().enumerate() {
                if allows(24 + i) {
                    add(
                        Token::Styled(Class::Operator),
                        alternatives(words, i == 1, false),
                    );
                }
            }
            let regex = (!pieces.is_empty())
                .then(|| {
                    RegexBuilder::new(&pieces.join("|"))
                        .case_insensitive(def.ignore_case)
                        .build()
                })
                .transpose()
                .map_err(|_| "The UDL token lists are too complex.".to_owned())?;
            matchers.push(Matcher { regex, tokens });
        }
        let multiline = regions
            .iter()
            .any(|region| !region.open.is_empty() && !region.close.is_empty() && !region.eol)
            || (!grammar.comments[0].is_empty() && !grammar.comments[1].is_empty());
        let mut phrases = Vec::new();
        for (i, words) in grammar.keywords.iter().enumerate() {
            let multi: Vec<_> = words.iter().filter(|s| s.contains(' ')).cloned().collect();
            if multi.is_empty() {
                continue;
            }
            let pattern =
                alternatives(&multi, true, grammar.prefix[i]).replace(r"[\t ]+", r"[\r\n\t ]+");
            let re = RegexBuilder::new(&pattern)
                .case_insensitive(def.ignore_case)
                .size_limit(2 * 1024 * 1024)
                .build()
                .map_err(|e| e.to_string())?;
            phrases.push((re, i));
        }
        Ok(Self {
            phrases,
            matchers,
            regions,
            styles: grammar.styles.clone(),
            continuation: grammar.comments[1].clone(),
            pure_line_comment: grammar.pure_line_comment,
            fold_comments: grammar.fold_comments,
            fold_compact: grammar.fold_compact,
            has_folds: grammar.fold_comments
                || grammar.folders.iter().flatten().any(|v| !v.is_empty()),
            multiline,
        })
    }

    fn scan(&self, line: &str, row: &mut RowState, mut emit: impl FnMut(Range<usize>, Class)) {
        let mut pos = 0;
        while pos < line.len() {
            let active = row.stack.last().copied();
            let class = active.map_or(Class::Default, |i| self.regions[i].class);
            let matcher = &self.matchers[active.map_or(0, |i| i + 1)];
            let Some(found) = matcher
                .regex
                .as_ref()
                .and_then(|r| r.captures_at(line, pos))
            else {
                emit(pos..line.len(), class);
                break;
            };
            let span = found.get(0).unwrap().range();
            let token = matcher.tokens[found.iter().skip(1).position(|m| m.is_some()).unwrap()];
            emit(pos..span.start, class);
            pos = span.end;
            let color = match token {
                Token::Open(LINE) if !self.line_comment_allowed(&line[..span.start]) => class,
                Token::Open(i) => {
                    if i == LINE && line[..span.start].trim().is_empty() {
                        row.comment_line = true;
                    }
                    let region = &self.regions[i];
                    if row.stack.len() < 64 && (region.eol || !region.close.is_empty()) {
                        row.stack.push(i);
                        if i == BLOCK && self.fold_comments {
                            row.folds.push((3, 0));
                        }
                    }
                    self.regions[i].class
                }
                Token::Close => {
                    if row.stack.pop() == Some(BLOCK) && self.fold_comments {
                        row.folds.push((3, 2));
                    }
                    class
                }
                Token::Escape => class,
                Token::Styled(class) => class,
                Token::Fold(group, action) => {
                    row.folds.push((group, action));
                    Class::Folder(group)
                }
            };
            emit(span, color);
        }
        if let Some(i) = row.stack.iter().position(|&i| {
            self.regions[i].eol
                && (i != LINE
                    || !self
                        .continuation
                        .iter()
                        .any(|marker| !marker.is_empty() && line.trim_end().ends_with(marker)))
        }) {
            if self.fold_comments {
                row.folds.extend(
                    row.stack[i..]
                        .iter()
                        .filter(|&&id| id == BLOCK)
                        .map(|_| (3, 2)),
                );
            }
            row.stack.truncate(i);
        }
    }

    fn line_comment_allowed(&self, prefix: &str) -> bool {
        match self.pure_line_comment {
            1 => prefix.is_empty(),
            2 => prefix.trim().is_empty(),
            _ => true,
        }
    }

    fn style(&self, class: Class, theme: &dyn HighlightStyleResolver) -> HighlightStyle {
        let (name, semantic) = class.colors();
        let mut style = theme.style(semantic).unwrap_or_default();
        if let Some(defined) = self.styles.get(name) {
            style.color = defined.foreground.map(|c| rgb(c).into()).or(style.color);
            style.background_color = defined
                .background
                .map(|c| rgb(c).into())
                .or(style.background_color);
            if let Some(font) = defined.font {
                style.font_weight = Some(if font & 1 == 0 {
                    FontWeight::NORMAL
                } else {
                    FontWeight::BOLD
                });
                style.font_style = Some(if font & 2 == 0 {
                    FontStyle::Normal
                } else {
                    FontStyle::Italic
                });
                if font & 4 != 0 {
                    style.underline = Some(UnderlineStyle {
                        thickness: px(1.),
                        color: None,
                        wavy: false,
                    });
                }
            }
        }
        style
    }
}

#[derive(Default)]
struct RowState {
    stack: Vec<usize>,
    folds: Vec<(usize, usize)>,
    comment_line: bool,
}

struct Lexer {
    id: SharedString,
    rules: Rc<Grammar>,
    text: Rope,
    states: RefCell<Vec<RowState>>,
}

impl Lexer {
    fn scan(
        &self,
        line: usize,
        stack: Vec<usize>,
        emit: impl FnMut(Range<usize>, Class),
    ) -> RowState {
        let slice = self.text.slice_line(line);
        let owned;
        let text = if let Some(text) = slice.as_str() {
            text
        } else {
            owned = slice.to_string();
            &owned
        };
        let mut row = RowState {
            comment_line: stack.contains(&LINE),
            stack,
            ..Default::default()
        };
        self.rules.scan(text.trim_end_matches('\r'), &mut row, emit);
        row
    }

    // Include surrounding lines for clipped viewport requests. Never feed joined
    // lines to the normal scanner: doing so would extend line comments.
    fn cross_line(
        &self,
        first: usize,
        last: usize,
        states: &mut Vec<RowState>,
    ) -> Vec<(Range<usize>, Class)> {
        if self.rules.phrases.is_empty() {
            return vec![];
        }
        let start = first.saturating_sub(15);
        let end = (last + 16).min(self.text.lines_len());
        let base = self.text.line_start_offset(start);
        let stop = self.text.line_end_offset(end - 1);
        if stop.saturating_sub(base) > 2 * 1024 * 1024 {
            return vec![];
        }
        let source = self.text.slice(base..stop).to_string();
        let mut matches = Vec::new();
        for (re, i) in &self.rules.phrases {
            for m in re.find_iter(&source) {
                if m.as_str().contains('\n')
                    && m.as_str().bytes().filter(|b| *b == b'\n').count() <= 15
                {
                    matches.push((base + m.start()..base + m.end(), *i));
                }
            }
        }
        if matches.is_empty() {
            return vec![];
        }
        matches.sort_by_key(|(r, i)| (r.start, *i));
        if self.rules.multiline {
            self.cache(states, start)
        }
        let mut stack = states
            .get(start.wrapping_sub(1))
            .map(|r| r.stack.clone())
            .unwrap_or_default();
        let mut protected = vec![];
        for line in start..end {
            let offset = self.text.line_start_offset(line);
            stack = self
                .scan(line, stack, |r, class| {
                    if matches!(
                        class,
                        Class::Delimiter(_) | Class::LineComment | Class::Comment
                    ) {
                        protected.push((
                            offset + r.start..offset + r.end,
                            self.rules
                                .styles
                                .get(class.colors().0)
                                .map_or(0, |s| s.nesting),
                        ));
                    }
                })
                .stack;
        }
        let mut cursor = 0;
        matches
            .into_iter()
            .filter_map(|(r, i)| {
                if r.start < cursor {
                    return None;
                }
                let first = protected.partition_point(|(s, _)| s.end <= r.start);
                if protected[first..]
                    .iter()
                    .take_while(|(s, _)| s.start < r.end)
                    .any(|(_, mask)| mask & (1 << (10 + i)) == 0)
                {
                    return None;
                }
                cursor = r.end;
                Some((r, Class::Keyword(i)))
            })
            .collect()
    }

    fn cache(&self, states: &mut Vec<RowState>, through: usize) {
        while states.len() < through {
            let stack = states
                .last()
                .map(|row| row.stack.clone())
                .unwrap_or_default();
            states.push(self.scan(states.len(), stack, |_, _| {}));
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
        self.text = text.clone();
        self.states
            .get_mut()
            .truncate(edit.map_or(0, |edit| edit.start_position.row));
    }

    fn styles(
        &self,
        range: &Range<usize>,
        theme: &dyn HighlightStyleResolver,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        if range.is_empty() {
            return Vec::new();
        }
        let first = self.text.offset_to_point(range.start).row;
        let last = self.text.offset_to_point(range.end - 1).row;
        let mut states = self.states.borrow_mut();
        let phrases = self.cross_line(first, last, &mut states);
        if self.rules.multiline {
            self.cache(&mut states, first);
        }
        let mut stack = states
            .get(first.wrapping_sub(1))
            .map(|row| row.stack.clone())
            .unwrap_or_default();
        let mut runs = Vec::new();
        let mut cursor = range.start;
        let mut emit = |span: Range<usize>, class| {
            let start = span.start.max(range.start);
            let end = span.end.min(range.end);
            if start < end {
                if cursor < start {
                    runs.push((cursor..start, self.rules.style(Class::Default, theme)));
                }
                runs.push((start..end, self.rules.style(class, theme)));
                cursor = end;
            }
        };
        for i in first..=last {
            let offset = self.text.line_start_offset(i);
            let row = self.scan(i, stack, |span, class| {
                let mut pos = offset + span.start;
                let end = offset + span.end;
                let idx = phrases.partition_point(|(s, _)| s.end <= pos);
                for (s, k) in phrases[idx..].iter().take_while(|(s, _)| s.start < end) {
                    if pos < s.start {
                        emit(pos..s.start, class)
                    }
                    emit(pos.max(s.start)..end.min(s.end), *k);
                    pos = end.min(s.end);
                }
                if pos < end {
                    emit(pos..end, class)
                }
            });
            stack = row.stack.clone();
            if i == states.len() {
                states.push(row);
            }
        }
        if cursor < range.end {
            runs.push((cursor..range.end, self.rules.style(Class::Default, theme)));
        }
        runs
    }

    fn fold_ranges(&self, _: &Rope) -> Vec<FoldRange> {
        if !self.rules.has_folds {
            return Vec::new();
        }
        let mut states = self.states.borrow_mut();
        self.cache(&mut states, self.text.lines_len());
        let mut open: [Vec<usize>; 4] = Default::default();
        let mut result = Vec::new();
        let mut comments = None;
        for (row, state) in states.iter().enumerate() {
            if self.rules.fold_comments {
                if state.comment_line {
                    comments.get_or_insert(row);
                } else if let Some(start) = comments.take()
                    && start + 1 < row
                {
                    result.push(FoldRange::new(start, row - 1));
                }
            }
            for &(group, action) in &state.folds {
                if action != 0
                    && let Some(start) = open[group].pop()
                {
                    let mut end = if action == 1 {
                        row.saturating_sub(1)
                    } else {
                        row
                    };
                    if self.rules.fold_compact && action == 2 {
                        while end + 1 < states.len()
                            && self
                                .text
                                .slice_line(end + 1)
                                .chars()
                                .all(char::is_whitespace)
                        {
                            end += 1;
                        }
                    }
                    if start < end {
                        result.push(FoldRange::new(start, end));
                    }
                }
                if action != 2 {
                    open[group].push(row);
                }
            }
        }
        if let Some(start) = comments
            && start + 1 < states.len()
        {
            result.push(FoldRange::new(start, states.len() - 1));
        }
        result.sort_unstable_by_key(|f| (f.start_line, f.end_line));
        result.dedup();
        result
    }
}

pub(in crate::editor) fn validate(def: &UserLanguage) -> Result<(), String> {
    Grammar::compile(def, def.grammar.as_ref().unwrap()).map(|_| ())
}

pub(in crate::editor) fn factory(def: &UserLanguage) -> InputHighlighterFactory {
    let id = super::id(def);
    let grammar = Grammar::compile(def, def.grammar.as_ref().unwrap())
        .ok()
        .map(Rc::new);
    Rc::new(move |name| {
        if name != id.as_ref() {
            return None;
        }
        Some(Box::new(Lexer {
            id: id.clone(),
            rules: grammar.as_ref()?.clone(),
            text: Rope::new(),
            states: RefCell::default(),
        }))
    })
}

#[cfg(test)]
mod tests {
    use super::{Class, Grammar, Lexer, RowState};
    use gpui_kit::component::input::{FoldRange, HighlightStyleResolver, InputHighlighter, Rope};
    use gpui_kit::{FontStyle, FontWeight, HighlightStyle, rgb};
    use std::{cell::RefCell, rc::Rc};

    const DEMO: &str = r#"<NotepadPlus><UserLang name="Demo" ext="demo"><Settings>
        <Global caseIgnored="yes" allowFoldOfComments="yes" foldCompact="yes" decimalSeparator="1"/>
        <Prefix Keywords2="yes"/>
    </Settings><KeywordLists>
        <Keywords name="Comments">00// 01\ 02((EOL)) 03/* 04*/</Keywords>
        <Keywords name="Delimiters">00[ 01\ 02] 03{ 04 05}</Keywords>
        <Keywords name="Keywords1">"end if" run</Keywords>
        <Keywords name="Keywords2">pre</Keywords>
        <Keywords name="Operators1">== =</Keywords><Keywords name="Operators2">and</Keywords>
        <Keywords name="Folders in code2, open">begin</Keywords>
        <Keywords name="Folders in code2, middle">else</Keywords>
        <Keywords name="Folders in code2, close">finish</Keywords>
    </KeywordLists><Styles>
        <WordsStyle name="KEYWORDS1" colorStyle="1" fgColor="0345AB" bgColor="FFFFFF" fontStyle="5"/>
        <WordsStyle name="KEYWORDS2" colorStyle="2" fgColor="FFFFFF" bgColor="CAFE70" fontStyle="2"/>
        <WordsStyle name="DELIMITERS1" nesting="1026"/>
    </Styles></UserLang></NotepadPlus>"#;

    fn grammar() -> Grammar {
        let def = super::super::from_xml(DEMO).unwrap();
        Grammar::compile(&def, def.grammar.as_ref().unwrap()).unwrap()
    }

    #[test]
    fn imported_number_rules_obey_affixes_and_word_boundaries() {
        let xml = r#"<UserLang name="Example"><Settings><Global caseIgnored="yes" decimalSeparator="2"/></Settings>
            <Keywords name="Numbers, prefix1">$</Keywords>
            <Keywords name="Numbers, prefix2">0x</Keywords>
            <Keywords name="Numbers, extras1">A B C D E F</Keywords>
            <Keywords name="Numbers, extras2">a b</Keywords>
            <Keywords name="Numbers, suffix1">H</Keywords>
            <Keywords name="Numbers, suffix2">ms %</Keywords>
            <Keywords name="Numbers, range">..</Keywords></UserLang>"#;
        let def = super::super::from_xml(xml).unwrap();
        let grammar = Grammar::compile(&def, def.grammar.as_ref().unwrap()).unwrap();
        let line = "0x1af 0xG foo0xFF $2.50 101abH 3,5ms 90% 2..12 17msLong 0xa..0xF";
        let mut found = Vec::new();
        grammar.scan(line, &mut RowState::default(), |span, class| {
            if class == Class::Number {
                found.push(&line[span]);
            }
        });
        assert_eq!(
            found,
            [
                "0x1af", "$2.50", "101abH", "3,5ms", "90%", "2..12", "0xa..0xF"
            ]
        );
    }

    #[test]
    fn paired_delimiters_keep_their_own_close_across_lines() {
        for (markers, paired) in [
            ("00[ 00{ 01 02] 02}", true),
            ("00(([ {)) 01 02((] }))", false),
        ] {
            let xml = format!(
                r#"<UserLang name="Example"><Keywords name="Delimiters">{markers}</Keywords></UserLang>"#
            );
            let def = super::super::from_xml(&xml).unwrap();
            let grammar = Grammar::compile(&def, def.grammar.as_ref().unwrap()).unwrap();
            for (begin, end) in [("[a}b", "]"), ("{x]y", "}")] {
                let mut row = RowState::default();
                grammar.scan(begin, &mut row, |_, _| {});
                assert_eq!(!row.stack.is_empty(), paired);
                grammar.scan(end, &mut row, |_, _| {});
                assert!(row.stack.is_empty());
            }
        }
    }

    #[test]
    fn groups_prefixes_operators_numbers_and_phrases() {
        let rules = grammar();
        let mut row = RowState::default();
        let line = "END\tIF present prelude == and candy 3,14";
        let mut actual = Vec::new();
        rules.scan(line, &mut row, |span, class| {
            if !span.is_empty() && class != Class::Default {
                actual.push((&line[span], class));
            }
        });
        assert_eq!(
            actual,
            [
                ("END\tIF", Class::Keyword(0)),
                ("present", Class::Keyword(1)),
                ("prelude", Class::Keyword(1)),
                ("==", Class::Operator),
                ("and", Class::Operator),
                ("3,14", Class::Number),
            ]
        );
    }

    #[test]
    fn style_masks_and_nesting_survive_xml_import() {
        struct Theme;
        impl HighlightStyleResolver for Theme {
            fn style(&self, _: &str) -> Option<HighlightStyle> {
                None
            }
        }
        let rules = grammar();
        let first = rules.style(Class::Keyword(0), &Theme);
        assert_eq!(first.color, Some(rgb(0x0345ab).into()));
        assert_eq!(first.background_color, None);
        assert_eq!(first.font_weight, Some(FontWeight::BOLD));
        assert!(first.underline.is_some());
        let second = rules.style(Class::Keyword(1), &Theme);
        assert_eq!(second.color, None);
        assert_eq!(second.background_color, Some(rgb(0xcafe70).into()));
        assert_eq!(second.font_style, Some(FontStyle::Italic));
        let mut row = RowState::default();
        let mut runs = Vec::new();
        let line = "[Run {Run} \\] run] prelude";
        rules.scan(line, &mut row, |span, class| {
            if !span.is_empty() {
                runs.push((&line[span], class));
            }
        });
        assert!(runs.contains(&("Run", Class::Keyword(0))));
        assert!(runs.contains(&("Run", Class::Delimiter(1))));
        assert!(runs.contains(&("\\]", Class::Delimiter(0))));
        assert!(runs.contains(&("prelude", Class::Keyword(1))));
        assert!(row.stack.is_empty());
    }

    #[test]
    fn multiline_phrases_respect_nested_regions_and_clipped_views() {
        let src = "END\r\n  IF\n/* end\nif */\n{end\nif}\n[end\nif]\n// end\nif";
        let lexer = Lexer {
            id: "demo".into(),
            rules: Rc::new(grammar()),
            text: Rope::from(src),
            states: RefCell::default(),
        };
        let found = lexer.cross_line(1, 1, &mut vec![]);
        assert_eq!(
            found
                .iter()
                .map(|(r, _)| &src[r.clone()])
                .collect::<Vec<_>>(),
            ["END\r\n  IF", "end\nif"]
        );
        assert_eq!(found[1].0.start, src.find("[end").unwrap() + 1);
        let theme = gpui_kit::component::highlighter::HighlightTheme::default_light();
        let i = src.find("IF").unwrap();
        assert_eq!(
            lexer.styles(&(i..i + 2), theme.as_ref())[0].1.color,
            Some(rgb(0x0345ab).into())
        );
    }

    #[test]
    fn folds_ignore_comments_and_split_middle_sections() {
        let text =
            Rope::from("begin\nrun\nelse\nrun\n/* begin\nfinish */\nfinish\n\n// one\n// two\nend");
        let lexer = Lexer {
            id: "demo".into(),
            rules: Rc::new(grammar()),
            text: text.clone(),
            states: RefCell::default(),
        };
        assert_eq!(
            lexer.fold_ranges(&text),
            [
                FoldRange::new(0, 1),
                FoldRange::new(2, 7),
                FoldRange::new(4, 5),
                FoldRange::new(8, 9)
            ]
        );
    }
}
