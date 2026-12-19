# Notepad++ compatibility checklist

Reference snapshot for NotepadRR 0.9.22, build 42, compared with [Notepad++ 8.9.9.1](https://github.com/notepad-plus-plus/notepad-plus-plus/tree/v8.9.9.1/PowerEditor/src). This is a source review of common workflows. It does not certify every command or the visual layout on macOS.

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
| [User languages](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/ScintillaComponent/UserDefineDialog.cpp) | Imported XML supports styled groups, nesting, operators, same-line phrases and fold markers. Remaining work includes advanced rule authoring, numeric affix rules, custom fonts, multiline phrases and opener-specific delimiter pairs. |
| [Completion](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/ScintillaComponent/AutoCompletion.cpp) | Local path completion and argument highlighting cover nearby declarations and selected built-ins. Complex declarations and cross-file resolution remain limited. |
| [Encodings](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/NppCommands.cpp#L3103-L3145) | Added 27 choices with strict single-byte round trips. ISO-8859-9 and DOS-857 are distinct from Windows-1254. Additional character sets can be tested independently. |
| [Sessions](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/Parameters.cpp#L3514-L3655) | Import and export session XML with bookmarks, folds, selections, pane state and colors. Windows paths need remapping. Verify interoperability with a live Notepad++ installation, especially wrapped and folded documents. |
| [Views and panels](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/NppCommands.cpp) | Added clipboard history, character panel, tab colors, linked scroll and zoom, folding levels and distraction-free mode. Check minimum widths, both themes, focus and live scrolling on macOS. |
| [Localization](https://github.com/notepad-plus-plus/notepad-plus-plus/tree/v8.9.9.1/PowerEditor/installer/nativeLang) | English and Turkish are selectable in General preferences. Check truncation and keyboard navigation on a Mac. Translate remaining secondary dialogs, prompts and status messages. |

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

## Release verification

- [ ] Compare actual dialogs, keyboard navigation, light and dark modes and Finder menu contrast on a Mac.
- [ ] Check startup, first input and editor responsiveness with the release build and representative files.
- [ ] Verify Developer ID signatures, notarization, stapling, clean installation and an upgrade from the previous release. Validate automatic update checks and the manual download path.
