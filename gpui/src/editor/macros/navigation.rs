use super::*;

// Resolve all destinations before reading a document or scheduling any edits.
// A clone has two independent carets and cannot be identified by tab index alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Layout {
    pub active: usize,
    pub side: usize,
    pub pair: Option<[usize; 2]>,
    pub sides: Vec<Option<usize>>,
}

pub(super) struct Route {
    pub visits: Vec<usize>,
    pub end: Layout,
}

impl Layout {
    pub fn plan(mut self, steps: &[Step], repeat: Repeat) -> Option<Route> {
        let mut visits = vec![self.active];
        let switches = steps
            .iter()
            .filter_map(|s| match s {
                Step::Switch { switch } => Some(*switch),
                _ => None,
            })
            .collect::<Vec<_>>();
        let len = self.sides.len();
        if !switches.is_empty() {
            let Repeat::Count(n @ 1..=10000) = repeat else {
                return None;
            };
            if n * steps.len() > 50000 || self.sides.get(self.active)?.is_none() {
                return None;
            }
            for _ in 0..n {
                for &switch in &switches {
                    let i = match switch {
                        Destination::NextTab if len > 1 => (self.active + 1) % len,
                        Destination::PreviousTab if len > 1 => (self.active + len - 1) % len,
                        Destination::OtherView => self.pair?[1 - self.side],
                        Destination::Slot(slot @ 1..=9) => usize::from(slot) - 1,
                        _ => return None,
                    };
                    self.side = (*self.sides.get(i)?)?;
                    self.active = i;
                    if let Some(pair) = &mut self.pair {
                        pair[self.side] = i;
                    }
                    visits.push(i);
                }
            }
        }
        Some(Route { visits, end: self })
    }
}

impl Pad {
    pub(super) fn macro_layout(&self) -> Layout {
        Layout {
            active: self.active,
            side: self.active_side(),
            pair: self.pane_indices(),
            sides: self
                .tabs
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    (!self.panes.is_cloned(t.editor.entity_id()))
                        .then(|| usize::from(self.tab_in_view(i, 1)))
                })
                .collect(),
        }
    }

    // Only explicit switch commands transfer the recorder. Other selections,
    // close, reload and file-open paths retain the normal stop-on-change rule.
    pub(in crate::editor) fn navigate_macro_tab(
        &mut self,
        i: usize,
        switch: Destination,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let step = Step::Switch { switch };
        let recording = if self.tape.recording()
            && self
                .macro_layout()
                .plan(std::slice::from_ref(&step), Repeat::Count(1))
                .is_some_and(|route| route.end.active == i)
        {
            self.tape.source.take()
        } else {
            if self.tape.recording() {
                self.stop_recording();
            }
            None
        };
        if switch == Destination::OtherView {
            self.select_in_view(i, 1 - self.active_side(), w, cx);
        } else {
            self.select(i, w, cx);
        }
        if let Some(mut recording) = recording
            && let Some(editor) = self.macro_editor(cx)
        {
            recording.id = editor.entity_id();
            self.tape.source = Some(recording);
            self.capture_command(&editor, step, false, cx);
        }
    }

    pub(in crate::editor) fn choose_switcher_tab(
        &mut self,
        id: EntityId,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(i) = self.tabs.iter().position(|t| t.editor.entity_id() == id) else {
            return;
        };
        if i == self.active {
            return;
        }
        // Record a committed MRU choice as its visible position, never as
        // a series of tentative Ctrl-Tab previews.
        if i < 9 {
            self.navigate_macro_tab(i, Destination::Slot((i + 1) as u8), w, cx);
        } else {
            self.select(i, w, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Destination::*, Layout, Repeat, Step};

    fn layout() -> Layout {
        Layout {
            active: 0,
            side: 0,
            pair: Some([0, 2]),
            sides: vec![Some(0), Some(0), Some(1)],
        }
    }

    #[test]
    fn tab_order_wrap_and_each_views_last_document_are_resolved_in_advance() {
        let steps = [NextTab, OtherView, OtherView, Slot(1), PreviousTab, NextTab]
            .map(|switch| Step::Switch { switch });
        let route = layout().plan(&steps, Repeat::Count(2)).unwrap();
        assert_eq!(route.visits, [0, 1, 2, 1, 0, 2, 0, 1, 2, 1, 0, 2, 0]);
        assert_eq!(route.end, layout());
    }

    #[test]
    fn absent_view_slot_clone_or_unbounded_switch_has_no_route() {
        let plan = |layout: Layout, switch, count| layout.plan(&[Step::Switch { switch }], count);
        let once = Repeat::Count(1);
        for slot in [0, 4, 10] {
            assert!(plan(layout(), Slot(slot), once).is_none());
        }
        assert!(plan(layout(), NextTab, Repeat::UntilEnd).is_none());
        let mut no_view = layout();
        no_view.pair = None;
        assert!(plan(no_view, OtherView, once).is_none());
        let mut clone = layout();
        clone.sides[1] = None;
        assert!(plan(clone, NextTab, once).is_none());
    }
}
