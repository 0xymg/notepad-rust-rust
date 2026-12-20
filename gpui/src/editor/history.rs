//! Per-tab change locations. No text is copied into the navigation index.
use super::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Bound::{Excluded, Unbounded},
};

const MAX_LINES: usize = 8192;

#[derive(Default)]
pub(super) struct History {
    rows: BTreeMap<usize, u64>,
    // Build the eviction index only for tabs that reach the limit.
    oldest: Option<BTreeSet<(u64, usize)>>,
    generation: u64,
    saved: u64,
}

#[derive(Action, Clone, Copy, PartialEq, Debug)]
#[action(namespace=rspad, no_json)]
pub(super) struct Jump {
    saved: Option<bool>,
    backward: bool,
}

pub(super) fn menu() -> Menu {
    let item = |name, saved, backward| MenuItem::action(name, Jump { saved, backward });
    Menu::new("Change History").items([
        item("Next Change", None, false),
        item("Previous Change", None, true),
        item("Next Unsaved Change", Some(false), false),
        item("Previous Unsaved Change", Some(false), true),
        item("Next Saved Change", Some(true), false),
        item("Previous Saved Change", Some(true), true),
        MenuItem::separator(),
        MenuItem::action("Clear Change History", ClearChangeHistory),
    ])
}

pub(super) type Shared = std::rc::Rc<std::cell::RefCell<History>>;

// Both views query the same revision index, only for rows being painted.
pub(super) fn marker(index: &Shared) -> impl Fn(usize) -> Option<bool> + use<> {
    let index = index.clone();
    move |row| {
        let h = index.borrow();
        h.rows.get(&row).map(|&rev| rev <= h.saved)
    }
}

impl History {
    pub(super) fn clear(&mut self) {
        // An earlier save may still be in flight. Never recycle revision numbers.
        self.rows.clear();
        self.oldest = None;
    }

    pub fn edit(&mut self, start: usize, old_end: usize, new_end: usize) {
        self.generation += 1;
        if old_end == new_end && start == old_end {
            let previous = self.rows.insert(start, self.generation);
            if let Some(index) = &mut self.oldest {
                if let Some(rev) = previous {
                    index.remove(&(rev, start));
                }
                index.insert((self.generation, start));
            } else if self.rows.len() > MAX_LINES {
                self.oldest = Some(self.rows.iter().map(|(&row, &rev)| (rev, row)).collect());
            }
            if self.rows.len() > MAX_LINES {
                let (_, row) = self.oldest.as_mut().unwrap().pop_first().unwrap();
                self.rows.remove(&row);
            }
            return;
        } else {
            self.oldest = None;
            // Inline edits keep all other line numbers. Structural edits move
            // the unaffected suffix and retire rows replaced by the edit.
            let tail = self.rows.split_off(&(old_end + 1));
            drop(self.rows.split_off(&start));
            self.rows.extend(
                tail.into_iter()
                    .map(|(row, generation)| (row - old_end + new_end, generation)),
            );
            for row in start..=new_end.min(start + MAX_LINES - 1) {
                self.rows.insert(row, self.generation);
            }
        }
        if self.rows.len() > MAX_LINES {
            let mut keys: Vec<_> = self.rows.iter().map(|(&row, &rev)| (rev, row)).collect();
            let remove = keys.len() - MAX_LINES;
            keys.select_nth_unstable(remove);
            for &(_, row) in &keys[..remove] {
                self.rows.remove(&row);
            }
        }
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn saved_through(&mut self, snapshot: u64) {
        self.saved = snapshot;
    }

    fn destination(&self, here: usize, jump: Jump) -> Option<usize> {
        let matching = |(&row, &rev): (&usize, &u64)| {
            jump.saved
                .is_none_or(|saved| (rev <= self.saved) == saved)
                .then_some(row)
        };
        if jump.backward {
            self.rows
                .range(..here)
                .rev()
                .chain(self.rows.range(here..).rev())
                .find_map(matching)
        } else {
            self.rows
                .range((Excluded(here), Unbounded))
                .chain(self.rows.range(..=here))
                .find_map(matching)
        }
    }
}

impl Pad {
    pub(super) fn history_jump(&mut self, jump: Jump, w: &mut Window, cx: &mut Context<Self>) {
        use input::RopeExt;
        let t = &self.tabs[self.active];
        let state = t.editor.read(cx);
        let here = state.cursor_position().line as usize;
        let kind = match jump.saved {
            Some(true) => "saved",
            Some(false) => "unsaved",
            None => "recorded",
        };
        if let Some(row) = t.history.borrow().destination(here, jump).filter(|&row| {
            row < state.text().lines_len() && t.file.as_ref().and_then(Source::page).is_none()
        }) {
            t.editor.update(cx, |state, cx| {
                state.set_cursor_position(input::Position::new(row as u32, 0), w, cx);
                state.focus(w, cx);
            });
            self.status = format!("Line {} · {kind} change", row + 1);
        } else {
            self.status = format!("No {kind} changes in this tab");
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{History, Jump, MAX_LINES};
    #[test]
    fn history_follows_lines_and_does_not_mark_concurrent_edits_saved() {
        let mut h = History::default();
        let next = Jump {
            saved: Some(false),
            backward: false,
        };
        h.edit(6, 6, 6);
        let snapshot = h.generation();
        h.edit(2, 2, 4);
        h.saved_through(snapshot);
        assert_eq!(h.destination(2, next), Some(3));
        assert_eq!(h.destination(4, next), Some(2));
        assert_eq!(
            h.destination(
                2,
                Jump {
                    backward: true,
                    ..next
                }
            ),
            Some(4)
        );
        let saved = Jump {
            saved: Some(true),
            ..next
        };
        assert_eq!(h.destination(0, saved), Some(8));
        h.edit(2, 4, 2);
        assert_eq!(h.destination(0, saved), Some(6));
        h.edit(6, 6, 6);
        assert_eq!(h.destination(0, saved), None);
    }
    #[test]
    fn eviction_preserves_retouched_rows_and_tracks_renumbering() {
        let mut h = History::default();
        h.edit(0, 0, MAX_LINES - 1);
        h.saved_through(h.generation());
        for row in [MAX_LINES, 1, MAX_LINES + 1] {
            h.edit(row, row, row);
        }
        assert!(!h.rows.contains_key(&0));
        assert!(!h.rows.contains_key(&2));
        assert!(h.rows.contains_key(&1));
        h.edit(0, 0, 2);
        h.edit(MAX_LINES + 4, MAX_LINES + 4, MAX_LINES + 4);
        assert_eq!(h.rows.len(), MAX_LINES);
        let saved = Jump {
            saved: Some(true),
            backward: false,
        };
        assert_eq!(h.destination(usize::MAX, saved), Some(9));
        assert_eq!(
            h.destination(
                0,
                Jump {
                    backward: true,
                    ..saved
                }
            ),
            Some(MAX_LINES + 1)
        );
        assert_eq!(
            h.oldest.unwrap(),
            h.rows.iter().map(|(&row, &rev)| (rev, row)).collect()
        );
    }
    #[test]
    fn clone_markers_follow_inverse_edits_save_wrap_and_clear() {
        let index = super::Shared::default();
        let live = super::marker(&index);
        let clone = super::marker(&index);
        index.borrow_mut().edit(7, 7, 7);
        let snapshot = index.borrow().generation();
        index.borrow_mut().edit(2, 2, 4);
        index.borrow_mut().saved_through(snapshot);
        assert_eq!((live(9), clone(2)), (Some(true), Some(false)));
        let next = Jump {
            saved: None,
            backward: false,
        };
        assert_eq!(index.borrow().destination(9, next), Some(2));
        assert_eq!(
            index.borrow().destination(
                2,
                Jump {
                    backward: true,
                    ..next
                }
            ),
            Some(9)
        );
        index.borrow_mut().edit(2, 4, 2);
        assert_eq!((live(7), clone(9)), (Some(true), None));
        index.borrow_mut().edit(2, 2, 4);
        assert_eq!(clone(9), Some(true));
        let pending = index.borrow().generation();
        index.borrow_mut().clear();
        assert_eq!(
            (clone(9), live(2), index.borrow().destination(0, next)),
            (None, None, None)
        );
        index.borrow_mut().edit(5, 5, 5);
        index.borrow_mut().saved_through(pending);
        assert_eq!(live(5), Some(false));
    }
    #[test]
    fn huge_pastes_are_bounded_and_new_edits_remain_reachable() {
        let mut h = History::default();
        h.edit(0, 0, 500_000);
        h.edit(499_999, 499_999, 499_999);
        assert_eq!(h.rows.len(), MAX_LINES);
        assert!(h.rows.contains_key(&499_999));
    }
}
