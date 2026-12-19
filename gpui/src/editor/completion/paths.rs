use super::{
    CompletionItem, CompletionItemKind, CompletionTextEdit, Path, PathBuf, Rope, RopeExt, TextEdit,
};
use std::{fs, ops::Range};

const MAX_FRAGMENT: usize = 2048;

fn boundary(ch: char) -> bool {
    ch.is_whitespace() || "=<>|;(),[]{}".contains(ch)
}

fn unescape(raw: &str) -> String {
    let mut chars = raw.chars();
    let mut out = String::with_capacity(raw.len());
    while let Some(c) = chars.next() {
        out.push(if c == '\\' {
            chars.next().unwrap_or(c)
        } else {
            c
        });
    }
    out
}

fn escape(name: &str, quote: Option<char>) -> String {
    let mut out = String::with_capacity(name.len());
    for ch in name.chars() {
        if ch == '\\'
            || quote == Some(ch)
            || quote.is_none() && (boundary(ch) || "'\"`$#&*!?".contains(ch))
        {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

struct Fragment<'a> {
    directory: &'a str,
    basename: &'a str,
    quote: Option<char>,
    start: usize,
}

fn fragment(line: &str, manual: bool) -> Option<Fragment<'_>> {
    let mut quote = None;
    let mut escaped = false;
    let mut start = 0;
    for (at, ch) in line.char_indices() {
        if escaped {
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if quote == Some(ch) {
            quote = None;
            start = at + ch.len_utf8();
        } else if quote.is_none() {
            if matches!(ch, '\'' | '"' | '`') {
                quote = Some(ch);
                start = at + ch.len_utf8();
            } else if boundary(ch) {
                start = at + ch.len_utf8();
            }
        }
    }
    let token = &line[start..];
    let slash = token.rfind('/').map(|at| at + 1);
    if token.contains("://")
        || (token == "/" && !manual && quote.is_none())
        || slash.is_none() && (!manual || quote.is_none() || token.is_empty())
    {
        return None;
    }
    let (directory, basename) = token.split_at(slash.unwrap_or(0));
    Some(Fragment {
        directory,
        basename,
        quote,
        start: start + directory.len(),
    })
}

fn directory(raw: &str, context: Option<&Path>) -> Option<PathBuf> {
    let decoded = unescape(raw);
    if let Some(home) = decoded.strip_prefix("~/") {
        return Some(PathBuf::from(std::env::var_os("HOME")?).join(home));
    }
    let path = PathBuf::from(decoded);
    if path.is_absolute() {
        return Some(path);
    }
    Some(
        context
            .map(Path::to_owned)
            .or_else(|| std::env::current_dir().ok())?
            .join(path),
    )
}

fn range_after(text: &Rope, offset: usize, quote: Option<char>) -> (Range<usize>, bool) {
    let mut end = offset;
    let mut escaped = false;
    for ch in text.chars_at(offset).take(MAX_FRAGMENT) {
        if !escaped && ch == '/' {
            return (offset..end, true);
        }
        if ch.is_control()
            || (!escaped
                && (quote == Some(ch)
                    || quote.is_none() && (boundary(ch) || matches!(ch, '\'' | '"' | '`'))))
        {
            break;
        }
        escaped = !escaped && ch == '\\';
        end += ch.len_utf8();
    }
    (offset..end, false)
}

pub(super) fn items(
    text: &Rope,
    offset: usize,
    context: Option<&Path>,
    manual: bool,
) -> Vec<CompletionItem> {
    if offset > text.len() || !text.is_char_boundary(offset) {
        return vec![];
    }
    let mut prefix: Vec<_> = text
        .chars_at(offset)
        .reversed()
        .take_while(|&ch| !matches!(ch, '\n' | '\r'))
        .take(MAX_FRAGMENT + 1)
        .collect();
    if prefix.len() > MAX_FRAGMENT {
        return vec![];
    }
    prefix.reverse();
    let prefix: String = prefix.into_iter().collect();
    let Some(fragment) = fragment(&prefix, manual) else {
        return vec![];
    };
    let Some(directory) = directory(fragment.directory, context) else {
        return vec![];
    };
    let Ok(entries) = fs::read_dir(directory) else {
        return vec![];
    };
    let (tail, existing_slash) = range_after(text, offset, fragment.quote);
    let start = offset - (prefix.len() - fragment.start);
    let range = lsp_types::Range::new(
        text.offset_to_position(start),
        text.offset_to_position(tail.end),
    );
    let needle = unescape(fragment.basename);
    let folded = needle.to_lowercase();
    let mut matches: Vec<_> = entries
        .take(8192)
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            if name.starts_with('.') && !needle.starts_with('.')
                || name.chars().any(char::is_control)
                || !name.to_lowercase().starts_with(&folded)
            {
                return None;
            }
            let kind = entry.file_type().ok()?;
            let folder = kind.is_dir() || kind.is_symlink() && entry.path().is_dir();
            if existing_slash && !folder {
                return None;
            }
            Some((!name.starts_with(&needle), !folder, name))
        })
        .collect();
    matches.sort_unstable();
    matches
        .into_iter()
        .take(48)
        .map(|(_, file, name)| {
            let replacement = escape(&name, fragment.quote);
            let (label, replacement) = if file {
                (name, replacement)
            } else {
                (
                    format!("{name}/"),
                    if existing_slash {
                        replacement
                    } else {
                        format!("{replacement}/")
                    },
                )
            };
            CompletionItem {
                label,
                filter_text: Some(needle.clone()),
                kind: Some(if file {
                    CompletionItemKind::FILE
                } else {
                    CompletionItemKind::FOLDER
                }),
                text_edit: Some(CompletionTextEdit::Edit(TextEdit::new(range, replacement))),
                ..Default::default()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_and_escaped_paths_keep_their_component_prefix() {
        let result = fragment(r#"load("some place/ab"#, false).unwrap();
        assert_eq!(
            (
                result.directory,
                result.basename,
                result.quote,
                result.start
            ),
            ("some place/", "ab", Some('"'), 17)
        );
        assert_eq!(
            unescape(fragment(r"open ./some\ place/ab", false).unwrap().directory),
            "./some place/"
        );
        assert_eq!(escape("résumé 1.txt", None), "résumé\\ 1.txt");
        assert!(fragment("https://example.com/abc", false).is_none());
        assert!(fragment("a /", false).is_none());
    }

    #[test]
    fn paths_replace_only_the_current_component_in_utf16_coordinates() {
        let root = std::env::temp_dir().join(format!("nrr-path-completion-{}", std::process::id()));
        fs::create_dir_all(root.join("some place/résumé")).unwrap();
        fs::write(root.join("some place/répertoire.txt"), "").unwrap();
        let source = "🦀 load(\"some place/rézz\")";
        let text = Rope::from(source);
        let caret = source.find("zz").unwrap();
        let hits = items(&text, caret, Some(&root), false);
        fs::remove_dir_all(root).unwrap();
        assert_eq!(
            hits.iter()
                .map(|item| item.label.as_str())
                .collect::<Vec<_>>(),
            ["résumé/", "répertoire.txt"]
        );
        let Some(CompletionTextEdit::Edit(edit)) = &hits[0].text_edit else {
            panic!()
        };
        let range =
            text.position_to_offset(&edit.range.start)..text.position_to_offset(&edit.range.end);
        assert_eq!(text.slice(range).to_string(), "rézz");
        assert_eq!(edit.new_text, "résumé/");
    }
}
