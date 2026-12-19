use super::{Op, Op::*, Rope, RopeExt};

pub(super) fn split(body: &str, start: usize, offsets: &[usize], ending: &str) -> String {
    let mut previous = 0;
    let mut out = String::with_capacity(body.len());
    for &offset in offsets {
        let Some(at) = offset.checked_sub(start) else {
            continue;
        };
        if at <= previous || at >= body.len() || !body.is_char_boundary(at) {
            continue;
        }
        out.push_str(&body[previous..at]);
        out.push_str(ending);
        previous = at;
    }
    out.push_str(&body[previous..]);
    out
}

pub(super) fn join(body: &str) -> String {
    let content = body
        .strip_suffix("\r\n")
        .or_else(|| body.strip_suffix('\n'))
        .unwrap_or(body);
    let ending = &body[content.len()..];
    let mut rows = content.split('\n').peekable();
    let first = rows.next().unwrap();
    if rows.peek().is_none() {
        return body.to_owned();
    }
    let mut out = first.trim_end_matches([' ', '\t', '\r']).to_owned();
    while let Some(row) = rows.next() {
        let row = row.trim_start_matches([' ', '\t']);
        let row = if rows.peek().is_some() {
            row.trim_end_matches([' ', '\t', '\r'])
        } else {
            row
        };
        if !row.is_empty() {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(row);
        }
    }
    out.push_str(ending);
    out
}

pub(super) fn tabs(
    body: &str,
    width: usize,
    op: Op,
    caret: Option<usize>,
) -> (String, Option<usize>) {
    let mut out = String::with_capacity(body.len());
    let mut chars = body.char_indices().peekable();
    let mut column = 0;
    let mut leading = true;
    let mut mapped = None;
    while let Some((index, ch)) = chars.next() {
        if caret == Some(index) {
            mapped = Some(out.len());
        }
        let stop = width - column % width;
        match ch {
            '\t' => {
                if op == TabsToSpaces {
                    out.extend(std::iter::repeat_n(' ', stop));
                } else {
                    out.push('\t');
                }
                column += stop;
            }
            ' ' if stop > 1
                && (op == SpacesToTabs(false) || op == SpacesToTabs(true) && leading)
                && body
                    .as_bytes()
                    .get(index..index + stop)
                    .is_some_and(|run| run.iter().all(|&b| b == b' ')) =>
            {
                for _ in 1..stop {
                    if chars.next().is_some_and(|(index, _)| caret == Some(index)) {
                        mapped = Some(out.len());
                    }
                }
                out.push('\t');
                column += stop;
            }
            '\n' | '\r' => {
                out.push(ch);
                column = 0;
                leading = true;
            }
            _ => {
                out.push(ch);
                column += 1;
                leading &= ch == ' ';
            }
        }
    }
    let mapped = if caret == Some(body.len()) {
        Some(out.len())
    } else {
        mapped
    };
    (out, mapped)
}

pub(super) fn split_scope(
    text: &Rope,
    selected: &std::ops::Range<usize>,
) -> std::ops::Range<usize> {
    let first = text.offset_to_point(selected.start).row;
    let end = text.offset_to_point(selected.end);
    let last = end.row - usize::from(end.column == 0 && end.row > first);
    let stop = if last + 1 == text.lines_len() {
        text.len()
    } else {
        text.line_start_offset(last + 1)
    };
    text.line_start_offset(first)..stop
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_stops_keep_unicode_and_mixed_endings() {
        let text = "🦀\tX\r\n\t🦀\tX\n";
        let (spaces, caret) = tabs(text, 4, TabsToSpaces, Some(5));
        assert_eq!(spaces, "🦀   X\r\n    🦀   X\n");
        assert_eq!(caret, Some(7));
        assert_eq!(tabs(&spaces, 4, SpacesToTabs(false), None).0, text);
        assert_eq!(
            tabs(&spaces, 4, SpacesToTabs(true), None).0,
            "🦀   X\r\n\t🦀   X\n"
        );
        assert_eq!(
            tabs("  x", 2, SpacesToTabs(false), Some(3)),
            ("\tx".into(), Some(2))
        );
    }

    #[test]
    fn split_and_join_preserve_external_endings() {
        assert_eq!(
            split("ab🦀cd\r\nef\n", 2, &[4, 5, 8], "\r\n"),
            "ab\r\n🦀\r\ncd\r\nef\n"
        );
        assert_eq!(
            join("  one \r\n\t two\n\n three \r\n"),
            "  one two three \r\n"
        );
        assert_eq!(join(" a\r\n"), " a\r\n");
    }
}
