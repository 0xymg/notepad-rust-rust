# NotepadRR release plan

**Release** [1.0.0](https://github.com/0xymg/notepadrr/releases/tag/v1.0.0) · macOS 14+ on Apple Silicon and Intel · Linux · [Releases](https://github.com/0xymg/notepadrr/releases) · [Community testing](https://github.com/0xymg/notepadrr/issues)

[Early milestones](#early-milestones) · [Detailed checklist](#0937--search-and-replacement) · [Verification log](#verification-log) · [Changelog](CHANGELOG.md)

## 1.0.0 — Stable release

- [x] Fill real volumes and check that a save and a recovery snapshot fail without harm. The file, the unsaved ranges and the last two snapshots stay as they were on APFS, HFS+, ext4 and tmpfs ([#16](https://github.com/0xymg/notepadrr/issues/16)).
- [x] Install the x86_64 Linux packages from the signed repositories with `apt`, `dnf` and `zypper` and ask them for their version. On Debian the window also opened and took typed text. They ran in x86_64 containers that Rosetta translates, not on an x86_64 processor.
- [x] Sign both disk images with Developer ID, attach the Apple notarization tickets and check them with Gatekeeper.

## 1.0.0-rc.4 — Less memory for the code

- [x] Link the functions that run at launch and while a document opens side by side in the Mac application. A 100 MiB file opened as pages then peaks below 100 MiB of resident memory at the median. See the [results](docs/performance/OPTIMIZATION_RESULTS.md).
- [x] Pass the checks with Clippy of Rust 1.101 ([#25](https://github.com/0xymg/notepadrr/pull/25)).
- [x] Sign both disk images with Developer ID, attach the Apple notarization tickets and check them with Gatekeeper.

## 1.0.0-rc.3 — Linux, Intel Macs and large files

- [x] Run the editor on Linux with Wayland and X11. Package it for Debian, Ubuntu, Fedora and openSUSE and as an AppImage, for x86_64 and arm64. See [the differences from the Mac](docs/guide.md#linux).
- [x] Offer the Linux packages in [signed repositories](https://github.com/0xymg/linux-packages) for apt, dnf and zypper.
- [x] Build for Intel Macs, with a disk image and update notices of their own.
- [x] Open, edit, search, save and recover large documents with less memory and shorter pauses. See the [results](docs/performance/OPTIMIZATION_RESULTS.md) and the [regression report](docs/performance/REGRESSION_REPORT.md).
- [x] Tell a changed tag from a changed file, clear the unsaved mark when Undo reaches the saved text and let ranges of files above 128 MiB be edited.
- [x] Start with a blank text document, show tooltips at once and put the line and column on the left of a simpler status bar.
- [x] Sign both disk images with Developer ID, attach the Apple notarization tickets and check them with Gatekeeper.

## 1.0.0-rc.2 — Startup and Terminal

- [x] Overlap session loading with Metal setup, reuse native menus and defer keyboard layout lookup. See the [implementation](https://github.com/0xymg/notepadrr/commit/acdc90b) and [paired benchmarks](PERFORMANCE.md).
- [x] Open or activate the app with `nrr` and open a workspace with `nrr .` without creating a blank tab. Set up the [Terminal command](docs/guide.md#terminal-command) on first launch from Applications without overwriting an existing command.
- [x] Use the transparent crab on the welcome screens and publish [light and dark screenshots](README.md) as PNGs.
- [x] Sign the Apple Silicon DMG and both extensions with Developer ID, attach the Apple notarization ticket and verify the bundle layout and check the image and app with Gatekeeper.

## Open after 1.0.0

1.0.0 went out with the unchecked items below still open. They need hands, hardware or other programs that the release run did not have. No lost edit, corrupted save or crash is on record.

- [ ] **Data integrity** — Recheck interrupted recovery, large-file writes and rollback with limited free space ([#16](https://github.com/0xymg/notepadrr/issues/16)). The tests of the core pass on full APFS, HFS+, ext4 and tmpfs volumes. Driving the same failure through the window stays open.
- [ ] **Installation** — Test a clean install and an upgrade in a separate macOS login. Check Finder, Quick Look, file associations and first-launch CLI setup with an existing command ([#19](https://github.com/0xymg/notepadrr/issues/19)). So far the scripts ran against the notarized app on the development Mac. The core of 1.0.0 read the profiles that the core of the three earlier candidates wrote, but nobody upgraded an installed candidate that held unsaved text.
- [ ] **Performance** — Repeat the [interactive checks](docs/parity.md#terminal-and-startup-checks-for-rc2) with a physical keyboard, input source changes and IME composition. The diagnostic median is 198 ms to the first callback and 272 ms through the first verified edit. The 100 ms first-callback target remains open, since a window made with AppKit alone takes about 130 ms ([#20](https://github.com/0xymg/notepadrr/issues/20)).
- [ ] **New platforms** — Collect results from Intel Macs, whose build has only run under Rosetta ([#23](https://github.com/0xymg/notepadrr/issues/23)), and from Linux desktops with a graphics driver, KDE and input methods ([#24](https://github.com/0xymg/notepadrr/issues/24)). The Linux builds have only run in virtual machines and containers, the x86_64 ones under Rosetta.
- [ ] **Compatibility** — Record the remaining cross-application and UI results in the [community checks](#community-checks-for-the-stable-release) below.
- [ ] **Distribution** — After publication, download the files of the release and compare their checksums, and check the update channels: Homebrew, the package repositories and the update notice of an installed candidate. Signing, notarization and Gatekeeper are in the list for 1.0.0 above.

Third-party plugins and cloud synchronization are outside this milestone. Submit synthetic reproductions using the [bug report template](https://github.com/0xymg/notepadrr/issues/new?template=report.md).

This is the working checklist for the release. The [compatibility review](docs/parity.md) holds reference cases and historical checks. The [editor guide](docs/guide.md) describes shipped behavior. Compare against [Notepad++ 8.9.9.1](https://github.com/notepad-plus-plus/notepad-plus-plus/tree/v8.9.9.1/PowerEditor/src). Third-party editor plugins, Windows DLLs and Windows shell integration are outside this release.

## Community checks for the stable release

Use the linked issues to report progress. The checklists below preserve the original acceptance criteria.

| Original checks | GitHub issue |
| --- | --- |
| V01 | [#11 · Check split sessions and cloned tabs against Windows Notepad++](https://github.com/0xymg/notepadrr/issues/11) |
| V02 | [#12 · Verify binary clipboard round trips with a second macOS app](https://github.com/0xymg/notepadrr/issues/12) |
| V03, A07 | [#13 · Compare Print Preview with exported PDF for Unicode selections](https://github.com/0xymg/notepadrr/issues/13) |
| V04, A01–A03 | [#14 · Exercise Search Results with unsaved edits and interrupted searches](https://github.com/0xymg/notepadrr/issues/14) |
| A04 | [#15 · Check macro cancellation and per-tab Undo across multiple windows](https://github.com/0xymg/notepadrr/issues/15) |
| A05 | [#16 · Test large-file edits and recovery on a constrained scratch volume](https://github.com/0xymg/notepadrr/issues/16) |
| V05, V06 | [#17 · Review Turkish dialogs, keyboard navigation and narrow-window layout](https://github.com/0xymg/notepadrr/issues/17) |
| P01, P02, D01, A07 | [#18 · Verify preferences, external viewers and theme imports after relaunch](https://github.com/0xymg/notepadrr/issues/18) |
| Q03, R02, R03 | [#19 · Verify Finder, Quick Look and file associations after a clean install or upgrade](https://github.com/0xymg/notepadrr/issues/19) |
| Q02 | [#20 · Measure launch, first input and scrolling on Apple Silicon](https://github.com/0xymg/notepadrr/issues/20) |

## How to continue

1. Start with the first unchecked task in the current milestone. Reproduce the gap before editing. Add a failing regression test for behavior changes or record the steps and expected appearance for a visual check.
2. Keep the same task ID through implementation, review and retesting. If a dependency blocks a task, record the reason beside it and continue independent work. Leave the box open.
3. Check a box only when its acceptance cases pass. Link the implementation commit or PR and name the test or attach the manual result in the [verification log](#verification-log). Record partial results separately. Reopen the same box on regression.
4. Before advancing the version, run the [project checks](CONTRIBUTING.md), update the guide and compatibility notes, and verify the app and extension build numbers together. Keep any unresolved difference visible. A version bump, a menu entry or a green unrelated test suite cannot close a task.

Use synthetic files and disposable profiles throughout. Preserve existing macOS features, user preferences and data protections. For changed dialogs use the [panel layout checks](CONTRIBUTING.md#panel-layout) and compare the same screen in both editors.

## Early milestones

These milestones trace development from the first local prototype to the last build before the detailed checklist. Version links point to source commits. See [GitHub Releases](https://github.com/0xymg/notepadrr/releases) for downloadable packages.

### From AppKit to GPUI

The first builds predate the public repository. The entries below come from local engineering notes and benchmark results.

| Version | What changed |
| --- | --- |
| 0.1.0 | The [AppKit and TextKit prototype](PERFORMANCE.md#appkit-results) used a Rust core for editing, encoding conversion, search and recovery. Large files opened in a paged viewer. |
| 0.2.0 | No separate build is documented for this version. The GPUI and Metal preview between 0.1.0 and 0.3.0 passed desktop checks for typing, Rust code folding and saving Unicode text. |
| 0.3.0 | Session checkpoints protected unsaved tabs across crashes. Large files opened in bounded pages with checks for file changes. |
| 0.4.0 | Advanced Find searched open tabs and folders. Bookmarks survived a restart, and column editing supported numbered rows. |
| 0.5.0 | Two panes supported side-by-side editing, split and unified comparisons of unsaved text, and text macro recording and playback. |
| 0.6.0 | Search crossed page boundaries in large UTF-8 files. Named macros persisted across launches. [Parallel Metal setup](PERFORMANCE.md#gpui-060-desktop-comparison-2026-12-18) became the default. |
| 0.7.0 | Line and format commands, Go to Line, tab reordering, recent files, guarded reloads and explicit save encodings arrived. |
| 0.8.0 | Tree-sitter coverage grew to 21 languages with automatic detection, a searchable picker and per-tab overrides. |
| 0.9.0 | Both panes shared appearance, font and indentation preferences. The status bar gained shortcuts to navigation and settings. |
| 0.9.1 | The Notepad++ layout brought together window controls, menus, a grouped toolbar and document tabs. The Windows dialog gained sorting and multi-selection. |
| 0.9.2 | Highlighting expanded to 60 modes. Language menus, file detection and session restore shared a registry. |
| 0.9.3 | Highlighting reached 131 modes across Tree-sitter, Syntect and local rules, with 302 recognized file suffixes. |

### Public source and macOS integration

| Version | What changed |
| --- | --- |
| [0.9.4](https://github.com/0xymg/notepadrr/commit/454ef2a6386e96520df40dc05463b7d6415b9017) | The first public MIT source included word completion, Function List and partial import of Notepad++ user-defined language XML. |
| [0.9.5](https://github.com/0xymg/notepadrr/commit/3d17b45c703f3f65731b63c95cc32028da1bff7f) | Find, Replace and Mark shared a tabbed dialog. Bookmark commands could extract matching lines from a log. |
| [0.9.6](https://github.com/0xymg/notepadrr/commit/86b7e9213d88a678e064ab9ee9ef63fdc5544dbf) | Project panels supported multi-file search and confirmed replacements across projects or open tabs. |
| [0.9.7](https://github.com/0xymg/notepadrr/commit/450e52514a030c8e65c1b3e0c25d5d5620137195) | Project trees could open and save Notepad++ workspace XML with virtual folders. |
| [0.9.8](https://github.com/0xymg/notepadrr/commit/d80f06c0cd656a6f5be75090b8be15c305eca5d8) | Folder as Workspace, Document Map and project drag and drop made large projects easier to navigate. |
| [0.9.9](https://github.com/0xymg/notepadrr/commit/775b83985710fc55048d72d5d0e33d118c115142) | Document List, grouped search results and expanded preferences arrived. Later builds added [Finder actions](https://github.com/0xymg/notepadrr/commit/011025b34b93e9f7c35f7c9f8fc25c50a36cc506), [the NotepadRR name](https://github.com/0xymg/notepadrr/commit/1127b444f11b4376d7c44dd81f53045f54001d22) and [the welcome screen after the last tab closes](https://github.com/0xymg/notepadrr/commit/28f4bbe41ba139f76c0adc9abf0c6bc4d9a9c924). |
| [0.9.10](https://github.com/0xymg/notepadrr/commit/42164bf8a486a22dd95ce5e33b7f333186b2b442) | Finder’s Open with NotepadRR action could open selected files in the editor. |
| [0.9.11](https://github.com/0xymg/notepadrr/commit/2fda282e817559fc78a1d74992bc8937628ee15a) | Background update checks ran at launch. Completed Finder setup stayed out of the way. |
| [0.9.12](https://github.com/0xymg/notepadrr/commit/fa8e8f3e8b256912469e74a3dc09ee966cb567c3) | Quick Look previewed text in Finder with the Space key. |
| [0.9.13](https://github.com/0xymg/notepadrr/commit/077a879966ea16ed0ffcffa40546178d232b713c) | File Association preferences let users choose defaults by extension. The app requested the plain-text default once. |

### Files, windows and sessions

| Version | What changed |
| --- | --- |
| [0.9.14](https://github.com/0xymg/notepadrr/commit/d06e1bfe29d74b42a16e21e458f22e82ca9b182f) | Save All, Save a Copy, Rename, printing and PDF export joined the File menu. |
| [0.9.15](https://github.com/0xymg/notepadrr/commit/985aa183b13244e1d9ad409af74ba43f7bbd7271) | Users could move tabs between windows or edit one document in two panes with Clone View. |
| [0.9.16](https://github.com/0xymg/notepadrr/commit/079d44831a566aac7d84a798dcbb74acacfde124) | Log monitoring followed new text. Large-file navigation supported page numbers and byte offsets. |
| [0.9.17](https://github.com/0xymg/notepadrr/commit/8e4e6a1afc38e74240478e60c48caf7d7c2d9d8d) | Regex replacement, repeatable macros and encoding conversion expanded, with 22 output encodings. |
| [0.9.18](https://github.com/0xymg/notepadrr/commit/6b63881aff7c9c7cec4025b363a6d9c1905cfe37) | Saved sessions restored pane layouts. Pinned tabs and the first version of the `nrr` Terminal command arrived. |
| [0.9.19](https://github.com/0xymg/notepadrr/commit/6adfd7273db066f789b2f578870bf84cc507036d) | Folder and project search covered larger files. Tab cleanup preserved pinned documents, and sorting gained more options. |
| [0.9.20](https://github.com/0xymg/notepadrr/commit/081d78e5e1fb912613eb3433e98c3be8c0951b8c) | Incremental search, color marks, macro shortcuts, column editing, read-only tabs and backup copies expanded everyday editing. |
| [0.9.21](https://github.com/0xymg/notepadrr/commit/dd82f0b7936530d9898f15ad4cf89c9c8fecaccd) | Notepad++ session import supported Windows path relinking. Turkish menus, path completion and synchronized scrolling arrived. |
| [0.9.22](https://github.com/0xymg/notepadrr/commit/2e90d84171e74c17939846082859cac3c4f712ff) | Tools could calculate checksums for selections and files. Run could save external commands. |
| [0.9.23](https://github.com/0xymg/notepadrr/commit/5be71b9cdd176947a6937faf8e96edb62e2350cd) | The compatibility review tracked remaining gaps. Update checks distinguished stable releases from release candidates. |

### Notepad++ compatibility and performance

| Version | What changed |
| --- | --- |
| [0.9.24](https://github.com/0xymg/notepadrr/commit/317faddc319d1729b6f4d6efd5fdc88f67b884d3) | More highlighting modes and encodings arrived, along with pasting into bookmarked lines. |
| [0.9.25](https://github.com/0xymg/notepadrr/commit/f2bca8a8c954bcc0eb43b88c820ac5555d3a3568) | Clipboard commands copied document paths and names. Editing commands gained timestamps and selection-based search. |
| [0.9.26](https://github.com/0xymg/notepadrr/commit/631590ae5f31c65bdc4d35a112f6dfbaff40b208) | Anchored and rectangular selection, redaction, document summaries, Always on Top and Post-It mode arrived. |
| [0.9.27](https://github.com/0xymg/notepadrr/commit/94dd5de557d07ab5b56536ed9eaa6986a1e962f8) | Tabs gained text direction controls. The editor preserved classic Mac line endings and supported direct printing. |
| [0.9.28](https://github.com/0xymg/notepadrr/commit/ca83514d869f04d45aec2c2ffff2c942d7b072c8) | Paged navigation handled mixed line endings. Hidden lines survived highlighting changes, and Paste Special supported more source encodings. |
| [0.9.29](https://github.com/0xymg/notepadrr/commit/64b796fdbf134d61e466807d5a1703ae09d2fae0) | Style Configurator, Shortcut Mapper, search within results and matching-tag highlights expanded customization and navigation. |
| 0.9.30, 0.9.31 and [0.9.32](https://github.com/0xymg/notepadrr/commit/e3d9c893290ca7c35553578ce4b4238cb8b07402) | One build combined these milestones. It added persistent tab groups, linked clones, Find history, automatic closing tags and opt-in editing of files up to 128 MiB. |
| [0.9.33](https://github.com/0xymg/notepadrr/commit/42db70d37f74a2167ec280c5eb1d92d8411c2c1d) | Preferences gained per-language indentation, new-document defaults, tab layouts and caret controls. |
| [0.9.34](https://github.com/0xymg/notepadrr/commit/8559eb6ab857bf7739e0ba15e90c507345601455) | Saved macros gained more actions. Language definitions gained number rules, and session relinking improved. |
| [0.9.35](https://github.com/0xymg/notepadrr/commit/e306c5f957dcc39c803e4f5a7d8f96549e553b49) | Print and PDF settings shared a page layout. Backups could keep the last copy or a dated history. |
| [0.9.36](https://github.com/0xymg/notepadrr/commit/7d6447ded38ab28f154810ce49de8090cb818ed4) | [Indexed cursor positions](PERFORMANCE.md#gpui-0936-cursor-position-benchmark-2026-12-20) and faster change-history navigation improved long-line editing. Narrow windows gained more compact controls. |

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
- [x] **H04** Extend [Shortcut Mapper](gpui/src/editor/shortcuts.rs) to named Run commands and dynamic tab actions. Verify rename, reset, deletion, conflicts, persistence and dispatch in another window. See the [two-window checks](docs/parity.md#shortcut-and-menu-checks-in-0953).

## 0.9.39 — Large files and monitoring

- [x] **L01** Extend [paged editing](gpui/src/editor/paging.rs) beyond 128 MiB using bounded working memory. Edit across page boundaries in UTF-8 and UTF-16, save, reopen and compare the rest byte for byte. Show absolute gutter numbers and preserve jumps after edits.
- [x] **L02** Extend disk replacement beyond 32 MiB and whole-file searches beyond 64 MiB. Test just below, at and above both thresholds, including a match spanning chunks. Stream where possible. Report unsupported patterns before writing, retain version checks and document remaining limits. Exercise the batch entry, file and output budgets separately.
- [x] **L03** Extend [log monitoring](src/document/monitor.rs) to UTF-16 LE/BE and selected legacy encodings. Test split characters, CRLF across reads, truncation, rotation, pause/resume and simultaneous logs. Compare memory, CPU and cancellation on a 1 GiB fixture with the 0.9.36 baseline.

## 0.9.40 — Preferences and missing commands

[Build 60][build60] implements P01–P04. The [category map and remaining manual cases](docs/parity.md#preferences-and-commands-in-0940) distinguish shipped behavior from outstanding desktop checks. Use disposable files and a dedicated test profile. Cloud synchronization is outside the RC scope.

- [ ] **P01** Map each [upstream preferences category](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/WinControls/Preference/preferenceDlg.cpp) to [its macOS controls](gpui/src/editor/settings.rs). Cover Default Directory, Multi-Instance & Date, Delimiter, Performance, clickable links, Search Engine and MISC. Reuse existing controls. Test a real behavior change, save, restart and reset for each setting. Document platform-specific differences individually. **Pending** Exercise each control in a live window and repeat after relaunch.
- [ ] **P02** Add Open in Default Viewer, Launch in Browser, Search on Internet and Change Search Engine. Test installed and absent browsers, URL encoding, non-ASCII paths, unsaved tabs and NotepadRR itself as the default viewer. Send selected text only on an explicit search command. **Pending** Verify the Launch Services handoff from the installed app.
- [x] **P03** Add Random Case and editable editor context menus. Verify Unicode selection boundaries, single undo, command ordering, invalid configuration recovery and reset. Check both the editor and tab menus separately from Finder.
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

## 0.9.43 — Search and macro gaps

- [ ] **A01** Copy complete result lines, including leading and trailing spaces, instead of previews. Check unsaved documents, disk, UTF-16, page boundaries, repeated hits, stale results and a bounded clipboard. A failure must leave the clipboard unchanged.
- [ ] **A02** Copy and open paths in the current result scope, clear history, optionally purge before each search and wrap long results. Test with identical filenames, unsaved tabs, keyboard navigation and grouped hits. Verify both themes at minimum width.
- [ ] **A03** Add a disk versus open-buffer preference to folder and project searches. Match only files admitted by the original traversal and filters. Check stale revisions, result limits and cancellation. Keep disk replacement protections for all windows.
- [ ] **A04** Expand macro recording in stages. Start with clipboard actions and bookmark navigation, then add view and tab commands. Test changed clipboard contents at playback, read-only tabs, undo grouping, selection changes, cancellation and compatible XML round trips. Do not silently substitute recorded text for dynamic commands.

## 0.9.44 — Large documents and remaining settings

- [ ] **A05** Extend editing beyond the current 128 MiB whole-document limit. Use a disk-backed edit model with bounded memory. Check 129 MiB and 1 GiB fixtures, cross-page selection, undo, external revisions, low space, recovery and atomic saves.
- [x] **A06** Expand streamed regex handling. Compare match offsets and substitutions with bounded in-memory fixtures, including long lines, anchors, UTF-16 and page seams. Keep cancellation, explicit unsupported-pattern errors and replacement limits.
- [ ] **A07** Review remaining Preferences, print and completion controls after A05 and A06. Cover virtual space, per-feature large-file switches, backup intervals, first-line titles, print colors and form feeds.

## 0.9.45 — Dialog and localization review

Complete the outstanding interactive P01–P02, D01 and V01–V06 cases above. Compare reference dialogs at normal and minimum widths. Record platform-specific differences and fix clipping, focus and translation gaps.

## 0.9.46 — Release regression

- [x] **Q01** Run the full [Rust and GPUI checks](CONTRIBUTING.md), reduced builds, benchmarks and native CLI, Finder, Quick Look and document action suites. Record commit, toolchain, test totals and skips. Repeat failed or skipped checks in an appropriate environment.
- [ ] **Q02** On a graphical Mac, test cold and warm launch, first input, typing, scrolling, search cancellation and memory with the same files and machine on 0.9.36 and the candidate. Record measurements in [PERFORMANCE.md](PERFORMANCE.md) and investigate regressions. Recheck the previously unavailable GUI probe and cross-application pasteboard.
- [ ] **Q03** Run the [macOS regression list](docs/parity.md#keep-working-on-macos) on fresh and existing profiles. Include recovery after forced quit, Finder permissions and menu contrast, onboarding after setup, Quick Look, file associations, multiple windows, comparison, CLI and large-file saves. Resolve all reproducible data-loss and crash cases before signing.

## 0.9.47 — Distribution rehearsal

- [x] **R01** Use [the packaging script](scripts/package-dmg.sh) and [notarization script](scripts/notarize.sh) for an authorized Developer ID build. Verify the app, both extensions, bundle versions, entitlements, ticket, stapling, Gatekeeper and checksum on the downloaded image.
- [ ] **R02** Install cleanly and upgrade from the previous build with a disposable profile. Check drafts, preferences, shortcuts, associations and extension registration. Rehearse rollback without overwriting the test profile.
- [ ] **R03** Test startup and manual checks against a controlled release feed with a real DMG. Verify stable/RC filtering, missing assets, offline retry, download and manual installation. Track the separate public-feed check under RC02.

## 0.9.48 — Window fixes

On the Mac, moving an unsaved tab to a new window preserved the text in single and split views. A saved macro ran once in the new window and Undo restored the original. Both drafts reopened in separate windows. In Turkish, **Pencere** and **Yardım** fit at 1,000 points. At 440 points, **… → Pencere** opened the same move command. The wider window displayed the filename beside the app name.

See the [window regression checks](docs/parity.md#window-checks-in-0948). Build 69 now belongs to 0.9.48. Use a higher build number for the actual RC.

## 0.9.49 — Recovery and Turkish editor checks

Two [recovery regressions](docs/parity.md#recovery-checks-in-0949) reproduced before the fix. Invalid metadata could displace a usable checkpoint. An interrupted disable could expose old drafts on re-enable. Both regression tests now pass. The child-process termination test also covers a second window with split panes.

The diagnostic app restored two unsaved tabs in Turkish. Macro playback and Undo worked in the light theme at 1,000 points. The dark theme at 440 points showed the overflow menu, both drafts and the localized close prompt. Cancel kept both drafts. The Replace panel fit at both widths.

## 0.9.50 — Installation and upgrade rehearsal

Build 71 passed [offline upgrade and rollback](tests/upgrade.rs) from builds 68 and 70, including a return to the edited candidate profile. The Finder selection test initially missed 349 of 394 suffixes in the build environment. The extension now carries the editor registry. All 394 pass in both cases. TXT was already recognized, so this change does not explain the missing live menu.

On the existing Mac, PlugInKit preferred both extensions on the 0.9.47 installer even though the same build was installed in Applications. Ejecting the 0.9.35 and 0.9.47 installers and opening the installed copy left the menus absent. Cycling only NotepadRR’s File Provider switch restored **Open with NotepadRR** on TXT and CSV and all three **New File** options. Space displayed the Unicode sample. This [recovery procedure](docs/guide.md#finder-integration) was verified on build 68. Recheck the preferred paths and repeat the [upgrade checks](docs/parity.md#upgrade-checks-in-0950) on the installed candidate.

- [ ] **Q03 / R02** Use a disposable Mac login. Check a fresh installation, upgrade from the notarized build and rollback with a profile backup. Confirm that only the intended copy supplies Finder actions. Check **New File** and **Open with NotepadRR** with the extension enabled, exercise selection transfer and verify Quick Look and default associations after each change.
- [ ] **Q02 / Q03** Repeat the [desktop suite](scripts/test-desktop.sh) in a graphical login and complete the remaining interactive comparisons.

## 0.9.51 — Update delivery and session locking

Build 72 adds a [repeatable update check](CONTRIBUTING.md#rehearse-updates). The local HTTPS test uses the notarized build 68 image. A separate diagnostic app simulates responses for [interface checks](docs/parity.md#update-checks-in-0951). The normal bundle excludes the simulation code.

- [x] Distinguish a valid list of unrelated prereleases from a failed request. Keep automatic checks quiet in both cases.
- [x] Release the profile lock on close even when a duplicate descriptor remains open. Check that the next writer still has exclusive access.
- [ ] **R03** Complete manual installation of a verified download in a disposable login and run the live Finder and Quick Look checks under Q03 / R02. Keep public GitHub verification under RC02.

## 0.9.52 — Installation checks and file associations

- [x] Keep file association lookup available on the installer, prevent default changes there and direct Finder setup to the installed copy. Preserve the first-run request for the installed app.
- [x] Check the expected release and build before querying PlugInKit. Flag mismatched registration versions when present.
- [ ] **Q03 / R02 / R03** Run the [installed candidate checks](docs/parity.md#installation-checks-in-0952) in a disposable macOS login. Repeat the Finder actions and Space preview after installing, upgrading and rolling back. Confirm the preferred extension paths and the default handler after each change.

## 0.9.53 — Keyboard shortcuts and context menus

- [x] **H04** Preserve skipped assignments on disk during named command edits. Verify live keyboard dispatch in a second window and keep the warning visible in Shortcut Mapper.
- [x] **P03** Exercise Random Case, undo, menu order and tab pinning in isolated desktop profiles.
- [ ] **P01** The Preferences sidebar now reveals the selected category when reopened. Complete the individual control, restart and reset checks above.

## 0.9.54 — Preferences and external applications

- [x] Remember a disabled large-file threshold across restarts. Confirm reset on disk and keep save failures visible. Check the [browser and file-change cases](docs/parity.md#preferences-and-viewer-checks-in-0954).
- [ ] **P01** Finish the full control matrix in both themes and widths, including folder pickers and external file routing.
- [ ] **P02** Repeat the diagnostic Launch Services checks on the installed candidate in a disposable login. Verify an explicit search with a synthetic query in the browser.

## 0.9.55 — Style Configurator and window preferences

- [x] Drag Style Configurator by its title bar. Keep its position separate from Preferences and other windows. Show the style preview below the two lists at narrow widths.
- [x] Remember the folder of a successful copy without rebinding the tab. Avoid a blank window when every requested file is already open.
- [ ] **P01, D01** Complete the [folder, external routing and theme checks](docs/parity.md#style-and-window-checks-in-0955) in a disposable login. Repeat the import with both appearances and verify language overrides after relaunch.

## 0.9.56 — Finder selections, folder modes and themes

- [x] Group files in one Finder delivery. Defer window allocation until a new text file is created. Keep CLI receipts separate from the save dialog.
- [x] Keep the last copy destination across folder mode changes. Prefer standalone JavaScript styles per token and retain missing categories from the embedded lexer.
- [ ] **P01** Repeat the [Finder and folder checks](docs/parity.md#finder-and-preference-checks-in-0956) with the installed extension in a disposable macOS login.

## 1.0.0-rc.1 — Public test

- [x] Recheck tab and project revisions in every window before honoring **Discard and Quit**. Cancel the exit if windows change or file operations start.
- [x] Exercise the 1 GiB multi-range edit, checkpoint recovery and byte verification. Repeat the offline upgrade and rollback check with builds 68, 75 and 77.
- [x] Run the full and reduced test suites, CLI, Finder, Quick Look, PDF, installation and local HTTPS update checks. Live pasteboard transfer remains open.

- [x] **RC01** Review every open ID, list residual differences with impact and obtain a release decision for any deferral. Rebuild and notarize the exact RC artifact. Verify the RC version, numeric bundle versions, signatures and checksum again.
- [x] **RC02** Publish the approved GitHub prerelease with the verified DMG, checksum, release notes, known limitations and feedback instructions. Repeat startup and manual update checks against GitHub. Download the published asset, compare the checksum and verify the upgrade from an earlier test candidate. Confirm stable users do not receive RC prompts.

### Published 2026-12-21

[Build 79](https://github.com/0xymg/notepadrr/commit/a0a6c052363cceb0b1c04cbf956a2fd21cac6d2a) updates the Dock, welcome screen and Finder artwork. The app and both extensions use bundle version 79. Apple accepted the new DMG and its downloaded copy matched the local checksum. Users of build 78 can install the new DMG manually.

[Build 78](https://github.com/0xymg/notepadrr/commit/6f6dcff942dd26b442bb76d1dd00d3c0121fee68) passed Apple notarization. The packaging script verified the ticket and Gatekeeper before moving the release pair to its final destination. The downloaded DMG and checksum matched the original files byte for byte. The app, Finder extension and Quick Look extension matched the tested executable UUIDs, Developer ID team and build numbers.

The live GitHub release list passed the editor's automatic and manual update logic. The stable endpoint returned 404 as expected for a repository with only a prerelease. Manual installation and live extension registration in a clean login are tracked in [#19](https://github.com/0xymg/notepadrr/issues/19).

DMG SHA-256 `a75a919b63acdd2c8cdf7fa63a57587f93389d718fe4833b9a78d4af8c189338`

### Pre-RC review of 0.9.47, 2026-12-20

The [rehearsal tests][preRC68] used the notarized Apple Silicon build. The separate RC packaging exercise used a temporary copy with a local signature. The table below records the status at that earlier rehearsal.

| Open IDs | What remains to check | User impact |
| --- | --- | --- |
| H04, P01–P03, D01 | Dispatch shortcuts in a second window, reopen preferences, change themes and token styles, launch an external viewer and undo a context-menu edit. | A command could target the wrong tab, a theme change may be incomplete or a preference could fail to persist. Token family and size are editor-wide. |
| V01–V03 | Round-trip split sessions through Windows Notepad++, transfer binary content between apps and compare Print Preview with PDF output. | A restored view, binary representation or printed page may differ. Binary bytes that cannot be represented as text use a reversible data URL. |
| V04–V06, A01–A03 | Check result focus, clipboard preservation on failure, path opening, parallel edits, cancellation and dialog clipping at both widths and in both themes. Review remaining untranslated errors. | Users could lose their place in results, copy stale text or miss controls in narrow windows. |
| A04, A05, A07 | Exercise macro cancellation and per-tab undo, large-file selection across edit windows, virtual space, completion and print controls. | Clone switching in macros remains unsupported. Large-file edits use bounded windows. Verify saved bytes and drafts after real interaction. |
| Q02–Q03, R02 | Run the [interactive Mac scenarios](docs/parity.md#keep-working-on-macos) in a disposable login. Compare cold and warm launch, typing, scrolling, cancellation and memory with 0.9.36. | Bundle replacement and profile storage tests cannot confirm live extension registration, default apps, window restoration or interactive latency. |
| R01, R03, RC01–RC02 | Exercise HTTPS delivery with an actual release pair, then obtain a release decision. Sign and notarize the exact approved RC and verify the downloaded assets after publication. | The 0.9.47 ticket only covers that image. Build 78 has its own ticket as recorded above. |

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
| V01 partial | [62][build62] | `multiple_drives_unc_and_partial_relink_preserve_tab_ids`, `round_trip_split_paths_marks_folds_and_view_state`, `clone_keeps_each_viewport_and_active_side` | Mapped separate drive roots and network shares and skipped unavailable locations. A round trip through the Windows application remains open. |
| V02 partial | [62][build62] | `binary_round_trip_is_exact_even_for_nul_and_invalid_utf8`, `brace_matching_skips_literals_and_comments`, native representations | Verified all byte values, explicit hex and three highlighting engines. Binary paste uses a reversible data URL where text would lose bytes. Verify cut, paste and undo with another application. |
| V03 partial | [62][build62] | `print_selection_offsets_follow_utf16_and_joined_lines`, DocumentActionTests | Four font choices, syntax runs, custom fields, Unicode, pagination and totals passed. Visually compare preview with exported selections on a configured printer. |
| V04 partial | [62][build62] | `result_history_copies_deletes_and_restores_folded_groups`, `bounded_nested_results_keep_the_parent_navigation`, desktop smoke test | Searched for alpha and beta in one document, navigated back and forward, folded with the keyboard, deleted a listed result and typed in the unchanged document after Escape. Verify clipboard contents and selection restoration on panel reopen. |
| V05 partial | [62][build62] | `find_form_fits_minimum_and_regular_windows`, `preferences_drag_preserves_grab_point_and_stays_inside_resized_window`, desktop smoke test | Verified dark Preferences at 440 points and search tabs at normal and intermediate widths. At 1000 × 685, dragging Preferences moved its origin from (63,119) to (14,38) and clamped at (126,239). Print page selection, close and reopen retained the position. Complete the paired light and dark reference screenshots, minimum-width search and keyboard checks. |
| V06 partial | [62][build62] | `custom_pack_fallback_hotkeys_and_dynamic_names`, [German sample](docs/examples/de.tsv) | Verified fallback, long labels, hotkeys and custom names. Fixed three English placeholders seen in the Turkish interface and verified all three on desktop. Secondary messages still need translation review. |
| Q01–Q03 partial | [62][build62] | Rust 1.95.0, Xcode 26.1.1, arm64 | Passed 116 core, 259 editor, two grammar and 231 reduced editor tests, all three benchmarks, minimal build, formatting, Clippy, native CLI, document actions, Quick Look and Finder checks except cross-board (no pasteboard server). The shell probe failed to connect to HIServices. Direct desktop launches succeeded. Reused the cached Metal library after source and header equality checks. Verified local ad hoc DMG, all three bundle versions, signatures and contents. Full regression and distribution remain open. |
| A01 partial | [63][build63] | `copy_uses_whole_line_not_trimmed_search_preview`, `unsaved_copy_keeps_spaces_and_deduplicates_plain_lines`, `utf16_copy_spans_both_page_edges` | Full lines, whitespace, stale disk rejection, budget and UTF-16 page edges passed. Check the system clipboard after failures. |
| A02 partial | [63][build63] | `result_paths_keep_order_and_distinguish_equal_names`, `purge_detaches_both_history_directions`, `grouped_hits_preserve_forward_reverse_and_wrap` | Scope, unique paths, grouped navigation and history passed. Verify opening multiple files and wrapping previews in both themes at minimum width. |
| A03 partial | [63][build63] | `open_buffer_overrides_only_filtered_files_and_never_changes_disk`, `old_search_preferences_preserve_disk_results_and_history`, `settings_survive_disabling_recovery` | Disk by default. Optional current-window open text respects the original filters. Check cancellation and concurrent edits across windows. |
| A04 partial | [63][build63] | `clipboard_steps_store_commands_only`, `clipboard_steps_resolve_at_playback_and_commit_only_on_success`, `clipboard_actions_round_trip_without_text` | Clipboard commands use playback text and round-trip in JSON and XML. Verify shortcut handling, a single Undo and cancellation in the live app. Navigation is tracked in build 64. |
| Q01–Q03 partial | [63][build63] | Local Apple Silicon test bundle | Passed 119 core, 266 editor, two grammar and 238 reduced editor tests, three benchmarks, minimal build, formatting, Clippy and native document tests. Reused the cached Metal library after matching shader and header bytes. Verified CLI version, ad hoc signature and matching app, Finder and Quick Look versions. Distribution and live UI checks remain open. |
| A04 partial | [64][build64] | `navigation_menu_actions_round_trip`, `bookmark_navigation_tracks_inserted_lines_and_wraps`, `reversed_selection_uses_the_caret_in_each_document` | Reproduced the unsupported menu action 43006 in build 63. Next and previous bookmarks now follow edits. XML preserves commands 43006, 43007, 44072 and 44086–44096. |
| A04 partial | [64][build64] | `tab_order_wrap_and_each_views_last_document_are_resolved_in_advance`, `cross_tab_clipboard_uses_each_selection_and_late_failure_discards_every_patch`, `changed_selection_revision_marks_or_unavailable_target_veto_the_whole_batch` | Fixed-count navigation across independent tabs and views. Each visited document is checked before any writes. Clone switching remains unsupported. Live keyboard dispatch, Escape, read-only tabs and per-tab Undo remain open. |
| Q01–Q03 partial | [64][build64] | Local Apple Silicon test bundle | Passed 120 core, 274 editor, two grammar and 246 reduced editor tests, all three benchmarks, minimal build, formatting, Clippy, native document actions, CLI, Finder and Quick Look tests. Checked the ad hoc signature and all three bundle versions. Reused the matching Metal library. The isolated desktop probe could not connect to macOS services in this environment. |
| A05 partial | [65][build65] | `multi_range_utf16_recovery_undo_and_atomic_save`, `multi_range_one_gib_utf8`, `recovery_restores_active_and_staged_large_ranges`, `adjacent_windows_do_not_overlap_and_stale_sources_keep_drafts`, `no_space_during_streamed_save_keeps_original_and_cleans_temp` | Tests checked saved bytes across 129 MiB and 1 GiB, restored drafts, rejected stale writes and simulated low space. Check cross-page selection, Undo and recovery after forced quit on the desktop. Editing above 128 MiB uses bounded ranges. |
| A06 | [65][build65] | `adaptive_stream_matches_buffer_offsets_anchors_and_captures`, `wider_bounded_multiline_pattern_crosses_page_and_can_be_cancelled`, `adaptive_window_stops_at_budget_without_partial_matches`, `entry_file_output_and_patch_limits_are_independent` | Streamed offsets and substitutions matched the in-memory results on long lines in UTF-8 and both UTF-16 byte orders. Checked page boundaries, cancellation and limit failures. The new scan window grows to 8 MiB. Whole-file fallback is still limited to 64 MiB. |
| A07 partial | [65][build65] | `recovery_interval_and_feature_defaults_are_backward_compatible`, `checkpoint_deadline_preserves_the_idle_delay`, `untitled_labels_are_bounded_and_do_not_scan_following_lines` | Added per-feature performance controls, recovery timing and optional first-line titles. Check both Preferences widths and themes. Virtual space, additional print colors and form feeds remain open. |
| Q01–Q03 partial | [65][build65] | Local Apple Silicon test bundle, Rust 1.95.0 and Swift 6.2.1 | Passed 130 core tests plus the separate 1 GiB test, 278 editor, two grammar and 250 reduced editor tests, three benchmarks and the reduced benchmark. Minimal build, formatting, Clippy, native document actions, CLI, Finder and Quick Look passed except the cross-board test skipped without a pasteboard server. Checked the ad hoc signature and all three bundle versions. Reused the matching Metal library. Live desktop checks remain open. |
| A07 partial | [66][build66] | `cursor_travel_does_not_pad_until_insertion`, `blank_lines_replacements_and_invalid_coordinates_do_not_pad`, `print_palette_and_legacy_settings`, `DocumentActionTests.m` | Added single-caret virtual space, four print palettes and optional form feed breaks. Tests cover deferred padding, legacy preferences, rendered PDF colors, blank pages, CRLF, wrapping and totals. Check live clicks, typing, Undo, paste, cloned views, print preview and both Preferences widths in English and Turkish. [Manual steps](docs/parity.md#virtual-space-and-print-checks-in-0945) |
| Q01–Q03 partial | [66][build66] | Local Apple Silicon test bundle, Rust 1.95.0 and Swift 6.2.1 | Passed 131 core tests plus the 1 GiB fixture, 280 editor, two grammar and 252 reduced editor tests and three full benchmarks. Formatting, Clippy, minimal build, native actions, CLI, Finder and Quick Look passed except the cross-board test skipped without a pasteboard server. Checked all three bundle versions and the ad hoc signature. Reused the matching Metal library. The isolated 440-point launch failed to connect to HIServices. No live desktop results recorded. |
| V04–V05 partial | [67][build67] | `find_form_fits_minimum_and_regular_windows`, `tab_order_only_visits_visible_search_inputs`, `go_to_and_status_use_physical_bytes_after_a_bom_and_surrogates` | Search fields move above the button columns at narrow widths. Checked width arithmetic from 440 to 1,000 points and field order in both directions. Reworked focus after closing a result search. Go To now shares the paged offset calculation with the status bar. Screenshots, mouse and keyboard interaction, focus restoration and clipping still need a graphical Mac. |
| V06 partial | [67][build67] | `dialog_and_status_translations_preserve_user_values`, `numeric_prompts_keep_the_limit_in_an_imported_language`, `custom_pack_fallback_hotkeys_and_dynamic_names` | Added 180 Turkish entries, wrapped preference labels and tested German prompts, missing translations, shortcuts, numeric limits and user values. A complete visual and error-message review remains open. |
| Q01 partial | [67][build67] | Apple Silicon, Rust 1.95.0, Swift 6.2.1 | Passed 132 core tests plus the separate 1 GiB fixture, 284 editor tests, two grammar tests, 256 reduced editor tests and the three full and one reduced benchmarks. Formatting, Clippy, minimal build, native actions, CLI, Quick Look and Finder checks passed except the cross-board check skipped without a pasteboard server. Verified the ad hoc signature and all three 0.9.46 (67) bundles. Reused the Metal library with matching source and header. |
| Q02–Q03 partial | [67][build67] | [Performance measurements](PERFORMANCE.md), `killed_after_large_range_checkpoint` | Repeated the 1 GiB benchmark against 0.9.36. Forced the recovery test child to quit after checkpointing two ranges on an existing profile. Verified the previous session, drafts and saved bytes. The isolated normal and 440-point probes both exited with SIGABRT after a failed HIServices connection. Repeat on a desktop with pasteboard access, then check live startup, input, memory, fresh and existing profiles, Finder and Quick Look. |
| Q01 partial | [68][build68] | Apple Silicon, Rust 1.95.0 and Swift 6.2.1 | Passed 132 core tests plus 1 GiB and upgrade tests, 286 editor, 258 reduced editor, two grammar tests, three full and one reduced benchmarks. Clippy, formatting, minimal build, document actions, CLI, Finder and Quick Look passed except the cross-board check skipped without a pasteboard server. Reused the Metal library with matching source and header. |
| R01 partial | [68][build68] | [Bundle checks](scripts/verify-bundle.py) and [release verification](scripts/verify-release.sh) | Verified all three identifiers, versions, sandbox entitlements and ad hoc signatures. Rejected build 67 and a local image as distribution inputs. Standard image creation reported Device not configured. Created a local HFS+ image offline and checked its CRC, SHA-256, extracted bytes, permissions and Applications link. The initial isolated run could not obtain a timestamp or access the notary profile. See the completed signing run below. |
| R02 partial | [68][build68] | `offline_upgrade_and_rollback` | Rehearsed a clean CLI install, replacement of 0.9.46 by the extracted 0.9.47 bundle and rollback in an isolated home. Verified the CLI link and declared file types. Reopened Turkish preferences, a shortcut, both the changed draft and untouched snapshot with the shared recovery store. Live GUI restoration, system associations and extension registration remain open. |
| R03 partial | [68][build68] | `incomplete_update_is_silent_and_can_be_retried`, `requires_uploaded_matching_image_and_checksum` | Six updater tests passed. Checked real local DMG metadata with the release parser and notice state, copied the file via a local fixture and checked its checksum. Simulated complete release metadata separately. Real HTTPS delivery, graphical checks and manual installation of a notarized build remain open. |
| R01 partial | [68][build68] | Developer ID build on macOS, 2026-12-20 | Apple accepted the signed DMG. Stapling and ticket validation passed. Gatekeeper accepted both the final image and the mounted app as Notarized Developer ID. The mounted app and both extensions passed signature, entitlement and version checks. Verified the final SHA-256 and image checksum. Recheck a downloaded copy when available. |
| R03 partial | [68][build68] | Offline feed using the final DMG and checksum file names and sizes | The automatic and manual update paths offered 0.9.47 to 0.9.46. On 0.9.47, startup stayed quiet and the manual check reported current. The live feed and installation checks remain open. |
| Q01–Q03 partial | [Pre-RC][preRC68] | [Performance](PERFORMANCE.md), full and reduced suites, [desktop checks](scripts/test-desktop.sh) | Passed 132 core tests plus the 1 GiB fixture, 286 editor, two grammar and 258 reduced editor tests, all benchmarks, formatting, Clippy, minimal build, CLI, Finder harness, Quick Look and native document actions. Finder icon checks passed in both appearances and association checks covered 394 extensions. The isolated desktop run could not connect to HIServices or the pasteboard. |
| R01–R02 partial | [Pre-RC][preRC68] | SHA-256, disk image, [bundle checks](scripts/verify-bundle.py) and [upgrade test](tests/upgrade.rs) | Read-only mounting was unavailable in the test shell. Extracted the HFS+ contents from the verified notarized DMG and rechecked Developer ID signatures, versions, entitlements and the Applications link. Clean CLI install, upgrade and rollback passed with copies of 0.9.35 and 0.9.46. The storage harness retained drafts, settings, a shortcut and the original snapshot. No changes were made to the installed app. |
| RC01 partial | [Pre-RC][preRC68] | Temporary version and build metadata exercise | In an isolated source copy, 1.0.0-rc.1 (69) passed 286 editor and two grammar tests, CLI checks, Finder and Quick Look harnesses apart from the unavailable pasteboard. The three bundles reported marketing version 1.0.0 and full release 1.0.0-rc.1. Offline upgrade from 0.9.47 and rollback passed. No tag or public artifact was created. |
| Q01 | [68][build68] and [desktop suite][preRC68] | Rust 1.95.0, Apple Clang 17.0.0, Swift 6.2.1, arm64 | The graphical rerun passed the previously skipped Finder test. A second process received both synthetic paths over the private pasteboard and the same request produced no paths on replay. This completes the automated checks listed above for build 68. |
| Q02 partial | [Desktop suite][preRC68] | [Six diagnostic launches](PERFORMANCE.md#desktop-launch-on-0947-2026-12-20) | Focus passed on all six launches at 1,000 and 440 points. First input, typing, scrolling, cancellation, memory and a matched graphical comparison with 0.9.36 remain open. |
| Q01 rerun | 70 | Automated checks | 134 core tests plus the 1 GiB fixture, 289 editor and two grammar tests, 261 reduced editor tests, three diagnostic benchmarks, minimal build, Clippy, CLI, native document actions, 394 associations, Finder text selection and icon checks, and Quick Look passed. Verified version 0.9.49 (70) in the local app and both extensions. |
| Q02–Q03 partial | 70 | [Log benchmark](PERFORMANCE.md#log-monitoring-on-0949-2026-12-21) and graphical checks | The desktop script lacked a pasteboard server and HIServices access. Finder listed 0.9.47 as the TXT default and Space showed the Unicode fixture. The separate extension command was absent on the test TXT. Multiple builds were visible. Extension registration and the active preview provider remain unconfirmed. |
| Q01 rerun | 71 | Automated checks | 134 core tests plus the 1 GiB fixture, 289 editor and two grammar tests, 261 reduced editor tests, three benchmarks, minimal build, formatting and Clippy passed. The local DMG passed checksum and offline extraction checks. CLI, Finder selection, associations, Quick Look and document action suites passed against the extracted bundle. |
| Q02–Q03, R02 partial | 71 | [Graphical launches](PERFORMANCE.md#graphical-launches-on-0950-2026-12-21), selection transfer and rollback | The shell lacked HIServices and pasteboard access. In a separate graphical run the private pasteboard delivered two paths once and rejected replay. Both diagnostic versions read the split session and build 68 restored edits from build 71. Focus passed on seven launches. The clean first launch took 1.35 s. Live installation in a disposable login and matched performance measurements remain open. |
| R03 partial | 72 | [Controlled delivery](scripts/test-updates.py) and diagnostic window | A local HTTPS download of build 68 passed SHA-256 verification. A truncated copy failed. The downloaded app passed isolated upgrade and rollback from 0.9.46. In Turkish, a manual offline check offered retry, missing checksums suppressed the release link, and a simulated newer release appeared on retry and at startup. At 440 points the older release reported current on demand. Manual installation and public delivery remain open. |
| Q03, R02 partial | 72 | [Recovery lock](src/recovery.rs) and [upgrade](tests/upgrade.rs) | Reproduced the duplicate descriptor failure and verified exclusive access across close and reopen. The local image passed isolated upgrade and rollback from builds 68 and 71. The installed app was unchanged. |
| Q03, R02 partial | 73 | [Installation tests](scripts/test-installation.py), native tests and graphical checks | Build 73 passed isolated fresh profile, CLI, Finder, Quick Look, 394 extensions and upgrade and rollback from 68 and 72. Its diagnostic app displayed current TXT and CSV handlers and blocked changes. A private pasteboard test transferred two paths once. On installed build 68, Finder showed all three New File items and the TXT and CSV commands, hid the command on mixed TXT and PNG selection, and displayed Unicode with Space. PlugInKit was unavailable to the shell. The preview provider identity and a live installation of build 73 remain unverified. |
| H04 | 74 | [Shortcut Mapper](gpui/src/editor/shortcuts.rs), `named_edits_preserve_skipped_keys_and_warning_in_peer_windows`, build 58 tests and [desktop checks](docs/parity.md#shortcut-and-menu-checks-in-0953) | Two tab keys selected the correct documents in the second window. The renamed command opened for review there. The skipped Split View conflict remained on disk and inactive. |
| P03, P01 partial | 73–74 | [Context menu checks](docs/parity.md#shortcut-and-menu-checks-in-0953), build 60 tests and `sidebar_positions_follow_the_visible_preferences_categories` | On 73, one undo restored the Unicode selection after Random Case and the tab menu pinned the tab. On 74, reordering appeared in the editor menu. Reopening Preferences revealed the last category and manual scrolling still worked. |
| Q01, Q03 partial | 74 | Rust, GPUI, package tests and local HTTPS update rehearsal | 135 core, 292 editor and 2 grammar tests passed. The reduced editor passed 264 plus 2 grammar tests. All three editor benchmarks passed. The local image passed bundle, CLI, Finder, Quick Look, document and offline upgrade and rollback checks from 68 and 73. The shell lacked a pasteboard server for cross-board transfer. Installed checks remain open. |
| P01 partial | 75 | `disabled_limit_survives_relaunch_until_reset`, `disabled_limit_round_trips_without_enabling_restrictions` and diagnostic app | Reproduced 32 MiB reverting to 1 MiB. On relaunch, the corrected build kept 32 MiB disabled, the custom word character and Google selection. Applied a test proxy. Reset restored both settings files to defaults for the tested controls. |
| P02 partial | 75 | [Viewer checks](docs/parity.md#preferences-and-viewer-checks-in-0954), `metadata_refresh_requires_same_identity_and_exact_clean_bytes`, `clickable_links_keep_balanced_punctuation` | Safari rendered the Unicode sample. Firefox was absent. The editor refused a recursive TXT launch, a dirty file and an unsaved tab. A metadata update left the HTML tab unchanged. A real same-size TXT edit raised the warning and Reload showed the new content. |
| Q01, Q03 partial | 75 | Rust, GPUI, package checks and local HTTPS update tests | Passed 137 core, 294 editor and 2 grammar tests, 266 plus 2 in the reduced editor and three editor benchmarks. CLI, Finder, Quick Look, document actions, offline upgrade and rollback from 68 and 74 passed. Cross-board transfer was skipped without a pasteboard server. |
| P01, D01 partial | 76 | `style_drag_keeps_the_grab_point_and_clamps_to_the_window`, `last_directory_tracks_successful_copies_and_survives_restart`, `already_open_batches_do_not_leave_empty_windows` and diagnostic app | Dragged the panel to the edges and reopened it independently of Preferences. A second window opened with centered controls and the applied XML style. Verified the unknown widget report and cancelled a draft edit. Loaded the saved style at 440 points in Turkish, checked the İstanbul preview and closed the panel after dragging. |
| Q01, Q03 partial | 76 | Rust, GPUI, package checks and local HTTPS update tests | Passed 138 core, 296 editor and 2 grammar tests, 268 plus 2 in the reduced editor and three editor benchmarks. Verified local DMG contents and checksum, CLI, Finder, Quick Look, document actions, offline upgrade and rollback from 68 and 75. Finder cross-board transfer was skipped without a pasteboard server. |
| P01, D01 partial | 77 | Finder grouping, directory modes and theme XML tests | Checked request order and boundaries, previously open files, copy destinations across mode switches and JavaScript precedence after a palette serialization round trip. Live Finder delivery, the folder picker and both theme appearances still need a graphical check on this build. |
| Q01, Q03 partial | 77 | Rust, GPUI, package checks and local HTTPS update tests | Passed 139 core, 299 editor and 2 grammar tests, 271 plus 2 in the reduced editor and three editor benchmarks. Verified local DMG contents and checksum, CLI, Finder, Quick Look, document actions, offline upgrade and rollback from 68 and 76. Finder cross-board transfer was skipped without a pasteboard server. |
| A05, Q01, Q03, R02, R03 partial | 78 | Rust 1.95.0 and Xcode 27.3 on Apple Silicon | 139 core, 300 editor and 2 grammar tests passed. The separate 1 GiB test, 272 reduced editor tests plus 2 grammar tests, three benchmarks and local HTTPS checks passed. Verified 394 Finder associations, Quick Look, document actions, CLI and temporary profile upgrades from 68, 75 and 77. Cross-board transfer requires a graphical pasteboard server. |
| Q03 | 78 | `discard_confirmation_expires_when_any_window_changes` | Check the window set, document identities, tab and project revisions and pending work again after the discard prompt. The test covers stale revisions, changed windows and busy state. A live multi-window prompt check is still useful. |
| RC2, Q02 and Q03 partial | [Startup and Terminal](https://github.com/0xymg/notepadrr/commit/acdc90b) · 2026-12-22 | Rust and GPUI suites, CLI, Finder, Quick Look, print and PDF, local HTTPS feed, installation and benchmark tests | Passed 144 core and upgrade checks, 308 editor checks and two grammar tests including the separately run cases. The 1 GiB edit and rollback from RC2 to a local RC1 copy passed in isolation. Finder checked 394 extensions. Live cross-board transfer still needs a pasteboard server. |
| RC3, Q01–Q03 and R02 partial | 83 · 2026-12-25 | Rust and GPUI suites on macOS, on macOS for Intel under Rosetta and on Ubuntu, CLI, Finder, Quick Look, print and PDF, installation, upgrade and benchmark tests, [regression report](docs/performance/REGRESSION_REPORT.md) | Passed 154 core tests, including the 1 GiB edit, 322 editor and grammar tests and 287 in the reduced editor. The Intel build passed the core and editor tests and the CLI, Finder and Quick Look checks. On Ubuntu 158 core and 333 editor and grammar tests passed. Apple accepted both disk images. The upgrade from RC2 and the rollback passed in isolation with the final arm64 image. An Intel Mac, a Linux desktop with a graphics driver, KDE and input methods remain open. |
| RC3 package repositories | 83 · 2026-12-26 | `apt`, `dnf` and `zypper` with the [published repositories](https://github.com/0xymg/linux-packages#readme) in arm64 containers, made by [`linux-repository.sh`](https://github.com/0xymg/notepadrr/commit/a6c83d8) | Debian 13, Ubuntu 24.04, Fedora 43 and openSUSE Tumbleweed installed 1.0.0~rc.3-83 and ran `nrr --version`. The signatures of `InRelease`, `Release.gpg`, both `repomd.xml` files and both RPM packages match the published key. The Debian packages are the files of the release. Nothing was installed from the x86_64 repositories. |
| RC4 | 84 · 2026-12-26 | Rust and GPUI suites on macOS, on macOS for Intel under Rosetta and on Ubuntu, Clippy of Rust 1.95 and 1.101, CLI, Finder, Quick Look, installation, upgrade and benchmark tests, the layout of both applications | Passed 154 core tests, including the 1 GiB edit, 322 editor and grammar tests and 287 in the reduced editor. The Intel build passed the core and editor tests and the CLI, Finder and Quick Look checks. On Ubuntu 158 core, 333 editor and grammar tests and 298 in the reduced editor passed. Apple accepted both disk images. The functions that ran while counting lie on 285 pages of 16 KiB in the application for Apple silicon and on 1,299 pages of 4 KiB in the one for Intel. The upgrade from RC3 and the rollback passed in isolation with the final arm64 image. Two core tests that depended on the tick of Linux timestamps failed in 4 and in 15 of 30 runs on Ubuntu; after their correction 40 runs passed. The memory of the two release builds was not measured, only that of test copies, and the desktop checks that take the keyboard were not repeated. The Linux packages for x86_64 were built and inspected, not run. An Intel Mac, a Linux desktop with a graphics driver, KDE and input methods remain open. |
| RC4 package repositories and Homebrew | 84 · 2026-12-26 | `apt`, `dnf` and `zypper` with the [published repositories](https://github.com/0xymg/linux-packages#readme) in arm64 containers that had 1.0.0-rc.3 from them, the [cask](https://github.com/0xymg/homebrew-tap) in a private Homebrew | Debian 13, Ubuntu 24.04, Fedora 43 and openSUSE Tumbleweed upgraded from 1.0.0~rc.3-83 to 1.0.0~rc.4-84 and ran `nrr --version`. On openSUSE the repository had been added again with automatic refreshing. One added before 1.0.0-rc.4 stays without it until `zypper modifyrepo --refresh notepadrr`. The signatures of `InRelease`, `Release.gpg`, both `repomd.xml` files and both RPM packages match the published key, and the Debian packages are the files of the release. Homebrew fetched the cask for both kinds of Mac and both Linux processors with matching checksums and installed it on Ubuntu for arm64, where `brew audit` passed. On the Mac the audit stopped at the version of the Command Line Tools. Nothing was installed from the x86_64 repositories. |
| A05 partial, full volumes | 85 · 2026-12-26 | `save_without_room_keeps_the_file_and_both_ranges` and `a_checkpoint_without_room_keeps_the_last_two` on the volume that `NRR_SMALL_VOLUME` names, then the `files::`, `document::windows::` and `recovery::` tests with `TMPDIR` on it | Passed on small APFS and HFS+ disk images on macOS 27.3 and on ext4 and tmpfs in an arm64 Ubuntu 22.04 virtual machine. With 16 MiB left, the save of a 129 MiB file with two edited ranges failed, the file kept its bytes and its stamp, both ranges stayed pending and came back from a snapshot, and no temporary file stayed. With room the same save succeeded and every untouched byte matched. With 1 MiB left, a recovery snapshot of 8 MiB failed and the last two stayed readable. Nobody drove a save on a full volume through the window ([#16](https://github.com/0xymg/notepadrr/issues/16)). |
| 1.0.0 | 85 · 2026-12-26 | Rust and GPUI suites on macOS, on macOS for Intel under Rosetta and on Ubuntu, Clippy of Rust 1.95 and 1.101, CLI, Finder, Quick Look, installation, upgrade, update and benchmark tests, the layout of both applications, profiles written by the core of the three earlier candidates | Passed 154 core tests, including the 1 GiB edit, 322 editor and grammar tests and 287 in the reduced editor. The Intel build passed the core and editor tests and the CLI, Finder and Quick Look checks. On Ubuntu 158 core, 333 editor and grammar tests and 298 in the reduced editor passed. Apple accepted both disk images. The functions that ran while counting lie on 285 pages of 16 KiB in the application for Apple silicon and on 1,298 pages of 4 KiB in the one for Intel. The upgrade from RC4 and the rollback passed in isolation with the final arm64 image, and the update rehearsal passed for both processors. The core of 1.0.0 read the sessions, unsaved text, pending ranges and settings that the core of RC1, RC2 and RC3 wrote, with 77 comparisons each. The images and packages were built from [0e2a578](https://github.com/0xymg/notepadrr/commit/0e2a578). The commits after it up to the tag change tests, documents and a benchmark script. Not repeated: the desktop checks that take the keyboard, `test-document-actions.sh` and the memory of the release builds. An Intel Mac, a Linux desktop with a graphics driver, KDE and input methods remain open. |

[preRC68]: https://github.com/0xymg/notepadrr/commit/50ff02ada39d1b99692dc396b0ba8063b5a13dda
[build68]: https://github.com/0xymg/notepadrr/commit/adbba9a4cb6337c5b1adf2cb0be755e0d3cc38c1
[build67]: https://github.com/0xymg/notepadrr/commit/cb4a208b5f53fae9e55bd8499bca27d5fe112506
[build66]: https://github.com/0xymg/notepadrr/commit/50e54fcdbca9be299afc3938c0fae7efb0a99446
[build65]: https://github.com/0xymg/notepadrr/commit/6f04bc363e0c8fd384083a40b7d6924a38a4f31d
[build64]: https://github.com/0xymg/notepadrr/commit/aa3a045abc59f149c537a705faa3eb98004b20c4
[build63]: https://github.com/0xymg/notepadrr/commit/26642ccbbbb22f2676b9284732d2253e1918194d
[build62]: https://github.com/0xymg/notepadrr/commit/38fd80c559fbf603e5b30e6be3f829204f2e467e
[build61]: https://github.com/0xymg/notepadrr/commit/0d1181db9f6f50aecebc9e680b3b31cbd5a7717c
[build60]: https://github.com/0xymg/notepadrr/commit/9566cfa839a29c779e74d571172ba144846dddd8
[build59]: https://github.com/0xymg/notepadrr/commit/a779269b0cbe0457d891ffce5ce1a32ec73dc315
[build58]: https://github.com/0xymg/notepadrr/commit/7a1f466305a49c784a3ac9b618693a3f8d790c55
[build57]: https://github.com/0xymg/notepadrr/commit/4b61ced2d290addf921476950bb5c0fd32262aad
