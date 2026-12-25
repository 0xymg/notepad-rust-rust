//! Syntect's result for one document, kept per line.
//!
//! Syntect reads a document from the top and carries its state from line to
//! line. Every line here keeps the state it ends in, so an edit parses the
//! lines it changed and then continues only until a line ends in the state it
//! ended in before. From there on the text reads the same as it did.
//!
//! Lines are parsed in the background only. A single one can take long, since
//! Syntect compiles the rules of a context when it first enters it. The editor
//! waits for the edited line just long enough to draw most keys in color.
//!
//! `scripts/gpui-highlighter.py` compiles this file inside the staged
//! highlighter, next to the parser and the scope names it uses.
use super::{Highlights, SYNTAXES, find_syntax, resolve_styles, semantic_name};
use gpui::{Context, HighlightStyle, SharedString, Task, Window};
use gpui_base::input::{
    EditorState, FoldRange, HighlightStyleResolver, InputEdit, InputHighlighter, RopeExt,
};
use ropey::{LineType, Rope};
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    ops::Range,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};
use syntect::parsing::{ParseState, Scope, ScopeStack, SyntaxReference};

/// The longest a key waits for its line.
const KEY_WAIT: Duration = Duration::from_millis(1);
/// The longest a document waits for its first lines, and how long those are
/// parsed. The difference leaves time to hand them over.
const OPEN_WAIT: Duration = Duration::from_millis(8);
const OPEN_CHUNK: Duration = Duration::from_millis(6);
/// The background hands over its lines this often, and notices an edit as late.
const CHUNK: Duration = Duration::from_millis(12);
/// Lines nobody sees wait until typing pauses.
const PAUSE: Duration = Duration::from_millis(150);
/// Printing waits for the colors of a document up to this size.
const PRINTED: usize = 64 * 1024;
/// Distinct parser states to compare with before storing another copy.
const RECENT: usize = 16;
/// How many rows below an edit one chunk can compare with their old states.
const REACH: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
struct State {
    parser: ParseState,
    scopes: ScopeStack,
}

type Span = (Range<u32>, &'static str);

#[derive(Clone, Debug, Default)]
struct Line {
    /// The state after this line. The line below was parsed from it.
    end: Option<Arc<State>>,
    spans: Box<[Span]>,
    /// Braces closing earlier lines, then braces left open.
    braces: (u32, u32),
}

/// Parses consecutive lines.
struct Parser {
    state: State,
    /// Equal to `state` between lines.
    shared: Arc<State>,
    /// Nested code keeps returning to a few states, so its lines share them.
    recent: VecDeque<Arc<State>>,
}

impl Parser {
    fn line(&mut self, text: &str) -> Line {
        let mut spans = Vec::new();
        // A line Syntect cannot parse keeps the scopes it started with.
        if !text.is_empty()
            && let Ok(operations) = self.state.parser.parse_line(text, &SYNTAXES)
        {
            let mut cursor = 0;
            for (index, operation) in operations {
                push(&mut spans, cursor..index, &self.state.scopes);
                let _ = self.state.scopes.apply(&operation);
                cursor = index;
            }
            push(&mut spans, cursor..text.len(), &self.state.scopes);
        }
        if *self.shared != self.state {
            let known = self.recent.iter().position(|state| **state == self.state);
            self.shared = known
                .and_then(|index| self.recent.remove(index))
                .unwrap_or_else(|| Arc::new(self.state.clone()));
            self.recent.push_front(self.shared.clone());
            self.recent.truncate(RECENT);
        }
        Line {
            end: Some(self.shared.clone()),
            braces: braces(text, &spans),
            spans: spans.into(),
        }
    }
}

fn push(spans: &mut Vec<Span>, range: Range<usize>, scopes: &ScopeStack) {
    thread_local! {
        static NAMES: RefCell<HashMap<Scope, Option<&'static str>>> = RefCell::default();
    }
    if range.start == range.end {
        return;
    }
    // The innermost scope that names something wins.
    let name = NAMES.with_borrow_mut(|names| {
        scopes.scopes.iter().rev().find_map(|scope| {
            *names
                .entry(*scope)
                .or_insert_with(|| semantic_name(*scope))
        })
    });
    let Some(name) = name else {
        return;
    };
    let range = range.start as u32..range.end as u32;
    match spans.last_mut() {
        Some((last, known)) if last.end == range.start && *known == name => last.end = range.end,
        _ => spans.push((range, name)),
    }
}

/// Count the braces of one line that pair up with other lines. Those in
/// comments and strings do not count, whichever way they are recognized.
fn braces(text: &str, spans: &[Span]) -> (u32, u32) {
    let (mut closes, mut opens) = (0, 0);
    if !text.bytes().any(|b| matches!(b, b'{' | b'}')) {
        return (closes, opens);
    }
    let mut code = text.as_bytes().to_vec();
    for (span, name) in spans {
        if name.starts_with("comment") || name.starts_with("string") {
            code[span.start as usize..span.end as usize].fill(b' ');
        }
    }
    let (mut quote, mut escaped) = (None, false);
    for (i, &byte) in code.iter().enumerate() {
        if let Some(open) = quote {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == open {
                quote = None;
            }
            continue;
        }
        match byte {
            b'/' if code.get(i + 1) == Some(&b'/') => break,
            b'#' => break,
            b'"' | b'\'' | b'`' => quote = Some(byte),
            b'{' => opens += 1,
            b'}' if opens > 0 => opens -= 1,
            b'}' => closes += 1,
            _ => {}
        }
    }
    (closes, opens)
}

fn folds(lines: &[Line]) -> Vec<FoldRange> {
    let (mut open, mut ranges) = (Vec::new(), Vec::new());
    for (row, line) in lines.iter().enumerate() {
        let (closes, opens) = line.braces;
        for _ in 0..closes {
            if let Some(start) = open.pop()
                && row - start >= 2
            {
                ranges.push(FoldRange::new(start, row));
            }
        }
        open.extend(std::iter::repeat_n(row, opens as usize));
    }
    ranges.sort_by_key(|range| range.start_line);
    ranges.dedup_by_key(|range| range.start_line);
    ranges
}

/// Consecutive lines to parse away from the document.
pub struct Chunk {
    text: Rope,
    rows: Range<usize>,
    from: Arc<State>,
    /// The states the last edited row and those below it used to end in.
    known: Vec<Option<Arc<State>>>,
    recent: VecDeque<Arc<State>>,
    lines: Vec<Line>,
}

impl Chunk {
    /// Parse at least one line, and more while `budget` lasts, down to the first
    /// one below the edit that ends as it did before.
    pub fn parse(mut self, budget: Duration) -> Self {
        let started = Instant::now();
        let last_edited = self.rows.end - self.known.len();
        let mut parser = Parser {
            state: (*self.from).clone(),
            shared: self.from.clone(),
            recent: self.recent,
        };
        for row in self.rows.clone() {
            let line = self.text.line(row, LineType::LF);
            let line = match line.as_str() {
                Some(line) => parser.line(line),
                None => parser.line(&line.to_string()),
            };
            let settled = row >= last_edited && self.known[row - last_edited] == line.end;
            self.lines.push(line);
            if settled || started.elapsed() >= budget {
                break;
            }
        }
        self.recent = parser.recent;
        self
    }
}

pub struct SyntectDocument {
    text: Rope,
    lines: Vec<Line>,
    /// Sorted, separate ranges of rows that have to be parsed. The row below a
    /// range was parsed from the state its last row still holds.
    pending: Vec<Range<usize>>,
    /// First row of the chunk being parsed, and how many of its lines still match the text.
    away: Option<(usize, usize)>,
    start: Arc<State>,
    recent: VecDeque<Arc<State>>,
    folds: Vec<FoldRange>,
    folds_changed: bool,
}

impl SyntectDocument {
    pub fn new(language: &str) -> Option<Self> {
        find_syntax(language).map(Self::with_syntax)
    }

    fn with_syntax(syntax: &SyntaxReference) -> Self {
        Self {
            text: Rope::new(),
            lines: Vec::new(),
            pending: Vec::new(),
            away: None,
            start: Arc::new(State {
                parser: ParseState::new(syntax),
                scopes: ScopeStack::new(),
            }),
            recent: VecDeque::new(),
            folds: Vec::new(),
            folds_changed: false,
        }
    }

    /// Start over with other contents.
    pub fn reset(&mut self, text: &Rope) {
        self.text = text.clone();
        self.lines = vec![Line::default(); text.lines_len()];
        self.pending = vec![0..self.lines.len()];
        self.away = None;
        self.folds_changed = true;
    }

    /// Follow one edit. `text` is the document right after it.
    pub fn edit(&mut self, edit: &InputEdit, text: &Rope) {
        let (start, old_end, new_end) = (edit.start_byte, edit.old_end_byte, edit.new_end_byte);
        let follows = start <= old_end.min(new_end)
            && old_end <= self.text.len()
            && new_end <= text.len()
            && self.text.len() - old_end == text.len() - new_end;
        if !follows || self.text.len() == 0 {
            return self.reset(text);
        }
        let position = |text: &Rope, offset| {
            let point = text.offset_to_point(offset);
            (point.row, point.column as u32)
        };
        let (first, first_column) = position(&self.text, start);
        let (last, last_column) = position(&self.text, old_end);
        let (end, end_column) = position(text, new_end);
        let one_row = first == last && first == end;

        // Keep the colors around the edit until the lines are parsed. Text
        // typed inside a comment or string looks like the rest of it.
        let moved = |column: u32| column - last_column + end_column;
        let mut lines = vec![Line::default(); end - first + 1];
        let (mut before, mut after) = (Vec::new(), Vec::new());
        for (span, name) in &self.lines[first].spans {
            if span.end <= first_column {
                before.push((span.clone(), *name));
            } else if one_row && span.start < first_column && span.end > last_column {
                before.push((span.start..moved(span.end), *name));
            }
        }
        for (span, name) in &self.lines[last].spans {
            if span.start >= last_column {
                after.push((moved(span.start)..moved(span.end), *name));
            }
        }
        if end == first {
            before.append(&mut after);
        }
        lines[end - first].spans = after.into();
        lines[0].spans = before.into();
        lines[end - first].end = self.lines[last].end.clone();
        if one_row {
            lines[0].braces = self.lines[first].braces;
        } else {
            self.folds_changed = true;
        }
        self.lines.splice(first..=last, lines);
        self.text = text.clone();

        let moved = |row: usize| row + end - last;
        if let Some((row, count)) = &mut self.away {
            if last < *row {
                *row = moved(*row);
            } else {
                *count = (*count).min(first.saturating_sub(*row));
            }
        }
        let mut changed = first..end + 1;
        let mut below = Vec::new();
        self.pending.retain(|range| {
            if range.end < first {
                return true;
            }
            if range.start > last + 1 {
                below.push(moved(range.start)..moved(range.end));
            } else {
                changed.start = changed.start.min(range.start);
                if range.end > last {
                    changed.end = changed.end.max(moved(range.end));
                }
            }
            false
        });
        self.pending.push(changed);
        self.pending.append(&mut below);
    }

    /// Whether every line shows its final colors.
    pub fn is_current(&self) -> bool {
        self.pending.is_empty()
    }

    fn state_before(&self, row: usize) -> Arc<State> {
        let above = row.checked_sub(1).and_then(|row| self.lines.get(row));
        above
            .and_then(|line| line.end.clone())
            .unwrap_or_else(|| self.start.clone())
    }

    /// Take the next lines to parse elsewhere. `accept` returns them.
    pub fn next_chunk(&mut self) -> Option<Chunk> {
        let mut rows = self.pending.first()?.clone();
        let last_edited = rows.end - 1;
        rows.end = (rows.end + REACH).min(self.lines.len());
        let known = self.lines[last_edited..rows.end].iter();
        self.away = Some((rows.start, usize::MAX));
        Some(Chunk {
            text: self.text.clone(),
            from: self.state_before(rows.start),
            known: known.map(|line| line.end.clone()).collect(),
            rows,
            recent: std::mem::take(&mut self.recent),
            lines: Vec::new(),
        })
    }

    /// Parse all that is left here and now. A chunk still away no longer counts.
    pub fn finish(&mut self) {
        while let Some(chunk) = self.next_chunk() {
            self.accept(chunk.parse(Duration::MAX));
        }
    }

    /// Store the lines of a chunk that edits have not overtaken. Returns the
    /// rows from the first to the last one with other colors.
    pub fn accept(&mut self, chunk: Chunk) -> Range<usize> {
        self.recent = chunk.recent;
        let mut changed = 0..0;
        let Some((first, count)) = self.away.take() else {
            return changed;
        };
        if self.state_before(first) != chunk.from {
            return changed;
        }
        for (row, line) in (first..).zip(chunk.lines.into_iter().take(count)) {
            let mut ranges = self.pending.iter();
            let Some(index) = ranges.position(|range| range.start == row) else {
                break;
            };
            if self.store(index, line) {
                let start = if changed.is_empty() { row } else { changed.start };
                changed = start..row + 1;
            }
        }
        changed
    }

    // Store the first line of a pending range. Whether it has other colors.
    fn store(&mut self, index: usize, line: Line) -> bool {
        let row = self.pending[index].start;
        let old = std::mem::replace(&mut self.lines[row], line);
        let new = &self.lines[row];
        self.folds_changed |= old.braces != new.braces;
        // The line below stays as it is if it would start in the same state.
        let ends = old.end == new.end || row + 1 == self.lines.len();
        let joins = self
            .pending
            .get(index + 1)
            .is_some_and(|next| next.start == row + 1);
        let range = &mut self.pending[index];
        range.start += 1;
        if range.start == range.end {
            if ends || joins {
                self.pending.remove(index);
            } else {
                range.end += 1;
            }
        }
        old.spans != new.spans
    }

    /// Highlight names in `range`, ordered and joined across lines.
    pub fn highlights(&self, range: &Range<usize>) -> Highlights {
        let mut found = Highlights::new();
        let end = range.end.min(self.text.len());
        if range.start >= end {
            return found;
        }
        let first = self.text.offset_to_point(range.start).row;
        let mut offset = self.text.line_start_offset(first);
        for (row, line) in self.lines.iter().enumerate().skip(first) {
            if offset >= end {
                break;
            }
            for (span, name) in &line.spans {
                let span = offset + span.start as usize..offset + span.end as usize;
                match found.last_mut() {
                    Some((last, known)) if last.end == span.start && known == name => {
                        last.end = span.end;
                    }
                    _ => found.push((span, name)),
                }
            }
            offset = self.text.line_start_offset(row + 1);
        }
        found
    }

    /// Fold ranges of the lines parsed so far.
    pub fn folds(&mut self) -> &[FoldRange] {
        if std::mem::take(&mut self.folds_changed) {
            self.folds = folds(&self.lines);
        }
        &self.folds
    }
}

struct Shared {
    document: SyntectDocument,
    /// The bytes drawn last.
    visible: Range<usize>,
    edited: Option<Instant>,
    /// The editor may still list folds that are gone.
    folds_differ: bool,
}

impl Shared {
    fn shows(&self, rows: Range<usize>) -> bool {
        let text = &self.document.text;
        !rows.is_empty()
            && text.line_start_offset(rows.start) < self.visible.end
            && text.line_start_offset(rows.end) > self.visible.start
    }

    // Time to leave typing alone, unless the next lines lead to visible ones.
    fn pause(&self) -> Option<Duration> {
        let next = self.document.pending.first();
        let text = &self.document.text;
        if next.is_some_and(|rows| text.line_start_offset(rows.start) < self.visible.end) {
            return None;
        }
        let left = PAUSE.saturating_sub(self.edited?.elapsed());
        (!left.is_zero()).then_some(left)
    }

    // Everything that can be folded, for the editor to replace its list. A
    // comment that is still being typed hides the blocks below it, so those the
    // user closed stay.
    fn folds(&mut self, state: &EditorState) -> Option<Vec<FoldRange>> {
        if !std::mem::take(&mut self.folds_differ) {
            return None;
        }
        let listed = state.fold_candidates();
        let mut folds = self.document.folds().to_vec();
        folds.extend(state.display_map().folded_ranges().iter().filter(|range| {
            listed
                .binary_search_by_key(&range.start_line, |fold| fold.start_line)
                .is_ok()
        }));
        folds.sort_by_key(|fold| fold.start_line);
        folds.dedup_by_key(|fold| fold.start_line);
        (listed != folds).then_some(folds)
    }
}

pub(super) struct Highlighter {
    language: SharedString,
    shared: Rc<RefCell<Shared>>,
    task: Option<Task<()>>,
}

impl Highlighter {
    pub(super) fn new(language: &str, syntax: &SyntaxReference) -> Self {
        Self {
            language: language.to_owned().into(),
            shared: Rc::new(RefCell::new(Shared {
                document: SyntectDocument::with_syntax(syntax),
                visible: 0..0,
                edited: None,
                folds_differ: false,
            })),
            task: None,
        }
    }

    fn follow<'a>(
        &mut self,
        edits: impl Iterator<Item = (&'a InputEdit, &'a Rope)>,
        folding: bool,
        window: &mut Window,
        cx: &mut Context<EditorState>,
    ) {
        let mut shared = self.shared.borrow_mut();
        let opening = shared.document.text.len() == 0;
        for (edit, text) in edits {
            shared.document.edit(edit, text);
        }
        shared.edited = (!opening).then(Instant::now);
        shared.folds_differ |= shared.document.folds_changed;
        if shared.document.away.is_some() {
            // The running task goes on with these lines.
            return;
        }
        let mut late = None;
        if let Some(chunk) = shared.document.next_chunk() {
            // The edited line alone, or as many of the first lines as fit.
            let (wait, work) = if opening {
                (OPEN_WAIT, OPEN_CHUNK)
            } else {
                (KEY_WAIT, Duration::ZERO)
            };
            let background = cx.background_executor();
            let mut parsed = background.spawn(async move { chunk.parse(work) });
            let foreground = cx.foreground_executor();
            match foreground.block_with_timeout(wait, &mut parsed).ok() {
                Some(chunk) => {
                    shared.document.accept(chunk);
                    shared.folds_differ |= shared.document.folds_changed;
                }
                None => late = Some(parsed),
            }
        }
        if late.is_none() && shared.document.is_current() && !(folding && shared.folds_differ) {
            self.task = None;
            return;
        }
        drop(shared);
        let shared = self.shared.clone();
        self.task = Some(cx.spawn_in(window, async move |entity, cx| {
            loop {
                let parsed = if let Some(parsed) = late.take() {
                    parsed
                } else {
                    let pause = shared.borrow().pause();
                    if let Some(pause) = pause {
                        cx.background_executor().timer(pause).await;
                        continue;
                    }
                    let Some(chunk) = shared.borrow_mut().document.next_chunk() else {
                        break;
                    };
                    cx.background_executor()
                        .spawn(async move { chunk.parse(CHUNK) })
                };
                let chunk = parsed.await;
                let visible = {
                    let mut shared = shared.borrow_mut();
                    let rows = shared.document.accept(chunk);
                    shared.folds_differ |= shared.document.folds_changed;
                    shared.shows(rows)
                };
                if visible && entity.update(cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            }
            let _ = entity.update(cx, |state, cx| {
                let folds = shared.borrow_mut().folds(state);
                if let Some(folds) = folds.filter(|_| folding) {
                    state.apply_highlighter_fold_candidates(folds, cx);
                }
            });
        }));
    }
}

impl InputHighlighter for Highlighter {
    fn language(&self) -> SharedString {
        self.language.clone()
    }

    fn update(
        &mut self,
        edit: Option<InputEdit>,
        text: &Rope,
        folding: bool,
        window: &mut Window,
        cx: &mut Context<EditorState>,
    ) {
        if edit.is_none() {
            self.shared.borrow_mut().document.reset(text);
        }
        let edits = edit.iter().map(|edit| (edit, text));
        self.follow(edits, folding, window, cx);
    }

    fn update_batch(
        &mut self,
        edits: &[(InputEdit, Rope)],
        folding: bool,
        window: &mut Window,
        cx: &mut Context<EditorState>,
    ) {
        let edits = edits.iter().map(|(edit, text)| (edit, text));
        self.follow(edits, folding, window, cx);
    }

    fn styles(
        &self,
        range: &Range<usize>,
        resolver: &dyn HighlightStyleResolver,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        let mut shared = self.shared.borrow_mut();
        // Folded and very long lines split one frame into several ranges.
        if range.start >= shared.visible.end {
            shared.visible.end = range.end;
        } else {
            shared.visible = range.clone();
        }
        resolve_styles(&shared.document.highlights(range), range, resolver)
    }

    fn nrr_finish(&self) {
        let document = &mut self.shared.borrow_mut().document;
        if document.text.len() <= PRINTED {
            document.finish();
        }
    }

    fn fold_ranges(&self, _: &Rope) -> Vec<FoldRange> {
        self.shared.borrow_mut().document.folds().to_vec()
    }

    // The editor keeps its list except for the blocks that an edit touches.
    fn fold_ranges_for_edit(&self, range: Range<usize>, text: &Rope) -> Vec<FoldRange> {
        let [first, last] = [range.start, range.end].map(|at| text.offset_to_point(at).row);
        let mut shared = self.shared.borrow_mut();
        let folds = shared.document.folds().iter();
        folds
            .filter(|fold| fold.start_line <= last && fold.end_line >= first)
            .copied()
            .collect()
    }
}
