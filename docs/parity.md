# Notepad++ compatibility checklist

Reference snapshot for NotepadRR 0.9.20, build 40, compared with [Notepad++ 8.9.9.1](https://github.com/notepad-plus-plus/notepad-plus-plus/tree/v8.9.9.1/PowerEditor/src). This is a source review of common workflows. It does not certify every command or the visual layout on macOS.

## Keep working on macOS

Use these as regression checks whenever an upstream feature changes the editor.

- [ ] Open a Finder selection, create a file through New File, and check a Quick Look preview with Space. Test a new profile and an already configured profile.
- [ ] Check the per-extension default app chooser, including shared macOS file types. Preserve the user's decisions.
- [ ] Compare unsaved files in both unified and side-by-side modes. Verify Clone View, split layout, tab pins and draft recovery after reopening.
- [ ] Pipe text to `nrr -`, open a folder, follow a rotating log and reopen a saved `.nrrsession`.
- [ ] Confirm fast page navigation, bounded memory and cancellation on a large UTF-8 log. Preserve disk version checks, preview before bulk writes and protection for open files.

## High-priority workflows in 0.9.20

| Workflow and reference | Implemented behavior and limits |
| --- | --- |
| [Find and Mark](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/NppCommands.cpp#L1584-L1908) | Mark highlights text and optionally bookmarks lines. Five additional styles support navigation, copying and clearing. Incremental and Unicode range searches use the loaded text. |
| [Regex](https://github.com/notepad-plus-plus/npp-usermanual/blob/master/content/docs/searching.md) | Lookahead, fixed-length lookbehind and numbered or named backreferences work in loaded text. Whole-file streaming requires a bounded expression without these features. |
| [Macro recording](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/ScintillaComponent/FindReplaceDlg.cpp#L2388-L2612) | Record 29 text commands and Find Next, Replace and Replace All with their parameters. Replay against current text, assign shortcuts and undo the batch. Other edits replay as text changes. Recording arbitrary menu commands or operations across files remains outside this scope. |
| [Large files](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/ScintillaComponent/Buffer.cpp#L988-L1047) | UTF-16 paging, absolute line and byte navigation, concurrent log monitoring, configurable result limits and opt-in editing up to 32 MiB on disk. Live monitoring requires UTF-8. Gutter numbers remain local to the page. |
| [Documents and history](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/NppCommands.cpp#L390-L437) | Move to Trash with confirmation, read-only tabs, optional copies before overwriting, and navigation to saved and unsaved changes. Check the system prompt and Trash with a disposable file on macOS. |
| [Editing](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/Notepad_plus.rc#L519-L601) | Split and join lines, convert indentation, comment code, sort by locale or integer, shuffle, match delimiters and select occurrences. Brace matching scans text and can include delimiters in strings and comments. |
| [Column Editor](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/ScintillaComponent/columnEditor.cpp) | Insert text or number sequences with a starting value, increment, repeat count, base and padding. Test rectangular dragging and undo in both themes. |

## Addressed in 0.9.19

- [x] Add Close All and the five [Close Multiple Documents](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/Notepad_plus.rc#L465-L474) filters. Keep pins grouped during ascending and descending sorts.
- [x] Add case and length sorting, decimal commas, reverse order, adjacent deduplication, separate empty-line cleanup, trimming, proper and sentence case with blend options, and inverted case. See the [editor guide](guide.md) for selection and Unicode behavior.
- [x] Search beyond the old 4 MiB cutoff in folders and projects. Report skips and open results at their page. Disk replacement retains the 4 MiB guard.

## Remaining work by workflow

Check each item with sample files, expected output and undo or cancellation where applicable. A visible menu item alone does not establish compatibility.

| Priority | Workflow and reference | Remaining checks or implementation |
| --- | --- | --- |
| Medium | [Languages](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/Notepad_plus.rc#L998-L1100) | Check missing dedicated modes including AutoIt, COBOL, VHDL, Inno Setup and Intel HEX. Test detection, styling, folding and outlines separately for each mode. |
| Medium | [User languages](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/ScintillaComponent/UserDefineDialog.cpp) | Extend XML import to group-specific styles, operators, nesting, multiword tokens and folding. Support token-level themes and per-language settings. |
| Medium | [Completion](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/ScintillaComponent/AutoCompletion.cpp) | Complete file paths, show function signatures and highlight the current argument. Keep word completion. |
| Medium | [Encodings](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/NppCommands.cpp#L3103-L3145) | Expand ISO and DOS choices, including Turkish ISO-8859-9 and DOS-857. Round-trip bytes and refuse lossy saves. |
| Medium | [Sessions](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/Parameters.cpp#L3514-L3655) | Import and export Notepad++ session XML including folds and view state. Keep native sessions and project XML working independently. |
| Medium | [Views and panels](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/NppCommands.cpp) | Check clipboard history, character panel, tab colors, synchronized scrolling and zoom, folding levels and distraction-free view. Compare panels at default and minimum widths in both themes. |
| Medium | [Localization](https://github.com/notepad-plus-plus/notepad-plus-plus/tree/v8.9.9.1/PowerEditor/installer/nativeLang) | Extract UI strings, add Turkish and validate menu layout, keyboard focus and truncation with translated labels. |
| Platform | [Tools and Run](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/Notepad_plus.rc#L1281-L1323) | Add checksum tools and user-defined external commands. |

## Release verification

- [ ] Compare actual dialogs, keyboard navigation, light and dark modes and Finder menu contrast on a Mac.
- [ ] Check startup, first input and editor responsiveness with the release build and representative files.
- [ ] Verify Developer ID signatures, notarization, stapling, clean installation and an upgrade from the previous release. Validate automatic update checks and the manual download path.
