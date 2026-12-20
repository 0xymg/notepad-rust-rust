# NotepadRR release plan

**Current build** [0.9.41 (61)][build61] · **Next independent task** V01 · **Needs a graphical Mac** H04, P01–P03, D01 · **Public test** 1.0.0-rc.1

This is the working checklist for the release. The [compatibility review](docs/parity.md) holds reference cases and historical checks. The [editor guide](docs/guide.md) describes shipped behavior. Compare against [Notepad++ 8.9.9.1](https://github.com/notepad-plus-plus/notepad-plus-plus/tree/v8.9.9.1/PowerEditor/src). Third-party editor plugins, Windows DLLs and Windows shell integration are outside this release.

## How to continue

1. Start with the first unchecked task in the current milestone. Reproduce the gap before editing. Add a failing regression test for behavior changes or record the steps and expected appearance for a visual check.
2. Keep the same task ID through implementation, review and retesting. If a dependency blocks a task, record the reason beside it and continue independent work. Leave the box open.
3. Check a box only when its acceptance cases pass. Link the implementation commit or PR and name the test or attach the manual result in the [verification log](#verification-log). Record partial results separately. Reopen the same box on regression.
4. Before advancing the version, run the [project checks](CONTRIBUTING.md), update the guide and compatibility notes, and verify the app and extension build numbers together. Keep any unresolved difference visible. A version bump, a menu entry or a green unrelated test suite cannot close a task.

Use synthetic files and disposable profiles throughout. Preserve existing macOS features, user preferences and data protections. For changed dialogs use the [panel layout checks](CONTRIBUTING.md#panel-layout) and compare the same screen in both editors.

## 0.9.37 — Search and replacement

S01–S06 cover the engine and editor behavior verified in build 57. Track the live macOS dialog, keyboard and pasteboard checks separately under V05, Q02 and Q03.

### Reproduction cases

These are observed results from the 0.9.36 Rust core. The disk cases use separate directories. Only replacement plans were computed.

| ID | Input and operation | Observed | Required |
| --- | --- | --- | --- |
| S01 | Regex on `ab`, find `(a)\|(b)`, replace with `(?1X:Y)` | `(?1X:Y)(?1X:Y)` | `XY`, two replacements |
| S02 | Extended on `A`, find `\x41` or `\u0041` | Zero matches for each | One match for each |
| S03 | Find `abc` in a file containing `abc abc abc` | One result row, three planned replacements | Three navigable hits at offsets 0, 4 and 8, including when grouped by line |
| S04 | Find `abc` in bytes `61 62 63 20 FD 0A` | Search and replacement each skip one unsupported file | With Windows-1254 selected, find one hit and preserve byte `FD` when replacing `abc` |
| S06 | Regex on `user=ymg`, find `(?<=user=)\w+`, replace with `OK` | `user=OK` | Keep this result |

- [x] **S01** Implement numbered and named [conditional replacements](https://github.com/notepad-plus-plus/npp-usermanual/blob/master/content/docs/searching.md) in [the replacement parser](src/search/syntax.rs). Test both branches, escaped punctuation, unmatched groups, nesting and invalid expressions. Report invalid or unsupported control syntax before changing any tab or file. Preserve literal mode, capture expansion and case conversion.
- [x] **S02** Replace chained substitutions in [Extended mode](src/search.rs) with one decoder for Find and Replace. Cover escaped backslashes, control characters, binary, octal, decimal, hex and Unicode. Test incomplete escapes, CRLF and literal backslash followed by n. Check results against Notepad++.
- [x] **S03** Preserve each match in [disk searches](src/search/batch.rs), [paged searches](src/search/paged.rs) and [the results panel](gpui/src/editor/find/results.rs). Add the one-entry-per-line preference. Check grouped and expanded views, F4 in both directions, zero-length matches, page boundaries, counts and truncation. Show actual replacements and skipped files before saving.
- [x] **S04** Add an explicit fallback encoding to Find in Files and Find in Projects. Exercise Windows-1254 and Windows-1252, BOM precedence, mixed folders and unmappable output. Preserve untouched bytes, BOM and line endings. Skip ambiguous files with a reason when no fallback is chosen. Keep open and protected files excluded from disk writes.
- [x] **S05** Add Select and Find Next/Previous to [Search](gpui/src/editor.rs) and Shortcut Mapper. With a selection or only a caret, update the active search, respect direction and wrap, and leave the existing Volatile commands independent.
- [x] **S06** Run S01–S05 through the applicable document, selection, open-tab, folder, project and macro paths. Compare single Replace with Replace All. Verify undo per edited tab, cancellation, stale-file refusal, read-only tabs and no writes on validation failure. Save regression cases in the repository.

## 0.9.38 — Change history, macros and shortcuts

- [x] **H01** Extend [Change History](gpui/src/editor/history.rs) with saved and unsaved gutter indicators, combined next/previous navigation and Clear Change History. Check edit, undo, redo, save during editing, clone, wrap and clear. Clearing markers must preserve text, dirty state and undo.
- [x] **H02** Inventory recordable commands against the upstream command handlers. Extend [macro playback](gpui/src/editor/macros.rs) and [storage](src/recovery/macros.rs) so navigation, selection, edits and search replay by intent on different input. Keep old recordings readable. Report unsupported steps and prevent unintended writes.
- [x] **H03** Import, validate and export Notepad++ `shortcuts.xml` for macros, key bindings and Run entries. Round-trip a real fixture, detect conflicts and unknown actions, preview differences and leave settings unchanged on cancel or malformed XML. Never execute commands during import.
- [ ] **H04** Extend [Shortcut Mapper](gpui/src/editor/shortcuts.rs) to named Run commands and dynamic tab actions. Verify rename, reset, deletion, conflicts, persistence and dispatch in another window. **Build 58** ships the actions. A second mapper resolves both kinds, but real two-window keyboard dispatch remains unverified because HIServices and LaunchServices failed in the test session. See the [Mac checks](docs/parity.md#compatibility-checks-for-0938). Continue P01 independently.

## 0.9.39 — Large files and monitoring

- [x] **L01** Extend [paged editing](gpui/src/editor/paging.rs) beyond 128 MiB using bounded working memory. Edit across page boundaries in UTF-8 and UTF-16, save, reopen and compare the rest byte for byte. Show absolute gutter numbers and preserve jumps after edits.
- [x] **L02** Extend disk replacement beyond 32 MiB and whole-file searches beyond 64 MiB. Test just below, at and above both thresholds, including a match spanning chunks. Stream where possible. Report unsupported patterns before writing, retain version checks and document remaining limits. Exercise the batch entry, file and output budgets separately.
- [x] **L03** Extend [log monitoring](src/document/monitor.rs) to UTF-16 LE/BE and selected legacy encodings. Test split characters, CRLF across reads, truncation, rotation, pause/resume and simultaneous logs. Compare memory, CPU and cancellation on a 1 GiB fixture with the 0.9.36 baseline.

## 0.9.40 — Preferences and missing commands

[Build 60][build60] implements P01–P04. The [category map and remaining manual cases](docs/parity.md#preferences-and-commands-in-0940) distinguish shipped behavior from outstanding desktop checks. Use disposable files and a disposable sync folder.

- [ ] **P01** Map each [upstream preferences category](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/WinControls/Preference/preferenceDlg.cpp) to [its macOS controls](gpui/src/editor/settings.rs). Cover Default Directory, Multi-Instance & Date, Delimiter, Performance, Cloud & Link, Search Engine and MISC. Reuse existing controls. Test a real behavior change, save, restart and reset for each setting. Document platform-specific differences individually. **Pending** Exercise each control in a live window and repeat after relaunch.
- [ ] **P02** Add Open in Default Viewer, Launch in Browser, Search on Internet and Change Search Engine. Test installed and absent browsers, URL encoding, non-ASCII paths, unsaved tabs and NotepadRR itself as the default viewer. Send selected text only on an explicit search command. **Pending** Verify the Launch Services handoff from the installed app.
- [ ] **P03** Add Random Case and editable editor context menus. Verify Unicode selection boundaries, single undo, command ordering, invalid configuration recovery and reset. Check both the editor and tab menus separately from Finder. **Pending** Click through both menus and undo one Random Case change in the editor.
- [x] **P04** Add a custom backup folder with write checks, collision handling and recovery of previous copies. Add updater proxy preferences and verify default system behavior, configured routing, failure feedback and reset.

## 0.9.41 — Languages and styles

See the [language coverage matrix](docs/language-coverage.md). D01 needs a graphical Mac for the two-theme import, preview, cancel, apply and relaunch sequence. Check the advanced language tabs and Function List clicks in V05.

- [ ] **D01** Extend [Style Configurator](gpui/src/editor/settings/styles.rs) and theme XML mapping to per-token font attributes and editor elements. Check import, preview, cancel, apply and restart in both themes. List unmapped entries.
- [x] **D02** Extend [user languages](gpui/src/editor/udl.rs) with visual nesting and fold controls, multiline phrases and style editing. Round-trip XML and compare highlighting inside strings, comments and nested blocks.
- [x] **D03** Support Notepad++ completion API XML, overloads and active-argument hints. Import custom Function List definitions, verify grouped symbols, nested declarations and navigation, and handle malformed definitions without losing built-ins.
- [x] **D04** Check all 93 reference syntax entries against the 171-mode registry. Compare representative multiline highlighting, folding and outlines across Tree-sitter, Syntect and local rules. Record mismatches by language and fix the failing fixtures.

## 0.9.42 — Remaining workflows and visual checks

- [ ] **V01** Extend [session relinking](gpui/src/editor/session/npp_xml.rs) to multiple drive roots and UNC shares. Test two roots with identical filenames, absent mounts and partial mappings. Round-trip bookmarks, folds, selections, active panes and clones with Notepad++.
- [ ] **V02** Add lossless binary clipboard handling including NUL and non-UTF-8 data. Preserve the explicit hex workflow. Verify copy, cut, paste and undo with another application. Test hidden-line boundaries and brace matching inside strings and comments.
- [ ] **V03** Extend [print and PDF output](mac/DocumentActions.m) with selectable fonts, syntax colors and custom header/footer fields. Compare preview and exported pages for selections, Unicode, pagination, margins and page totals.
- [ ] **V04** Complete result history and panel operations. Test multiple searches, refining previous results, copying, deleting, collapsing, reopening and keyboard navigation. Restore focus and selection after closing each panel.
- [ ] **V05** Audit every dialog against the corresponding reference layout, starting with Find, Replace, Find in Files, Find in Projects, Mark and Preferences. Record side-by-side screenshots at normal and 440-point widths, light and dark. Check tab order, keyboard focus, Escape and clipping. Fix each discrepancy or record the macOS reason.
- [ ] **V06** Complete Turkish dialogs, errors and status strings. Support additional localization files with English fallback. Verify one additional language fixture, missing keys, long labels, shortcuts and user-defined names.

## 0.9.43 — Release regression

- [ ] **Q01** Run the full [Rust and GPUI checks](CONTRIBUTING.md), reduced builds, benchmarks and native CLI, Finder, Quick Look and document action suites. Record commit, toolchain, test totals and skips. Repeat failed or skipped checks in an appropriate environment.
- [ ] **Q02** On a graphical Mac, test cold and warm launch, first input, typing, scrolling, search cancellation and memory with the same files and machine on 0.9.36 and the candidate. Record measurements in [PERFORMANCE.md](PERFORMANCE.md) and investigate regressions. Recheck the previously unavailable GUI probe and cross-application pasteboard.
- [ ] **Q03** Run the [macOS regression list](docs/parity.md#keep-working-on-macos) on fresh and existing profiles. Include recovery after forced quit, Finder permissions and menu contrast, onboarding after setup, Quick Look, file associations, multiple windows, comparison, CLI and large-file saves. Resolve all reproducible data-loss and crash cases before signing.

## 0.9.44 — Distribution rehearsal

- [ ] **R01** Use [the packaging script](scripts/package-dmg.sh) and [notarization script](scripts/notarize.sh) for an authorized Developer ID build. Verify the app, both extensions, bundle versions, entitlements, ticket, stapling, Gatekeeper and checksum on the downloaded image.
- [ ] **R02** Install cleanly and upgrade from the previous build with a disposable profile. Check drafts, preferences, shortcuts, associations and extension registration. Rehearse rollback without overwriting the test profile.
- [ ] **R03** Test startup and manual checks against a controlled release feed with a real DMG. Verify stable/RC filtering, missing assets, offline retry, download and manual installation. Track the separate public-feed check under RC02.

## 1.0.0-rc.1 — Public test

- [ ] **RC01** Review every open ID, list residual differences with impact and obtain a release decision for any deferral. Rebuild and notarize the exact RC artifact. Verify the RC version, numeric bundle versions, signatures and checksum again.
- [ ] **RC02** Publish the approved GitHub prerelease with the verified DMG, checksum, release notes, known limitations and feedback instructions. Repeat startup and manual update checks against GitHub. Download the published asset, compare the checksum and verify the upgrade from an earlier test candidate. Confirm stable users do not receive RC prompts.

## Verification log

The reproduction cases above establish the starting behavior. Append a row for each completed task or blocked verification.

| Task | Build and change link | Test or manual steps | Observed result and outstanding checks |
| --- | --- | --- | --- |
| S01–S04, S06 baseline | [0.9.36](https://github.com/0xymg/notepadrr/commit/7d6447ded38ab28f154810ce49de8090cb818ed4) | Rust core, synthetic inputs in [reproduction cases](#reproduction-cases) | Four gaps reproduced, lookbehind passed. No fixes verified yet. |
| S01 | [57][build57] | `conditional_replacements`, `conditional_disk_plan_validates_before_any_write` | Both branches, empty captures, named and nested conditions, single and bulk replacement passed. Invalid branches stopped the plan before writes. |
| S02 | [57][build57] | `extended_decoder_preserves_literals_and_decodes_once` | Numeric forms matched A. Unicode, CRLF, escaped backslashes and incomplete sequences passed against cases derived from [the reference decoder](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/ScintillaComponent/FindReplaceDlg.cpp#L132-L221). |
| S03 | [57][build57] | `repeated_matches_and_zero_width_offsets_survive_disk_search`, `grouped_hits_preserve_forward_reverse_and_wrap`, `folder_search_preserves_repeated_hits_and_reopens_a_cross_page_hit` | Three offsets and three planned changes, both directions, wrapping, limits, page boundaries and both row layouts passed in the search and results models. |
| S04 | [57][build57] | `fallback_preserves_legacy_mixed_folders_and_refuses_lossy_output`, `open_aliases_binary_and_linked_files_are_excluded` | Verified both code pages, UTF-8 and BOM precedence, unchanged bytes and refusal of unencodable output. Fallback is limited to non-paged files. See L02 for large-file work. |
| S05 | [57][build57] | `select_find_skips_current_word_and_respects_direction_case_and_wrap`, `volatile_search_wraps_both_directions_with_literal_case_insensitive_selection`, `nested_and_parameterized_menu_entries_have_distinct_identifiers` | Both directions, whole-word, case, wrap, Volatile behavior and distinct Shortcut Mapper actions passed. Physical keyboard dispatch remains in V05. |
| S06 | [57][build57] | `open_tab_plans_keep_independent_revisions_and_reject_invalid_edits`, `conditional_and_extended_macros_respect_selection_and_abort_bad_replacements`, `preview_cancel_and_external_change_leave_all_files_alone`, `overlapping_projects_and_multiline_results` | Open-tab eligibility, selection, macro, cancellation, project and stale-file tests passed. A separate headless check sent conditional replacement outputs to two GPUI undo managers and restored both original texts independently. Window-level interaction still needs a Mac session. |
| V05, Q02, Q03 open | [57][build57] | Graphical launch probe, Finder cross-board test | HIServices connection failed and LaunchServices returned -10827. No pasteboard server was available. Recheck the [interactive search scenarios](docs/parity.md#compatibility-checks-for-0937) and cross-board test on a graphical Mac. |
| H01 | [58][build58] | `clone_markers_follow_inverse_edits_save_wrap_and_clear`, `history_follows_lines_and_does_not_mark_concurrent_edits_saved`, separate GPUI UndoManager test | Both marker handles tracked save and edit ordering, renumbering, wraps and clearing. Undo and redo restored the expected bytes after clear. The clear handler only resets the index and status. Check gutter appearance under V05. |
| H02 | [58][build58] | `motion_and_selection_adapt_to_different_input`, `recorded_commands_use_current_text_and_never_edit_after_a_failed_find`, `legacy_steps_open_and_search_settings_and_shortcuts_survive_reload` | Selection replacement on words of different lengths, combining characters, reverse selection, CRLF, search failure and old recordings passed. [Recordable actions and exclusions](docs/parity.md#compatibility-checks-for-0938). |
| H03 | [58][build58] | `upstream_shortcuts_fixture` with the 7.9.5 source XML, `xml_round_trip_and_cancel`, `bad_or_unsafe_xml_never_yields_a_partial_plan`, `binding_import_rejects_stale_or_invalid_batches_before_writing` | The reader and writer preserved the upstream records. Applying Save (41006) was refused. Supported commands, keys and macros survived export and re-import. Cancellation discards a separate proposal. Unknown actions, malformed XML, conflicts and stale settings failed before writes. No Run command was launched. |
| H04 partial | [58][build58] | `named_runs_and_slots_follow_window_state`, `clear_and_replace_only_remove_the_selected_action_and_reset_restores_all`, `assignment_checks_complete_bindings_and_prefixes` and the H03 store test | Rename, key removal, reset, persistence, conflicts and lookup in the second mapper passed. Keyboard dispatch between real windows is still open. |
| V05, Q02, Q03 open | [58][build58] | Distribution checks and launch diagnostics | DMG verification, app and both extensions at 0.9.38 (58), CLI, Finder selection, associations, Quick Look and PDF checks passed. The graphical diagnostic could not connect to HIServices. LaunchServices returned -10827 despite a verified executable. Cross-application pasteboard was skipped without a server. |
| L01 | [59][build59] | `range_edits_above_128_mib_preserve_every_other_byte_and_rebase_jumps`, `page_lines_handle_both_byte_orders_reverse_jumps_and_revisions` | Three encodings passed byte-for-byte checks outside the edit, stale save refusal and absolute jumps after reopening. The gutter uses the same indexed line base. Verify the painted numbers under V05. |
| L02 | [59][build59] | `byte_limits_stream_across_boundaries_without_touching_other_bytes`, `streamed_utf16_preview_cancellation_and_stale_refusal`, `entry_file_output_and_patch_limits_are_independent` | Passed at both thresholds ±1 byte and at the exact sizes. Cross-page matches, late changes, open-file protection and cancellation passed. [Streaming restrictions](docs/guide.md#monitoring-and-large-files) remain explicit. |
| L03 | [59][build59] | `split_utf16_rotated_and_simultaneous_legacy_logs`, `paused_navigation_can_follow_growth_but_rejects_replaced_contents`, `navigation_freezes_a_live_tail_without_changing_original_options`, [performance](PERFORMANCE.md#1-gib-log-benchmark-2026-12-20) | Split characters, paused growth, rotation, truncation and independent Windows-1252/1254 logs passed. Compared CPU, peak RSS and cancellation on the same 1 GiB fixture. |
| V05, Q02, Q03 open | [59][build59] | Packaging and diagnostic launch | Verified local arm64 DMG, executable bytes, signatures and version 0.9.39 (59) for the app, Finder and Quick Look extensions. CLI, PDF and 394 associations passed. Graphical startup and cross-app clipboard checks need a desktop session. |
| P01 partial | [60][build60] | `preferences_follow_the_reference_order_and_reset_desktop_flags`, `desktop_restart_reset_and_portable_scope`, `nested_delimiters_words_and_safe_links` | All 24 category names and positions match. Saved preferences reopened and reset in a disposable profile. Check live keyboard focus, 440-point layout, both themes, routing and controls after relaunch. |
| P02 partial | [60][build60] | `internet_search_encodes_one_query_only`, `viewer_paths_are_literal_and_require_saved_documents`, [native viewer checks](mac/DocumentActionTests.m) | Verified query escaping, unchanged files, dirty and unsaved guards, missing applications and self-viewer refusal. A separate local test recognized Safari and round-tripped a Unicode file URL. Launch Services could not resolve the installed browser in this session. |
| P03 partial | [60][build60] | `random_case_preserves_unicode_boundaries_and_is_one_patch`, `editor_and_tab_commands_reorder_independently`, `desktop_restart_reset_and_portable_scope` | Verified Unicode ranges, single replacement, command order, reset, invalid layout fallback and preservation of unrelated settings. Verify actual undo and menu dispatch on a graphical Mac. |
| P04 | [60][build60] | `custom_folder_checks_writes_keeps_names_separate_and_recovers_old_bytes`, `desktop_restart_reset_and_portable_scope`, `auto_only_announces_upgrades_and_manual_checks_share_the_request`, [CFNetwork routing](mac/DocumentActionTests.m) | Checked backup identity, missing and redirected folders, recovery of old bytes, proxy validation, system defaults, HTTPS routing, manual failure state and reset. CFNetwork resolved the route without sending a request. Include an end-to-end proxy retry in Q03. |
| V05, Q02, Q03 open | [60][build60] | Local arm64 distribution checks | Passed 115 core, 240 editor and two grammar tests, three benchmarks, reduced and minimal builds, formatting, Clippy, native document actions, 394 associations, CLI and Quick Look. Cargo reused existing Metal shader artifacts. Verified the compressed image, extracted file bytes, Applications link, strict signatures and 0.9.40 (60) on all three bundles. The diagnostic launch aborted when HIServices disconnected. Cross-app pasteboard checks lacked a server. |
| D01 partial | [61][build61] | `widget_import_reports_unsupported_entries`, `widget_preview_stays_local_until_apply`, `overrides_follow_language_and_token_family`, `styles_round_trip_inherit_and_reject_invalid_updates` | Tested default theme XML, nine widget mappings, draft isolation, four token decorations and persisted overrides. The importer reports skipped and merged entries. Family and size remain editor-wide. Verify both themes on a graphical desktop. |
| D02 | [61][build61] | `round_trip_preserves_phrases_pairs_folds_and_styles`, `multiline_phrases_respect_nested_regions_and_clipped_views`, `folds_ignore_comments_and_split_middle_sections` | Checked quoted phrases through nested delimiters, comment exclusions, clipped views, paired and grouped markers, numeric lists and XML round trips. Multiline keyword matching spans at most 16 lines. |
| D03 | [61][build61] | `imported_api_tracks_active_argument_and_overloads`, `xml_ranges_keep_nested_symbol_offsets_after_unicode_comments`, `invalid_or_empty_import_keeps_builtin_navigation`, `upstream_function_files` | Verified active arguments, overloads, class paths, Unicode jump offsets, fallback and the reference Python and Rust parsers. Imported APIs use parentheses and commas. Complex Boost constructs may be unsupported. |
| D04 | [61][build61] | `reference_menu_maps_to_distinct_working_modes`, `multiline_comment_colors_and_real_fold_boundaries`, `multiline_comments_hide_declarations_in_three_engines` | All 93 reference menu entries resolve to distinct highlighters in the 171-mode registry. Rust, ActionScript and AutoIt passed both-theme coloring, fold and declaration checks. Syntect uses masked comment and string spans for folding and outlines. |
| V05, Q02, Q03 open | [61][build61] | Local arm64 distribution checks | Passed 116 core, 252 editor, two grammar and 225 reduced editor tests, three benchmarks, minimal build, formatting, Clippy, native document actions, 394 associations, CLI and Quick Look. Reused a local Metal library after checking the shader source and generated header byte for byte. Verified DMG, extracted bytes, Applications link, strict signatures and 0.9.41 (61) on all three bundles. Diagnostic startup aborted after HIServices disconnected. No cross-app pasteboard server was available. |

[build61]: https://github.com/0xymg/notepadrr/commit/0d1181db9f6f50aecebc9e680b3b31cbd5a7717c
[build60]: https://github.com/0xymg/notepadrr/commit/9566cfa839a29c779e74d571172ba144846dddd8
[build59]: https://github.com/0xymg/notepadrr/commit/a779269b0cbe0457d891ffce5ce1a32ec73dc315
[build58]: https://github.com/0xymg/notepadrr/commit/7a1f466305a49c784a3ac9b618693a3f8d790c55
[build57]: https://github.com/0xymg/notepadrr/commit/4b61ced2d290addf921476950bb5c0fd32262aad
