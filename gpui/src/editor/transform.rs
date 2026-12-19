use super::*;
use input::{Rope, RopeExt};
use std::cmp::Ordering;
use std::collections::HashSet;
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Op {
    Duplicate,
    Delete,
    Up,
    Down,
    Asc,
    Desc,
    Numeric,
    NumericDesc,
    IgnoreCase(bool),
    ByLength(bool),
    DecimalComma(bool),
    Reverse,
    DedupAdjacent,
    Nonempty,
    TrimStart,
    TrimEnd,
    TrimBoth,
    Invert,
    Proper(bool),
    Sentence(bool),
    Unique,
    Nonblank,
    Upper,
    Lower,
    Lf,
    Crlf,
}
use Op::*;

#[derive(Action, Clone, Copy, Debug, PartialEq)]
#[action(namespace=rspad, no_json)]
pub(super) struct Edit(pub Op);

pub(super) fn sort_menu() -> Menu {
    Menu::new("More Sort Options").items([
        MenuItem::action("Ascending Ignoring Case", Edit(IgnoreCase(false))),
        MenuItem::action("Descending Ignoring Case", Edit(IgnoreCase(true))),
        MenuItem::action("By Length Ascending", Edit(ByLength(false))),
        MenuItem::action("By Length Descending", Edit(ByLength(true))),
        MenuItem::action("Decimals (Comma) Ascending", Edit(DecimalComma(false))),
        MenuItem::action("Decimals (Comma) Descending", Edit(DecimalComma(true))),
    ])
}

pub(super) fn trim_menu() -> Menu {
    Menu::new("Blank Operations").items([
        MenuItem::action("Trim Trailing Space", Edit(TrimEnd)),
        MenuItem::action("Trim Leading Space", Edit(TrimStart)),
        MenuItem::action("Trim Leading and Trailing Space", Edit(TrimBoth)),
    ])
}

fn change_case(body: &str, op: Op) -> String {
    let mut result = String::with_capacity(body.len());
    let mut start = true;
    for ch in body.chars() {
        if op == Invert {
            if ch.is_lowercase() {
                result.extend(ch.to_uppercase());
            } else {
                result.extend(ch.to_lowercase());
            }
        } else if ch.is_alphabetic() {
            if start {
                result.extend(ch.to_uppercase());
            } else if matches!(op, Proper(true) | Sentence(true)) {
                result.extend(ch.to_lowercase());
            } else {
                result.push(ch);
            }
            start = false;
        } else {
            result.push(ch);
            if matches!(op, Proper(_)) {
                if !ch.is_numeric() && !matches!(ch, '\'' | '’') {
                    start = true;
                }
            } else if matches!(ch, '.' | '!' | '?' | '\n' | '\r') {
                start = true;
            }
        }
    }
    result
}

struct Patch {
    range: Range<usize>,
    replacement: String,
    selection: Range<usize>,
}

fn number(line: &str, comma: bool) -> Option<f64> {
    let token = line.split_whitespace().next()?;
    let n = if comma {
        if token.contains('.') {
            return None;
        }
        token.replace(',', ".").parse::<f64>().ok()?
    } else {
        token.parse::<f64>().ok()?
    };
    n.is_finite().then_some(n)
}

fn numeric(a: Option<f64>, b: Option<f64>, descending: bool) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => if descending {
            b.partial_cmp(&a)
        } else {
            a.partial_cmp(&b)
        }
        .unwrap(),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        _ => Ordering::Equal,
    }
}

fn separator(text: &Rope, at: usize) -> &'static str {
    if at >= 2 && text.char_at(at - 2) == Some('\r') {
        "\r\n"
    } else {
        "\n"
    }
}

fn transform(text: &Rope, selected: Range<usize>, op: Op) -> Option<Patch> {
    let len = text.len();
    let single = selected.is_empty();
    let case = matches!(op, Upper | Lower | Invert | Proper(_) | Sentence(_));
    let whole = matches!(op, Lf | Crlf)
        || (single && !case && !matches!(op, Duplicate | Delete | Up | Down));
    let first = text.offset_to_point(selected.start).row;
    let end = text.offset_to_point(selected.end);
    let last = end.row - usize::from(end.column == 0 && end.row > first);
    let start_of = |row| {
        if row >= text.lines_len() {
            len
        } else {
            text.line_start_offset(row)
        }
    };
    let start = start_of(first);
    let stop = start_of(last + 1);
    let mut range = if whole {
        0..len
    } else if !single && case {
        selected.clone()
    } else {
        start..stop
    };
    let mut cursor = None;
    let mut focus = None;
    let body = text.slice(range.clone()).to_string();
    let replacement = match op {
        Upper => body.to_uppercase(),
        Lower => body.to_lowercase(),
        Invert | Proper(_) | Sentence(_) => change_case(&body, op),
        Lf | Crlf => {
            let lf = body.replace("\r\n", "\n").replace('\r', "\n");
            if op == Crlf {
                lf.replace('\n', "\r\n")
            } else {
                lf
            }
        }
        Duplicate => {
            let sep = if body.ends_with('\n') {
                ""
            } else {
                separator(text, start)
            };
            let offset = body.len() + sep.len();
            range = stop..stop;
            focus = Some(selected.start + offset..selected.end + offset);
            format!("{sep}{body}")
        }
        Delete => {
            if !body.ends_with('\n') && start > 0 {
                range.start -= separator(text, start).len();
            }
            cursor = Some(range.start);
            String::new()
        }
        Up | Down => {
            if (op == Up && first == 0) || (op == Down && stop == len) {
                return None;
            }
            let (left, right) = if op == Up {
                range.start = start_of(first - 1);
                (text.slice(range.start..start).to_string(), body)
            } else {
                range.end = start_of(last + 2);
                (body, text.slice(stop..range.end).to_string())
            };
            let strip = |s: &str| {
                s.strip_suffix("\r\n")
                    .or_else(|| s.strip_suffix('\n'))
                    .map(str::len)
                    .unwrap_or(s.len())
            };
            let a = strip(&left);
            let b = strip(&right);
            let split = range.start + b + left.len() - a;
            let new_start = if op == Up { range.start } else { split };
            let new_end = if op == Up {
                split
            } else {
                range.start + left.len() + right.len()
            };
            let pos = new_start + (selected.start - start).min(if op == Up { b } else { a });
            focus = Some(if single { pos..pos } else { new_start..new_end });
            format!("{}{}{}{}", &right[..b], &left[a..], &left[..a], &right[b..])
        }
        Asc | Desc | Numeric | NumericDesc | Unique | Nonblank | IgnoreCase(_) | ByLength(_)
        | DecimalComma(_) | Reverse | DedupAdjacent | Nonempty | TrimStart | TrimEnd | TrimBoth => {
            let mut rows: Vec<_> = body.lines().collect();
            match op {
                Asc => rows.sort_unstable(),
                Desc => rows.sort_unstable_by(|a, b| b.cmp(a)),
                Numeric | NumericDesc | DecimalComma(_) => {
                    let comma = matches!(op, DecimalComma(_));
                    let descending = matches!(op, NumericDesc | DecimalComma(true));
                    // Parse each numeric key once and preserve the order of ties.
                    let mut keys: Vec<_> = rows
                        .iter()
                        .map(|&line| (number(line, comma), line))
                        .collect();
                    keys.sort_by(|a, b| numeric(a.0, b.0, descending));
                    for (row, (_, line)) in rows.iter_mut().zip(keys) {
                        *row = line;
                    }
                }
                IgnoreCase(false) => rows.sort_by_cached_key(|s| s.to_lowercase()),
                IgnoreCase(true) => {
                    rows.sort_by_cached_key(|s| std::cmp::Reverse(s.to_lowercase()))
                }
                ByLength(false) => rows.sort_by_cached_key(|s| s.chars().count()),
                ByLength(true) => rows.sort_by_cached_key(|s| std::cmp::Reverse(s.chars().count())),
                Reverse => rows.reverse(),
                DedupAdjacent => rows.dedup(),
                Nonempty => rows.retain(|line| !line.is_empty()),
                TrimStart | TrimEnd | TrimBoth => {
                    for row in &mut rows {
                        if op != TrimEnd {
                            *row = row.trim_start_matches([' ', '\t']);
                        }
                        if op != TrimStart {
                            *row = row.trim_end_matches([' ', '\t']);
                        }
                    }
                }
                Unique => {
                    let mut seen = HashSet::new();
                    rows.retain(|line| seen.insert(*line));
                }
                Nonblank => rows.retain(|line| !line.trim().is_empty()),
                _ => unreachable!(),
            }
            let mut out = String::with_capacity(body.len());
            let count = rows.len();
            for (i, (row, slot)) in rows.into_iter().zip(body.split_inclusive('\n')).enumerate() {
                out.push_str(row);
                if i + 1 < count || body.ends_with('\n') {
                    out.push_str(if slot.ends_with("\r\n") { "\r\n" } else { "\n" });
                }
            }
            out
        }
    };
    if text.slice(range.clone()) == replacement {
        return None;
    }
    let selection = focus.unwrap_or_else(|| {
        if let Some(pos) = cursor {
            pos..pos
        } else if single {
            let offset = replacement
                .floor_char_boundary((selected.start - range.start).min(replacement.len()));
            // The same byte column may now sit between CR and LF.
            let offset = if replacement[..offset].ends_with('\r')
                && replacement[offset..].starts_with('\n')
            {
                offset - 1
            } else {
                offset
            };
            let pos = range.start + offset;
            pos..pos
        } else {
            range.start..range.start + replacement.len()
        }
    });
    Some(Patch {
        range,
        replacement,
        selection,
    })
}

impl Pad {
    pub(super) fn transform(&mut self, op: Op, w: &mut Window, cx: &mut Context<Self>) {
        let t = &self.tabs[self.active];
        let state = t.editor.read(cx);
        if t.file.as_ref().and_then(Source::page).is_some() || state.selections().len() != 1 {
            self.status = "Use one selection in an editable document".into();
            cx.notify();
            return;
        }
        let editor = t.editor.clone();
        let rev = t.revision;
        let selection = state.selected_range();
        let text = state.text().clone();
        let job = cx.background_spawn(async move {
            transform(&text, selection.clone(), op).map(|p| (p, selection))
        });
        cx.spawn_in(w, async move |view, cx| {
            let Some((patch, selected)) = job.await else {
                return;
            };
            let _ = view.update_in(cx, |pad, w, cx| {
                let Some(t) = pad.tabs.get(pad.active) else {
                    return;
                };
                let state = t.editor.read(cx);
                if t.editor != editor
                    || t.revision != rev
                    || state.selected_range() != selected
                    || state.selections().len() != 1
                    || pad.panes.comparing()
                {
                    pad.status = "Selection changed. Try again.".into();
                    cx.notify();
                    return;
                }
                let marks = t.marked_rows(cx);
                let from = state.text().offset_to_position(selected.start);
                let to = state.text().offset_to_position(selected.end);
                editor.update(cx, |s, cx| {
                    s.set_selected_range(patch.range, cx);
                    s.replace(patch.replacement, w, cx);
                    let range = if matches!(op, Lf | Crlf) {
                        s.text().position_to_offset(&from)..s.text().position_to_offset(&to)
                    } else {
                        patch.selection
                    };
                    s.set_selected_range(range, cx);
                    s.focus(w, cx);
                });
                t.set_marks(&marks, cx);
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{Op, Op::*, Range, Rope, transform};
    fn apply(s: &str, selection: Range<usize>, op: Op) -> String {
        let mut out = s.to_owned();
        if let Some(p) = transform(&Rope::from(s), selection, op) {
            out.replace_range(p.range, &p.replacement);
            assert!(out.get(p.selection).is_some());
        }
        out
    }
    #[test]
    fn move_last_and_first_with_crlf() {
        assert_eq!(apply("a\r\nb\r\nc", 3..3, Down), "a\r\nc\r\nb");
        assert_eq!(apply("a\r\nb\r\nc", 6..6, Up), "a\r\nc\r\nb");
        assert_eq!(apply("a\nb\nc\nd\n", 0..4, Down), "c\na\nb\nd\n");
        assert_eq!(apply("a\nb\nc", 0..0, Up), "a\nb\nc");
    }
    #[test]
    fn duplicate_delete_and_final_newline() {
        assert_eq!(apply("a\r\nb", 3..3, Duplicate), "a\r\nb\r\nb");
        assert_eq!(apply("a\r\nb", 3..3, Delete), "a");
        assert_eq!(apply("a\r\n", 3..3, Delete), "a");
        assert_eq!(apply("x\ny\nz", 0..4, Duplicate), "x\ny\nx\ny\nz");
        assert_eq!(apply("x\ny\nz", 0..4, Delete), "z");
    }
    #[test]
    fn sorted_cursor_never_splits_a_crlf() {
        let p = transform(&Rope::from("zzz\r\na\r\n"), 2..2, Asc).unwrap();
        assert_eq!(p.selection, 1..1);
    }
    #[test]
    fn extended_sorts_are_stable_and_keep_line_endings() {
        assert_eq!(
            apply("b\r\nA\na\nB", 0..0, IgnoreCase(false)),
            "A\r\na\nb\nB"
        );
        assert_eq!(apply("a\nb\nB", 0..0, IgnoreCase(true)), "b\nB\na");
        assert_eq!(apply("ab\n🦀\nz", 0..0, ByLength(false)), "🦀\nz\nab");
        assert_eq!(apply("a\nbb\ncc", 0..0, ByLength(true)), "bb\ncc\na");
        assert_eq!(
            apply("z\n2,1\n-3,4\n2,01", 0..0, DecimalComma(false)),
            "-3,4\n2,01\n2,1\nz"
        );
        assert_eq!(
            apply("z\n2,1\n-3,4\n2,01", 0..0, DecimalComma(true)),
            "2,1\n2,01\n-3,4\nz"
        );
        assert_eq!(apply("x\na\nb\nc", 2..6, Reverse), "x\nb\na\nc");
    }

    #[test]
    fn spaces_and_repeats_are_distinct_operations() {
        assert_eq!(apply(" a\t\r\n\tb \n", 0..0, TrimBoth), "a\r\nb\n");
        assert_eq!(apply(" a \nb", 0..1, TrimStart), "a \nb");
        assert_eq!(apply(" a \nb", 0..0, TrimEnd), " a\nb");
        assert_eq!(apply("a\n\n \nb", 0..0, Nonempty), "a\n \nb");
        assert_eq!(apply("a\na\nb\na", 0..0, DedupAdjacent), "a\nb\na");
    }

    #[test]
    fn case_commands_handle_unicode_and_blend_preserves_capitals() {
        assert_eq!(apply("aa Çß 🦀", 3..7, Invert), "aa çSS 🦀");
        assert_eq!(apply("hELLO can't", 0..0, Proper(true)), "Hello Can't");
        assert_eq!(apply("hELLO rUST", 0..0, Proper(false)), "HELLO RUST");
        assert_eq!(apply("çAY? 'aBC'!", 0..0, Sentence(true)), "Çay? 'Abc'!");
        assert_eq!(
            apply("hi. XML parser", 0..0, Sentence(false)),
            "Hi. XML parser"
        );
    }

    #[test]
    fn sorting_and_cleanup() {
        assert_eq!(apply("z\r\na\nb", 0..0, Asc), "a\r\nb\nz");
        assert_eq!(apply("x\na\nb\ny", 2..6, Desc), "x\nb\na\ny");
        assert_eq!(apply("10\n2\n-1.5\na\n", 0..0, Numeric), "-1.5\n2\n10\na\n");
        assert_eq!(
            apply("2 x\n2 y\n10\na", 0..0, NumericDesc),
            "10\n2 x\n2 y\na"
        );
        assert_eq!(apply("a\nb\na", 0..0, Unique), "a\nb");
        assert_eq!(apply(" \r\n\r\nb\r\n", 0..0, Nonblank), "b\r\n");
    }
    #[test]
    fn unicode_and_normalization() {
        assert_eq!(apply("aß🦀", 1..3, Upper), "aSS🦀");
        assert_eq!(apply("İ\nABC", 0..0, Lower), "i\u{307}\nABC");
        assert_eq!(apply("a\r\nb\rc\n", 1..1, Lf), "a\nb\nc\n");
        assert_eq!(apply("a\nb\r\n", 1..1, Crlf), "a\r\nb\r\n");
    }
}
