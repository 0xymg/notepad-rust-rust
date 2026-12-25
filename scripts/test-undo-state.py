#!/usr/bin/env python3
"""Run the staged undo manager's own tests plus checks for its content names.

The manager only needs three plain types, so rustc can test the exact staged
source in seconds without building GPUI. Stage it first with scripts/gpui.sh.
"""
from pathlib import Path
import subprocess
import tempfile

root = Path(__file__).resolve().parents[1]
source = root / "target/gpui-compat/gpui-base/src/input"
manager = (source / "base/undo_manager.rs").read_text()
clock = "use web_time::Instant;"
assert manager.count(clock) == 1
manager = manager.replace(clock, "use std::time::Instant;")

STUBS = """#![allow(dead_code, unused_imports)]
pub mod input {
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct Selection { pub start: usize, pub end: usize }
    impl Selection { pub fn is_empty(&self) -> bool { self.start == self.end } }
    impl From<std::ops::Range<usize>> for Selection {
        fn from(r: std::ops::Range<usize>) -> Self { Self { start: r.start, end: r.end } }
    }
    pub mod inline_tokens { #[derive(Debug, Clone, PartialEq)] pub struct TokenDelta; }
    pub mod change;
    pub mod base {
        pub mod auto_close { #[derive(Debug, Clone, Default)] pub struct AutoClosedPairs; }
        pub mod cursor { #[derive(Debug, Clone, Copy, PartialEq)] pub struct CursorSelection; }
        pub mod undo_manager;
    }
}
"""
TESTS = """
#[cfg(test)]
mod nrr_tests {
    use super::*;

    fn insert(at: usize, text: &str) -> Change {
        Change::new(at..at, "", at..at + text.len(), text)
    }
    fn typed(m: &mut UndoManager, at: usize) {
        m.record_transaction(insert(at, "a"), EditIntent::Typing);
    }

    #[test]
    fn undo_and_redo_return_to_the_same_names() {
        let mut m = UndoManager::new();
        let opened = m.nrr_savepoint();
        typed(&mut m, 0);
        let edited = m.nrr_content_state();
        assert_ne!(opened, edited);
        m.undo();
        assert_eq!(m.nrr_content_state(), opened);
        m.redo();
        assert_eq!(m.nrr_content_state(), edited);
    }

    #[test]
    fn typing_after_a_savepoint_can_be_undone_back_to_it() {
        let mut m = UndoManager::new();
        typed(&mut m, 0);
        let saved = m.nrr_savepoint();
        typed(&mut m, 1);
        typed(&mut m, 2);
        m.undo();
        assert_eq!(m.nrr_content_state(), saved);
        assert!(m.undo().is_some());
        assert_ne!(m.nrr_content_state(), saved);
    }

    #[test]
    fn coalesced_typing_renames_the_entry() {
        let mut m = UndoManager::new();
        typed(&mut m, 0);
        let first = m.nrr_content_state();
        typed(&mut m, 1);
        assert_eq!(m.undo_count(), 1);
        assert_ne!(m.nrr_content_state(), first);
        m.undo();
        m.redo();
        assert_ne!(m.nrr_content_state(), first);
    }

    #[test]
    fn a_new_branch_never_reuses_a_discarded_name() {
        let mut m = UndoManager::new();
        typed(&mut m, 0);
        let saved = m.nrr_savepoint();
        m.undo();
        m.record_transaction(insert(0, "b"), EditIntent::Typing);
        assert_ne!(m.nrr_content_state(), saved);
        m.undo();
        assert_ne!(m.nrr_content_state(), saved);
    }

    #[test]
    fn eviction_names_the_oldest_reachable_contents() {
        let mut m = UndoManager::new();
        let opened = m.nrr_content_state();
        m.record_transaction(insert(0, "a"), EditIntent::Atomic);
        let first = m.nrr_content_state();
        for i in 1..=MAX_UNDO_TRANSACTIONS {
            m.record_transaction(insert(i, "a"), EditIntent::Atomic);
        }
        while m.undo().is_some() {}
        assert_eq!(m.nrr_content_state(), first);
        assert_ne!(first, opened);
    }

    #[test]
    fn clearing_history_keeps_the_name_of_unchanged_text() {
        let mut m = UndoManager::new();
        typed(&mut m, 0);
        let saved = m.nrr_content_state();
        m.set_enabled(false);
        m.set_enabled(true);
        assert_eq!(m.nrr_content_state(), saved);
        typed(&mut m, 1);
        assert_ne!(m.nrr_content_state(), saved);
        m.undo();
        assert_eq!(m.nrr_content_state(), saved);
    }

    #[test]
    fn a_large_change_is_replayed_as_one() {
        let mut m = UndoManager::new();
        m.record_transaction(insert(0, "a"), EditIntent::Atomic);
        m.nrr_mark_bulk();
        m.record_transaction(insert(1, "b"), EditIntent::Atomic);
        assert!(!m.undo().unwrap().nrr_bulk);
        assert!(m.undo().unwrap().nrr_bulk);
        assert!(m.redo().unwrap().nrr_bulk);
        assert!(!m.redo().unwrap().nrr_bulk);
    }

    #[test]
    fn unrecorded_and_open_edits_are_never_the_saved_contents() {
        let mut m = UndoManager::new();
        let saved = m.nrr_content_state();
        m.nrr_unrecorded_edit();
        assert_ne!(m.nrr_content_state(), saved);

        let saved = m.nrr_content_state();
        m.begin_transaction();
        assert_eq!(m.nrr_content_state(), saved);
        typed(&mut m, 0);
        assert_eq!(m.nrr_content_state(), None);
        assert_eq!(m.nrr_savepoint(), None);
        // Dropping an open edit leaves text that no entry describes.
        m.clear();
        assert!(m.nrr_content_state().is_some());
        assert_ne!(m.nrr_content_state(), saved);
    }
}
"""

with tempfile.TemporaryDirectory(prefix="nrr-undo-") as directory:
    base = Path(directory)
    (base / "input/base").mkdir(parents=True)
    (base / "main.rs").write_text(STUBS)
    (base / "input/change.rs").write_text((source / "base/change.rs").read_text())
    (base / "input/base/undo_manager.rs").write_text(manager + TESTS)
    binary = base / "tests"
    subprocess.run(["rustc", "--edition", "2024", "--test", str(base / "main.rs"), "-o", str(binary)], check=True)
    subprocess.run([str(binary), "--quiet"], check=True)
