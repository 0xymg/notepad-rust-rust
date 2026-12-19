# Notepad++ compatibility checklist

Reference snapshot for NotepadRR 0.9.19, build 39, compared with [Notepad++ 8.9.9.1](https://github.com/notepad-plus-plus/notepad-plus-plus/tree/v8.9.9.1/PowerEditor/src). This is a source review of common workflows. It does not certify every command or the visual layout on macOS.

## Keep working on macOS

Use these as regression checks whenever an upstream feature changes the editor.

- [ ] Open a Finder selection, create a file through New File, and check a Quick Look preview with Space. Test a new profile and an already configured profile.
- [ ] Check the per-extension default app chooser, including shared macOS file types. Preserve the user's decisions.
- [ ] Compare unsaved files in both unified and side-by-side modes. Verify Clone View, split layout, tab pins and draft recovery after reopening.
- [ ] Pipe text to `nrr -`, open a folder, follow a rotating log and reopen a saved `.nrrsession`.
- [ ] Confirm fast page navigation, bounded memory and cancellation on a large UTF-8 log. Preserve disk version checks, preview before bulk writes and protection for open files.

## Addressed in 0.9.19

- [x] Add Close All and the five [Close Multiple Documents](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/Notepad_plus.rc#L465-L474) filters. Keep pins grouped during ascending and descending sorts.
- [x] Add case and length sorting, decimal commas, reverse order, adjacent deduplication, separate empty-line cleanup, trimming, proper and sentence case with blend options, and inverted case. See the [editor guide](guide.md) for selection and Unicode behavior.
- [x] Search beyond the old 4 MiB cutoff in folders and projects. Report skips and open results at their page. Disk replacement retains the 4 MiB guard.

## Remaining work by workflow

Check each item with sample files, expected output and undo or cancellation where applicable. A visible menu item alone does not establish compatibility.

| Priority | Workflow and reference | Remaining checks or implementation |
| --- | --- | --- |
| High | [Find and Mark](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/NppCommands.cpp#L1584-L1908) | Separate text highlights from bookmarks. Apply, navigate, copy and clear five independent styles. Add incremental search and character-range search. |
| High | [Regex](https://github.com/notepad-plus-plus/npp-usermanual/blob/master/content/docs/searching.md) | Match lookahead, fixed-length lookbehind and search-pattern backreferences. Test capture replacement independently. Keep bounded search and cancellation on large files. |
| High | [Macro recording](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/ScintillaComponent/FindReplaceDlg.cpp#L2388-L2612) | Record commands and Find/Replace parameters. Replay against different text lengths, assign individual shortcuts and check one-step undo. Current recordings store text edits and distances. |
| High | [Large files](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/ScintillaComponent/Buffer.cpp#L988-L1047) | Offer an explicit editable mode with memory limits. Extend paging to UTF-16. Check global line positions, live monitoring beyond the active tab and configurable search limits. |
| High | [Documents and history](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/NppCommands.cpp#L390-L437) | Add Move to Trash, per-document read-only controls, backup copies on save and navigation between edited or saved lines. Verify cancellation, file identity and recovery. |
| High | [Editing](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/Notepad_plus.rc#L519-L601) | Complete split/join, tabs and spaces, comment commands, locale and integer sorting, random order, matching-brace selection and next-occurrence workflows. Test tabs, Unicode and mixed line endings. |
| High | [Column Editor](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/ScintillaComponent/columnEditor.cpp) | Add configurable text, starting number, increment, repeat, padding and base. Verify rectangular edits with tabs, emoji and short lines. |
| Medium | [Languages](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/Notepad_plus.rc#L998-L1100) | Check missing dedicated modes including AutoIt, COBOL, VHDL, Inno Setup and Intel HEX. Test detection, styling, folding and outlines separately for each mode. |
| Medium | [User languages](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/ScintillaComponent/UserDefineDialog.cpp) | Extend XML import to group-specific styles, operators, nesting, multiword tokens and folding. Support token-level themes and per-language settings. |
| Medium | [Completion](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/ScintillaComponent/AutoCompletion.cpp) | Complete file paths, show function signatures and highlight the current argument. Keep word completion. |
| Medium | [Encodings](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/NppCommands.cpp#L3103-L3145) | Expand ISO and DOS choices, including Turkish ISO-8859-9 and DOS-857. Round-trip bytes and refuse lossy saves. |
| Medium | [Sessions](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/Parameters.cpp#L3514-L3655) | Import and export Notepad++ session XML including folds and view state. Keep native sessions and project XML working independently. |
| Medium | [Views and panels](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/NppCommands.cpp) | Check clipboard history, character panel, tab colors, synchronized scrolling and zoom, folding levels and distraction-free view. Compare panels at default and minimum widths in both themes. |
| Medium | [Localization](https://github.com/notepad-plus-plus/notepad-plus-plus/tree/v8.9.9.1/PowerEditor/installer/nativeLang) | Extract UI strings, add Turkish and validate menu layout, keyboard focus and truncation with translated labels. |
| Platform | [Tools, Run and Plugins](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/Notepad_plus.rc#L1281-L1330) | Add checksum tools and user-defined external commands. Specify a macOS extension API and manager. Track Windows DLL compatibility separately. |

## Release verification

- [ ] Compare actual dialogs, keyboard navigation, light and dark modes and Finder menu contrast on a Mac.
- [ ] Check startup, first input and editor responsiveness with the release build and representative files.
- [ ] Verify Developer ID signatures, notarization, stapling, clean installation and an upgrade from the previous release. Validate automatic update checks and the manual download path.
