use super::{App, AppContext, HoverProvider, Rope, RopeExt, Task, Window};
use lsp_types::{Hover, HoverContents, MarkupContent, MarkupKind};
use regex::Regex;
use std::sync::LazyLock;

const CALL_WINDOW: usize = 16 * 1024;
const DEFINITION_WINDOW: usize = 64 * 1024;

pub(super) struct Provider(pub String, pub i32);

impl HoverProvider for Provider {
    fn hover(
        &self,
        text: &Rope,
        offset: usize,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<anyhow::Result<Option<Hover>>> {
        let text = text.clone();
        let language = self.0.clone();
        let index = self.1;
        let api = super::definitions::api(&language);
        cx.background_spawn(async move {
            Ok(
                with_api(&text, offset, &language, index, api.as_deref()).map(|markdown| {
                    let position = text.offset_to_position(offset);
                    Hover {
                        contents: HoverContents::Markup(MarkupContent {
                            kind: MarkupKind::Markdown,
                            value: markdown,
                        }),
                        range: Some(lsp_types::Range::new(position, position)),
                    }
                }),
            )
        })
    }
}

pub(super) fn supported(language: &str) -> bool {
    matches!(
        language,
        "rust"
            | "python"
            | "javascript"
            | "typescript"
            | "tsx"
            | "go"
            | "swift"
            | "kotlin"
            | "java"
            | "c"
            | "cpp"
            | "csharp"
    )
}

fn identifier(ch: char) -> bool {
    ch.is_alphanumeric() || matches!(ch, '_' | '$')
}

fn floor(text: &Rope, mut offset: usize) -> usize {
    while !text.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

// Only structural punctuation outside strings and comments reaches the visitor.
fn punctuation(source: &str, language: &str, mut visit: impl FnMut(usize, char) -> bool) {
    let mut chars = source.char_indices().peekable();
    while let Some((at, ch)) = chars.next() {
        let next = chars.peek().map(|&(_, ch)| ch);
        if ch == '#' && language == "python"
            || ch == '/' && next == Some('/') && language != "python"
        {
            chars.by_ref().find(|&(_, c)| c == '\n');
        } else if ch == '/' && next == Some('*') && language != "python" {
            chars.next();
            while let Some((_, c)) = chars.next() {
                if c == '*' && chars.next_if(|&(_, n)| n == '/').is_some() {
                    break;
                }
            }
        } else if matches!(ch, '\'' | '"' | '`') {
            if ch == '\''
                && language == "rust"
                && next.is_some_and(identifier)
                && source[at + 1..].chars().nth(1) != Some('\'')
            {
                continue; // Lifetime, not a quoted character.
            }
            let triple = language == "python"
                && source[at..].starts_with(if ch == '\'' { "'''" } else { "\"\"\"" });
            if triple {
                chars.next();
                chars.next();
            }
            while let Some((index, current)) = chars.next() {
                if current == '\\' {
                    chars.next();
                } else if current == ch
                    && (!triple
                        || source[index + 1..].starts_with(if ch == '\'' { "''" } else { "\"\"" }))
                {
                    if triple {
                        chars.next();
                        chars.next();
                    }
                    break;
                }
            }
        } else if "()[]{},<>".contains(ch) && !visit(at, ch) {
            break;
        }
    }
}

fn closing(open: char) -> Option<char> {
    Some(match open {
        '(' => ')',
        '[' => ']',
        '{' => '}',
        '<' => '>',
        _ => return None,
    })
}

struct Frame {
    open: char,
    at: usize,
    argument: usize,
    start: usize,
}

fn calls(source: &str, language: &str) -> Vec<Frame> {
    let mut stack: Vec<Frame> = vec![];
    punctuation(source, language, |at, ch| {
        match ch {
            '(' | '[' | '{' => stack.push(Frame {
                open: ch,
                at,
                argument: 0,
                start: at + 1,
            }),
            ')' | ']' | '}' if stack.last().and_then(|frame| closing(frame.open)) == Some(ch) => {
                stack.pop();
            }
            ',' => {
                if let Some(frame) = stack.last_mut() {
                    frame.argument += 1;
                    frame.start = at + 1;
                }
            }
            _ => {}
        }
        true
    });
    stack
}

fn name_before(source: &str) -> &str {
    let prefix = source.trim_end();
    let start = prefix
        .rfind(|ch| !identifier(ch))
        .map_or(0, |at| at + prefix[at..].chars().next().unwrap().len_utf8());
    &prefix[start..]
}

static NAMED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"\b(?:fn|def|func|fun|function)\s+([$\p{L}_][$\p{L}\p{N}_]*)\s*(?:<[^()\r\n]{1,128}>\s*)?\(",
).unwrap()
});
static ARROW: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:const|let|var)\s+([$\p{L}_][$\p{L}\p{N}_]*)\s*=\s*(?:async\s+)?\(").unwrap()
});
static TYPED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?m)(?:^|[;{}])\s*(?:[\p{L}_][\p{L}\p{N}_:<>,?\[\]*&]*[ \t]+)+([$\p{L}_][$\p{L}\p{N}_]*)[ \t]*\(",
).unwrap()
});

fn parameters(source: &str, language: &str) -> Option<(Vec<String>, usize)> {
    let mut params = vec![];
    let mut end = None;
    let mut start = 0;
    let mut nesting = Vec::new();
    punctuation(
        &source[..source.floor_char_boundary(source.len().min(4096))],
        language,
        |at, ch| {
            if ch == ')' && nesting.is_empty() {
                end = Some(at);
                return false;
            }
            if ch == ',' && nesting.is_empty() {
                params.push(
                    source[start..at]
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" "),
                );
                start = at + 1;
            } else if let Some(close) = closing(ch) {
                nesting.push(close);
            } else if nesting.last() == Some(&ch) {
                nesting.pop();
            }
            true
        },
    );
    let end = end?;
    let last = source[start..end]
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if !last.is_empty() && last != "void" {
        params.push(last);
    }
    if params.len() > 32 {
        return None;
    }
    Some((params, end))
}

fn declarations(source: &str, offset: usize, name: &str, language: &str) -> Vec<Vec<String>> {
    let mut patterns = vec![(&*NAMED, false, false)];
    if matches!(language, "javascript" | "typescript" | "tsx") {
        patterns.push((&*ARROW, true, false));
    }
    if matches!(language, "java" | "c" | "cpp" | "csharp") {
        patterns.push((&*TYPED, false, true));
    }
    let candidates = patterns.into_iter().flat_map(|(pattern, arrow, typed)| {
        pattern.captures_iter(source).filter_map(move |found| {
            let declaration = found.get(0)?;
            if found.get(1)?.as_str() != name || declaration.end() == offset + 1 {
                return None;
            }
            let after = &source[declaration.end()..];
            let (params, end) = parameters(after, language)?;
            let suffix = after[end + 1..].trim_start();
            if arrow && !suffix.starts_with("=>") && !suffix.starts_with(':')
                || typed
                    && (!suffix.starts_with(['{', ';'])
                        || declaration
                            .as_str()
                            .split_whitespace()
                            .any(|token| matches!(token, "return" | "new" | "await" | "throw")))
            {
                return None;
            }
            Some((offset.abs_diff(declaration.start()), params))
        })
    });
    // Bound the retained signatures even for generated source files.
    let mut variants: Vec<(usize, Vec<String>)> = Vec::new();
    for (distance, params) in candidates {
        if let Some((old, _)) = variants
            .iter_mut()
            .find(|(_, existing)| *existing == params)
        {
            *old = distance.min(*old);
        } else {
            variants.push((distance, params));
        }
        variants.sort_by_key(|v| v.0);
        variants.truncate(32);
    }
    variants.into_iter().map(|(_, params)| params).collect()
}

fn builtin(language: &str, name: &str) -> Option<&'static [&'static str]> {
    Some(match (language, name) {
        ("python", "print") => &[
            "*objects",
            "sep=' '",
            "end='\\n'",
            "file=None",
            "flush=False",
        ],
        ("python", "range") => &["start", "stop", "step=1"],
        ("python", "open") => &[
            "file",
            "mode='r'",
            "buffering=-1",
            "encoding=None",
            "errors=None",
            "newline=None",
            "closefd=True",
            "opener=None",
        ],
        ("python", "len") => &["obj"],
        ("python", "enumerate") => &["iterable", "start=0"],
        ("python", "sorted") => &["iterable", "key=None", "reverse=False"],
        ("javascript" | "typescript" | "tsx", "parseInt") => &["string", "radix"],
        ("javascript" | "typescript" | "tsx", "setTimeout" | "setInterval") => {
            &["callback", "delay", "...args"]
        }
        ("javascript" | "typescript" | "tsx", "fetch") => &["resource", "options"],
        ("javascript" | "typescript" | "tsx", "stringify") => &["value", "replacer", "space"],
        ("javascript" | "typescript" | "tsx", "parse") => &["text", "reviver"],
        ("rust", "drop") => &["value: T"],
        ("rust", "swap") => &["a: &mut T", "b: &mut T"],
        ("rust", "replace") => &["dest: &mut T", "src: T"],
        ("rust", "min" | "max") => &["v1: T", "v2: T"],
        ("c" | "cpp", "printf") => &["const char *format", "..."],
        ("c" | "cpp", "memcpy" | "memmove") => &["void *dest", "const void *src", "size_t count"],
        ("go", "append") => &["slice []T", "values ...T"],
        ("go", "copy") => &["dst []T", "src []T"],
        ("go", "Printf") => &["format string", "a ...any"],
        _ => return None,
    })
}

fn code(value: &str) -> String {
    let longest = value.split(|ch| ch != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest + 1);
    format!("{fence} {value} {fence}")
}

fn render(name: &str, params: &[String], argument: usize, keyword: Option<&str>) -> String {
    let variadic = params
        .iter()
        .position(|p| p.starts_with('*') || p.contains("..."));
    let active = keyword
        .and_then(|keyword| {
            params.iter().position(|p| {
                p.trim_start_matches('*').split(|ch| !identifier(ch)).next() == Some(keyword)
            })
        })
        .or_else(|| variadic.filter(|&index| argument >= index))
        .or_else(|| (argument < params.len()).then_some(argument));
    let Some(active) = active else {
        return code(&format!("{name}({})", params.join(", ")));
    };
    let leading = if active == 0 {
        format!("{name}(")
    } else {
        format!("{name}({},", params[..active].join(", "))
    };
    let trailing = if active + 1 == params.len() {
        ")".to_owned()
    } else {
        format!(", {})", params[active + 1..].join(", "))
    };
    format!(
        "{} **{}** {}",
        code(&leading),
        code(&params[active]),
        code(&trailing)
    )
}

#[cfg(test)]
fn hint(text: &Rope, offset: usize, language: &str) -> Option<String> {
    hint_at(text, offset, language, 0)
}
#[cfg(test)]
fn hint_at(text: &Rope, offset: usize, language: &str, index: i32) -> Option<String> {
    with_api(text, offset, language, index, None)
}
fn with_api(
    text: &Rope,
    offset: usize,
    language: &str,
    index: i32,
    api: Option<&super::definitions::Api>,
) -> Option<String> {
    if offset > text.len() || !text.is_char_boundary(offset) {
        return None;
    }
    let lo = floor(text, offset.saturating_sub(CALL_WINDOW));
    let before = text.slice(lo..offset).to_string();
    if !before.contains('(') {
        return None;
    }
    let frames = calls(&before, language);
    let mut definitions = None;
    for frame in frames
        .into_iter()
        .rev()
        .filter(|frame| frame.open == '(')
        .take(8)
    {
        let name = name_before(&before[..frame.at]);
        if name.is_empty()
            || matches!(
                name,
                "if" | "else" | "while" | "switch" | "for" | "match" | "return" | "catch"
            )
        {
            continue;
        }
        let (source, base) = definitions.get_or_insert_with(|| {
            let lo = floor(text, offset.saturating_sub(DEFINITION_WINDOW));
            let end = floor(
                text,
                offset.saturating_add(DEFINITION_WINDOW).min(text.len()),
            );
            (text.slice(lo..end).to_string(), lo)
        });
        let mut variants = declarations(source, lo + frame.at - *base, name, language);
        let imported = api.and_then(|api| api.signatures(name)).unwrap_or_default();
        let local = variants.len();
        variants.extend(imported.iter().map(|v| v.params.clone()));
        if variants.is_empty()
            && let Some(params) = builtin(language, name)
        {
            variants.push(params.iter().map(|s| (*s).to_owned()).collect());
        }
        if !variants.is_empty() {
            let selected = index.rem_euclid(variants.len() as i32) as usize;
            let params = &variants[selected];
            let keyword = (language == "python")
                .then(|| before[frame.start..].split_once('='))
                .flatten()
                .and_then(|(name, rest)| {
                    (!rest.starts_with('=')
                        && !name.trim().is_empty()
                        && name.trim().chars().all(identifier))
                    .then_some(name.trim())
                });
            let mut tip = render(name, params, frame.argument, keyword);
            if let Some(v) = selected.checked_sub(local).and_then(|i| imported.get(i))
                && !v.result.is_empty()
            {
                tip = format!("{tip} → {}", code(&v.result));
            }
            return Some(if variants.len() > 1 {
                format!("{} / {}  ·  {tip}", selected + 1, variants.len())
            } else {
                tip
            });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imported_api_tracks_active_argument_and_overloads() {
        let api=crate::editor::definitions::parse_api(r#"<NotepadPlus><AutoComplete language="Demo"><Environment ignoreCase="yes"/><KeyWord name="draw" func="yes"><Overload retVal="void"><Param name="x"/><Param name="y"/></Overload><Overload retVal="Color"><Param name="width"/><Param name="height"/></Overload></KeyWord></AutoComplete></NotepadPlus>"#).unwrap();
        let text = Rope::from("DRAW(other(2, 1), ");
        let tip = super::with_api(&text, text.len(), "demo", -1, Some(&api)).unwrap();
        assert!(
            tip.contains("2 / 2")
                && tip.contains("height")
                && tip.contains("**")
                && tip.contains("Color"),
            "{tip}"
        );
        assert!(hint(&text, text.len(), "demo").is_none());
    }
    #[test]
    fn overloads_cycle_in_both_directions_and_deduplicate() {
        let src = "int draw(int x);\nint draw(int x);\nint draw(double x, int y);\ndraw(";
        let text = Rope::from(src);
        let next = |step| hint_at(&text, src.len(), "cpp", step).unwrap();
        assert!(next(0).contains("1 / 2"));
        assert!(next(0).contains("double x"));
        assert!(next(-1).contains("int x"));
        assert_eq!(next(1), next(-1));
        assert_eq!(next(0), next(2));
    }

    #[test]
    fn local_signatures_ignore_nested_calls_strings_and_type_commas() {
        let code = "fn paint(色: Vec<(i16, i16)>, label: &str, mode: Mode) {}\npaint(vec![(1, 2)], \"a,b\", ";
        let tip = hint(&Rope::from(code), code.len(), "rust").unwrap();
        assert!(tip.contains("**` mode: Mode `**"));
        assert!(tip.contains("色: Vec<(i16, i16)>"));
    }

    #[test]
    fn builtin_and_keyword_hints_highlight_the_argument() {
        let code = "print('a', 'b', sep=\"";
        let tip = hint(&Rope::from(code), code.len(), "python").unwrap();
        assert!(tip.contains("**` sep=' ' `**"));
        let finished = "parseInt('f', 16)";
        assert!(hint(&Rope::from(finished), finished.len(), "javascript").is_none());
    }
}
