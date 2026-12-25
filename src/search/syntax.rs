//! Translate editor escapes before compilation. Keep the regex engine's
//! bounded matching and use the same template for one match or many files.
use super::engine::{Captures, Engine};

pub(super) fn pattern(input: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    let mut chars = input.chars();
    while let Some(c) = chars.next() {
        match c {
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            '\\' => {
                match chars.next() {
                    Some('R') if depth == 0 => {
                        out.push_str(r"(?:\r\n|[\n\r\x0B\x0C\x85\x{2028}\x{2029}])")
                    }
                    Some('h') => out.push_str(r"[\t\p{Zs}]"),
                    Some('H') => out.push_str(r"[^\t\p{Zs}]"),
                    Some('v') => out.push_str(r"[\n\r\x0B\x0C\x85\x{2028}\x{2029}]"),
                    Some('V') => out.push_str(r"[^\n\r\x0B\x0C\x85\x{2028}\x{2029}]"),
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => out.push('\\'),
                }
                continue;
            }
            _ => {}
        }
        out.push(c);
    }
    out
}

#[derive(Clone, Copy)]
struct Flags {
    multiline: bool,
    dot_all: bool,
    verbose: bool,
    crlf: bool,
}

/// Keep the editor's CRLF defaults when compiling lookaround or backreferences.
/// The backtracking engine does not expose a CRLF setting.
pub(super) fn backtracking_pattern(mut input: &str) -> Option<String> {
    let mut flags = Flags {
        multiline: true,
        dot_all: false,
        verbose: false,
        crlf: true,
    };
    let mut groups = Vec::new();
    let mut classes = 0usize;
    let mut out = String::new();
    let mut advanced = false;
    while let Some(c) = input.chars().next() {
        if c == '\\' {
            let mut end = input[1..].chars().next().map_or(1, |next| {
                if classes == 0 && matches!(next, '1'..='9' | 'k' | 'K') {
                    advanced = true;
                }
                1 + next.len_utf8()
            });
            if matches!(
                input.as_bytes().get(1),
                Some(b'p' | b'P' | b'x' | b'u' | b'U')
            ) && let Some(close) = input[end..].strip_prefix('{').and_then(|s| s.find('}'))
            {
                end += close + 2;
            }
            out.push_str(&input[..end]);
            input = &input[end..];
            continue;
        }
        if flags.verbose && c == '#' {
            let end = input.find('\n').unwrap_or(input.len());
            out.push_str(&input[..end]);
            input = &input[end..];
            continue;
        }
        match c {
            '[' => classes += 1,
            ']' => classes = classes.saturating_sub(1),
            '(' if classes == 0 => {
                if let Some(comment) = input.strip_prefix("(?#")
                    && let Some(end) = comment.find(')')
                {
                    out.push_str(&input[..end + 4]);
                    input = &input[end + 4..];
                    continue;
                }
                if ["(?=", "(?!", "(?<=", "(?<!", "(?P="]
                    .iter()
                    .any(|prefix| input.starts_with(prefix))
                {
                    advanced = true;
                }
                if let Some(rest) = input.strip_prefix("(?") {
                    let end = rest
                        .bytes()
                        .take_while(|c| {
                            matches!(c, b'i' | b'm' | b's' | b'U' | b'u' | b'x' | b'R' | b'-')
                        })
                        .count();
                    if end > 0
                        && let Some(delimiter @ (b':' | b')')) = rest.as_bytes().get(end)
                    {
                        if *delimiter == b':' {
                            groups.push(flags);
                        }
                        let (enable, disable) =
                            rest[..end].split_once('-').unwrap_or((&rest[..end], ""));
                        for (enabled, change) in [(true, enable), (false, disable)] {
                            for flag in change.bytes() {
                                match flag {
                                    b'm' => flags.multiline = enabled,
                                    b's' => flags.dot_all = enabled,
                                    b'x' => flags.verbose = enabled,
                                    b'R' => flags.crlf = enabled,
                                    _ => {}
                                }
                            }
                        }
                        let enable = enable.replace('R', "");
                        let disable = disable.replace('R', "");
                        if !(enable.is_empty() && disable.is_empty() && *delimiter == b')') {
                            out.push_str("(?");
                            out.push_str(&enable);
                            if !disable.is_empty() {
                                out.push('-');
                                out.push_str(&disable);
                            }
                            out.push(char::from(*delimiter));
                        }
                        input = &rest[end + 1..];
                        continue;
                    }
                }
                groups.push(flags);
            }
            ')' if classes == 0 => {
                if let Some(parent) = groups.pop() {
                    flags = parent;
                }
            }
            '^' if classes == 0 && flags.crlf && flags.multiline => {
                out.push_str(r"(?:\A|(?<=\n)|(?<=\r)(?!\n))");
                input = &input[1..];
                continue;
            }
            '$' if classes == 0 && flags.crlf && flags.multiline => {
                out.push_str(r"(?:\z|(?=\r)|(?<!\r)(?=\n))");
                input = &input[1..];
                continue;
            }
            '.' if classes == 0 && flags.crlf && !flags.dot_all => {
                out.push_str(r"[^\r\n]");
                input = &input[1..];
                continue;
            }
            _ => {}
        }
        out.push(c);
        input = &input[c.len_utf8()..];
    }
    advanced.then_some(out)
}

enum Token {
    Text(String),
    Capture(usize),
    Case(char),
    IfAbsent(usize, usize),
    Jump(usize),
}

pub(super) struct Template(Vec<Token>);
pub(super) const MAX_OUTPUT: usize = 16 * 1024 * 1024;

impl Template {
    pub fn literal(text: String) -> Self {
        Self(vec![Token::Text(text)])
    }

    pub fn parse(regex: &Engine, input: &str, strict: bool) -> Result<Self, String> {
        if input.len() > 65536 {
            return Err("Replacement too long".into());
        }
        let mut tokens = Vec::new();
        Self::branch(
            regex,
            &mut input.chars().peekable(),
            &mut tokens,
            strict,
            0,
            false,
            false,
        )?;
        Ok(Self(tokens))
    }

    // Compile both alternatives before expanding any match. Branches jump over
    // unselected tokens, preserving the active case conversion across groups.
    fn branch(
        regex: &Engine,
        iter: &mut std::iter::Peekable<std::str::Chars<'_>>,
        tokens: &mut Vec<Token>,
        strict: bool,
        depth: usize,
        grouped: bool,
        stop_colon: bool,
    ) -> Result<(), String> {
        if depth > 32 {
            return Err("Replacement condition nesting exceeds 32".into());
        }
        let mut text = String::new();
        while let Some(&c) = iter.peek() {
            if (grouped && c == ')') || (stop_colon && c == ':') {
                break;
            }
            iter.next();
            let paren = c == '(' && iter.peek() == Some(&'?');
            if paren || (c == '?' && matches!(iter.peek(), Some('0'..='9' | '{'))) {
                if paren {
                    iter.next();
                }
                let name: String = if iter.next_if_eq(&'{').is_some() {
                    let mut name = String::new();
                    loop {
                        match iter.next() {
                            Some('}') => break,
                            Some(c) => name.push(c),
                            None => return Err("Missing } in replacement condition".into()),
                        }
                    }
                    name
                } else {
                    std::iter::from_fn(|| iter.next_if(char::is_ascii_digit)).collect()
                };
                let group = regex
                    .capture_index(&name)
                    .ok_or_else(|| format!("Unknown replacement condition “{name}”"))?;
                if !text.is_empty() {
                    tokens.push(Token::Text(std::mem::take(&mut text)));
                }
                let test = tokens.len();
                tokens.push(Token::IfAbsent(group, 0));
                Self::branch(
                    regex,
                    iter,
                    tokens,
                    strict,
                    depth + 1,
                    paren || grouped,
                    true,
                )?;
                let end_yes = tokens.len();
                tokens.push(Token::Jump(0));
                tokens[test] = Token::IfAbsent(group, tokens.len());
                if iter.next_if_eq(&':').is_some() {
                    Self::branch(
                        regex,
                        iter,
                        tokens,
                        strict,
                        depth + 1,
                        paren || grouped,
                        !paren && stop_colon,
                    )?;
                }
                tokens[end_yes] = Token::Jump(tokens.len());
                if paren && iter.next_if_eq(&')').is_none() {
                    return Err("Missing ) in replacement condition".into());
                }
                continue;
            }
            if !matches!(c, '$' | '\\') {
                text.push(c);
                continue;
            }
            let Some(&next) = iter.peek() else {
                text.push(c);
                break;
            };
            let name: String = match (c, next) {
                (_, '0'..='9') => {
                    std::iter::from_fn(|| iter.next_if(char::is_ascii_digit)).collect()
                }
                ('$', '&') => {
                    iter.next();
                    "0".into()
                }
                ('$', '{') => {
                    iter.next();
                    let mut name = String::new();
                    loop {
                        match iter.next() {
                            Some('}') => break,
                            Some(ch) => name.push(ch),
                            None => return Err("Missing } in capture reference".into()),
                        }
                    }
                    name
                }
                ('$', ch) if ch.is_ascii_alphabetic() || ch == '_' => {
                    std::iter::from_fn(|| iter.next_if(|x| x.is_ascii_alphanumeric() || *x == '_'))
                        .collect()
                }
                ('$', '$') => {
                    iter.next();
                    text.push('$');
                    continue;
                }
                ('\\', ch) => {
                    iter.next();
                    match ch {
                        'n' => text.push('\n'),
                        'r' => text.push('\r'),
                        't' => text.push('\t'),
                        '\\' | '$' | ':' | '?' | '(' | ')' => text.push(ch),
                        'u' | 'l' | 'U' | 'L' | 'E' => {
                            if !text.is_empty() {
                                tokens.push(Token::Text(std::mem::take(&mut text)));
                            }
                            tokens.push(Token::Case(ch));
                        }
                        _ => {
                            text.push('\\');
                            text.push(ch);
                        }
                    }
                    continue;
                }
                _ => {
                    text.push(c);
                    continue;
                }
            };
            let Some(index) = regex.capture_index(&name) else {
                // AppKit sends the old replacement even for find-only requests.
                if !strict {
                    continue;
                }
                return Err(format!(
                    "Unknown capture group “{name}”. Use $$ for a literal dollar sign."
                ));
            };
            if !text.is_empty() {
                tokens.push(Token::Text(std::mem::take(&mut text)));
            }
            tokens.push(Token::Capture(index));
        }
        if !text.is_empty() {
            tokens.push(Token::Text(text));
        }
        Ok(())
    }

    pub fn expand(&self, cap: &Captures<'_>, out: &mut String) -> Result<(), String> {
        let mut case = None;
        let mut once = None;
        let mut pc = 0;
        while let Some(token) = self.0.get(pc) {
            pc += 1;
            let value = match token {
                Token::IfAbsent(group, target) => {
                    if !cap.participated(*group) {
                        pc = *target;
                    }
                    continue;
                }
                Token::Jump(target) => {
                    pc = *target;
                    continue;
                }
                Token::Text(t) => t.as_str(),
                Token::Capture(i) => cap.group(*i),
                Token::Case(ch) => {
                    match ch {
                        'u' | 'l' => once = Some(*ch == 'u'),
                        'U' | 'L' => case = Some(*ch == 'U'),
                        _ => {
                            case = None;
                            once = None;
                        }
                    }
                    continue;
                }
            };
            if case.is_none() && once.is_none() {
                if out.len() + value.len() > MAX_OUTPUT {
                    return Err("Replacement too large".into());
                }
                out.push_str(value);
            } else {
                for ch in value.chars() {
                    match once.take().or(case) {
                        Some(true) => out.extend(ch.to_uppercase()),
                        Some(false) => out.extend(ch.to_lowercase()),
                        None => out.push(ch),
                    }
                    if out.len() > MAX_OUTPUT {
                        return Err("Replacement too large".into());
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::search::{Mode, Query};
    fn regex(s: &str) -> Query {
        Query::new(s, Mode::Regex, true, false).unwrap()
    }

    #[test]
    fn conditional_replacements() {
        let q = regex(r"(?<first>a)|(b)");
        for replacement in ["(?1X:Y)", "?{first}X:Y", "?1X:Y", "(?{1}X:(?2Y:Z))"] {
            assert_eq!(q.replace("ab", replacement).unwrap(), ("XY".into(), 2));
            assert_eq!(
                q.replacement_at("ab", 1..2, replacement)
                    .unwrap()
                    .as_deref(),
                Some("Y")
            );
        }
        assert_eq!(
            q.replace("ab", r"\U(?1$1\:\?\(\):$2)\E").unwrap().0,
            "A:?()B"
        );
        assert_eq!(regex("()a").replace("a", "(?1yes:no)").unwrap().0, "yes");
        assert_eq!(
            regex("(?<=x)(a)?b")
                .replace("xb xab", "(?1$1:Y)")
                .unwrap()
                .0,
            "xY xa"
        );
        for bad in [
            "(?3X:Y)",
            "(?1X",
            "(?{bad}x:y)",
            "(?1X:(?9a:b))",
            "(?{}x:y)",
            "(?=X)",
        ] {
            assert!(q.replace("a", bad).is_err(), "{bad}");
        }
        assert!(
            q.replace("a", &format!("{}x{}", "(?1".repeat(80), ")".repeat(80)))
                .is_err()
        );
        assert_eq!(
            Query::new("a", Mode::Literal, true, false)
                .unwrap()
                .replace("a", "(?1X:Y)")
                .unwrap()
                .0,
            "(?1X:Y)"
        );
    }

    #[test]
    fn line_endings_and_horizontal_space() {
        let text = "a\r\nb\nc\rd\u{2028}e";
        assert_eq!(
            regex(r"\R").replace(text, r"\n").unwrap(),
            ("a\nb\nc\nd\ne".into(), 4)
        );
        assert_eq!(
            regex(r"^(.+)$").replace("a\r\nb\r\n", r"[\1]").unwrap().0,
            "[a]\r\n[b]\r\n"
        );
        assert_eq!(
            regex(r"[\h]+").replace("x\t \u{a0}y", "-").unwrap().0,
            "x-y"
        );
        assert_eq!(regex(r"\\R").replace(r"\R", r"\\1").unwrap().0, r"\1");
        assert_eq!(
            regex(r"\H\v\V")
                .count_matches("a\nb", 0..3, || false)
                .unwrap(),
            1
        );
    }

    #[test]
    fn single_replace_and_replace_all_agree() {
        let q = regex(r"(?<first>\w+)\h+(\w+)");
        let text = "ada straße";
        let template = r"\U\2\E,\t\u$first $1 \n$& $$ \$";
        let expected = "STRASSE,\tAda ada \nada straße $ $";
        assert_eq!(q.replace(text, template).unwrap().0, expected);
        assert_eq!(
            q.replacement_at(text, 0..text.len(), template)
                .unwrap()
                .unwrap(),
            expected
        );
        assert_eq!(q.replace("ADA B", r"\L${first}\E-\l$2").unwrap().0, "ada-b");
    }

    #[test]
    fn bad_references_are_not_silently_deleted() {
        let q = regex("(a)(b)?");
        for bad in [r"\3", "$3", "${missing}", "${1"] {
            assert!(q.replace("a", bad).is_err());
        }
        assert_eq!(q.replace("a", r"\2\1x").unwrap().0, "ax");
        assert_eq!(
            Query::new("a", Mode::Literal, true, false)
                .unwrap()
                .replace("a", r"\1\n")
                .unwrap()
                .0,
            r"\1\n"
        );
    }
}
