use std::ops::Range;

use super::syntax;

const SIZE_LIMIT: usize = 4_000_000;
const BACKTRACK_LIMIT: usize = 1_000_000;

pub(super) enum Engine {
    Regular(regex::Regex),
    Backtracking(fancy_regex::Regex),
}

impl Engine {
    pub fn new(pattern: &str, case: bool, regex_mode: bool) -> Result<Self, String> {
        match regex::RegexBuilder::new(pattern)
            .multi_line(true)
            .crlf(regex_mode)
            .case_insensitive(!case)
            .size_limit(SIZE_LIMIT)
            .build()
        {
            Ok(regex) => Ok(Self::Regular(regex)),
            Err(error) => {
                if regex_mode
                    && matches!(error, regex::Error::Syntax(_))
                    && let Some(pattern) = syntax::backtracking_pattern(pattern)
                {
                    fancy_regex::RegexBuilder::new(&pattern)
                        .multi_line(true)
                        .case_insensitive(!case)
                        .backtrack_limit(BACKTRACK_LIMIT)
                        .delegate_size_limit(SIZE_LIMIT)
                        .build()
                        .map(Self::Backtracking)
                        .map_err(|error| error.to_string())
                } else {
                    Err(error.to_string())
                }
            }
        }
    }

    pub fn regular(&self) -> Option<&regex::Regex> {
        match self {
            Self::Regular(regex) => Some(regex),
            Self::Backtracking(_) => None,
        }
    }

    pub fn find_iter<'a>(
        &'a self,
        text: &'a str,
    ) -> Box<dyn Iterator<Item = Result<Range<usize>, String>> + 'a> {
        match self {
            Self::Regular(regex) => Box::new(regex.find_iter(text).map(|m| Ok(m.range()))),
            Self::Backtracking(regex) => Box::new(
                regex
                    .find_iter(text)
                    .map(|m| m.map(|m| m.range()).map_err(|error| error.to_string())),
            ),
        }
    }

    pub fn captures_iter<'a>(
        &'a self,
        text: &'a str,
    ) -> Box<dyn Iterator<Item = Result<Captures<'a>, String>> + 'a> {
        match self {
            Self::Regular(regex) => {
                Box::new(regex.captures_iter(text).map(|m| Ok(Captures::Regular(m))))
            }
            Self::Backtracking(regex) => Box::new(regex.captures_iter(text).map(|m| {
                m.map(Captures::Backtracking)
                    .map_err(|error| error.to_string())
            })),
        }
    }

    pub fn captures_at<'a>(
        &self,
        text: &'a str,
        at: usize,
    ) -> Result<Option<Captures<'a>>, String> {
        match self {
            Self::Regular(regex) => Ok(regex.captures_at(text, at).map(Captures::Regular)),
            Self::Backtracking(regex) => regex
                .captures_from_pos(text, at)
                .map(|captures| captures.map(Captures::Backtracking))
                .map_err(|error| error.to_string()),
        }
    }

    pub fn capture_index(&self, name: &str) -> Option<usize> {
        let number = name.parse::<usize>().ok();
        match self {
            Self::Regular(regex) => number
                .or_else(|| regex.capture_names().position(|v| v == Some(name)))
                .filter(|&i| i < regex.captures_len()),
            Self::Backtracking(regex) => number
                .or_else(|| regex.capture_names().position(|v| v == Some(name)))
                .filter(|&i| i < regex.captures_len()),
        }
    }
}

pub(super) enum Captures<'a> {
    Regular(regex::Captures<'a>),
    Backtracking(fancy_regex::Captures<'a>),
}

impl<'a> Captures<'a> {
    pub fn range(&self) -> Range<usize> {
        match self {
            Self::Regular(captures) => captures.get(0).unwrap().range(),
            Self::Backtracking(captures) => captures.get(0).unwrap().range(),
        }
    }

    pub fn participated(&self, index: usize) -> bool {
        match self {
            Self::Regular(c) => c.get(index).is_some(),
            Self::Backtracking(c) => c.get(index).is_some(),
        }
    }

    pub fn group(&self, index: usize) -> &'a str {
        match self {
            Self::Regular(captures) => captures.get(index).map_or("", |m| m.as_str()),
            Self::Backtracking(captures) => captures.get(index).map_or("", |m| m.as_str()),
        }
    }
}
