use super::*;
use input::{RangeDecoration, RangeDecorationCollection, RangeDecorationStyle};
use std::{cell::Cell, rc::Rc};

const COLORS: [u32; 6] = [
    0x67c86f64, 0xf0af416b, 0xe180b270, 0x6ab3f075, 0xaa85f06b, 0xe15d5d75,
];
const LABELS: [&str; 5] = [
    "1st Style",
    "2nd Style",
    "3rd Style",
    "4th Style",
    "5th Style",
];
const USING: [&str; 5] = [
    "Using 1st Style",
    "Using 2nd Style",
    "Using 3rd Style",
    "Using 4th Style",
    "Using 5th Style",
];
const CLEAR: [&str; 5] = [
    "Clear 1st Style",
    "Clear 2nd Style",
    "Clear 3rd Style",
    "Clear 4th Style",
    "Clear 5th Style",
];
pub(super) const FIND_MARK: usize = LABELS.len();
pub(super) const LIMIT: usize = 50_000;

#[derive(Clone, Copy, Debug, PartialEq, Action)]
#[action(namespace = rspad, no_json)]
pub(in crate::editor) struct StyleAll(usize);

#[derive(Clone, Copy, Debug, PartialEq, Action)]
#[action(namespace = rspad, no_json)]
pub(in crate::editor) struct StyleOne(usize);

#[derive(Clone, Copy, Debug, PartialEq, Action)]
#[action(namespace = rspad, no_json)]
pub(in crate::editor) struct ClearStyle(Option<usize>);

#[derive(Clone, Copy, Debug, PartialEq, Action)]
#[action(namespace = rspad, no_json)]
pub(in crate::editor) struct JumpToStyle(usize, bool);

#[derive(Clone, Copy, Debug, PartialEq, Action)]
#[action(namespace = rspad, no_json)]
pub(in crate::editor) struct CopyStyle(Option<usize>);

pub(in crate::editor) fn search_mark_menus() -> Vec<MenuItem> {
    let style_one = Menu::new("Style One Token").items(
        USING
            .into_iter()
            .enumerate()
            .map(|(i, label)| MenuItem::action(label, StyleOne(i))),
    );
    let style_all = Menu::new("Style All Occurrences of Token").items(
        USING
            .into_iter()
            .enumerate()
            .map(|(i, label)| MenuItem::action(label, StyleAll(i))),
    );
    let clear = Menu::new("Clear Style").items(
        CLEAR
            .into_iter()
            .enumerate()
            .map(|(i, label)| MenuItem::action(label, ClearStyle(Some(i))))
            .chain([
                MenuItem::Separator,
                MenuItem::action("Clear All Styles", ClearStyle(None)),
            ]),
    );
    let jump = |backward| {
        Menu::new(if backward { "Jump Up" } else { "Jump Down" }).items(
            LABELS
                .into_iter()
                .enumerate()
                .map(move |(i, label)| MenuItem::action(label, JumpToStyle(i, backward)))
                .chain([
                    MenuItem::Separator,
                    MenuItem::action("Find Mark Style", JumpToStyle(FIND_MARK, backward)),
                ]),
        )
    };
    let copy = Menu::new("Copy Styled Text").items(
        LABELS
            .into_iter()
            .enumerate()
            .map(|(i, label)| MenuItem::action(label, CopyStyle(Some(i))))
            .chain([
                MenuItem::Separator,
                MenuItem::action("All Styles", CopyStyle(None)),
                MenuItem::action("Find Mark Style", CopyStyle(Some(FIND_MARK))),
            ]),
    );
    [style_one, style_all, clear, jump(true), jump(false), copy]
        .into_iter()
        .map(MenuItem::submenu)
        .collect()
}

pub(in crate::editor) struct Highlights {
    styles: [RangeDecorationCollection; COLORS.len()],
    generations: [Cell<u64>; COLORS.len()],
    versions: [Cell<u64>; COLORS.len()],
    pub(super) incremental: HighlightPreview,
}

fn decorations(ranges: Vec<Range<usize>>, color: u32) -> Vec<RangeDecoration> {
    ranges
        .into_iter()
        .map(|range| {
            RangeDecoration::new(range)
                .with_style(RangeDecorationStyle::Fill)
                .with_color(rgba(color).into())
        })
        .collect()
}

#[derive(Clone)]
pub(super) struct HighlightPreview {
    collection: RangeDecorationCollection,
    version: Rc<Cell<u64>>,
}

impl HighlightPreview {
    pub(super) fn set(&self, ranges: Vec<Range<usize>>, cx: &mut App) {
        self.collection.set(decorations(ranges, 0xf2bc5658), cx);
        self.version.set(self.version.get().wrapping_add(1));
    }

    pub(super) fn clear(&self, cx: &mut App) {
        self.set(vec![], cx);
    }
}

fn coalesce(mut ranges: Vec<Range<usize>>) -> Vec<Range<usize>> {
    ranges.retain(|range| !range.is_empty());
    ranges.sort_unstable_by_key(|range| (range.start, range.end));
    let mut merged: Vec<Range<usize>> = Vec::with_capacity(ranges.len());
    for range in ranges {
        if let Some(last) = merged.last_mut().filter(|last| range.start <= last.end) {
            last.end = last.end.max(range.end);
        } else {
            merged.push(range);
        }
    }
    merged
}

fn adjacent(
    ranges: &[Range<usize>],
    selection: &Range<usize>,
    backward: bool,
) -> Option<Range<usize>> {
    if backward {
        ranges
            .iter()
            .rev()
            .find(|range| range.end <= selection.start)
            .or_else(|| ranges.last())
    } else {
        ranges
            .iter()
            .find(|range| range.start >= selection.end)
            .or_else(|| ranges.first())
    }
    .cloned()
}

impl Highlights {
    pub(in crate::editor) fn new(state: &mut EditorState, cx: &mut Context<EditorState>) -> Self {
        Self {
            styles: std::array::from_fn(|_| state.create_range_decorations_collection(vec![], cx)),
            generations: Default::default(),
            versions: Default::default(),
            incremental: HighlightPreview {
                collection: state.create_range_decorations_collection(vec![], cx),
                version: Default::default(),
            },
        }
    }

    pub(super) fn generation(&self, style: usize) -> u64 {
        self.generations[style].get()
    }

    pub(super) fn apply(
        &self,
        style: usize,
        mut ranges: Vec<Range<usize>>,
        purge: bool,
        cx: &mut App,
    ) -> Result<(), &'static str> {
        let collection = &self.styles[style];
        if !purge {
            ranges.extend(collection.get_ranges(cx));
        }
        let ranges = coalesce(ranges);
        if ranges.len() > LIMIT {
            return Err("Over 50,000 highlights. Clear this style or narrow your search.");
        }
        collection.set(decorations(ranges, COLORS[style]), cx);
        self.versions[style].set(self.versions[style].get().wrapping_add(1));
        Ok(())
    }

    fn clear(&self, style: usize, cx: &mut App) {
        self.generations[style].set(self.generation(style).wrapping_add(1));
        self.styles[style].clear(cx);
        self.versions[style].set(self.versions[style].get().wrapping_add(1));
    }

    pub(in crate::editor) fn clear_for_buffer_replacement(&self, cx: &mut App) {
        for style in 0..COLORS.len() {
            self.clear(style, cx);
        }
        self.incremental.clear(cx);
    }

    /// Let the next `sync_to` copy everything again.
    pub(in crate::editor) fn outdate(&self) {
        for version in self.versions.iter().chain([&*self.incremental.version]) {
            version.set(u64::MAX);
        }
    }

    pub(in crate::editor) fn sync_to(&self, mirror: &Self, cx: &mut App) {
        for (style, &color) in COLORS.iter().enumerate() {
            let version = self.versions[style].get();
            if mirror.versions[style].get() != version {
                let ranges = self.styles[style].get_ranges(cx);
                mirror.styles[style].set(decorations(ranges, color), cx);
                mirror.versions[style].set(version);
            }
        }
        let version = self.incremental.version.get();
        if mirror.incremental.version.get() != version {
            let ranges = self.incremental.collection.get_ranges(cx);
            mirror.incremental.set(ranges, cx);
            mirror.incremental.version.set(version);
        }
    }
}

impl Pad {
    fn style_target(&mut self, cx: &mut Context<Self>) -> Option<(&Tab, Range<usize>)> {
        let tab = self.tabs.get(self.active)?;
        let state = tab.editor.read(cx);
        let range = seed_range(
            state.text(),
            state.selected_range(),
            state.cursor(),
            true,
            true,
        );
        if tab.file.as_ref().and_then(Source::page).is_some() {
            self.status = "Text styles require a fully loaded document".into();
        } else if let Some(range) = range {
            return Some((tab, range));
        } else {
            self.status = "Select text or place the caret in a word".into();
        }
        cx.notify();
        None
    }

    pub(in crate::editor) fn style_one(
        &mut self,
        StyleOne(style): StyleOne,
        cx: &mut Context<Self>,
    ) {
        let Some((tab, range)) = self.style_target(cx) else {
            return;
        };
        self.status = match tab.highlights.apply(style, vec![range], false, cx) {
            Ok(()) => format!("Applied {}", LABELS[style]),
            Err(message) => message.into(),
        };
        cx.notify();
    }

    pub(in crate::editor) fn style_all(
        &mut self,
        StyleAll(style): StyleAll,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let case = self.find.as_ref().is_some_and(|panel| panel.case);
        let word = self.find.as_ref().is_some_and(|panel| panel.word);
        let Some((tab, range)) = self.style_target(cx) else {
            return;
        };
        let text = tab.editor.read(cx).text().clone();
        let term = text.slice(range).to_string();
        let id = tab.editor.entity_id();
        let revision = tab.revision;
        let generation = tab.highlights.generation(style);
        self.status = "Finding occurrences…".into();
        cx.notify();
        let task = cx.background_spawn(async move {
            let query = Query::new(&term, Mode::Literal, case, word)?;
            let text = Buffer(text);
            query.matching_ranges(&text, 0..text.0.len(), LIMIT, || false)
        });
        cx.spawn_in(w, async move |view, cx| {
            let matches = task.await;
            let _ = view.update_in(cx, |pad, _, cx| {
                let Some(tab) = pad.tabs.iter().find(|tab| tab.editor.entity_id() == id) else {
                    return;
                };
                if tab.highlights.generation(style) != generation {
                    return;
                }
                let message = if tab.revision != revision {
                    "Document changed. Try again.".into()
                } else {
                    match matches {
                        Ok(ranges) => {
                            let count = ranges.len();
                            match tab.highlights.apply(style, ranges, false, cx) {
                                Ok(()) => format!("Matches styled: {count}"),
                                Err(message) => message.into(),
                            }
                        }
                        Err(message) => message,
                    }
                };
                if pad.tabs[pad.active].editor.entity_id() == id {
                    pad.status = message;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(in crate::editor) fn clear_style(
        &mut self,
        ClearStyle(style): ClearStyle,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        if let Some(style) = style {
            tab.highlights.clear(style, cx);
        } else {
            for style in 0..LABELS.len() {
                tab.highlights.clear(style, cx);
            }
        }
        self.status = style.map_or_else(
            || "Cleared all token styles".into(),
            |style| {
                if style == FIND_MARK {
                    "Cleared marked text".into()
                } else {
                    format!("Cleared {}", LABELS[style])
                }
            },
        );
        cx.notify();
    }

    pub(super) fn clear_find_marks(&mut self, cx: &mut Context<Self>) {
        if let Some(panel) = &mut self.find {
            panel.reset();
            panel.message = "Cleared marked text".into();
        }
        self.clear_style(ClearStyle(Some(FIND_MARK)), cx);
    }

    pub(in crate::editor) fn jump_to_style(
        &mut self,
        JumpToStyle(style, backward): JumpToStyle,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let ranges = coalesce(tab.highlights.styles[style].get_ranges(cx));
        let selection = tab.editor.read(cx).selected_range();
        if let Some(range) = adjacent(&ranges, &selection, backward) {
            tab.editor.update(cx, |state, cx| {
                state.set_selected_range_with_direction(range, backward, cx)
            });
            tab.editor.focus_handle(cx).focus(w, cx);
        } else {
            self.status = "No text with this style".into();
        }
        cx.notify();
    }

    pub(in crate::editor) fn copy_style(
        &mut self,
        CopyStyle(style): CopyStyle,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let ranges = if let Some(style) = style {
            tab.highlights.styles[style].get_ranges(cx)
        } else {
            tab.highlights.styles[..LABELS.len()]
                .iter()
                .flat_map(|style| style.get_ranges(cx))
                .collect()
        };
        let ranges = coalesce(ranges);
        if ranges.is_empty() {
            self.status = "No styled text to copy".into();
        } else {
            let text = tab.editor.read(cx).text();
            let count = ranges.len();
            let copy = ranges
                .into_iter()
                .map(|range| text.slice(range).to_string())
                .collect::<Vec<_>>()
                .join("\n");
            cx.write_to_clipboard(ClipboardItem::new_string(copy));
            self.status = format!("Copied {count} styled text ranges");
        }
        cx.notify();
    }

    pub(super) fn copy_find_marks(&mut self, cx: &mut Context<Self>) {
        self.copy_style(CopyStyle(Some(FIND_MARK)), cx);
        if let Some(panel) = &mut self.find {
            panel.message = self.status.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{adjacent, coalesce};

    #[test]
    fn styled_ranges_are_sorted_and_coalesce_nested_and_touching_runs() {
        assert_eq!(
            coalesce(vec![14..20, 2..6, 3..4, 6..8, 24..24]),
            vec![2..8, 14..20]
        );
    }

    #[test]
    fn style_navigation_wraps_in_both_directions() {
        let ranges = [2..4, 6..8, 10..12];
        assert_eq!(adjacent(&ranges, &(10..12), false), Some(2..4));
        assert_eq!(adjacent(&ranges, &(2..4), true), Some(10..12));
        assert_eq!(adjacent(&ranges, &(6..8), false), Some(10..12));
        assert_eq!(adjacent(&ranges, &(6..8), true), Some(2..4));
        assert_eq!(adjacent(&[], &(2..4), true), None);
    }
}
