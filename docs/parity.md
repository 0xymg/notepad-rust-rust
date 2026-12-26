# Notepad++ compatibility checklist

Track open work, acceptance cases and completion evidence in the [release plan](../ROADMAP.md). This document preserves the comparison and regression scenarios for each build.

Reference snapshot for NotepadRR 0.9.47, build 68, compared with [Notepad++ 8.9.9.1](https://github.com/notepad-plus-plus/notepad-plus-plus/tree/v8.9.9.1/PowerEditor/src). This is a source review of common workflows. It does not certify every command or the visual layout on macOS.

## Checks for RC3 on a new platform

On an Intel Mac, open the disk image ending in `x86_64`, start the installed app and check that typing, scrolling, printing and the Finder and Quick Look extensions work. On Linux, install a package and check opening, saving and printing through the dialogs of your desktop, the `nrr` command and typing with an input method. Say which graphics driver, desktop and session type you use.

## Terminal and startup checks for RC2

From an installed copy, check that `nrr` activates an existing window and `nrr .` opens the current folder without an extra untitled document. Repeat with a folder whose name contains spaces. On a clean account, verify [first-launch setup](guide.md#terminal-command) with and without a pre-existing `nrr` command.

For keyboard changes, switch input sources before the first keystroke and again after editing. Check shortcuts and IME composition in both windows. The [automated measurements](../PERFORMANCE.md) cover synthetic input. Track hands-on results in [#20](https://github.com/0xymg/notepadrr/issues/20).

## Second review before 1.0.0-rc.1

The [upstream menu resources](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/Notepad_plus.rc#L420-L1390) were checked again against [document actions](../gpui/src/editor.rs), their submenus, the [language registry](../gpui/src/editor/languages.rs) and the [encoding list](../src/encoding.rs). Version 0.9.29 adds controls for styling, shortcuts, result searches, invisible characters, selection highlighting and tag matching. The findings below are examples of unfinished work. A menu match does not establish behavioral or visual parity.

### Gaps a tester can reproduce

| Area | How to check | Current difference |
| --- | --- | --- |
| Clipboard | Paste binary data containing NUL bytes. | The text buffer displays a reversible Base64 data URL. Hex remains a separate command. |
| View | Edit a hidden range or its boundary. | The range expands to show affected text. Hidden ranges are local to the current view. |
| Large files | Search a paged classic Mac file for a line break. | The viewer exposes lone CR as LF for display and search. Absolute offsets refer to the original bytes. |

### Finder and preference checks in 0.9.56

1. Enable **Open external files in a new window**. Open a single selection containing two new files and an already open file from Finder. Check that the two new tabs share one window and the existing file stays in its original window. Repeat with the Finder extension. Cancel **New File** and verify the window count stays unchanged.
2. With **Remember last used directory** enabled, save a copy into another directory. Switch to the current document folder, select a fixed folder, then return to last-used mode. Check the starting directory of **Open** after each change and again after relaunch.
3. Import a theme with a standalone JavaScript keyword and an embedded JavaScript comment. Provide conflicting keyword colors and an unsupported widget. Check both colors, the import report, cancellation and persistence after Apply.

### Style and window checks in 0.9.55

1. Drag **Style Configurator** by its title bar. Verify the pointer stays at the grab point, the dialog stops at the window edges and the close button still works. Reopen it and check that moving Preferences has no effect on its position. Resize to 440 points and check that the lists and color fields remain usable.
2. In both appearances, import a test theme with a default foreground, a caret color, a lexer keyword and an unknown widget. Verify the preview and unmapped list. Close without applying, then reopen. Import again, apply and relaunch. Check that the saved styles and appearance return.
3. Select **Remember last used directory**, save a copy elsewhere and check the next Open dialog. Check the original tab path. Repeat in fixed and current document modes. Reopen the app with the same test profile.
4. Enable new-window routing. Request an already open file, a line position and an open log. Check for stray windows. Request a mix of existing and new files and confirm that only the new files need an additional window.

### Preferences and viewer checks in 0.9.54

1. Set a 32 MiB restriction and switch it off. Change an individual restriction, the search provider and the additional word characters. Quit and reopen the same test profile. Check that the threshold still reads 32 MiB and the checkbox stays clear. Re-enable it and check the boundary at 32 MiB.
2. Enter a test proxy under MISC. Scroll to **Apply** and confirm the feedback remains visible. In a disposable profile only, choose **General → Reset preferences**. Verify that the proxy clears, the threshold reads 1 MiB with restrictions off and the search provider returns to DuckDuckGo.
3. Save a small local UTF-8 page named `İzmir #1 + & 東京.html`. With automatic reload off, use **View → Launch in Browser**. Check the actual title and Unicode text in Safari. A last-used metadata change alone should leave the tab clean. Try a missing browser, a modified document, an untitled tab and a TXT file assigned to NotepadRR.
4. Change one byte of a separate saved document from outside the editor without changing its length. Confirm that the old text remains until **Reload** and the new text appears afterwards. A changed identity, symlink, dirty buffer or different bytes must never qualify for silent metadata refresh.

### Shortcut and menu checks in 0.9.53

1. In a disposable profile, bind Activate Tab 1 and 2 to ⌥⌘1 and ⌥⌘7 and a saved Run command to ⌥⌘8. With the app closed, add a conflicting ⌥⌘2 for tab 3 in `shortcuts-v1.json`. Relaunch and rename the command. Verify that only its name changes in the shortcut file. Open Shortcut Mapper in Turkish, filter for `sekmeyi etkinleştir` and check that tab 3 has no key and the conflict warning remains visible.
2. Open a second window with two distinct documents. Switch between them with the two assigned keys. Press ⌥⌘8 and verify the new command name, then cancel without running it.
3. Select **Context Menus** at the bottom of Preferences. Close and reopen Preferences with ⌘, and verify that the selected row is visible. Scroll up without selecting another category. Move Random Case below Undo and check the editor menu order.
4. Apply Random Case to a selection containing accented Latin and Japanese text. Undo once and compare with the original. Right-click a tab and pin it. Check the tab order separately from the editor menu.

### Installation checks in 0.9.52

1. In a disposable macOS login, record the default apps for TXT and CSV. Launch the installer copy. Check that the installation hint can be dismissed and that searching for `.CSV` shows the current handler with changes disabled. Quit and verify both defaults are unchanged.
2. Copy to Applications, eject the installer and open the installed app. Check the first TXT request and Finder setup. Verify the default after accepting or declining. Reopen to check that the request does not repeat.
3. Run `python3 scripts/check-installation.py --expect 0.9.52 73`. Both preferred extension paths should point into the installed app. Test all three **New File** choices, **Open with NotepadRR** for TXT and CSV, and a mixed selection including a PNG. Press Space on a Unicode file. A working preview alone does not identify its provider.
4. Repeat on upgrade and rollback using the corresponding version and build. Restore any changed defaults in the test account.

### Update checks in 0.9.51

- Run the [controlled download](../CONTRIBUTING.md#rehearse-updates) and verify that a truncated image fails with the original checksum.
- Start the diagnostic app offline. Expect no banner. Check manually, retry with a newer version missing the checksum, then retry with a complete pair. Only the complete pair should offer **View Release**. Relaunch with the complete pair and repeat at 440 points.
- Supply an older release. Confirm a quiet launch and a current-version message on demand. On an RC, try a list containing only unrelated candidates and betas, then a later candidate in the same series and its stable successor.
- In a disposable macOS login, verify the downloaded app and repeat the installation and rollback checks below. Repeat with the public GitHub feed after publication.

### Upgrade checks in 0.9.50

- Start with a clean profile. Install the CLI link and verify the editor opens without drafts. On the old build, create two unsaved tabs in split view. Back up the profile after quitting.
- Upgrade, edit the second tab, quit and reopen. Keep the new profile separate when restoring the previous app and backup. Confirm that switching back to the candidate recovers the newer text. Check the CLI version, shortcuts and associations at each step.
- Run the [installation check](guide.md#finder-integration) from the graphical login. Confirm the preferred Finder and Quick Look paths belong to the installed copy. Check both Finder menus, uppercase extensions and Space preview after every switch. Verify that a mixed selection containing a PNG hides the text action.

### Recovery checks in 0.9.49

- In a disposable profile, put Unicode text in one untitled tab and a different draft in another. Run a saved macro, undo it and split the tabs. Wait for the checkpoint, quit and relaunch. Check both panes, the active tab and the restored count in Turkish.
- Run `cargo test --locked recovery::tests`. Check that invalid window metadata leaves both recovery files intact, an interrupted disable cannot bring discarded drafts back, and a child killed after a checkpoint restores the split window and empty draft.
- Repeat the desktop test after a forced quit in an isolated login. Check a fresh profile and an upgrade separately.

### Window checks in 0.9.48

- Restore two unsaved documents. Move one to a new window from its tab menu, run a saved macro by shortcut and undo it. Verify only the moved document changes. Repeat from the right side of a split editor. Quit and confirm each draft appears exactly once in the saved session.
- Switch to Turkish. At 1,000 points, check the boundary between **Pencere**, **Yardım** and the title. At 440 points, use **…** to open an overflow menu. Widen the window and check menu order and the full macOS menu bar.

### Distribution rehearsal in 0.9.47

- Test a newer release without its installer, with a missing or empty checksum, with different build numbers, and with both files uploaded. Startup should stay silent for incomplete pairs. A manual check should offer Retry. Recheck candidate ordering when the newest release is incomplete.
- Run the [offline upgrade test](../tests/upgrade.rs) with the previous and candidate app bundles. Check a fresh CLI installation, then replace the executable bundle and restore the old one. Verify the CLI link and declared file types at each stage. The profile test uses the same Rust storage code across both versions.
- The local 0.9.47 image passed checksum, file content, executable bit, Applications link, signature, version and entitlement checks after extraction. The local image has ad hoc signatures. The separate distribution build passed Developer ID signing, Apple notarization, stapling and ticket validation. Gatekeeper accepted the image and the mounted app. The final file `NotepadRR-0.9.47-68-arm64-notarized.dmg` has SHA-256 `68ddc2b7df37e7047a6a766dd65014d3995977cfaf90953a9aad31c05f95baba`. Live installation and download checks remain open.

### Search layout and language checks in 0.9.46

- Compare Find, Replace, Find in Files, Find in Projects and Mark with the [reference search dialog](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/ScintillaComponent/FindReplaceDlg.rc). At regular width the actions sit to the right of the fields. At 440 points the fields move above the two columns to leave room for history and folder controls. The layout test checks the input width budget at each whole point from 440 to 1,000. It does not measure rendered text.
- On a graphical Mac, capture both widths in light and dark mode. Check switching tabs, clicking each field, Tab and Shift-Tab, opening a result search and pressing Escape. Verify that focus returns to the previous input or results. Repeat with Turkish and the [German sample](examples/de.tsv). In Preferences check wrapping, scrolling and dragging with long labels. These visual and keyboard checks remain open.
- Open a paged UTF-16 file containing a BOM and an emoji. Compare the current offset in Go To with the status bar after the emoji. Repeat with Windows-1254 and a Turkish character. The shared byte conversion and translated numeric limits have automated coverage.
- Recovery tests now force a child process to quit after checkpointing two edited ranges of a 129 MiB file. Check the previous session, both drafts, the untouched source before saving and the saved prefix and length afterward.

### Virtual space and print checks in 0.9.45

- In Editing 1, enable virtual space. Click three spaces past a short line, then use Backspace. Typing should add two spaces and the text. Undo should restore the original line in one step. Repeat with a paste, CRLF, an empty line, a wrapped line and a cloned view. Check the caret and status column while moving vertically. Disable the option and confirm that Right crosses to the next line.
- In Print, compare the four color modes at normal width and 440 points in both themes and languages. Export a selection with leading, repeated and final form feeds. Confirm the page counts in the macOS print preview. Automated checks cover legacy preferences, text padding, PDF pixels, natural wrapping, CRLF and manual breaks. Live keyboard, mouse and print panel checks remain open.

### Large documents, search and preferences in 0.9.44

- A05 tests edit across a page seam and in distant ranges in a 129 MiB UTF-16 file and a 1 GiB UTF-8 file. They compare saved bytes, revisit drafts and exercise undo by restoring the original text. Separate tests cover recovery, stale revisions and a simulated out-of-space write. Editing beyond 128 MiB still uses ranges. Desktop selection and undo need an interactive pass.
- A06 compares streamed offsets and capture substitutions against whole-buffer search on long UTF-8 and UTF-16 lines. Tests cover a wide multiline match across a page, cancellation and the scan budget. Unbounded multiline regex and backreferences still require whole-file search.
- A07 adds individual large-file switches, a recovery interval and optional first-line titles. Build 66 adds virtual space, print colors and form feed handling.

### Search and macro checks in 0.9.43

| Case | Expected behavior | Remaining desktop check |
| --- | --- | --- |
| A01 | Copy complete lines from a tab, folder result or paged file. Preserve spaces and stop on stale results or output above 16 MiB. | Check the pasteboard in another app after success and failure. |
| A02 | Copy and open unique paths within a result group, wrap previews and clear history manually or on search. | Try keyboard navigation, multiple opens, minimum width and both themes. |
| A03 | Folder and project searches can prefer open nonpaged tabs in this window. Disk remains the default. Bulk replacement still skips open files. | Change a tab while searching and test cancellation across windows. |
| A04 | Record text clipboard operations, bookmark navigation, numbered and adjacent tabs and switching between split documents. Validate the entire batch before applying any edits. | Check key dispatch, the Control-Tab chooser, a read-only target, Escape and one Undo in each edited tab. |

### Workflows and dialog checks in 0.9.42

- Relink XML with identical filenames on two drives and a UNC share. Skip one root and check which tabs load. Verify bookmarks, folds, selections, active pane and clone viewports in Notepad++ after export.
- Exchange bytes 00 through FF with another app. Test binary paste, copy, cut and undo, then repeat with explicit hex conversion. Check braces in strings and comments.
- Compare print preview against the exported PDF for Unicode selections, colors, fields, page count and margins. Test the four font choices.
- Search twice, refine, return to the first result and go forward. Collapse a file, right-click another group, copy or remove it, reopen the panel and check keyboard focus and the editor selection.
- Compare Find, Replace, Find in Files, Find in Projects, Mark and Preferences at 440 and 1000 points in light and dark. At 440, the dialog gets 424 points. The previous 455 and 500 point form minimums forced horizontal scrolling. Drag Preferences to each edge, switch categories and resize the window. Verify the title and close button remain accessible. Check the smaller insets, button wrapping, tab order, Escape and focus with English, Turkish and the [German sample](examples/de.tsv).

### Languages and styles in 0.9.41

See the [reference menu and regression cases](language-coverage.md). In a temporary profile, import a theme, change the caret, gutter and a keyword, then close without applying. Reopen to check cancellation. Repeat with Apply, switch windows, restart and compare light and dark appearances. The editor supports four token decorations. Font families and sizes still apply to the entire editor. Review unmapped and merged entries in the import panel.

Check the advanced language tabs at narrow widths. Export and reimport a definition with grouped delimiters, two keyword groups, nesting and fold markers. Compare candidate lists, argument hints and symbol navigation before and after resetting imports.

### Preferences and commands in 0.9.40

The first 24 categories follow the [Notepad++ 8.9.9.1 preference list](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/WinControls/Preference/preferenceDlg.cpp). The [dialog resources](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/WinControls/Preference/preference.rc) give the group and control names. NotepadRR adds Context Menus after MISC. and uses a category picker in narrow windows. See the [editor guide](guide.md#desktop-preferences-in-0940).

| Reference category | macOS controls and differences |
| --- | --- |
| General | Interface language, status bar and document list. Dialog fonts follow the app. |
| Toolbar | Show or hide the toolbar and select icon size. Icons use the app theme. |
| Tab Bar | Layout, size, close behavior and tab preview. The switcher and preview settings also appear in MISC. |
| Editing 1 | Caret, single-caret virtual space, indicator, wrapping and scrolling. GPUI handles rendering. |
| Editing 2 | Whitespace and non-printing characters use the editor symbol layer. |
| Dark Mode | System, Light or Dark appearance. Native sheets follow macOS. |
| Margins/Border/Edge | Indentation guides, line numbers and edge column. Window borders follow macOS. |
| New Document | Language, line endings, wrap, encoding and optional first-line titles for untitled tabs. |
| Default Directory | Current, last or fixed directory for document dialogs. Folder drops retain the workspace workflow. |
| Recent Files History | History length and filename display. |
| File Association | Launch Services handles shared types and user confirmation. Finder controls are here too. |
| Language | Current document language from the editor registry. Language visibility lists differ. |
| Indentation | Global and per-language widths, tabs and smart indentation. |
| Highlighting | Smart selection, cross-view matching, tags and attributes. |
| Print | Paper, margins, four color modes, form feed page breaks, line numbers, header and footer through the PDF path. |
| Searching | Seed preferences, result limits, grouping and dialog behavior. |
| Backup | Local draft recovery with a configurable interval and separate simple or verbose backups. A custom root retains private per-source directories. |
| Auto-Completion | Local providers, pairs and markup closing. |
| Multi-Instance & Date | Windows share one process and recovery profile. No separate process or panel persistence per process. Short and long dates can be reversed. The custom formatter stays in the insertion sheet. |
| Delimiter | Option-double-click avoids the macOS Control-click context menu. Extra characters affect gestures and web search. Regex word rules stay unchanged. |
| Performance | Individual switches for syntax, completion and smart highlighting share a threshold. Wrap overrides and the Windows 2 GB warning are absent. |
| Cloud & Link | Mirror editor preferences to a user-selected sync folder. No provider account, command sync or live merge. Command-click supports HTTP(S). Custom schemes and underline styles are absent. |
| Search Engine | Four built-ins and HTTPS query templates. No query is sent during setup. |
| MISC. | Reload controls, switcher, tab previews, Save All confirmation and update proxy. No Windows tray or rendering-mode selector. Update checks run on launch. |

Build 59 lacked these seven pages and the viewer, web search, Random Case, menu customization and proxy commands. Use a disposable profile for the following checks.

| Case | Expected in build 60 |
| --- | --- |
| P01 | Change each new preference, exercise the behavior, restart and reset. Check both themes, English and Turkish, at 440 points and default width. |
| P02 | Try a filename containing spaces, # and ç in an installed browser and an absent browser. Try a dirty tab and a type owned by NotepadRR. Inspect a query containing & and + in the chosen search engine only after invoking the command. |
| P03 | Change the order of both menus, restart and reset each one. Convert a selection containing ß and 🦀. Undo once and compare the entire document. |
| P04 | Save files with the same basename in two directories, recover the original bytes and disconnect the backup volume. Check default and custom proxy routing and retry with an unavailable proxy. |

### Compatibility checks for 0.9.39

Build 58 refused edits over 128 MiB, skipped disk replacement over 32 MiB, required a bounded expression for files over 64 MiB and accepted only UTF-8 for monitoring.

| Case | Expected in build 59 |
| --- | --- |
| L01 | Open an interior page of a UTF-8 or UTF-16 file above 128 MiB. Edit across a page boundary. Save, reopen and compare the entire prefix and suffix. Jump to the new second line and check the absolute gutter after indexing. Reject stale saves. |
| L02 | Search and replace at 32 and 64 MiB, one byte below and one byte above. Include a cross-page capture, a late hit, cancellation, a protected file and a stale preview. A pattern that needs unbounded multiline context must report a skip above the fallback limit. |
| L03 | Split a UTF-16 surrogate pair across writes, pause, navigate, truncate and rotate. Monitor Windows-1252 and Windows-1254 concurrently. Compare the [1 GiB measurements](../PERFORMANCE.md) to 0.9.36. |

The [guide](guide.md#monitoring-and-large-files) lists range and scan limits. Visually check the page indicator, Save prompt, gutter and paused log on a graphical Mac under V05 and Q03.

### Compatibility checks for 0.9.38

Build 57 tracked touched rows without a gutter or combined navigation. Relative typing and deletion recorded fixed distances. The mapper omitted named commands and tab slots, and there was no shortcuts.xml exchange.

The macro inventory compares the [menu recorder](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/NppCommands.cpp#L4418-L4642), [Scintilla messages](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/scintilla/include/Scintilla.h), [search recorder](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/ScintillaComponent/FindReplaceDlg.cpp#L4464-L4550) and [Windows command IDs](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/menuCmdID.h). See the [actual XML mapping](../gpui/src/editor/shortcuts/xml.rs).

| Upstream command family | NotepadRR recording and playback | XML support and differences |
| --- | --- | --- |
| Navigation and selection | Arrows, word boundaries, line and document ends, Shift extension, Select All | 2013, 2300–2319, 2441–2442 and menu 42007. Vertical moves use logical rows. Rectangular selections and multiple cursors are excluded. |
| Typing and deletion | Replace the target selection, delete a grapheme, retain legacy relative edits | 2170, 2180 and 2326. Undo and Redo have no dedicated replay action. |
| Clipboard | Record Copy, Cut and Paste as commands. Replay uses current text and commits clipboard writes after success. | 2177, 2178 and 2179. Text only, up to 1 MiB per clipboard action. |
| Text transforms | Case, line operations, sorting, whitespace and conversions recompute against new input | Duplicate, join, upper, lower, trim, remove empty or duplicate lines and invert case with compatible selection requirements. Other transforms stay local. |
| Find and Replace | Find Next, Replace and Replace All retain options, including selection for Replace All | Type 3 search sequences for the current document. Unknown flags, incomplete sequences and cross-file replacement are rejected. |
| Bookmark navigation | Next and Previous follow the current marks and wrap. Missing marks cancel the run. | Menu actions 43006 and 43007. Toggle and Clear are excluded. |
| Tabs and split views | Adjacent tabs, positions 1–9 and the other split editor. A confirmed switcher choice records a position within the first nine tabs. | Menu actions 44072 and 44086–44096. Use a fixed count and distinct editable documents. Switching through clone views is excluded. |
| Styles, folding, format and read-only state | Excluded from playback. | Unsupported XML commands reject the import. |
| New, Save, Close, browser, Run and external effects | No file, network or process steps in a recording | Unsupported macro actions reject the file. A named Run shortcut opens an editable dialog. |
| Date, redaction, comments and other editor operations | A resulting edit can be recorded literally. Replay does not request the current date. | No direct XML equivalents in this build. |

To exercise the real [Notepad++ 7.9.5 example](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v7.9.5/PowerEditor/src/shortcuts.xml), set `NRR_NPP_SHORTCUTS_FIXTURE` to the absolute path of that file when running `scripts/gpui.sh test --locked upstream_shortcuts_fixture`. The XML reader and writer retain the example’s three Run entries and macro. Applying that macro is refused because it includes Save (41006). The separate supported fixture exercises import, export and re-import with a tab binding, selection, text, search, Unicode, XML entities and a named Run command.

On a graphical Mac, test a clone at two scroll positions. Edit, save, type while saving, undo, redo, clear history and undo again. Check marker colors in both themes. Assign a key to tab 2 and a saved Run command, open a second window, reorder tabs, rename the command and use both keys. Validate a file, cancel the import, then confirm a fresh import. Check the preview and key focus at 440 points and normal width.

### Compatibility checks for 0.9.37

- Run the [reproduction cases](../ROADMAP.md#reproduction-cases) with Replace, Replace All, a selection and a saved macro. Check an invalid group in the unused branch before allowing a batch write.
- Search a folder and a project with UTF-8, BOM-marked UTF-16 and separate Windows-1254 and Windows-1252 fixtures. Test both fallback choices, follow a match, refine the results and compare bytes after saving. Paged legacy text remains unsupported.
- Check every repeated match in grouped and expanded views using F4 and ⇧F4. Try Select and Find with a word, a selection and wrap disabled. Check that Volatile Find leaves the active search alone.
- On a graphical Mac, change two editable tabs plus a read-only tab, undo in each editable tab and close the dialog. Check the encoding controls in both languages and at minimum width.

### Compatibility checks for 0.9.36

- Check line and column values near the end of a multi-megabyte line. Include accented letters, combining marks, emoji, empty lines and CRLF.
- Make edits on more than 8,192 lines, revisit an older line, then insert and delete rows. Check both directions of saved and unsaved change navigation across the end of the document.
- Visit tabs in a different order from their display order. Preview a tab with Control-Tab in tab order, cancel with Escape, then restore recent order and verify the previously visited tab.
- Try Preferences, Find and Replace in a narrow window in English and Turkish. Check the category selector, search actions and cursor position, then widen the window to restore the full layout.

### Compatibility checks for 0.9.35

- Compare Print and Export as PDF on A4 portrait and Letter landscape. Change margins, text size, line numbers and all six header and footer positions. Check the last page number and total. For multiple selections, verify that intervening text stays out of the PDF.
- Save two files with the same name in different directories. In Simple mode check the previous bytes, then try an unencodable edit. Verify that the previous backup survives. Switch to Verbose, save twice and inspect both copies.
- Reveal a saved tab in Finder, open its parent as a workspace and inspect the file-specific backup folder. Check a file with no backups and an untitled tab.
- Build 62 adds four print fonts, custom fields and syntax colors. Verify the shared preview and export layout on macOS.

### Compatibility checks for 0.9.34

- Run a saved macro from the menu, rename it and duplicate it. Check the original shortcut, the unbound copy and the updated list in a second window. Try a duplicate name.
- Load an XML session from one Windows drive through **Relink Session…**. Check the common folder, nested files, missing entries, bookmarks and clone selections. Test a moved NotepadRR session and save under another name.
- Import repeated and grouped delimiters. Try hexadecimal, decimal and range examples on **Comment & Number**. Reopen the definition and verify case, separators and highlights inside and outside comments.

### Compatibility checks for 0.9.33

- Set new documents to Rust and CRLF, create a tab and restore the draft. Check Enter between braces and with several carets. Save and inspect line endings. Reopen an existing LF file and confirm it retains LF.
- Give Rust a three-column hard tab and leave plain text at four spaces. Switch languages, clone the view, change the fallback and restore inheritance. Check the status bar and column editor.
- Try each tab layout in one and two groups, including more than three rows of tabs. Switch to a distant tab, close the last tab and double-click the empty strip. Check Control-Tab with and without previews and the popup.
- Change caret width, steady mode, wrap alignment, scrolling and the vertical guide. Scroll horizontally, reopen the app and check both windows.

### Compatibility checks for 0.9.32

- Search twice in separate windows. Recall a query, swap fields, replace once with and without stopping, and clear the history. Check all search tabs in a narrow window in Turkish.
- Type an HTML tag, a self-closing XML tag and a custom Unicode pair. Test undo and cycle between two declarations with the same name.
- Clone a document, select two other documents and reopen both copies. Verify shared edits, single-view close, stacked groups and restore with a missing file. Switch documents with Control held and cancel with Escape.
- Change a file externally while it is in a background tab. Repeat with unsaved edits, silent reload enabled, a cloned document, a missing file and a rotated log.
- Recheck a multi-page regex hit in UTF-16. Check a 33 MiB edit and save, a 17 MiB disk replacement and the over-limit warning for an unbounded search above 64 MiB.

### Compatibility checks for 0.9.29

- Import a Notepad++ theme such as Monokai, preview a language-specific override and cancel. Repeat with Apply styles and check another window. Verify mapped token colors separately from unsupported widget styles and fonts.
- Replace a default shortcut, try a conflicting macro key, clear a language shortcut and reset it. Reopen the app to check persistence. Dynamic tab and named Run entries are outside the mapper.
- Refine a Find All result by full document and then by matching lines. Compare line numbers with mixed line endings. Go back, edit a source and check the stale-result warning.
- Show control characters, CR, CRLF, LF, spaces, tabs and soft wraps. Compare copied and saved text before and after toggling the marks.
- Select a whole word in a split view. Change case sensitivity and switch tabs quickly. Check that marks from Find remain independent and that large selections and views respect the [documented limits](guide.md).
- Check nested HTML and case-sensitive XML tags with attributes, quoted angle brackets, comments and CDATA. Test an incomplete edit and then restore the closing tag.

### Compatibility checks for 0.9.28

- Open UTF-8 and both byte orders of UTF-16 with a CRLF spanning a 64 KiB boundary. Mix CR, CRLF and LF. Compare Go To Line, all-pages search, status bar and byte offsets. Check a final empty line after CR.
- Hide a range alongside a syntax fold. Refresh highlighting, insert lines above the hidden range and use Show All Lines. Check that clearing a range prevents it from reappearing later.
- Paste a UTF-16 HTML fragment and Windows-1254 RTF with Turkish text. Verify the markup is retained. Repeat with malformed data and check that the selection is unchanged.

### Printing, text and Help checks for 0.9.27

- Use Print to inspect pagination. Only test Print Now on a configured test printer. It skips the panel and sends one copy of all pages.
- Switch between RTL, LTR and automatic direction with Arabic or Hebrew, numbers and Latin words. Check selection, wrapping and cursor movement in both panes. Verify a second tab keeps its own direction.
- Open a CR-only file, edit, save a copy and compare the bytes. Restore an unsaved draft and convert it to LF and CRLF. Check that opening a mixed file leaves its bytes intact.
- Test GB2312 punctuation and Thai text in TIS-620. Check that unrepresentable characters block a save and the original survives.
- Compare About and Debug Info with the installed build. Verify the copied report contains no document paths or text.

### Selection and view checks for 0.9.26

- Start and end a selection in both directions. Try unequal line lengths, tabs, emoji and combining accents in column mode.
- Redact multiple ranges across mixed line endings. Undo once. Repeat with Shift held and with a legacy encoding.
- Compare Summary counts on disk and in a dirty tab. Check selection totals and the page-only label for a large file.
- Hide a single interior line, then a group. Verify the first and last lines remain visible and Show All Lines expands the view.
- Toggle Always on Top in one of two windows. Enter Post-It Mode, leave with Escape and check that each window retains its own pin setting.

### Editing checks for 0.9.25

- Open two saved tabs and one untitled tab. Copy all filenames and all paths, then compare their order and the handling of the unsaved tab.
- Set a search expression, select another string and use both volatile search directions. Check that the original search expression is unchanged.
- Lock all documents, unlock them and confirm a monitored file stays protected. Test the same sequence in a second window.
- Insert each date style and cancel a custom insertion. Check the [clipboard round trip](guide.md#editing-commands-in-0925) with an external application.

### Language menu coverage

The reference has 93 distinct named syntax entries after removing the repeated menu, plain text and user-language management commands. Each has a corresponding mode in the 171-mode registry, allowing for aliases such as Bash for Shell and OCaml for Caml. The editor now distinguishes fixed-form and free-form Fortran.

Version 0.9.24 adds local highlighting rules for the following 34 modes.

- ASN.1, AviSynth, BaanC, Blitzbasic, CSound, ErrorList, Escape Sequence (ANSI), ESCRIPT, Forth.
- Freebasic, Gui4Cli, Hollywood, KIXtart, Microsoft Transact-SQL, MMIXAL, MS-DOS Style, Nncrontab, OScript.
- PostScript, Purebasic, Raku, REBOL, Registry, Resource file, SAS, Scheme.
- Smalltalk, Spice, Structured Text, S-Record, Tektronix extended HEX, TeX, txt2tags, Visual Prolog.

Color samples cover both themes. Local rules can differ from Lexilla on multiline expressions, nested structures and folding. ANSI escapes are highlighted as source text. The editor does not execute terminal commands. The [guide](guide.md) covers ambiguous extensions.

### Encoding and bookmark checks

- KOI8-U uses code page 21866 in session XML. ISO-8859-10 is an additional choice in NotepadRR. The reference menu line is commented out. NotepadRR preserves it with an optional `nrrEncoding` attribute in XML, which other editors may ignore.
- Copy two lines, bookmark several nonadjacent lines and use **Paste to (Replace) Bookmarked Lines**. Each receives the entire copied block. Check mixed CRLF and LF endings, then undo once.

### RC checks

- [x] Package a temporary `1.0.0-rc.1` build and verify the full CLI version, numeric app and extension versions, matching build numbers and local signatures.
- [x] Check that the stable updater rejects previews and that an RC can discover a later candidate in its own series and the stable release. Cover unordered tags, drafts and malformed responses.
- [ ] Verify manual and automatic notifications against an actual GitHub release with a downloadable image.
- [ ] Test an upgrade from a previous installation on a Mac with a disposable profile. Check Finder, Quick Look, shortcuts, associations and recovery before and after the upgrade.

The compatibility target excludes third-party editor plugins, Windows DLLs and Windows-specific integration. Finder and Quick Look remain in the release checks.

## Keep working on macOS

Use these as regression checks whenever an upstream feature changes the editor.

- [ ] Open a Finder selection, create a file through New File, and check a Quick Look preview with Space. Test a new profile and an already configured profile.
- [ ] Check the per-extension default app chooser, including shared macOS file types. Preserve the user's decisions.
- [ ] Compare unsaved files in both unified and side-by-side modes. Verify Clone View, split layout, tab pins and draft recovery after reopening.
- [ ] Pipe text to `nrr -`, open a folder, follow a rotating log and reopen a saved `.nrrsession`.
- [ ] Confirm fast page navigation, bounded memory and cancellation on a large UTF-8 log. Preserve disk version checks, preview before bulk writes and protection for open files.

## Tools and Run in 0.9.22

The [upstream menus](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/Notepad_plus.rc#L1281-L1324) place Tools before Macro and Run after it.

| Workflow | Implemented behavior and remaining checks |
| --- | --- |
| Tools | MD5, SHA-1, SHA-256 and SHA-512 for typed text, individual lines, file batches and selected text. Known-answer tests and binary stream tests cover computation. Check the live clipboard and file picker on macOS. |
| Run | F5, program picker, named commands, seven document variables, per-window dialogs and shared local storage. Menu choices open for review. Check launching bundled apps and the physical F5 key with macOS function-key settings. Windows shortcut XML validation is outside the macOS command format. |

## Medium-priority workflows in 0.9.21

| Workflow and reference | Implemented behavior and remaining checks |
| --- | --- |
| [Languages](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/Notepad_plus.rc#L998-L1100) | AutoIt, COBOL, VHDL, Inno Setup and Intel HEX now have detection, coloring, line-based folding and outline tests. Check additional dialects and large documents on a Mac. |
| [User languages](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/ScintillaComponent/UserDefineDialog.cpp) | Advanced controls edit keyword groups, operator lists, colors, nesting, delimiter pairs and folds. Double-quoted keyword phrases can cross up to 15 line breaks. XML export checks the supported fields by reparsing. Custom fonts and unknown XML attributes are excluded. |
| [Completion](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/ScintillaComponent/AutoCompletion.cpp) | API XML import adds keywords and overloads to local declarations and built-ins. Argument hints support parenthesized calls with comma separators. Complex declarations and cross-file resolution remain limited. |
| [Encodings](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/NppCommands.cpp#L3103-L3145) | Added 27 choices with strict single-byte round trips. ISO-8859-9 and DOS-857 are distinct from Windows-1254. Additional character sets can be tested independently. |
| [Sessions](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/Parameters.cpp#L3514-L3655) | Import and export session XML with bookmarks, folds, selections, pane state and colors. Relink Session maps drive roots and UNC shares independently. Verify interoperability with a live Notepad++ installation, especially wrapped and folded documents. |
| [Views and panels](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/NppCommands.cpp) | Added clipboard history, character panel, tab colors, linked scroll and zoom, folding levels and distraction-free mode. Check minimum widths, both themes, focus and live scrolling on macOS. |
| [Localization](https://github.com/notepad-plus-plus/notepad-plus-plus/tree/v8.9.9.1/PowerEditor/installer/nativeLang) | General preferences offer English, Turkish and one imported TSV language with English fallback. Check truncation and keyboard navigation on a Mac. Translate remaining secondary dialogs, prompts and status messages. |

## High-priority workflows in 0.9.20

| Workflow and reference | Implemented behavior and limits |
| --- | --- |
| [Find and Mark](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/NppCommands.cpp#L1584-L1908) | Mark highlights text and optionally bookmarks lines. Five additional styles support navigation, copying and clearing. Incremental and Unicode range searches use the loaded text. |
| [Regex](https://github.com/notepad-plus-plus/npp-usermanual/blob/master/content/docs/searching.md) | Lookahead, fixed-length lookbehind and numbered or named backreferences work in loaded text. Whole-file streaming requires a bounded expression without these features. |
| [Macro recording](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/ScintillaComponent/FindReplaceDlg.cpp#L2388-L2612) | Record 29 text commands and Find Next, Replace and Replace All with their parameters. Run saved macros from the menu, rename or duplicate them, assign shortcuts and undo the batch. Other edits replay as text changes. Recording arbitrary menu commands or operations across files remains outside this scope. |
| [Large files](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/ScintillaComponent/Buffer.cpp#L988-L1047) | UTF-16 paging, absolute line and byte navigation, concurrent UTF-8, UTF-16 and selected legacy logs, configurable result limits and range editing above 128 MiB. The gutter uses file numbers once the background count finishes. |
| [Documents and history](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/NppCommands.cpp#L390-L437) | Move to Trash with confirmation, read-only tabs, optional copies before overwriting, and navigation to saved and unsaved changes. Check the system prompt and Trash with a disposable file on macOS. |
| [Editing](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/Notepad_plus.rc#L519-L601) | Split and join lines, convert indentation, comment code, sort by locale or integer, shuffle, match delimiters and select occurrences. Brace matching scans text and can include delimiters in strings and comments. |
| [Column Editor](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/ScintillaComponent/columnEditor.cpp) | Insert text or number sequences with a starting value, increment, repeat count, base and padding. Test rectangular dragging and undo in both themes. |

## Addressed in 0.9.19

- [x] Add Close All and the five [Close Multiple Documents](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/Notepad_plus.rc#L465-L474) filters. Keep pins grouped during ascending and descending sorts.
- [x] Add case and length sorting, decimal commas, reverse order, adjacent deduplication, separate empty-line cleanup, trimming, proper and sentence case with blend options, and inverted case. See the [editor guide](guide.md) for selection and Unicode behavior.
- [x] Search beyond the old 4 MiB cutoff in folders and projects. Report skips and open results at their page. Build 59 streams compatible replacements over 32 MiB.

## Release verification

- [ ] Compare actual dialogs, keyboard navigation, light and dark modes and Finder menu contrast on a Mac.
- [ ] Check startup, first input and editor responsiveness with the release build and representative files.
- [ ] Verify Developer ID signatures, notarization, stapling, clean installation and an upgrade from the previous release. Validate automatic update checks and the manual download path.
