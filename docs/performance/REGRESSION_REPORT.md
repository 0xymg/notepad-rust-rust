# Regression report

State at `cd3a938` on 2026-12-25. The commands are listed in
[CONTRIBUTING.md](../../CONTRIBUTING.md).

| Check | Result |
| --- | --- |
| Core tests | 153 passed. The test with a 1 GiB file, normally ignored, passed too |
| Application tests | 322 passed. Four are ignored: three benchmarks and one that needs a notarized disk image |
| Application without default features, editor only | 287 passed, 2 ignored |
| Undo history in the patched widget library | 18 passed |
| Formatting and clippy for both crates, also with `--features diagnostics` | Clean |
| Document actions, installation, benchmark scripts | Passed |

## Documents in the running application

Every row is a scenario of `scripts/benchmark-open.py`, which fails if the document in
the editor or the SHA-256 of the file on disk is not the expected one.

| Scenario | Size (MiB) | Runs | Failed |
| --- | --- | ---: | ---: |
| A tag or an attribute changes every second while the document is open | 1, 10, 100, 130 | 4 | 0 |
| Another program overwrites the open file, `--control` | 1, 10, 100 | 3 | 0 |
| Files of 16 sizes, opened, edited, undone and compared, `--quick` | 0.001 to 1024 | 48 | 0 |
| Before and after in turns, `--quick` | 1, 10, 50, 100 | 160 | 0 |
| Search, replace, paste, delete, undo, redo and save, `--operations` | 1, 10 | 4 | 0 |
| Kill the process with an unsaved key and start again, `--restore` | 1, 10, 100, 130 | 7 | 0 |
| Open, edit, undo and close twelve times, `--reopen` | 1, 50, 100 | 3 | 0 |
| What a screen reader gets, after each of 300 keys, `--accessibility` | 0.5, 0.95, 1, 1.1 | 5 | 0 |
| Colors and folds against a full parse, `--extension scss` | 1 | 2 | 0 |
| Seven languages, `--extension` | 0.02, 0.2, 1 | 44 | 0 |
| Line ends, encodings and extreme lines, `--text` | 1, 10, 100 | 21 | 0 |
| Wrapped lines in a narrow window, `--wrap` | 50, 100 | 6 | 0 |

## Where a guarantee is tested

| Guarantee | Tests |
| --- | --- |
| Encodings, byte order marks, line endings | `files.rs`, `encoding/`, `editor/endings.rs`, `pieces_are_saved_like_the_whole_text`, `--text utf-16`, `crlf`, `cr` |
| Pages, full editing and ranges | `document.rs`, `document/windows.rs`, `search/paged.rs`, `--mib 10` and `130` |
| Changes on disk | `content_changes_are_never_mistaken_for_metadata`, `attribute_changes_keep_paged_and_editable_documents_current`, `editor/workspace/watch.rs`, `--control` |
| Saved state, undo and redo | `editor/savepoint.rs`, `scripts/test-undo-state.py`, `--operations` |
| Safe saving | `no_space_during_streamed_save_keeps_original_and_cleans_temp`, `native_editor_retains_encoding_and_rejects_stale_saves`, `--operations` |
| Sessions and crash recovery | `recovery.rs`, `recovery/draft.rs`, `editor/session.rs`, `--restore` |
| Late or cancelled background results | `revisions_disk_replacements_and_removals_invalidate_pending_reads`, `streamed_utf16_preview_cancellation_and_stale_refusal`, `cancellation_limits_and_rotation` |
| Memory of closed documents | `--reopen` |
| Text for assistive tools | `--accessibility` |

## Old and new code side by side

These comparisons used programs outside the repository. The tests in the last column keep
a smaller version of them.

| Change | Compared | Difference | Test |
| --- | --- | --- | --- |
| Line records | 60,800 random states with edits, folds, wrapping and 10,431 other widths, and the widget library's own tests | None in rows or positions | |
| Search in blocks | 278 texts up to 3 MiB, 1,562 queries, 86 million matches | None | `blocks_find_the_same_as_the_whole_text` |
| Replace All | 1,748 queries on 310 random texts. 1,035 rounds of large edits, undo and redo with a second view | None in text, rows or colors | `a_large_change_is_replayed_as_one` |
| Faster Syntect rules | 66 MiB in all 199 syntaxes, 14.9 million parser operations | None | `rules_find_what_the_plain_engine_finds` |
| Syntect's endless rules | 1,860,452 lines | None where the original ends | `script_comments_do_not_stop_the_editor` |
| Colors after an edit | Random edits against a parse of the whole text | None | `edits_match_a_full_parse` |
| Descriptions for assistive tools | 240,000 random states | None | `a_shared_leaf_is_sent_until_the_platform_has_it` |

## What people can notice

- The caret stops blinking after ten seconds without input and stays visible.
- Undo clears the unsaved mark when it reaches the saved text. A document that is clean
  again can be reloaded when its file changes, which drops its redo steps.
- Undo after Replace All brings back the selection. Before, it was lost.
- Typing works in ranges of files above 128 MiB. The view set the editor to read-only
  again with every drawing, in the baseline as well.
- The status bar, the tooltips, the blank document at launch and the yellow match were
  asked for separately and are no part of the performance work.

## Build fix

rustc strips release proc macros with an objcopy that can misalign their string table.
dyld on macOS 27 refuses to load them and the build fails with "can't find crate".
`gpui/Cargo.toml` now skips stripping for build tools.
