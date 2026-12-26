//! The regular expressions of Syntect's rules.
//!
//! Most searches for a rule find nothing. Look-around, a back reference and
//! even a word boundary make `fancy-regex` run them in a backtracking engine,
//! which tries one position after the other. So an automaton looks for the first
//! position worth a try, and the rule itself is compiled once there is one.
//!
//! `scripts/gpui-syntect.py` compiles this file inside the staged Syntect
//! instead of its own few lines around `fancy-regex`.
use fancy_regex::{Assertion, Expr, LookAround, internal::FLAG_UNICODE};
use once_cell::sync::OnceCell;
use regex_automata::{Input, meta, nfa::thompson::WhichCaptures};
use regex_syntax::hir::{Class, ClassUnicodeRange, Hir, HirKind};
use std::error::Error;

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

#[derive(Debug)]
pub struct Regex {
    pattern: String,
    starts: Option<Starts>,
    regex: OnceCell<fancy_regex::Regex>,
}

impl Regex {
    pub fn new(pattern: &str) -> Result<Self> {
        let regex = Self {
            pattern: pattern.to_owned(),
            starts: Starts::new(pattern),
            regex: OnceCell::new(),
        };
        if regex.starts.is_none() {
            regex.regex()?;
        }
        Ok(regex)
    }

    fn regex(&self) -> Result<&fancy_regex::Regex> {
        Ok(self.regex.get_or_try_init(|| {
            fancy_regex::RegexBuilder::new(&self.pattern)
                .oniguruma_mode(true)
                .build()
                .map_err(Box::new)
        })?)
    }

    // As in Syntect, an error during a search means that nothing matches.
    pub fn is_match(&self, text: &str) -> bool {
        self.regex()
            .is_ok_and(|regex| regex.is_match(text).unwrap_or(false))
    }

    pub fn search(
        &self,
        text: &str,
        mut begin: usize,
        end: usize,
        region: Option<&mut Region>,
    ) -> bool {
        let text = &text[..end];
        if let Some(starts) = &self.starts {
            let Some(found) = starts.regex.find(Input::new(text).range(begin..)) else {
                return false;
            };
            if starts.exact {
                if let Some(region) = region {
                    region.positions.clear();
                    region.positions.push(Some((found.start(), found.end())));
                }
                return true;
            }
            begin = found.start();
        }
        let regex = self.regex().expect("regex string should be pre-tested");
        let Ok(Some(captures)) = regex.captures_from_pos(text, begin) else {
            return false;
        };
        if let Some(region) = region {
            region.positions.clear();
            let groups = captures.iter().map(|m| m.map(|m| (m.start(), m.end())));
            region.positions.extend(groups);
        }
        true
    }
}

/// Finds a match wherever the pattern has one, and maybe elsewhere.
#[derive(Debug)]
struct Starts {
    regex: meta::Regex,
    /// It finds just the matches of the pattern, which has no groups.
    exact: bool,
}

impl Starts {
    fn new(pattern: &str) -> Option<Self> {
        // The flag behind `RegexBuilder::oniguruma_mode`.
        const ONIGURUMA_MODE: u32 = 1 << 6;
        let tree = Expr::parse_tree_with_flags(pattern, ONIGURUMA_MODE | FLAG_UNICODE).ok()?;
        let (mut exact, mut relaxed) = (true, String::new());
        relax(&tree.expr, true, &mut exact, &mut relaxed)?;
        let hir = widen(regex_syntax::parse(&relaxed).ok()?, &mut exact);
        // A one-pass automaton finds a match no faster, and takes memory.
        let config = meta::Config::new()
            .which_captures(WhichCaptures::Implicit)
            .onepass(false);
        let regex = meta::Builder::new()
            .configure(config)
            .build_from_hir(&hir)
            .ok()?;
        // Of no use when it matches in the middle of anything.
        let found = regex.find(Input::new("\u{1}\u{1}").range(1..));
        let useful = exact || found.is_none_or(|found| found.start() != 1);
        useful.then_some(Self { regex, exact })
    }
}

/// Write `expr` without the parts an automaton cannot run. `last` says that
/// nothing follows `expr`.
fn relax(expr: &Expr, last: bool, exact: &mut bool, out: &mut String) -> Option<()> {
    match expr {
        Expr::Empty | Expr::Any { .. } | Expr::Literal { .. } | Expr::Delegate { .. } => {
            expr.to_str(out, 0)
        }
        // Both engines have the same idea of a word.
        Expr::Assertion(Assertion::WordBoundary) => out.push_str(r"\b"),
        Expr::Assertion(Assertion::NotWordBoundary) => out.push_str(r"\B"),
        Expr::Assertion(Assertion::LeftWordBoundary) => out.push_str(r"\b{start}"),
        Expr::Assertion(Assertion::RightWordBoundary) => out.push_str(r"\b{end}"),
        Expr::Assertion(_) => expr.to_str(out, 0),
        Expr::Concat(parts) => {
            for (i, part) in parts.iter().enumerate() {
                relax(part, last && i + 1 == parts.len(), exact, out)?;
            }
        }
        Expr::Alt(parts) => {
            out.push_str("(?:");
            for (i, part) in parts.iter().enumerate() {
                if i > 0 {
                    out.push('|');
                }
                relax(part, last, exact, out)?;
            }
            out.push(')');
        }
        Expr::Group(inner) | Expr::AtomicGroup(inner) => {
            *exact = false;
            relax(inner, last, exact, out)?
        }
        // What has to follow the match can be a part of it here.
        Expr::LookAround(inner, kind) => {
            *exact = false;
            if last && *kind == LookAround::LookAhead {
                relax(inner, true, exact, out)?
            }
        }
        Expr::Repeat {
            child,
            lo,
            hi,
            greedy,
        } => {
            out.push_str("(?:");
            relax(child, last && *hi == 1, exact, out)?;
            out.push_str(&match hi {
                &usize::MAX => format!("){{{lo},}}"),
                hi => format!("){{{lo},{hi}}}"),
            });
            if !greedy {
                out.push('?');
            }
        }
        Expr::Backref { .. } => {
            *exact = false;
            out.push_str("(?s:.)*")
        }
        _ => return None,
    }
    Some(())
}

/// Unicode classes make large automata. Let a class that takes more than ASCII
/// take all the rest.
fn widen(hir: Hir, exact: &mut bool) -> Hir {
    let mut each = |parts: Vec<Hir>| parts.into_iter().map(|part| widen(part, exact)).collect();
    match hir.into_kind() {
        HirKind::Class(Class::Unicode(mut class)) => {
            if class.ranges().last().is_some_and(|r| !r.end().is_ascii()) {
                let before = class.clone();
                class.push(ClassUnicodeRange::new('\u{80}', char::MAX));
                *exact &= class == before;
            }
            Hir::class(Class::Unicode(class))
        }
        HirKind::Class(class) => Hir::class(class),
        HirKind::Empty => Hir::empty(),
        HirKind::Literal(literal) => Hir::literal(literal.0),
        HirKind::Look(look) => Hir::look(look),
        HirKind::Capture(capture) => widen(*capture.sub, exact),
        HirKind::Repetition(mut repetition) => {
            repetition.sub = Box::new(widen(*repetition.sub, exact));
            Hir::repetition(repetition)
        }
        HirKind::Concat(parts) => Hir::concat(each(parts)),
        HirKind::Alternation(parts) => Hir::alternation(each(parts)),
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Region {
    positions: Vec<Option<(usize, usize)>>,
}

pub fn new_region() -> Region {
    Region {
        positions: Vec::with_capacity(8),
    }
}

impl Region {
    pub fn pos(&self, i: usize) -> Option<(usize, usize)> {
        self.positions.get(i).copied().flatten()
    }
}
