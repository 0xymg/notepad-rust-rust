//! Translate editor escapes before compilation. Keep the regex engine's
//! bounded matching and use the same template for one match or many files.
use regex::{Captures, Regex};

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

enum Token {
    Text(String),
    Capture(usize),
    Case(char),
}

pub(super) struct Template(Vec<Token>);
const MAX_OUTPUT: usize = 16 * 1024 * 1024;

impl Template {
    pub fn literal(text: String) -> Self {
        Self(vec![Token::Text(text)])
    }

    pub fn parse(regex: &Regex, input: &str, strict: bool) -> Result<Self, String> {
        if input.len() > 65536 {
            return Err("Replacement too long".into());
        }
        let mut tokens = Vec::new();
        let mut text = String::new();
        let mut iter = input.chars().peekable();
        while let Some(c) = iter.next() {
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
                        '\\' | '$' => text.push(ch),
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
            let index = name
                .parse::<usize>()
                .ok()
                .or_else(|| regex.capture_names().position(|v| v == Some(&name)))
                .filter(|&i| i < regex.captures_len());
            let Some(index) = index else {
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
        Ok(Self(tokens))
    }

    pub fn expand(&self, cap: &Captures<'_>, out: &mut String) -> Result<(), String> {
        let mut case = None;
        let mut once = None;
        for token in &self.0 {
            let value = match token {
                Token::Text(t) => t.as_str(),
                Token::Capture(i) => cap.get(*i).map_or("", |m| m.as_str()),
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
        assert_eq!(regex(r"\H\v\V").count_matches("a\nb", || false).unwrap(), 1);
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
