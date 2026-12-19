//! Group membership is independent of tab order. Each group stores its own
//! most recent selection last. Closing a tab thus never picks a tab from the
//! other view unless the group became empty.
#[derive(Debug)]
pub(super) struct Groups<T> {
    members: [Vec<T>; 2],
    pub(super) focus: usize,
    pub(super) stacked: bool,
}

impl<T: Copy + Eq> Groups<T> {
    pub(super) fn new(
        tabs: impl IntoIterator<Item = T>,
        pair: [T; 2],
        focus: usize,
        right: impl Fn(T) -> bool,
        stacked: bool,
    ) -> Self {
        let mut this = Self {
            members: [Vec::new(), Vec::new()],
            focus,
            stacked,
        };
        for tab in tabs {
            if !pair.contains(&tab) {
                this.members[usize::from(right(tab))].push(tab);
            }
        }
        for (group, id) in this.members.iter_mut().zip(pair) {
            group.push(id);
        }
        this
    }

    pub(super) fn pair(&self) -> [T; 2] {
        self.members
            .each_ref()
            .map(|m| *m.last().expect("group is non-empty"))
    }

    pub(super) fn has(&self, id: T, side: usize) -> bool {
        self.members[side].contains(&id)
    }

    pub(super) fn show(&mut self, id: T, side: usize) {
        let tabs = &mut self.members[side];
        if tabs.last() != Some(&id) {
            tabs.retain(|t| *t != id);
            tabs.push(id);
        }
        self.focus = side;
    }

    pub(super) fn restore_peer(&mut self, id: T) {
        let other = usize::from(self.has(id, 0));
        if !self.has(id, other) {
            self.members[other].insert(0, id);
        }
    }

    pub(super) fn select(&mut self, id: T) {
        let other = 1 - self.focus;
        let side = if self.pair()[self.focus] != id
            && (self.pair()[other] == id || (!self.has(id, self.focus) && self.has(id, other)))
        {
            other
        } else {
            // New documents open in the focused group.
            self.focus
        };
        self.show(id, side);
    }

    // Return the surviving document to focus if either side was emptied.
    pub(super) fn remove(&mut self, id: T, from: Option<usize>) -> Result<(), Option<T>> {
        for (side, tabs) in self.members.iter_mut().enumerate() {
            if from.is_none_or(|s| s == side) {
                tabs.retain(|t| *t != id);
            }
        }
        if self.members.iter().any(Vec::is_empty) {
            Err(self.members.iter().find_map(|v| v.last().copied()))
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_documents_stay_with_their_group_and_close_returns_to_mru() {
        let mut g = Groups::new([1, 2, 3], [2, 3], 1, |_| false, false);
        g.select(4);
        assert_eq!(g.pair(), [2, 4]);
        g.select(1);
        assert_eq!(g.pair(), [1, 4]);
        g.select(5);
        assert_eq!(g.pair(), [5, 4]);
        assert_eq!(g.remove(5, None), Ok(()));
        assert_eq!(g.pair(), [1, 4]);
        assert_eq!(g.remove(3, None), Ok(()));
        assert_eq!(g.remove(4, None), Err(Some(1)));
    }
    #[test]
    fn cloned_document_survives_independent_navigation_and_close() {
        let mut g = Groups::new([1, 2], [1, 1], 0, |_| false, true);
        g.select(2);
        g.show(3, 1);
        assert_eq!(g.pair(), [2, 3]);
        assert!(g.has(1, 0) && g.has(1, 1));
        g.show(1, 1);
        g.show(1, 0);
        g.select(1);
        assert_eq!(g.focus, 0);
        assert_eq!(g.remove(1, Some(0)), Ok(()));
        assert_eq!(g.pair(), [2, 1]);
        assert!(g.has(1, 1) && !g.has(1, 0));
        g.select(1);
        assert_eq!(g.focus, 1);
    }
    #[test]
    fn restoring_background_clones_does_not_replace_visible_documents() {
        let mut g = Groups::new([1, 2, 3, 4], [3, 2], 1, |id| id == 4, true);
        g.restore_peer(1);
        g.restore_peer(4);
        assert_eq!(g.pair(), [3, 2]);
        assert_eq!(g.focus, 1);
        assert!(g.stacked);
        assert_eq!(g.remove(4, None), Ok(()));
        assert!(!g.has(4, 0) && !g.has(4, 1));
        assert_eq!(g.remove(2, None), Ok(()));
        assert_eq!(g.pair(), [3, 1]);
    }
    #[test]
    fn removing_an_only_document_closes_both_clone_views() {
        let mut g = Groups::new([1], [1, 1], 1, |_| false, true);
        assert_eq!(g.remove(1, None), Err(None));
    }
    #[test]
    fn movement_uses_stable_ids_and_collapses_the_last_empty_group() {
        let mut g = Groups::new([1, 2, 3], [1, 3], 0, |_| false, false);
        g.show(1, 1);
        assert_eq!(g.remove(1, Some(0)), Ok(()));
        assert_eq!(g.pair(), [2, 1]);
        g.show(2, 1);
        assert_eq!(g.remove(2, Some(0)), Err(Some(2)));
    }
}
