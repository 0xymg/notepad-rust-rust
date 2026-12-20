//! Transient selection and matching-tag decorations. These are separate from
//! syntax, Find, incremental search and each of the user's persistent marks.
use super::*;
use input::{RangeDecoration, RangeDecorationCollection, RangeDecorationStyle};
use rspad::search::{Mode, Query};
use std::{cell::Cell, ops::Range, time::Duration};

const MAX_BYTES: usize = 2 * 1024 * 1024;
const MAX_TERM: usize = 1024;
const MAX_HITS: usize = 10_000;

fn occurrence_color() -> u32 {
    settings::styles::applied()
        .get("", "@smart")
        .background
        .map_or(0x56c77c55, |v| v << 8 | 0x75)
}

pub(super) struct Layers {
    painted: Cell<bool>,
    words: RangeDecorationCollection,
    tags: RangeDecorationCollection,
}

impl Layers {
    pub(super) fn new(state: &mut EditorState, cx: &mut Context<EditorState>) -> Self {
        Self {
            painted: Cell::new(false),
            words: state.create_range_decorations_collection(vec![], cx),
            tags: state.create_range_decorations_collection(vec![], cx),
        }
    }

    fn clear(&self, cx: &mut App) {
        if !self.painted.replace(false) {
            return;
        }
        self.words.clear(cx);
        self.tags.clear(cx);
    }

    fn paint(
        &self,
        words: &[Range<usize>],
        omit: Option<&Range<usize>>,
        tags: &[TagSpan],
        cx: &mut App,
    ) {
        // Preserve the native selection color. Its counterpart in a clone
        // is independently selectable, so the clone includes this match.
        let color = occurrence_color();
        let occurrences: Vec<_> = words
            .iter()
            .filter(|range| Some(*range) != omit)
            .map(|range| {
                RangeDecoration::new(range.clone())
                    .with_style(RangeDecorationStyle::Fill)
                    .with_color(rgba(color).into())
            })
            .collect();

        let pairs: Vec<_> = tags
            .iter()
            .map(|tag| {
                let color = if tag.attribute {
                    0xc98d31b0
                } else {
                    0x369eead0
                };
                RangeDecoration::new(tag.range.clone())
                    .with_style(RangeDecorationStyle::Frame)
                    .with_color(rgba(color).into())
            })
            .collect();
        if !occurrences.is_empty() || !pairs.is_empty() {
            self.painted.set(true);
            self.words.set(occurrences, cx);
            self.tags.set(pairs, cx);
        }
    }
}

#[derive(Default)]
pub(super) struct State {
    key: Option<Key>,
    pending: Option<Task<()>>,
}

#[derive(PartialEq, Eq, Clone, Copy)]
struct Buffer {
    id: EntityId,
    revision: u64,
    reading: bool,
    bytes: usize,
}

impl Buffer {
    fn read(tab: &Tab, cx: &App) -> Self {
        Self {
            id: tab.editor.entity_id(),
            revision: tab.revision,
            reading: tab.reading,
            bytes: tab.editor.read(cx).text().len(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct TagRequest {
    caret: usize,
    html: bool,
    attributes: bool,
}

#[derive(Clone, PartialEq, Eq)]
struct Key {
    color: u32,
    active: Buffer,
    split: Option<Buffer>,
    mirror: Option<EntityId>,
    another_view: bool,
    selection: Option<Range<usize>>,
    case: bool,
    whole: bool,
    markup: Option<TagRequest>,
}

struct TagSpan {
    range: Range<usize>,
    attribute: bool,
}

#[derive(Default)]
struct Matches {
    words: Vec<Range<usize>>,
    split: Vec<Range<usize>>,
    tags: Vec<TagSpan>,
}

fn occurrences(query: &Query, text: &str) -> Vec<Range<usize>> {
    // Drop an overflowing preview instead of silently showing a subset.
    query
        .matching_ranges(text, 0..text.len(), MAX_HITS, || false)
        .unwrap_or_default()
}

fn selection_query(text: &str, range: Range<usize>, case: bool, whole: bool) -> Option<Query> {
    if range.is_empty() || range.len() > MAX_TERM {
        return None;
    }
    let term = text.get(range)?;
    if term.trim().is_empty() || term.contains(['\r', '\n']) {
        return None;
    }
    Query::new(term, Mode::Literal, case, whole).ok()
}

fn scan(key: &Key, current: input::Rope, split: Option<input::Rope>) -> Matches {
    let text = current.to_string();
    let mut found = Matches::default();
    if let Some(range) = &key.selection
        && let Some(query) = selection_query(&text, range.clone(), key.case, key.whole)
    {
        found.words = occurrences(&query, &text);
        if let Some(other) = split {
            found.split = occurrences(&query, &other.to_string());
        }
    }
    if let Some(request) = key.markup {
        found.tags = tags::matching(&text, request.caret, request.html, request.attributes)
            .into_iter()
            .map(|range| TagSpan {
                attribute: !matches!(text.as_bytes()[range.start], b'<' | b'>' | b'/'),
                range,
            })
            .collect();
    }
    found
}

fn markup_mode(language: &str) -> Option<bool> {
    match language {
        "html" => Some(true),
        "xml" => Some(false),
        _ => None,
    }
}

impl Pad {
    fn smart_peer(&self) -> Option<&Tab> {
        self.pane_indices()?
            .into_iter()
            .find(|&index| index != self.active)
            .and_then(|index| self.tabs.get(index))
    }

    fn smart_key(&self, cx: &App) -> Option<Key> {
        let tab = self.tabs.get(self.active)?;
        let state = tab.editor.read(cx);
        let prefs = &self.settings.prefs;
        let (case, whole) = self
            .find
            .as_ref()
            .filter(|_| prefs.smart_use_find)
            .map(find::Panel::smart_options)
            .unwrap_or((prefs.smart_case, prefs.smart_whole));
        let active = Buffer::read(tab, cx);
        let available = !self.panes.comparing()
            && !state.is_composing()
            && !tab.reading
            && (!prefs.limit_highlighting || !prefs.restrict(active.bytes))
            && active.bytes <= MAX_BYTES
            && active.bytes > 0;
        let selected = state.selected_range();
        let selection = (available
            && prefs.smart_highlight
            && !selected.is_empty()
            && selected.len() <= MAX_TERM)
            .then_some(selected);
        let markup = if available && prefs.match_tags {
            markup_mode(&state.language_name()).map(|html| TagRequest {
                caret: state.cursor(),
                html,
                attributes: prefs.tag_attributes,
            })
        } else {
            None
        };
        Some(Key {
            color: occurrence_color(),
            active,
            split: self.smart_peer().map(|t| Buffer::read(t, cx)),
            mirror: self.panes.mirror().map(|m| m.entity_id()),
            another_view: prefs.smart_other
                && self.smart_peer().is_none_or(|t| {
                    !prefs.limit_highlighting || !prefs.restrict(t.editor.read(cx).text().len())
                }),
            selection,
            case,
            whole,
            markup,
        })
    }

    pub(super) fn refresh_smart(&mut self, cx: &mut Context<Self>) {
        let next = self.smart_key(cx);
        if self.smart.key == next {
            return;
        }
        // Dropping the foreground task cancels a stale timer or pending delivery.
        self.smart.pending = None;
        self.smart.key = next.clone();
        let Some(key) = next else { return };
        let tab = &self.tabs[self.active];
        tab.smart.clear(cx);
        if let Some(other) = self.smart_peer() {
            other.smart.clear(cx);
        }
        if let Some(mirror) = self.panes.mirror_smart() {
            mirror.clear(cx);
        }
        if key.selection.is_none() && key.markup.is_none() {
            return;
        }
        // Rope clones are snapshots. Conversion and all scanning happen off the
        // main thread and only after the user stops moving the caret briefly.
        let current = tab.editor.read(cx).text().clone();
        let split = self
            .smart_peer()
            .filter(|t| {
                key.another_view
                    && key.selection.is_some()
                    && !t.reading
                    && t.editor.read(cx).text().len() <= MAX_BYTES
            })
            .map(|t| t.editor.read(cx).text().clone());
        self.smart.pending = Some(cx.spawn(async move |view, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(60))
                .await;
            let (key, found) = cx
                .background_spawn(async move {
                    let found = scan(&key, current, split);
                    (key, found)
                })
                .await;
            let _ = view.update(cx, |pad, cx| {
                // A selection, language or document can change before GPUI gets
                // to the next render. Check the live state, not just our cache.
                if pad.smart_key(cx).as_ref() != Some(&key) {
                    return;
                }
                pad.tabs[pad.active].smart.paint(
                    &found.words,
                    key.selection.as_ref(),
                    &found.tags,
                    cx,
                );
                if key.another_view
                    && let Some(other) = pad.smart_peer()
                {
                    other.smart.paint(&found.split, None, &[], cx);
                }
                if let Some(mirror) = pad.panes.mirror_smart() {
                    let words = if key.another_view {
                        found.words.as_slice()
                    } else {
                        &[]
                    };
                    mirror.paint(words, None, &found.tags, cx);
                }
            });
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_HITS, MAX_TERM, markup_mode, occurrences, selection_query};

    #[test]
    fn word_and_case_flags_match_find_in_both_views() {
        let source = "Résumé résumé Résumé2";
        let selected = 0.."Résumé".len();
        let exact = selection_query(source, selected.clone(), true, true).unwrap();
        assert_eq!(occurrences(&exact, source), vec![selected.clone()]);
        let whole = selection_query(source, selected.clone(), false, true).unwrap();
        assert_eq!(occurrences(&whole, source), vec![0..8, 9..17]);
        let peer = "🦀 RÉSUMÉ _résumé";
        assert_eq!(
            occurrences(&whole, peer).as_slice(),
            std::slice::from_ref(&(5..13))
        );
        let partial = selection_query(source, selected, false, false).unwrap();
        assert_eq!(occurrences(&partial, peer), vec![5..13, 15..23]);
    }

    #[test]
    fn phrases_are_literal_and_whitespace_never_floods_the_editor() {
        let phrase = "a.* + b";
        let query = selection_query(phrase, 0..phrase.len(), false, true).unwrap();
        assert_eq!(
            occurrences(&query, "a.* + b abc + b A.* + B"),
            vec![0..7, 16..23]
        );
        for s in ["", "  ", "\t", "a\rb", "a\nb"] {
            assert!(selection_query(s, 0..s.len(), false, false).is_none());
        }
        assert!(selection_query("🦀", 0..1, false, false).is_none());
        let long = "x".repeat(MAX_TERM + 1);
        assert!(selection_query(&long, 0..long.len(), false, false).is_none());
        let q = selection_query("x", 0..1, false, false).unwrap();
        assert_eq!(occurrences(&q, &"x".repeat(MAX_HITS)).len(), MAX_HITS);
        assert!(occurrences(&q, &"x".repeat(MAX_HITS + 1)).is_empty());
    }

    #[test]
    fn selection_and_tag_layers_can_coexist_across_panes() {
        use super::{Buffer, Key, TagRequest, input::Rope, scan};
        let text = "<b style='bold'>b</b>";
        let peer = "🦀 b b";
        let buffer = |id: u64, bytes| Buffer {
            id: id.into(),
            revision: 1,
            bytes,
            reading: false,
        };
        let key = Key {
            color: super::occurrence_color(),
            active: buffer(1, text.len()),
            split: Some(buffer(2, peer.len())),
            mirror: None,
            another_view: true,
            selection: Some(1..2),
            case: true,
            whole: true,
            markup: Some(TagRequest {
                caret: 2,
                html: true,
                attributes: true,
            }),
        };
        let found = scan(&key, Rope::from(text), Some(Rope::from(peer)));
        assert_eq!(found.words, vec![1..2, 16..17, 19..20]);
        assert_eq!(found.split, vec![5..6, 7..8]);
        let spans = found
            .tags
            .iter()
            .map(|tag| (&text[tag.range.clone()], tag.attribute))
            .collect::<Vec<_>>();
        assert_eq!(
            spans,
            vec![
                ("<b", false),
                ("style='bold'", true),
                (">", false),
                ("</b>", false)
            ]
        );
        let mut changed = key.clone();
        changed.split.as_mut().unwrap().revision += 1;
        assert!(changed != key);
        changed = key.clone();
        changed.mirror = Some(3_u64.into());
        assert!(changed != key);
    }

    #[test]
    fn plain_text_and_non_markup_languages_never_trigger_tag_scans() {
        assert_eq!(markup_mode("html"), Some(true));
        assert_eq!(markup_mode("xml"), Some(false));
        for language in ["text", "javascript", "rust", "udl:xml"] {
            assert_eq!(markup_mode(language), None);
        }
    }
}
