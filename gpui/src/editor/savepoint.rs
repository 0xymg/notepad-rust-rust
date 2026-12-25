//! Clean-state tracking. The revision stays monotonic because queued work uses
//! it to detect stale results. Contents are named by the undo history instead,
//! so returning to the saved version never requires reading the document.

/// Contents as named by the undo history. None while an edit is still open.
pub(super) type Contents = Option<(u64, u64)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Snapshot {
    revision: u64,
    contents: Contents,
    format: u64,
}

#[derive(Default)]
pub(super) struct Savepoint {
    saved: u64,
    // Encoding and line-ending choices change the output without an undo entry.
    format: u64,
    clean: Option<Snapshot>,
}

impl Savepoint {
    pub(super) fn dirty(&self, revision: u64) -> bool {
        self.saved != revision
    }

    /// Capture this before writing. Later edits cannot change what was saved.
    pub(super) fn snapshot(&self, revision: u64, contents: Contents) -> Snapshot {
        Snapshot {
            revision,
            contents,
            format: self.format,
        }
    }

    /// Record a text change. Returns true if it restored the saved contents.
    pub(super) fn edited(&mut self, revision: &mut u64, contents: Contents) -> bool {
        *revision += 1;
        self.settle(*revision, contents)
    }

    /// Name the contents of a new, unmodified buffer.
    pub(super) fn opened(&mut self, revision: u64, contents: Contents) {
        self.saved = revision;
        self.clean = Some(self.snapshot(revision, contents));
    }

    /// The buffer holds contents that were never saved, such as a recovered draft.
    /// Undo cannot reach a saved version from here.
    pub(super) fn unsaved(&mut self, revision: &mut u64) {
        *revision += 1;
        self.clean = None;
    }

    /// Record a change that Undo cannot reverse, so only a save can clear it.
    pub(super) fn altered(&mut self, revision: &mut u64) {
        *revision += 1;
        self.format += 1;
    }

    /// The buffer was replaced with contents read from disk.
    pub(super) fn replaced(&mut self, revision: &mut u64, contents: Contents) {
        *revision += 1;
        self.opened(*revision, contents);
    }

    /// Accept a finished save. Edits made during the write stay dirty unless
    /// they were already undone.
    pub(super) fn saved(&mut self, snapshot: Snapshot, revision: u64, contents: Contents) {
        self.saved = snapshot.revision;
        self.clean = Some(snapshot);
        self.settle(revision, contents);
    }

    fn settle(&mut self, revision: u64, contents: Contents) -> bool {
        let clean = contents.is_some()
            && self
                .clean
                .is_some_and(|s| s.contents == contents && s.format == self.format);
        if clean {
            self.saved = revision;
        }
        clean
    }
}

#[cfg(test)]
mod tests {
    use super::{Contents, Snapshot};

    #[derive(Default)]
    struct Tab {
        revision: u64,
        point: super::Savepoint,
    }
    impl Tab {
        fn dirty(&self) -> bool {
            self.point.dirty(self.revision)
        }
        fn edited(&mut self, contents: Contents) -> bool {
            self.point.edited(&mut self.revision, contents)
        }
        fn altered(&mut self) {
            self.point.altered(&mut self.revision);
        }
        fn replaced(&mut self, contents: Contents) {
            self.point.replaced(&mut self.revision, contents);
        }
        fn snapshot(&self, contents: Contents) -> Snapshot {
            self.point.snapshot(self.revision, contents)
        }
        fn saved(&mut self, snapshot: Snapshot, contents: Contents) {
            self.point.saved(snapshot, self.revision, contents);
        }
    }

    const fn at(entry: u64) -> Contents {
        Some((0, entry))
    }

    #[test]
    fn undo_restores_clean_state_and_redo_leaves_it() {
        let mut s = Tab::default();
        s.replaced(at(0));
        assert!(!s.dirty());
        assert!(!s.edited(at(1)) && s.dirty());
        let queued = s.revision;
        assert!(s.edited(at(0)) && !s.dirty());
        assert!(s.revision > queued, "stale work must still be rejected");
        assert!(!s.edited(at(1)) && s.dirty());
    }

    #[test]
    fn a_branch_below_the_savepoint_never_becomes_clean() {
        let mut s = Tab::default();
        s.replaced(at(0));
        s.edited(at(1));
        s.saved(s.snapshot(at(1)), at(1));
        assert!(!s.dirty());
        assert!(!s.edited(at(0)) && s.dirty());
        // A new edit replaces the redo entry that led to the saved contents.
        for state in [2, 0, 2] {
            assert!(!s.edited(at(state)) && s.dirty());
        }
    }

    #[test]
    fn edits_during_a_save_stay_dirty_unless_undone() {
        let mut s = Tab::default();
        s.replaced(at(0));
        s.edited(at(1));
        let writing = s.snapshot(at(1));
        s.edited(at(2));
        s.saved(writing, at(2));
        assert!(s.dirty());
        assert!(s.edited(at(1)) && !s.dirty());

        let writing = s.snapshot(at(1));
        s.edited(at(3));
        s.edited(at(1));
        s.saved(writing, at(1));
        assert!(!s.dirty());
    }

    #[test]
    fn output_changes_and_detached_files_need_a_save() {
        let mut s = Tab::default();
        s.replaced(at(0));
        s.altered();
        s.edited(at(1));
        assert!(!s.edited(at(0)) && s.dirty());
        // A format change during the write is not part of what was written.
        let writing = s.snapshot(at(0));
        s.altered();
        s.saved(writing, at(0));
        assert!(s.dirty());
        s.saved(s.snapshot(at(0)), at(0));
        assert!(!s.dirty());
        s.edited(at(1));
        s.point.unsaved(&mut s.revision);
        assert!(!s.edited(at(0)) && s.dirty());
    }

    #[test]
    fn a_new_buffer_is_clean_without_advancing_its_revision() {
        let mut s = Tab::default();
        s.point.opened(s.revision, at(0));
        assert!(!s.dirty() && s.revision == 0);
        s.edited(at(1));
        assert!(s.edited(at(0)) && !s.dirty());
    }

    #[test]
    fn a_recovered_draft_stays_dirty_after_undoing_new_edits() {
        let mut s = Tab::default();
        s.point.opened(s.revision, at(0));
        s.point.unsaved(&mut s.revision);
        assert!(s.dirty());
        s.edited(at(1));
        assert!(!s.edited(at(0)) && s.dirty());
    }

    #[test]
    fn an_open_composition_is_never_treated_as_clean() {
        let mut s = Tab::default();
        s.replaced(None);
        assert!(!s.edited(None) && s.dirty());
    }
}
