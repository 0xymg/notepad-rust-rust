# Changelog

[Download NotepadRR](https://github.com/0xymg/notepadrr/releases) · [Roadmap](ROADMAP.md)

## 1.0.0

- The first stable release. The editor works as in 1.0.0-rc.4.
- When a volume has no room left, a save and a recovery snapshot fail and leave the file, the unsaved ranges and the last two recovery snapshots as they were. Two new tests of the core fill a volume to check this, and they pass on APFS, HFS+, ext4 and tmpfs.

## 1.0.0-rc.4

- On a Mac with Apple silicon NotepadRR keeps about 8 MB less of its own code in resident memory. The functions that run at launch and while a document opens now lie side by side in the application. The memory that Activity Monitor shows stays the same. Intel Macs get the same order.
- Debian, Ubuntu, Fedora and openSUSE can take NotepadRR from a [signed package repository](https://github.com/0xymg/linux-packages#readme). New versions then come with the updates of the system.

## 1.0.0-rc.3

- NotepadRR runs on Linux with Wayland or X11, as a Debian or RPM package or an AppImage for arm64 and x86_64. The [guide](docs/guide.md#linux) lists the differences from the Mac.
- NotepadRR runs on Intel Macs with macOS 14 or later. They have their own disk image, and each app only offers updates for its own processor.
- NotepadRR starts with a blank text document when there are no tabs to restore. The welcome screen still appears in a new window and after you close the last tab.
- The status bar has the line and column on the left and the document details on the right. Length and line count have icons instead of labels, and messages appear only when there is something to say.
- Buttons, tabs and the status bar show their tooltips without a delay.
- The match a search selects is highlighted in yellow, also while the search field has the focus.
- An idle window needs about 30 MB instead of 130 MB and almost no processor time. To allow that, the caret stops blinking and stays visible after ten seconds without input.
- Opening a file from Finder or changing its tags no longer reports that it changed on disk, and large files can still be switched to full editing afterwards.
- Typing works after **Edit range** in files above 128 MB. The editor stayed read-only there.
- Undoing every change clears the unsaved mark, so closing the document no longer asks to save it.
- Large files need much less memory. A 100 MB file peaks at about 250 MB in full editing instead of 690, and a file with ten million empty lines at 130 MB instead of 1,900. Closing the last document now frees its memory.
- Find Next in a 100 MB document takes a few milliseconds and no extra memory. Before, every search copied the whole text first.
- **Replace All** no longer rebuilds the document. In a 100 MB file it needs about 20 MB of extra memory instead of 490. Undo and Redo are faster too, and **Undo** brings back the selection.
- Turning on word wrap in a 100 MB file takes 0.8 seconds instead of 1.2 and less than half the memory.
- Saving a UTF-8 or UTF-16 document no longer copies its text in memory. Keeping and restoring unsaved documents needs less memory as well.
- Opening a TypeScript, Swift, Kotlin, Ruby or Rust file no longer stops the window for up to a tenth of a second, and typing right after opening such a file is several times faster.
- Colors in SCSS, PHP, R, reStructuredText and many other languages appear several times faster, and typing colors only the lines that change. A 1 MB style sheet takes about 1.3 seconds of processor time instead of 10.5.
- Typing draws the window once for each key instead of twice.
- Typing in files up to 1 MB stays fast while VoiceOver or another accessibility tool is running.
- A statement such as `x++ /* note */` no longer freezes the editor in Vue, JSP, ASP, Twig, CFML, QML, Slim and Textile files.

## 1.0.0-rc.2

- Run `nrr` to open NotepadRR or bring it forward. Run `nrr .` to open the current folder in the workspace without adding a blank tab.
- On first launch from Applications, NotepadRR sets up `~/.local/bin/nrr` if no existing command is found. It leaves existing commands and shell configuration alone.
- Session loading and Metal setup can run in parallel. The editor reuses native menus and waits until needed to look up the keyboard layout. See the [measurements and test conditions](PERFORMANCE.md).
- The welcome screens now show the crab and pencil on a transparent background.

## 1.0.0-rc.1

- The Dock, welcome screen and Finder menu now show a larger crab holding a diagonal pencil. If you have the earlier RC1, [download the updated DMG](https://github.com/0xymg/notepadrr/releases/tag/v1.0.0-rc.1) and replace the app in Applications. The update checker treats both packages as the same version.
- When local recovery is unavailable, **Discard and Quit** checks every window again before closing. A new window, a changed tab or project, or a pending file operation cancels an outdated confirmation.

## 0.9.56

- With **Open external files in a new window** enabled, files delivered together by Finder share one new window. Cancelling **New File** leaves your windows alone.
- Switch between folder modes without losing the destination of your last saved copy.
- Import JavaScript themes with separate embedded and standalone styles. Standalone styles take priority, and embedded styles fill in missing categories.

## 0.9.55

- Drag **Style Configurator** by its title bar to see the text beneath it. It remembers its own position in each editor window. At narrow widths the language and style lists share a row above the preview.
- **Remember last used directory** now follows **Save a Copy As** without changing the open document. Preferences shows the remembered folder.
- Reopening files that already have tabs no longer creates an empty extra window when new-window routing is enabled.

## 0.9.54

- Turning off large-file restrictions keeps your chosen threshold for the next launch. Preferences shows save errors and reset confirmation below the controls.
- Opening a small, unmodified UTF-8 file in a browser no longer triggers a disk-change warning when macOS only updates its last-used metadata. The editor checks the bytes before accepting the new timestamp.
- Command-click keeps balanced parentheses and brackets in web addresses. Browser and default viewer errors now have separate messages in English and Turkish.

## 0.9.53

- Reopening Preferences brings the selected category back into view. You can still scroll through the list without changing the selection.
- Renaming a saved Run command keeps its shortcut even if another key conflicted at startup. Shortcut Mapper shows a warning for skipped keys and lists tab positions in Turkish when selected.

## 0.9.52

- If you launch NotepadRR from the installer, you can still edit and look up file associations. Open the installed copy to change defaults or set up Finder shortcuts.
- The [installation check](docs/guide.md#finder-integration) can now verify the exact version and build you installed and flag an older extension registration at the same path.

## 0.9.51

- Reopening a session no longer has to wait for another process to close an inherited copy of the lock file. A second writer still cannot open an active profile.
- When the release list contains only unrelated candidates or betas, an RC build now explains why no update applies. A failed change to draft recovery no longer triggers another update check.

## 0.9.50

- Finder now checks the same 394 built-in extensions as the editor, including uppercase filenames. The shortcut can recognize a supported file even when macOS has no type information for it.
- If Finder shortcuts disappear after an upgrade, the [installation check](docs/guide.md#finder-integration) reports which app copy macOS prefers for each extension.

## 0.9.49

- Draft recovery keeps the last usable copies if a window reports an invalid tab or file path. If turning recovery off was interrupted, turning it back on finishes clearing the old drafts first.
- Turkish labels now cover recovery status, restored tabs, window prompts, language selection and macro results. Custom language names stay as written.

## 0.9.48

- **Move Tab to New Window** carries the open document into the new window. Saved macro shortcuts work there too.
- The title bar makes room for translated menus. When the window is narrow, open **…** to reach the remaining commands.

## 0.9.47

- Update checks wait for the matching Apple Silicon DMG and checksum to finish uploading. If either is missing, a manual check explains why and offers Retry.
- The [distribution checks](docs/guide.md#notarizing-a-release) verify the app, Finder and Quick Look extension identities, versions and entitlements. Maintainers can sign the same prepared app they tested.
- A new offline upgrade test checks the CLI link, file type list, preferences, shortcuts and unsaved drafts across an app replacement and rollback.

## 0.9.46

- Find and Replace give the input fields a full row in narrow windows. Tab and Shift-Tab move between the visible search fields.
- Go To now reports the same byte position as the status bar in the paged viewer, including UTF-16 files with emoji.
- The Turkish interface has 180 more translations for dialogs, controls and status messages. Long preference labels can wrap.

## 0.9.45

- Enable **Preferences → Editing 1 → Enable virtual space** to place a caret past the end of a line. Click or press Right, then type or paste. The editor adds the spaces and your text in one edit.
- Choose **WYSIWYG**, **Invert**, **Black on white** or **No background color** in **Preferences → Print**. Print and PDF export share the same colors and page breaks.
- Turn on **Print formfeed as page break** to start a new page at each form feed in a report.

## 0.9.44

- Edit several parts of a large UTF-8 or UTF-16 file before saving. Use **Edit range**, jump to another page and press **⌘S** once to write all pending changes. [See the limits and recovery steps](docs/guide.md#monitoring-and-large-files).
- Search long lines with regular expressions. The scanner grows from 1 to 8 MiB when needed and handles wider bounded matches across pages.
- In Preferences, choose which features to limit in large files, set the draft recovery interval and optionally name untitled tabs from their first line.

## 0.9.43

- Copy full lines from Search Results, including whitespace. Copy file paths, open a group of files, wrap previews or clear results before each search.
- Include unsaved edits from this window in folder and project searches. Turn off **Prefer disk over open documents in this window** in **Preferences → Searching**. Disk replacements still skip open files.
- Record Copy, Cut and Paste in macros. Paste reads the current clipboard during playback. These actions also round-trip through Notepad++ shortcuts XML.
- Navigate to the next or previous bookmark, change tabs or focus the other split editor during a recording. If a target is missing or read-only, playback stops before making changes.

## 0.9.42

- Relink a Notepad++ session across Windows drives and network shares. Choose a Mac folder for each location or skip an unavailable share.
- Move back and forward through search results. Copy or remove a hit, a file group or a whole search without editing the source files.
- Select a print font, enable syntax colors and add custom headers or footers to printed pages and PDFs.
- Round-trip binary clipboard data as a visible data URL or choose **Paste Binary as Hex**.
- Drag the **Preferences** title bar to move the panel within the editor window.
- Import an [interface translation file](docs/examples/de.tsv) in General preferences. Missing translations fall back to English.

## 0.9.41

- Import completion APIs and Function List definitions from the **Language** menu. Browse overloads with **⌥⌘↑** and **⌥⌘↓**.
- Edit keyword groups, nesting, fold markers and colors in **Define your language…**, then exchange definitions as XML.
- Set caret, selection, gutter and change marker colors in **Style Configurator**. Review merged and unsupported entries before applying a theme.
- See the [93 reference languages and their highlighters](docs/language-coverage.md).

## 0.9.40

- Pick a default folder, set a large-file threshold or configure a synced settings folder. See the [preferences guide](docs/guide.md#desktop-preferences-in-0940).
- Open saved files in the default viewer or in one of five browsers. **Search → Search on Internet** sends the selection or current word to your chosen engine only when you invoke the command.
- **Settings → Edit Context Menus…** lets you arrange editor and tab commands separately. **Format → Random Case** works on Unicode text.
- Choose a backup destination under **Backup** and an HTTP proxy for update checks under **MISC.**

## 0.9.39

- **Edit range** opens the current page with its neighbors in UTF-8 and UTF-16 files above 128 MiB. Save writes the edited range and copies the rest byte for byte. The gutter shows absolute line numbers once the background scan finishes.
- **Replace in Files** and **Replace in Projects** can edit files above 32 MiB. **Find All in All Pages** also streams single-line patterns such as `ERROR.*timeout` above 64 MiB. See [search limits](docs/guide.md#monitoring-and-large-files).
- Monitor UTF-16 logs with a BOM. For Windows-1252 or Windows-1254, choose the encoding when opening the file, then press **⇧⌘Y**.

## 0.9.38

- **Search → Change History** shows saved lines in green and edits since the last save in amber. Jump through both kinds or clear the markers without losing Undo.
- Record a word selection and type over it. Replay selects the word at the new location even when its length changes.
- Map shortcuts to saved Run commands and tab positions 1–9. Run opens the command for review.
- Under **Settings**, validate, import or export a [supported subset of Notepad++ shortcuts.xml](docs/guide.md#notepad-shortcutsxml). Review the changes before applying them.

## 0.9.37

- Use numbered and named conditions in regex replacements. For example, find `(a)|(b)` and replace with `(?1X:Y)` to turn `ab` into `XY`.
- Extended mode understands binary, octal, decimal, hexadecimal and Unicode escapes. Search for `\x41` or `\u0041` to find `A`.
- F4 and ⇧F4 step through every match, even on a single result line. Choose one row per line or per hit in **Preferences → Searching**.
- Find in Files and Find in Projects offer Windows-1254 and Windows-1252 fallback decoding for non-paged files. See [search limits and byte preservation](docs/guide.md#search-encoding-and-results).
- Use **Search → Select and Find Next** (⌃F3) or **Previous** (⌃⇧F3) to reuse the selection or the word at the caret.

## 0.9.36

- Moving through long lines now uses the text index to calculate the cursor column. [See the benchmark](PERFORMANCE.md).
- Change History finds the next or previous edit from the cursor and keeps a separate index for retiring old entries when the history fills up.
- Canceling **Control-Tab** in tab order preserves the order of your recent documents.
- In narrow windows, Preferences uses a category menu, search tabs wrap and the status bar prioritizes the cursor position. More status labels are available in Turkish.

## 0.9.35

- Use **File → Print Settings…** for paper size, orientation, margins, line numbers and three fields each in the header and footer. Printing and PDF export share the layout. Both can output just your selection.
- Choose **Simple backup** for the last version or **Verbose backup** for a dated copy on each save. Existing backup users keep their version history.
- **File → Open Containing Folder** reveals the document in Finder, opens its folder as a workspace or shows that document’s backups.

See [saving, renaming and printing](docs/guide.md#saving-renaming-and-printing) for details.

## 0.9.34

- Run saved macros directly from **Macro**. In **Saved Macros…**, rename a recording to keep its shortcut or duplicate it under a new name.
- Use **File → Relink Session…** to reopen a moved project or bring a Windows Notepad++ session to your Mac. Point the old project folder at its local copy. The original session stays unchanged.
- Under **Language → Define your language… → Comment & Number**, define hexadecimal prefixes, units, ranges and decimal separators. Imported delimiter lists can now pair each opener with its own closing marker.

## 0.9.33

- Set a language, line ending, encoding and word wrap for new documents. Give individual languages their own tab width and choice of tabs or spaces.
- Keep tabs on one line, wrap them across rows or move them to the left. Choose how Control-Tab cycles through documents and whether hovering shows a preview.
- Adjust the caret width and blink rate, mark a column with a vertical guide, align wrapped lines and choose whether to scroll past the last line.

Open **Settings → Preferences…** (⌘,) to [configure the editor](docs/guide.md#appearance-and-editor-settings).

## 0.9.32

- **Find and Replace** remembers recent searches during this run. Swap the search and replacement fields, use separate direction buttons or stop after replacing one match.
- **Preferences → Auto-Completion** offers three custom character pairs and optional HTML and XML closing tags. Use **⌥⌘↑** and **⌥⌘↓** to browse local function signatures.
- **View → Move to Other View** opens an independent tab group. Drag tabs between groups, clone a document, resize the divider or choose **Rotate Views** to stack the editors. Hover over a filename to preview it. Hold Control and press Tab to switch by recent use.
- **Preferences → MISC. → File Status Auto-Detection** can refresh unmodified files in the background. The default is to show a warning and wait for your decision.
- This release introduced full-buffer editing up to 128 MiB, a 64 MiB search fallback and disk replacement up to 32 MiB. Version 0.9.39 adds streaming above those thresholds. See the [editor guide](docs/guide.md#monitoring-and-large-files) for memory and output limits.

## 0.9.29

- **Settings → Style Configurator** lets you change colors and text styles by language or import supported styles from a Notepad++ XML theme.
- **Settings → Shortcut Mapper** can replace, clear or restore shortcuts, including language and encoding commands.
- **Search → Find in Search Results** searches the documents from a previous search or just the matching lines. Navigate with **Previous results** and **Next results**.
- **View → Show Symbol** reveals line endings, invisible characters and wrap points without changing your document.
- Select a word to highlight occurrences in both views. Place the caret in an HTML or XML tag to locate its partner. Adjust both features under **Preferences → Highlighting**.

## 0.9.28 · Large files, hidden lines and Paste Special

- Jump to a line or search across pages in a classic Mac log. The viewer recognizes CR, LF and CRLF, including files that mix them. Byte offsets still refer to the original file.
- **View → Hide Lines** keeps a range collapsed when syntax highlighting refreshes. Edits above it move the range with the text.
- **Edit → Paste Special** reads HTML and RTF source in more encodings, including UTF-16 with a byte order mark and Turkish Windows-1254.

## 0.9.27 · Text direction and file formats

Choose **View → Text Direction RTL** or **Text Direction LTR** for the current tab. Switch back to **Automatic Text Direction** at any time. These controls leave the file contents unchanged.

The editor recognizes classic Mac files with CR line endings and preserves them on save. **Format → Convert to CR (Classic Mac)** also works on new documents. The encoding menu now includes GB2312 and TIS-620.

**File → Print Now** sends one copy to the default printer without opening a print panel. Use **Print…** to review the settings first. For bug reports, **Help → Debug Info…** shows a report you can review and copy.

## 0.9.26 · Selection and window controls

- Choose **Edit → Begin/End Select**, move the cursor and run the command again. The column variant selects a rectangle across lines.
- **Redact Selection** replaces selected characters with blocks. Hold Shift for dots. Undo and backups can still contain the original text.
- Open **View → Summary…** or click the length and line count in the status bar to copy document statistics.
- **Hide Lines** temporarily collapses selected rows. **Always on Top** pins a window. **F12** switches to a floating Post-It view. [See the controls and limits](docs/guide.md#selection-and-window-controls-in-0926).

## 0.9.25 · Editing shortcuts

- Select text and press **⌃⌥F3** to find the next occurrence without changing the Find dialog. Add **Shift** to search backwards.
- **Edit → Copy to Clipboard** copies a file name, its path or folder, or a list of names or paths for the current window.
- **Edit → Insert** adds the local date and time in short, long or custom format.
- **Edit → Paste Special** inserts HTML or RTF source and handles binary clipboard data. [See the byte-preserving workflow](docs/guide.md#editing-commands-in-0925).
- **Edit → Read-Only in NotepadRR** locks one tab or all eligible tabs in the current window.

## 0.9.24 · Languages and bookmarked lines

- Use **⌥⌘L** to try Scheme, Raku, Structured Text, Transact-SQL and 30 other new rule-based modes. Fortran has separate fixed-form and free-form modes. [See how language detection works](docs/guide.md#syntax-highlighting).
- Copy text, bookmark the lines you want to change and choose **Search → Bookmark → Paste to (Replace) Bookmarked Lines**. Each marked line gets the full clipboard text and keeps its original line ending.
- Open and save Ukrainian KOI8-U and Nordic ISO-8859-10 text. The editor checks that the selected encoding can preserve your characters before saving.

## 0.9.23 · Release preparation

The [compatibility checklist](docs/parity.md#second-review-before-100-rc1) lists remaining differences from Notepad++, including editing commands and view controls. Regular builds check for stable updates. Release candidates can also find later candidates for the same version. The [release guide](docs/guide.md#notarizing-a-release) covers packaging and distribution.

## 0.9.22 · Checksums and external commands

Use **Tools → SHA-256 → Generate from files…** to check downloaded files, or copy a checksum directly from selected text. MD5, SHA-1 and SHA-512 are available in the same menu.

Press **F5** to open **Run**. For a Finder shortcut, enter `/usr/bin/open -R $(FULL_CURRENT_PATH)`, name it **Reveal in Finder** and click **Save**. Choose it from **Run**, review the command and press Return. [See the command variables and examples](docs/guide.md#external-commands).

## 0.9.21 · Bring your workspace over

Open a Notepad++ session XML file with **File → Load Session…**. For Windows drive paths, choose **File → Relink Session…** and select the matching local folder. Use **File → Export Notepad++ Session…** to take your bookmarks, folds and view state back.

- **Language** adds AutoIt, COBOL, Inno Setup, Intel HEX and VHDL. User-defined XML languages can carry their own keyword colors, delimiters and folding rules.
- Press **Control-Space** inside a path to complete a file or folder. Press **⌥⌘I** inside a supported function call to see its parameters.
- **Edit** opens Clipboard History and Character Panel. Right-click a tab to give it a color. In **View**, link scrolling, change the zoom of each pane, fold a level or enter Distraction Free Mode.
- Open legacy files using the new **ISO-8859** and **DOS** menus. Turkish text can use ISO-8859-9, DOS-857 or Windows-1254.
- For Turkish menus, choose **Settings → Preferences → General → Interface language → Türkçe**. Some dialogs and status messages are still in English.

## 0.9.20 · Search, edit and protect files

- Press **⇧⌘I** to search as you type. In **Search**, highlight text in five colors, jump between matches or copy just one color. **Mark** can add bookmarks independently.
- Find repeated words with `(\w+)\h+\1` and replace them with `$1`. Record searches and editing commands in a macro and assign a shortcut in **⇧⌘M**.
- Press **⇧⌘C** to insert a column of text or numbers. Use **⌘D** to select another occurrence, **⌘/** to toggle line comments and **⌘J** to join lines.
- Use **Edit → Read-Only in NotepadRR** to lock a tab. Enable **Preferences → Backup → Keep a copy of the previous version** before editing important files. **Search → Change History** jumps between changed lines.
- Search large UTF-8 and BOM-marked UTF-16 files in pages. Choose **File → Edit Large File** to load an eligible file for editing. Multiple UTF-8 logs can follow changes in the background.

## 0.9.19 · Search large folders and clean up text

**Find in Files** and **Find in Projects** can now search past the old 4 MiB cutoff. For a large UTF-8 log, try a literal like `ERROR` or a bounded expression like `ERROR.{0,80}`. Open a result to jump to the matching page. The search summary reports skipped files. Version 0.9.39 adds streamed disk replacement above 32 MiB.

Use **File → Close Multiple Documents** to keep just your pinned tabs or close unchanged files. Sorting keeps pinned tabs on the left. **Lines → More Sort Options** handles case, line length and decimal commas. **Format** adds proper, sentence and inverted case.

See the [Notepad++ comparison](docs/parity.md) for remaining differences and the macOS features we intend to preserve.

## 0.9.18 · Sessions and Terminal

Choose **File → Save Session…** to keep a window’s file list and layout in a `.nrrsession` file. Open it later with **Load Session…** from File or the welcome screen. Right-click a tab and choose **Pin Tab** to keep it on the left. Local recovery also remembers split panes, Clone View and scroll positions.

Move NotepadRR to Applications, then choose **Settings → Install nrr Command…**. With `$HOME/.local/bin` on your PATH, try these commands.

```sh
nrr README.md gpui/src/main.rs
nrr --new-window .
nrr --goto 42:5 src/lib.rs
nrr --log server.log
nrr --session work.nrrsession
git diff | nrr -
```

See [the Terminal guide](docs/guide.md#terminal-command) for setup and [saved sessions](docs/guide.md#saved-sessions) for what the file contains.

## 0.9.17 · Edit repeated text

To turn *Ada Lovelace* into *LOVELACE, Ada*, open Replace (⌥⌘F), choose **Regular expression**, find `^(\w+)\h+(\w+)$` and replace with `\U\2\E, \1`. Use `\R` to match line breaks across Windows and Unix files.

For edits you prefer to record, choose **Macro → Run a Macro Multiple Times…**. Enter a count or run to the end of the file. One Undo reverses the batch.

**File → Open with Encoding** reads legacy text. Choose **Encoding → Convert to UTF-8** and use **Save a Copy As…** to keep a Unicode copy. The editor offers 53 output options including Windows-1254, Shift_JIS and GB18030. [Encoding details](docs/guide.md#character-encoding).

## 0.9.16 · Follow a log

Choose **File → Open Log…** to see the last 64 KiB of a UTF-8 or BOM-marked UTF-16 log. For an open file, press **⇧⌘Y** to start or stop monitoring. Pause to inspect an error, then resume to catch up, even after log rotation.

In a large file, press **⌘G** to jump to a line, page or byte offset. Page and offset jumps go directly to the target without scanning from the start. [Monitoring and large files](docs/guide.md#monitoring-and-large-files).

## 0.9.15 · Multiple windows and Clone View

Press **⇧⌘N** for a new window. Right-click a tab to move it to a new or existing window with its unsaved text, bookmarks and undo history. With local recovery enabled, **⌘Q** saves all windows together.

To edit two parts of one document side by side, choose **View → Clone to Other View**. Each pane has its own cursor and scroll position. Press **⌥⌘O** to switch sides and **⌥⌘2** to rejoin them. [Window and recovery details](docs/guide.md#multiple-windows-and-clone-view).

## 0.9.14 · Save, rename and print

Press **⌥⌘S** to save changes across editable tabs. Use **File → Save a Copy As…** to keep working on the original, or **Rename…** to change its name on disk. **⌘P** opens the macOS print panel. **File → Export as PDF…** creates a searchable PDF of your current text, including unsaved edits. See [file actions](docs/guide.md#saving-renaming-and-printing) for details.

## 0.9.13 · Choose default apps by extension

On the first launch of the installed app after this update, NotepadRR asks macOS to make it the default for `.txt`. macOS may ask you to confirm. NotepadRR remembers the attempt and respects later changes.

For other files, open **Settings → Preferences → File Association → Manage file associations…**. Search by extension or language, check the current app and choose **Set as Default…**. The confirmation lists extensions that share a macOS file type. [Learn more](docs/guide.md#default-editor).

## 0.9.12 · Preview text in Finder

Select a text file in Finder and press **Space**. Press **Space** again to close Quick Look. The bundled extension prepares plain text without launching the editor. It shows up to the first 128 KiB of a large file and marks the cutoff. See [Quick Look](docs/guide.md#quick-look) for supported formats and setup.

## 0.9.11 · Check for updates

NotepadRR checks [GitHub Releases](https://github.com/0xymg/notepadrr/releases) in the background on every launch. A newer stable version appears in a banner. Choose **View Release** to see the release notes and available downloads. You can also use **Settings → Check for Updates…** at any time.

## 0.9.10 · Open files from Finder

Select one or more text files in Finder, then right-click and choose **Open with NotepadRR**. The editor opens the selection in tabs, including CSV and TSV files. When updating, replace the entire app in Applications so Finder gets the matching extension. See [Finder integration](docs/guide.md#finder-integration) for setup.

## 0.9.9 · Switch files and follow search results

1. Open **View → Document List**. Click **Name** to sort open files without moving your tabs. Right-click the header to show paths.
2. Press **⌘F** and choose **Find All in All Opened Documents**. Fold the files you have finished reading. Press **F4** or **⇧F4** to move between hits.
3. In **Settings → Preferences → Searching**, choose whether the dialog should stay open after Find All. The [editor guide](docs/guide.md#appearance-and-editor-settings) also covers new document defaults, tab behavior and completion sources.

## 0.9.8 · Navigate a codebase

- Choose **File → Open Folder as Workspace…** to browse files on the left. Right-click a folder to search it, or use **Locate current file** to reveal the active document.
- Open **View → Document Map** on the right. Click the preview or drag the shaded area to scroll while keeping your selection.
- In a Project Panel, drag a file or virtual folder onto another folder or project. The files stay where they are on disk.

See [Folders and Document Map](docs/guide.md#folders-and-document-map) for refresh behavior and large-file limits.

## 0.9.7 · Open a Notepad++ workspace

1. Choose **View → Project → Project Panel 1**, then **Workspace → Open Workspace…**. To try the [example workspace](docs/examples/workspace.xml), open it from a local checkout.
2. Expand a project or folder and double-click a file. Right-click a folder to add files or move it within the tree. Each panel can hold a separate workspace.
3. Choose **Workspace → Find in Projects…** to search that panel, or **Workspace → Save As…** to write a new XML file.

The [workspace guide](docs/guide.md#project-panels-and-workspace-xml) explains Windows paths, virtual folders and importing a directory.

## 0.9.6 · Search across projects

1. Use **Workspace → Add New Project** and give your project a name. Select it, then use **Edit → Add Files…** or **Add Files from Directory…**.
2. Open **Search → Find in Projects…**, check the panels to include and enter a filter such as `*.rs;*.toml`. **Find All** lists matching lines below the editor.
3. Choose **Replace in Projects** to review the number of replacements before saving. The editor skips open files and checks for external edits before it writes.

For unsaved work, use **⌥⌘F → Replace All in All Opened Documents**. Undo works separately in each tab. [The editor guide](docs/guide.md#replacing-across-documents) explains the limits and which changes go directly to disk.

## 0.9.5 · Pull errors out of a log

1. Open an editable log in a fresh tab. Press **⌘F**, choose **Mark**, type `ERROR`, check **Bookmark line** and click **Mark All**.
2. Press **F2** to step through the marked lines. Use **Search → Bookmark → Copy Bookmarked Lines** to paste them into a scratch tab.
3. To filter the original tab in place, choose **Remove Unmarked Lines** from the same menu. **⌘Z** restores the text.

Bookmark All adds to existing bookmarks. [The bookmark guide](docs/guide.md#highlighting-incremental-search-and-bookmarks) covers selections, limits and mixed line endings.

## 0.9.4 · Try the language tools

1. Open **Language → Define your language…** and select **Import XML…**. Choose [tasks.xml](docs/examples/tasks.xml), enter `task` in **Function keyword** and save.
2. Open [build.tasks](docs/examples/build.tasks). The editor recognizes the extension. Press **⌥⌘J** to open the Function List and jump to `compile` or `test`.
3. Type `dep` on a new line. Select `depends` with the arrow keys and press Return. Use **Edit → Complete Word** if macOS reserves Control-Space for input sources.

Suggestions come from nearby words and local keyword lists. No language server or account is required. The [language tools guide](docs/guide.md#language-tools-in-094) explains XML compatibility and how to change the suggestion threshold.
