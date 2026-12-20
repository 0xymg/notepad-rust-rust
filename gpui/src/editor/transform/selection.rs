use super::{Op, Op::*, Range, Rope, RopeExt};
use regex::RegexBuilder;

pub(super) type Selections = Vec<(Range<usize>, bool)>;
const MAX_SELECTIONS: usize = 5_000;

#[derive(Clone, Copy)]
pub(super) struct MatchMode {
    case: bool,
    whole: bool,
}

impl Default for MatchMode {
    fn default() -> Self {
        Self {
            case: true,
            whole: false,
        }
    }
}

impl MatchMode {
    pub(super) fn for_action(self, op: Op) -> Self {
        if let Occurrence { case, whole, .. } = op {
            Self { case, whole }
        } else {
            self
        }
    }
}

fn partner(brace: u8) -> Option<(u8, bool)> {
    Some(match brace {
        b'(' => (b')', true),
        b'[' => (b']', true),
        b'{' => (b'}', true),
        b')' => (b'(', false),
        b']' => (b'[', false),
        b'}' => (b'{', false),
        _ => return None,
    })
}

fn search_brace(
    bytes: impl Iterator<Item = (usize, u8)>,
    first: u8,
    forward: bool,
) -> Option<usize> {
    let mut stack = vec![first];
    for (offset, byte) in bytes {
        if let Some((other, opens)) = partner(byte) {
            if opens == forward {
                stack.push(other);
            } else if stack.pop() != Some(byte) {
                return None;
            } else if stack.is_empty() {
                return Some(offset);
            }
        }
    }
    None
}

fn matching(text: &Rope, caret: usize, select: bool) -> Option<(Range<usize>, bool)> {
    for offset in [Some(caret), caret.checked_sub(1)].into_iter().flatten() {
        if offset >= text.len() {
            continue;
        }
        let Some((other, forward)) = partner(text.byte(offset)) else {
            continue;
        };
        let found = if forward {
            search_brace((offset + 1..).zip(text.bytes_at(offset + 1)), other, true)
        } else {
            search_brace(
                (0..offset).rev().zip(text.bytes_at(offset).reversed()),
                other,
                false,
            )
        };
        if let Some(found) = found {
            return Some(if select {
                ((offset.min(found) + 1)..offset.max(found), !forward)
            } else {
                (found..found, false)
            });
        }
    }
    None
}

fn overlaps(ranges: &[Range<usize>], r: &Range<usize>) -> bool {
    ranges
        .get(ranges.partition_point(|existing| existing.end <= r.start))
        .is_some_and(|existing| existing.start < r.end)
}

fn occurrences(
    text: &Rope,
    mut selections: Selections,
    all: bool,
    mode: MatchMode,
    skip: bool,
) -> Result<Selections, &'static str> {
    let active = selections[0].0.clone();
    let seed = if active.is_empty() {
        let seed = text
            .word_range(active.start)
            .or_else(|| {
                active
                    .start
                    .checked_sub(1)
                    .filter(|_| active.start == text.len())
                    .and_then(|at| text.word_range(at))
            })
            .ok_or("Select text or place the caret on a word")?;
        if !all {
            selections[0] = (seed, false);
            return Ok(selections);
        }
        seed
    } else {
        active.clone()
    };
    let pattern = regex::escape(&text.slice(seed.clone()).to_string());
    let pattern = if mode.whole {
        format!(r"\b(?:{pattern})\b")
    } else {
        pattern
    };
    let regex = RegexBuilder::new(&pattern)
        .case_insensitive(!mode.case)
        .build()
        .map_err(|_| "Selected text is too large to search")?;
    let body = text.to_string();
    let found = regex.find_iter(&body).map(|m| m.range());
    if all {
        let mut matches: Selections = found.take(MAX_SELECTIONS + 1).map(|r| (r, false)).collect();
        if matches.len() > MAX_SELECTIONS {
            return Err("Select up to 5,000 occurrences");
        }
        if matches.is_empty() {
            return Err("No matching occurrences");
        }
        if let Some(at) = matches.iter().position(|(r, _)| *r == seed) {
            matches.swap(0, at);
            matches[0].1 = selections[0].1;
        }
        return Ok(matches);
    }

    let mut occupied: Vec<_> = selections.iter().map(|(r, _)| r.clone()).collect();
    occupied.sort_unstable_by_key(|r| (r.start, r.end));
    let mut first = None;
    let mut next = None;
    for hit in found.filter(|r| !overlaps(&occupied, r)) {
        if hit.start >= active.end {
            next = Some(hit);
            break;
        }
        first.get_or_insert(hit);
    }
    let next = next.or(first).ok_or("No more matching occurrences")?;
    if skip {
        selections[0] = (next, false);
    } else if selections.len() >= MAX_SELECTIONS {
        return Err("Select up to 5,000 occurrences");
    } else {
        selections.insert(0, (next, false));
    }
    Ok(selections)
}

pub(super) fn run(
    text: &Rope,
    mut selections: Selections,
    op: Op,
    mode: MatchMode,
) -> Result<Selections, &'static str> {
    match op {
        MatchBrace(select) => {
            let (range, reversed) = &selections[0];
            let caret = if *reversed { range.start } else { range.end };
            matching(text, caret, select)
                .map(|matched| vec![matched])
                .ok_or("Place the caret beside a matching brace")
        }
        Occurrence { all, .. } => occurrences(text, selections, all, mode, false),
        SkipOccurrence => occurrences(text, selections, false, mode, true),
        UndoOccurrence if selections.len() > 1 => {
            let active = selections.remove(0).0;
            // Secondary selections arrive in text order. The previous occurrence
            // is the last selection before the active one, with wrapping.
            let previous = selections.partition_point(|(range, _)| range.start < active.start);
            let index = previous.checked_sub(1).unwrap_or(selections.len() - 1);
            selections.swap(0, index);
            Ok(selections)
        }
        UndoOccurrence => Err("No additional occurrence to undo"),
        _ => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(feature = "syntax")]
    fn brace_matching_skips_literals_and_comments() {
        for (id, source) in [
            ("rust", r#"fn run(){ let s="🦀}"; /* } */ call(); }"#),
            (
                "actionscript",
                r#"function run(){ var x="}"; /* } */ call(); }"#,
            ),
            ("autoit", "{ \"}\" ; }\n}"),
        ] {
            let rope = crate::editor::lexical::brace_input(&Rope::from(source), id);
            let start = source.find('{').unwrap();
            let end = source.rfind('}').unwrap();
            assert_eq!(
                matching(&rope, start, false),
                Some((end..end, false)),
                "{id}"
            );
            assert_eq!(
                matching(&rope, end, true),
                Some((start + 1..end, true)),
                "{id}"
            );
            assert_eq!(
                matching(&rope, source.find('}').unwrap(), false),
                None,
                "{id}"
            );
        }
    }

    #[test]
    fn brace_selection_handles_nested_unicode_and_reverse_direction() {
        let text = Rope::from("x{[🦀()]}");
        assert_eq!(matching(&text, 1, true), Some((2..10, false)));
        assert_eq!(matching(&text, 10, true), Some((2..10, true)));
        assert_eq!(matching(&text, 11, false), Some((1..1, false)));
        assert_eq!(matching(&Rope::from("([)]"), 0, true), None);
    }

    #[test]
    fn occurrences_respect_case_boundaries_wrapping_and_skipping() {
        let text = Rope::from("ök ÖK sök ök");
        let select = |selections, op| {
            run(&text, selections, op, MatchMode::default().for_action(op)).unwrap()
        };
        let next = Occurrence {
            all: false,
            case: false,
            whole: true,
        };
        let seed = vec![(13..13, false)];
        let last = select(seed, next);
        assert_eq!(last, vec![(13..16, false)]);
        let wrapped = select(last, next);
        assert_eq!(wrapped, vec![(0..3, false), (13..16, false)]);
        let third = select(wrapped, next);
        assert_eq!(third[0], (4..7, false));
        let undone = select(third, UndoOccurrence);
        assert_eq!(undone[0], (0..3, false));
        let skipped = select(undone, SkipOccurrence);
        assert_eq!(skipped, vec![(9..12, false), (13..16, false)]);
        let inherited = MatchMode::default()
            .for_action(next)
            .for_action(SkipOccurrence);
        let skipped = run(
            &text,
            vec![(0..3, false), (13..16, false)],
            SkipOccurrence,
            inherited,
        )
        .unwrap();
        assert_eq!(skipped, vec![(4..7, false), (13..16, false)]);
    }
}
