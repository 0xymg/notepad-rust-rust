# Editor guide

NotepadRR runs on Apple Silicon and Intel Macs with macOS 14 or newer, and on [Linux](#linux). This guide names the menus and keys of a Mac. Both app builds use the single line in [PRODUCT_NAME](../PRODUCT_NAME). To rename the app, edit that line, quit the previous build and rebuild the desired bundle. The executable, menus and window titles follow the new name. The GPUI bundle displays **NotepadRR** and uses **nrr** as its short name. The app identifier is `me.ymg.notepadrr`.

Before switching from `notepad-rust-rust.app`, save any unsaved tabs, quit the old app and disable its Finder extension to prevent duplicate menus. Install `NotepadRR.app` and enable its extension separately. The new app starts with fresh settings and session storage. Your previous profile stays on disk. If you used the old app as your default editor, select NotepadRR again.

### Before you upgrade

Save important files and quit the editor before upgrading. Existing users can copy `~/Library/Application Support/me.ymg.notepadrr` to a private backup location while the app is closed. The profile may contain unsaved text. Keep it out of issue reports.

If you see **Discard and Quit**, local recovery could not save your edits. Cancel and save your work if you want to keep it. If a document, project or window changes while the confirmation is open, the editor cancels the exit. Review all windows before quitting again.

### Terminal command

Homebrew links `nrr` when it installs the app. Without Homebrew, move **NotepadRR.app** to `/Applications` or `~/Applications`, then open it. NotepadRR creates a link at `~/.local/bin/nrr` on first launch. This step skips existing commands found in the app’s PATH, `~/.local/bin`, `/opt/homebrew/bin` or `/usr/local/bin`. It leaves shell startup files alone. Removing the link after setup keeps it uninstalled.

To reinstall, choose **Settings → Install nrr Command…** or run `/Applications/NotepadRR.app/Contents/MacOS/NotepadRR --cli --install`. Check with `command -v nrr` and `nrr --version`. If needed, add `export PATH="$HOME/.local/bin:$PATH"` to your shell startup file and open a new Terminal window.

| Command | Result |
| --- | --- |
| `nrr` | Launch NotepadRR or bring it to the front. |
| `nrr .` | Show the current folder in **Folder as Workspace**. Expand subfolders and open files as needed. |
| `nrr --help` or `nrr --version` | Print usage or version without launching the editor. |
| `nrr README.md "my notes.txt"` | Open existing files in tabs. Use `--` before names starting with a dash. |
| `nrr -n .` | Open the current folder as a workspace in another window. |
| `nrr -g 12:4 src/lib.rs` | Go to line 12, column 4. Both start at 1. Columns count Unicode characters. |
| `nrr --log app.log` | Monitor UTF-8 or BOM-marked UTF-16 logs. |
| `nrr --session work.nrrsession` | Load a saved session. |
| `nrr -` | Read up to 8 MiB of UTF-8 from standard input into an unsaved tab. |

Use `-n` or `--new-window` with any open command. A file already open in another window stays there. The command routes requests to the app through Launch Services and waits for receipt, then exits without waiting for edits. During handoff a private temporary file in the app profile holds the request, including piped text. It is removed on receipt or normal command exit. Unsaved tabs follow the usual local recovery setting.

```sh
git diff | nrr -
nrr --new-window --goto 42 gpui/src/main.rs
```

## Linux

NotepadRR runs on Wayland and X11 desktops with glibc 2.35 or later, such as Ubuntu 22.04, Debian 12 and Fedora 36. It draws with Vulkan or OpenGL ES. Without a graphics driver, as in some virtual machines, it draws in software. Vulkan software drivers are in `mesa-vulkan-drivers`.

- **Debian, Ubuntu, Fedora and openSUSE:** add the [package repository](https://github.com/0xymg/linux-packages#readme). Updates then come with those of your system. The next two ways install a single package.
- **Debian and Ubuntu:** install the package from the [release](https://github.com/0xymg/notepadrr/releases) with `sudo apt install ./NotepadRR-VERSION-linux-ARCH.deb`. It includes the `nrr` command.
- **Fedora and openSUSE:** run `sudo dnf install ./NotepadRR-VERSION-linux-ARCH.rpm`. On openSUSE, use `sudo zypper install --allow-unsigned-rpm` with the same file.
- **Homebrew:** run `brew install 0xymg/tap/notepadrr`.
- **Other distributions:** make the AppImage executable and run it. For the `nrr` command, choose **Settings → Install nrr Command…** and keep the AppImage where it is.

Ctrl takes the place of ⌘ and ⌃, and Alt that of ⌥. The menus and the Shortcut Mapper show the keys of your system. Some differ because desktops use them for themselves or have another custom.

| Command | Mac | Linux |
| --- | --- | --- |
| Replace | ⌥⌘F | Ctrl+H |
| Redo | ⇧⌘Z | Ctrl+Y or Ctrl+Shift+Z |
| Choose a language | ⌥⌘L | Ctrl+Alt+Shift+L |
| Compare the two editors | ⌥⌘D | Ctrl+Alt+Shift+D |
| Cycle through signatures | ⌥⌘↑ and ⌥⌘↓ | Ctrl+Shift+Up and Ctrl+Shift+Down |
| Find (Volatile) | ⌃⌥F3 | No default, set one in the Shortcut Mapper |
| Full screen | Green button | F11 |

Other differences from the Mac:

- Settings, sessions and recovered text are in `~/.local/share/notepadrr`, or in the folder of that name below `XDG_DATA_HOME`.
- There is one running editor for each user. Files from the file manager, `notepadrr` or `nrr` open in its active window. **Preferences → Multi-Instance & Date** can send them to a new one.
- The dialogs to open, save and print come from the desktop through `xdg-desktop-portal` and its backend, such as `xdg-desktop-portal-gtk`. Install them if NotepadRR reports that a dialog is unavailable. **Print Now** needs `lp` from CUPS.
- PDFs and printouts use DejaVu Sans Mono, Noto Sans Mono, Liberation Mono or DejaVu Sans.
- Your desktop decides which application opens a type of file. Choose NotepadRR in its settings, or right-click a file in the file manager and choose **Open With**. There are no counterparts to the Finder menus and Quick Look.
- **Always on Top** works on X11. Wayland leaves it to the menu of the title bar.
- The update check needs `curl` or `wget`. It waits for a release that has the AppImage for your processor, and its notice opens the page of that release. With the [package repository](https://github.com/0xymg/linux-packages#readme) the version then comes with the updates of your system. Replace a single package or the AppImage by hand.
- A change by another program can go unnoticed if it keeps the size of the file and follows the change before it within a few milliseconds. Linux stamps a file with the time of the last timer tick, which can lie up to 10 ms back.
- Emoji are black and white if DejaVu Sans is installed.

## Checksums

Choose **Tools** and then **MD5**, **SHA-1**, **SHA-256** or **SHA-512**. Each submenu offers the same three actions.

| Action | Input and output |
| --- | --- |
| Generate… | Type or paste up to 4 MiB of text. The result changes as you type. **Each line separately** produces one digest per line, up to 10,000 lines. A final newline does not create another line. |
| Generate from files… | Select up to 512 files. The editor reads their bytes in the background, including any BOM and original line endings. Each result includes the path. Close the dialog to stop reading. |
| Generate from selection into clipboard | Copies the digest of selected text. Multiple selections are joined in document order with one newline between them. An empty selection leaves the clipboard unchanged. |

Text and selections use UTF-8. To compare a download with the checksum published by its author, use **Generate from files…** and select the same algorithm. Unsaved edits are excluded from the file checksum.

## External commands

Open **Run → Run…** with **F5**. Enter the absolute path to the executable followed by arguments, or use **Browse…**. Enclose paths with spaces in quotes. Choose **Run** or press Return in the command field to launch it. The status bar reports completion or an error. Programs run without a terminal, with standard input and output disconnected.

- Reveal the saved document in Finder with `/usr/bin/open -R $(FULL_CURRENT_PATH)`.
- Open the saved file in TextEdit with `/usr/bin/open -a TextEdit $(FULL_CURRENT_PATH)`.
- Open the containing folder with `/usr/bin/open $(CURRENT_DIRECTORY)`.

| Variable | Value |
| --- | --- |
| `$(FULL_CURRENT_PATH)` | Full path of the saved file |
| `$(CURRENT_DIRECTORY)` | Parent folder and working directory |
| `$(FILE_NAME)` | Filename, including its extension |
| `$(NAME_PART)`, `$(EXT_PART)` | Filename stem and final suffix, including the dot |
| `$(CURRENT_LINE)`, `$(CURRENT_COLUMN)` | One-based editor position, relative to the visible page for paged files |

NotepadRR splits the command into arguments before inserting these values. Spaces inside a filename stay in the same argument. There is no implicit shell, pipe, glob or environment expansion. File variables require a saved document. Save edits first if you want another application to see them.

To keep a command, give it a unique name and click **Save**. It appears in the **Run** menu across windows. Selecting it opens the editable command for review. Choose **Save** to update it or **Remove** to delete it. Saving and loading a session never launch a program. Up to 32 templates are stored locally in `commands-v1.json` in the app profile, with a combined 64 KiB limit.

## Welcome and tabs

NotepadRR starts with your previous tabs or, if there are none, with a blank text document ready for typing. A file you open next takes the place of that document unless you have edited it.

Close the last tab with **⌘W** or its close button to go to the welcome screen. You can open a file or folder, pick one of the five most recent files, or reopen a closed file with **⇧⌘T**. A new window also starts with the welcome screen.

Double-click the empty part of the tab bar, including on the welcome screen, to create a plain text tab. **New File**, **⌘N** and **+** do the same thing. The suggested name is `Untitled 1.txt`, then `Untitled 2.txt` and so on. Choose a location and name when you save. The double-click preference for closing a document applies only to the tab itself.

With the Document Switcher enabled, hold **Control** and press **Tab** to preview a different document. Release Control to switch or press **Esc** to cancel. Switching the list to tab order and canceling a preview preserves the order of your recent documents.

The status bar shows the line, column and selection on the left, followed by messages. On the right are the font size, the length and line count behind their icons, indentation, word wrap, line ending, encoding, **INS** or **Read only**, and the language. As you narrow the window, it hides these from left to right and keeps the cursor position. Use the **Language** menu if the language button is hidden. In Find and Replace, tabs wrap onto another row and you can scroll sideways to reach the action buttons.

Buttons, tabs and the status bar show their tooltip at once. Rows in side panels and result lists wait until the pointer rests, so that a tooltip does not cover the next row.

## Saving, renaming and printing

| File menu command | What happens |
| --- | --- |
| **Save** (⌘S) | Writes the current tab using its chosen encoding. A new tab prompts for a filename. |
| **Save As…** (⇧⌘S) | Saves to an unused filename and switches the tab to that file. |
| **Save a Copy As…** | Writes the current text and encoding to an unused filename. The original tab keeps its path and unsaved changes. |
| **Save All** (⌥⌘S) | Saves modified, editable tabs in tab order. Untitled drafts prompt for a location. Both split panes stay in place. |
| **Rename…** | Renames the file in its current directory. Any unsaved changes remain in the editor. An untitled tab opens Save As instead. |
| **Open Containing Folder** | Reveal the document, open its parent in Finder or as a workspace, or show the document’s backup folder. |
| **Export as PDF…** | Writes a new PDF with selectable text and your print layout. |
| **Export Selection as PDF…** | Writes a PDF containing only the selected ranges and configured page labels. |
| **Print Settings…** | Opens the Print section of Preferences. |
| **Print Selection…** | Opens the system print panel for the selected text. |
| **Print…** (⌘P) | Opens the system print panel for the same document layout. |
| **Print Now** | Sends all pages to the default printer in a single copy without a confirmation dialog. |

Save All skips untouched blank tabs, locked tabs and read-only pages. Cancelling a dialog, a failed write or a revision conflict stops the remaining saves. Files already saved stay on disk. Project workspace XML has its own Save command.

**Edit → Read-Only in NotepadRR → Read-Only on Current Document** locks editing in this tab without changing permissions on disk. Unlock it to save changes to the original. **Save a Copy As…** is available for a locked, fully loaded document. **Search → Change History** jumps forward or backward through up to 8,192 changed lines in this tab, grouped by whether a save covered the edit. Next Change and Previous Change wrap through both groups. The gutter shows amber for lines touched since the last save and green for changes covered by the saved snapshot. Undo and Redo count as edits. Both views of a clone share the same markers. Clear Change History removes the markers and navigation entries without changing the text, saved revision, undo stack or bookmarks. Reloading resets this list.

**Preferences → Backup** controls what happens before Save or Save All overwrites a file. **None** is the default. **Simple backup** keeps the previous disk bytes in `latest.bak`. **Verbose backup** keeps a timestamped copy per save. Existing profiles with backup enabled keep verbose mode. Switching modes leaves existing backups in place. If copying fails, the save stops. A failed save does not replace the previous simple backup. An interrupted save or failed rotation can leave an additional timestamped copy.

By default, copies stay in the local profile. **Browse…** selects an existing directory and tests a write inside its private `NotepadRR Backups` subfolder. Choose a trusted location. If a cloud provider syncs that folder, it can also sync the contents of the backups. Picking a location leaves the backup mode unchanged. **Use default folder** switches back to the profile. Switching folders leaves previous copies in place. Select the previous directory again to browse them.

Copies are organized by source path. Each folder includes a hidden `.source` file identifying the original path. Use **File → Open Containing Folder → Show Backups for This File** to inspect copies for the current path. **Show Backups in Finder** under Backup opens the full collection, including older versions created before 0.9.35 and files saved under previous names. Open the backup in a separate tab and use **Save a Copy As…** to recover it to another path. Copies can contain sensitive data and are independent of draft recovery.

**File → Move to Trash…** asks for confirmation on a saved, unlocked file. Stop monitoring first. A changed file or an unsafe link cancels the move. Use Finder to recover a file from the Trash.

Rename checks for external edits and refuses linked or protected files and existing destinations. It updates recent files and references in open project panels. Save the affected project workspace to persist its new path. Both Rename and Save a Copy As are also in the Document List context menu.

Printing and PDF export capture the current text, including unsaved edits. The selection commands require at least one nonempty selection. They join separate ranges in document order with a line break when needed. Line numbers start at 1 in the output and skip wrapped continuations. Paged files cannot be printed or exported until opened in editable mode.

**Preferences → Print** defaults to A4 portrait, 10-point Menlo, wrapped lines, 15 mm side margins, 17 mm top and bottom margins and a centered page number in the footer. Choose A4 or US Letter, portrait or landscape, 6–24 pt text and 10–50 mm for each margin. The left, center and right fields in each header and footer can show the filename, full path, date, time, page number, page count or current page and total. Leave a field blank to omit it. Choose Menlo, Monaco, Courier or Helvetica. For a custom field, select **Custom text**, enter a template such as `{file} — {page}/{pages}` and choose **Apply custom text**. The other placeholders are `{path}`, `{date}` and `{time}`. Long labels are shortened to fit. The full path is opt-in and may reveal private folder names. The system print panel can scale the layout to fit a printer. **Reset print settings** leaves all other editor preferences alone.

Under **Color Options**, **Black on white** is the default. **No background color** uses syntax colors from the light theme on white paper. Existing profiles with syntax printing enabled use this mode. **WYSIWYG** uses the editor theme’s text, syntax and background colors in the document body. **Invert** reverses those RGB colors. Margins, line numbers, headers and footers stay on white paper. Print, Print Now, selection output and exported PDFs share these settings.

Enable **Print formfeed as page break** to treat U+000C as a page boundary. An immediately following CR, LF or CRLF belongs to that boundary. Consecutive form feeds leave a blank page between sections. A final form feed ends the current page without adding an empty last page. Page totals include manual breaks and automatic wrapping. These options leave the file unchanged.

## Updates

**Preferences → MISC. → Updater proxy** follows macOS network settings by default. To use an HTTP proxy for the HTTPS update request, enter a host and port such as `proxy.example.org:3128` and choose **Apply**. Credentials and URL prefixes are rejected. **Use system settings** removes the override. Use **Check for Updates…** to see a connection failure and retry. The setting affects the next request, including the first one after a restart.

Once preferences load on each launch, NotepadRR checks the latest public release on GitHub over HTTPS. The request contains no document text, file paths or account credentials. Editing and session recovery continue while the request runs. Automatic checks stay quiet unless a newer eligible version is available. GitHub answers 60 such requests an hour for one network address. Past that, the automatic check stays quiet and a manual one reports a failure until the hour is over. Regular builds follow stable releases. An RC build checks the 30 most recent releases for a newer stable version or a later candidate with the same major, minor and patch numbers. For example, 1.0.0-rc.1 can offer 1.0.0-rc.2 and 1.0.0. It ignores 1.1.0-rc.1.

Use **NotepadRR → Check for Updates…** in the macOS menu bar or **Settings → Check for Updates…** inside the window to see the result. If a check is already running, the command shows its progress. Choose **Retry** after a connection error, **View Release** to open the matching GitHub page, or **Dismiss** to close the banner. Download and installation are manual. If you installed NotepadRR with Homebrew, run `brew upgrade notepadrr` instead. It quits the editor, replaces the app and keeps your tabs and unsaved text. On Linux with the package repository, update your system instead.

If the list contains only betas or candidates for another version, a manual RC check reports that no compatible release was found. If a newer release lacks its Mac installer or checksum, wait for the upload to finish and choose **Retry**. Neither case interrupts startup.

For maintainers, publish a full [GitHub Release](https://github.com/0xymg/notepadrr/releases) with a version tag such as `v0.9.47` and upload both `NotepadRR-0.9.47-68-arm64-notarized.dmg` and the matching `.dmg.sha256` file, substituting the release version and build number. Upload the same pair ending in `-x86_64-notarized.dmg` for Intel Macs. For Linux, upload everything that [`scripts/package-linux.sh`](#building-linux-packages) writes for both processors. The editor there looks for its AppImage and the checksum. The checker waits for a nonempty uploaded pair with the same build and version for the processor it was built for. Local and intermediate signed images do not trigger a banner. This checks availability only. Verify the downloaded image separately. The checker accepts tags with or without a leading `v` and ignores drafts. Mark a candidate such as `v1.0.0-rc.1` as a prerelease on GitHub. Publish a stable version with a matching numeric tag and the prerelease flag off. The Releases button provides a manual link if the check fails or no release exists. Pushing a commit or a tag alone does not trigger a notification.

Then raise `version` and every `sha256` in the [Homebrew tap](https://github.com/0xymg/homebrew-tap/blob/main/Casks/notepadrr.rb), so that `brew upgrade` finds the release. Publish the Debian and RPM packages in [their repositories](#building-linux-packages).

## Finder integration

The Finder extension includes the editor's built-in filename extensions. It checks them without opening the selected files, then falls back to macOS text types and known names such as `Makefile`. Selecting a folder or mixing a text file with an unsupported file hides the command. Custom language definitions in your editor profile do not change the bundled list.

If shortcuts disappear after an upgrade, run `python3 scripts/check-installation.py` from the project directory in Terminal. Optionally pass the installed app path. The check verifies the bundle and reports the preferred Finder and Quick Look registrations and any additional copies. It changes no settings. A connection error leaves registration unverified.

To check a specific installation, run `python3 scripts/check-installation.py --expect 1.0.0 85` with the release and build you copied. The check stops if a different build is installed. It also reports an outdated extension version when PlugInKit supplies one. A second registration alone is informational if the correct copy is preferred.

If you open NotepadRR from its disk image, a read-only volume or a temporary macOS App Translocation folder, choose **Continue Editing** to use the editor. You can search file associations and see current defaults. To change them or configure Finder, copy the app to Applications, quit the temporary copy, eject the installer and open the installed copy.

If the preferred path starts with `/Volumes/NotepadRR`, macOS selected the copy on the installer. This can happen even when both extensions appear enabled.

1. Once copying finishes, eject the mounted NotepadRR installers in Finder. Open `/Applications/NotepadRR.app`.
2. If the menus are still missing, open **System Settings → General → Login Items & Extensions → By App** and click ⓘ beside **NotepadRR**. Switch **File Provider** off and back on, then click **Done**. Earlier versions may call it **Finder**. Leave Quick Look enabled.
3. Run the check again. Right-click a folder background for **New File** and a single TXT or CSV for **Open with NotepadRR**. Press Space on a text file to check the preview.

Run `scripts/package-dmg.sh` to create a disk image for the processor of your Mac, or [name the other one](#building-for-another-processor). Drag the app onto the Applications shortcut, eject the disk image and start the installed app. By default the app and both extensions are locally signed. For distribution, see [Notarizing a release](#notarizing-a-release).

On first launch from Applications after installing or upgrading to 0.9.13, NotepadRR requests the plain text association from macOS once. If Finder shortcuts are enabled and NotepadRR is already your default text editor, the setup sheet stays hidden, even on first launch. Otherwise **Welcome to NotepadRR** introduces two independent settings.

- **Finder shortcuts → Open Settings…** opens the macOS extension controls. Enable NotepadRR under File Providers, then switch back to the editor. A green check appears when Finder reports that the extension is enabled.
- **Default text editor → Set as Default** asks macOS to open plain text files with NotepadRR. Confirm if macOS asks. Leave this option alone to keep your current editor.

**Start Editing** or Escape closes the welcome screen without changing either setting. On later launches, the editor only shows a reminder if the Finder extension is off or missing. **Not Now** dismisses that reminder until the next launch. If the extension is missing, reinstall the complete app from the disk image.

**Open with NotepadRR** in the Finder extension sends the selected paths to the editor using a temporary named pasteboard. The launch URL carries a one-time identifier. The editor accepts the selection for up to 60 seconds and releases it on receipt. The extension leaves the general clipboard alone. macOS may still ask the editor for access to a protected folder.

After an update, quit the previous app and replace the entire bundle in Applications. Eject the installer, launch the installed copy, then try the shortcut on a sample CSV. If Finder still shows the old permission alert, relaunch Finder. Use **File → Open…** (⌘O) to pick the file directly.

**Open With** works independently of the extension. Select text files and choose NotepadRR from the standard Finder menu. A new launch waits for session recovery, then opens the files in tabs. Selecting a file already open activates its tab and keeps unsaved changes.

The Finder context menu section shows whether macOS enabled the extension. Click **Manage Finder Extensions…** to open System Settings. On macOS 27, go to **General → Login Items & Extensions → By App**, click ⓘ next to **NotepadRR**, enable **File Provider** and click **Done**. Earlier versions may call this setting **Finder**. Switch back to NotepadRR to refresh the status, or click **Refresh**. The standard Open With menu and the default editor setting also work with the extension off.

Try the menu in a local folder. If it is missing, check that you launched the copy in Applications, ejected the installer and enabled that copy's extension. You can inspect registration with `pluginkit -mAvv -i me.ymg.notepadrr.finder`.

| Right-click target | Action |
| --- | --- |
| Empty space in a Finder folder | **New File → Text File** suggests `Untitled.txt`. |
| Empty space in a Finder folder | **New File → Rich Text Document** creates a valid `.rtf` and opens it in your system RTF editor. |
| Empty space in a Finder folder | **New File → Blank Document** suggests `Untitled` without an extension. |
| One or more recognized text or source files | **Open with NotepadRR** opens the selection in tabs. |

The save dialog starts in the clicked folder. Choose an unused name and confirm to create the file. The editor will not overwrite an existing file from this menu. Text and blank files open in NotepadRR. The extension requests menus for folders under the filesystem root. It does not scan directories, read document contents or apply badges.

### Default editor

NotepadRR requests the `.txt` default once from the installed copy in **Applications** or **~/Applications**. If prompted by macOS, confirm or decline. After that, changing the default in Finder or declining the request prevents another automatic attempt. The welcome sheet still offers a manual retry.

1. Open **Settings → Preferences → File Association → Manage file associations…**.
2. Search for a suffix such as `.csv` or a language such as **Rust**. The list includes 394 built-in extensions and any extensions from your user-defined languages. The current default app appears beside each extension.
3. Choose **Set as Default…** on the desired row and check the affected extensions before confirming. The list refreshes when macOS responds.

macOS assigns defaults by file type. For example, `.md` and `.markdown` can share a default, as can `.txt` and `.text`. A filename such as `Makefile` has no extension to assign. For ambiguous extensions such as `.ts`, NotepadRR targets a text type when available. Other formats using the same suffix can still open in their own apps.

To switch to a different app, select a representative file in Finder, press ⌘I, choose the app under **Open with** and click **Change All**.

### Quick Look

Select a file in Finder and press **Space** to preview it. Press **Space** again to close the preview. Quick Look works independently of the Finder context menu and your default editor. macOS chooses the preview provider for each file type. If needed, check **System Settings → General → Login Items & Extensions → Quick Look** for **NotepadRR Quick Look**.

The extension supports plain text, logs, Markdown, CSV, TSV, JSON, XML, YAML, TOML and common source files. It displays the saved text, including markup, without starting the editor. It reads up to 128 KiB plus one byte to detect truncation. Open the file to read beyond the cutoff. UTF-8, UTF-16 and UTF-32 with a byte order mark, and a Windows-1252 fallback for unmarked text are supported.

After building the app, run `scripts/test-quicklook.sh` to check the provider and measure warm file reads and decoding. The timings exclude launching the extension and rendering the Finder window.

## Notarizing a release

Set the full version in `gpui/Cargo.toml`, refresh its package entry in `gpui/Cargo.lock` and increase the build number in `scripts/package-gpui.sh` for every distributed build. The package script accepts `X.Y.Z` and `X.Y.Z-rc.N`. The app and both extensions use the numeric portion for [CFBundleShortVersionString](https://developer.apple.com/documentation/bundleresources/information-property-list/cfbundleshortversionstring). The custom `NRRReleaseVersion` key, CLI, update check and DMG filename retain the complete version. Run `scripts/package-gpui.sh` and `scripts/test-cli.sh` before signing. Confirm the full version with `nrr --version` after installing the intended build.

Set `NRR_ORDER=1` for the build of a release, as in the commands below. The packager then builds a second copy that counts the calls of its functions. It starts that copy three times, opens and edits a 100 MiB and a 1 MiB document in it, and links the application with the functions that ran side by side. On Apple silicon they share about 290 pages of 16 KiB instead of 1,000. Measured there, about 8 MiB less of the code stays in memory. This takes about five more minutes and needs a desktop session. The windows stay above others and leave the keyboard alone. The counting build stays in `target/order-build`. Without the variable the application is linked in the order of its object files and works the same. `scripts/notarize.sh` says so when it builds a release that way. Linux packages are not ordered.

Use a Mac with one valid **Developer ID Application** identity and its private key for your team. Run `security find-identity -v -p codesigning` to check availability. A local build does not require these credentials.

```sh
NRR_ORDER=1 scripts/notarize.sh TEAM_ID
# The image for Intel Macs
NRR_ARCH=x86_64 NRR_ORDER=1 scripts/notarize.sh TEAM_ID
# To use a different existing notarytool keychain profile
NRR_ORDER=1 scripts/notarize.sh TEAM_ID PROFILE_NAME
# Reuse a trusted local build that passed the checks below and was made with NRR_ORDER=1
scripts/notarize.sh TEAM_ID PROFILE_NAME --prepared-app /path/to/NotepadRR.app
```

Replace `TEAM_ID` with the ten-character team identifier. The default profile is `notepadrr`. If unavailable, the script offers interactive setup with your Apple Account email and an app-specific password. Enter that password only at the secure notarytool prompt. Press Return at the email prompt to stop without updating the profile.

The script signs both embedded extensions and the app with hardened runtime and secure timestamps, signs the DMG and checks the app signature inside a read-only mount. It sends the signed DMG to Apple and records the submission under `target/notary/`. The `-signed.dmg` is an intermediate artifact. Distribute the `-notarized.dmg` in `dist/` after the script reports success. Its SHA-256 checksum covers the stapled image.

The prepared app must match the current project version, build, architecture, identifiers and entitlements. Use only a trusted build you produced. The packager signs a staging copy and leaves the original in place. To repeat the release checks on a downloaded image, place the checksum beside it and run the following command from the project root.

```sh
bash scripts/verify-release.sh /path/to/NotepadRR-0.9.47-68-arm64-notarized.dmg TEAM_ID
```

The check compares the filename and checksum, validates the outer signature, ticket and Gatekeeper assessment, mounts the image read-only and verifies both extensions and the app. It does not open the editor.

Rehearse an upgrade with two trusted bundles in a temporary directory. The test uses a disposable home for the CLI and the current Rust recovery store for both profile snapshots. It preserves the edited profile separately, restores the old app and original profile, then switches back to the candidate and checks the newer edits. Live Finder registration, user defaults and graphical session restoration need a separate Mac test.

```sh
NRR_UPGRADE_FROM=/path/to/previous/NotepadRR.app \
NRR_UPGRADE_TO=/path/to/candidate/NotepadRR.app \
cargo test --locked --test upgrade -- --ignored
```

If a submission is interrupted, check its ID with `xcrun notarytool info SUBMISSION_ID --keychain-profile PROFILE_NAME`. For rejected submissions, use `xcrun notarytool log` with the same arguments. See [Apple’s distribution guide](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution).

## GPUI Kit 1.0.0

The new editor lives in `gpui/`. Use stable Rust, Python 3, full Xcode and Apple's Metal toolchain. With the dependencies cached, run these commands from the project root.

```sh
scripts/package-gpui.sh
open "dist/gpui/$(cat PRODUCT_NAME).app"
```

For a fresh machine, run the following once before packaging. The fetch uses registry sources. The first scripted build resolves the five local overrides in the lockfile. Subsequent builds use `--locked` and run offline.

```sh
xcodebuild -downloadComponent MetalToolchain
xcrun metal --version
cargo fetch --manifest-path gpui/Cargo.toml --target "$(rustc --print host-tuple)" --target x86_64-unknown-linux-gnu
scripts/gpui.sh build
```

The lockfile and the overrides describe macOS and Linux together. That is why the fetch names a target of the other system, too.

The manifest pins GPUI Kit to exactly 1.0.0. It supplies Editor and EditorState through GPUI Component 1.0.0 and uses GPUI 0.3.0. The stable Rust build uses disposable copies of gpui, gpui_platform_apple, gpui_platform_macos, gpui_platform_linux, gpui-base and gpui-component under `target/gpui-compat`. The staged gpui-base reconnects editor events after a tab move and mirrors edits into the second view. The staged gpui-component exposes both highlighter factories. The build script supplies a GraphQL query, enables the correct EJS and ERB injections and handles heading colors for Syntect. The script substitutes stable equivalents for DropGuard and map_or_default and precompiles shaders with Metal. The registry sources and GPUI Kit remain unchanged. Use scripts/gpui.sh for GPUI builds, tests and Clippy so Cargo uses these overrides.

For an existing checkout with the generated overrides, fetch new dependencies with the checked-in lockfile. Version 0.8.0 locks `cc` to 1.2.67 to satisfy both Tree-sitter and the SQL grammar.

```sh
cargo fetch --locked --manifest-path gpui/Cargo.toml --config "$PWD/target/gpui-compat/config.toml" --target "$(rustc --print host-tuple)" --target x86_64-unknown-linux-gnu
scripts/gpui.sh test --locked
```

### Building for another processor

Apple Silicon and Intel Macs have separate builds, so nobody downloads code for a processor they do not have. The scripts build for the Mac they run on. To build for Intel Macs on Apple Silicon, install the Rust library and the dependencies for that target once. Rosetta runs the result.

```sh
softwareupdate --install-rosetta
rustup target add x86_64-apple-darwin
cargo fetch --locked --manifest-path gpui/Cargo.toml --config "$PWD/target/gpui-compat/config.toml" --target x86_64-apple-darwin
```

Then set `NRR_ARCH` to `x86_64` for the packaging scripts. The app goes to `dist/gpui-x86_64`.

```sh
NRR_ARCH=x86_64 scripts/package-dmg.sh
scripts/gpui.sh test --locked --target x86_64-apple-darwin
NRR_TEST_APP=dist/gpui-x86_64/NotepadRR.app scripts/test-finder.sh
```

Rosetta checks the code but not the graphics driver. Try a release on an Intel Mac before publishing it.

By default the build uses a staged offline cache if `target/gpui-cargo/registry/index` exists. To use the standard Cargo cache after fetching there, run `CARGO_HOME="$HOME/.cargo" scripts/package-gpui.sh`.

The first window prepares Metal pipelines in parallel with AppKit startup. If the worker has no finished result for the chosen GPU, GPUI performs setup on the window thread. To build with synchronous setup, run `RSPAD_PARALLEL_METAL=0 scripts/package-gpui.sh`. Run the usual packaging command again to restore the default. See [launch measurements](../PERFORMANCE.md) for timings and scope.

- Use ⌘N/O/S/W, ⇧⌘S and Control-Tab for documents. Use ⌘F and ⌥⌘F for search and replacement. Toggle wrap with ⌥⌘W. Fold and unfold with ⌥⌘[ and ⌥⌘].
- Save checks the original file revision. Save and Save As use the encoding shown in the status bar. Save As requires an unused filename. The AppKit bundle retains its original profile and recovery history.
- Local recovery is on by default. Draft text is stored in plain text under `~/Library/Application Support/me.ymg.notepadrr`, with a private directory and owner-only files. Normal checkpoints retain one older generation. File → Toggle Local Recovery removes both checkpoints when turned off. Damaged records moved aside during recovery may remain in the profile.
- If an interruption prevents cleanup, turning recovery back on removes any remaining checkpoints before accepting new ones. While recovery is off, late writes cannot recreate them. If a window reports an invalid active tab or a relative file path, the editor keeps both existing copies. Save your documents directly if the status bar reports a recovery failure.
- With draft recovery on, the editor schedules a checkpoint after 750 ms of inactivity or, by default, five seconds of continuous edits. **Preferences → Backup** lets you set the continuous editing interval to 1, 5, 10, 30 or 60 seconds. Quitting with ⌘Q or closing the last window flushes the current state. Closing a dirty tab and choosing Discard removes that draft. Keep a saved copy of important work. A crash can lose changes since the last completed write.
- Restoring a draft retains its original encoding and on-disk revision. If another program changed the file, use Save As for whole documents. For ranges, see the precautions below. Unmodified tabs reopen from disk. A second process cannot write the same recovery profile.
- UTF-8 and BOM-marked UTF-16 files of 10 MiB or more and files with lines reaching 256 KiB use a read-only viewer with 64 KiB pages. Use ⌘[ and ⌘] for previous and next, ⇧⌘B and ⇧⌘E for first and last. The gutter uses the loaded text. Choose Current page only in Find to restrict a search. Use File → Reload from Disk after an external change.

### Building Linux packages

First [build the editor](../README.md#build-on-linux) on the oldest system that should run the packages. They need its version of glibc or a later one. The releases come from Ubuntu 22.04, where the packages need these tools:

```sh
sudo apt install curl desktop-file-utils dpkg-dev librsvg2-bin patchelf rpm squashfs-tools
scripts/package-linux.sh
```

The script writes a Debian package, an RPM package, an AppImage and their checksums to `dist`. It downloads the [AppImage runtime](https://github.com/AppImage/type2-runtime) and verifies it. The AppImage has its own copies of the keyboard libraries of X11, which some Wayland desktops lack.

To build for another processor, set `NRR_ARCH` to `x86_64` or `arm64`. That takes its Rust target, C compiler and libraries, on arm64 for example:

```sh
rustup target add x86_64-unknown-linux-gnu
sudo dpkg --add-architecture amd64 # and an apt source for amd64
sudo apt install gcc-x86-64-linux-gnu libfontconfig-dev:amd64 libxcb1-dev:amd64 libxkbcommon-x11-dev:amd64
cargo fetch --locked --manifest-path gpui/Cargo.toml --config "$PWD/target/gpui-compat/config.toml" --target x86_64-unknown-linux-gnu
NRR_ARCH=x86_64 scripts/package-linux.sh
```

`scripts/package-linux.sh --diagnostics` builds a separate copy for tests, which keeps its data beside the program.

`scripts/linux-repository.sh` turns the packages into repositories for `apt`, `dnf` and `zypper`, signed with your GPG key. It needs `apt-utils`, `createrepo-c`, `gpg` and `rpm`. Give it the name of the key, the address where people will find the folder, a new folder and the packages. Use the key of the last release: the files on people's systems name it, and `apt` refuses a repository that another key signed. Pass the packages of one version for both processors. The script takes every file it gets, and `dist` keeps older versions:

```sh
scripts/linux-repository.sh KEY https://0xymg.github.io/linux-packages target/linux-repository dist/NotepadRR-VERSION-BUILD-linux-*.{deb,rpm}
```

A web server can offer the folder as it is. It has one file for each kind of system: `notepadrr.sources` belongs in `/etc/apt/sources.list.d` and `notepadrr.repo` in `/etc/yum.repos.d`, or give its address to `zypper addrepo`.

The releases are in [linux-packages](https://github.com/0xymg/linux-packages). Its branch `gh-pages` is the website. To publish a version, replace the folder there. The branch keeps a single commit, as the packages of a version take about 75 MB. A new clone commits with your global Git identity, so set the one you publish with first:

```sh
git clone --branch gh-pages https://github.com/0xymg/linux-packages.git target/linux-packages
cd target/linux-packages
rm -rf apt rpm
cp -R ../linux-repository/. .
git add --all
git commit --amend --reset-author -m "Offer NotepadRR VERSION"
git push --force
```

### Monitoring and large files

NotepadRR checks open files in the background about every two seconds. An exclamation mark on a tab indicates an external change or an inaccessible file. Choose **Preferences → MISC. → File Status Auto-Detection → Update unmodified files silently** to reload clean tabs automatically. You can also scroll to the end after each refresh. With that option off, the editor tries to retain your cursor and scroll position. A missing file, modified buffer or cloned document keeps its contents and displays a warning. Monitoring has its own refresh cycle.

To change a paged document, stop monitoring and choose **File → Edit Large File**. The editor checks the disk revision. Up to 128 MiB on disk, it loads the whole file in the background with a 192 MiB decoded limit. Saving in this mode also checks the encoded size.

For larger UTF-8 and UTF-16 files, **Edit range** opens the selected page and one neighbor on each side. A multi-page search result can cover up to 15 selected pages. The original BOM and encoding stay in place. Keep the edited range under 4 MiB in both UTF-8 and the disk encoding. Use Previous, Next, First, Last or Go to Page to move without saving. The editor keeps up to 128 other edited ranges with a combined 16 MiB of UTF-8 text. Save to free that space. Returning to an edited range restores its text. One Undo reverts the edits made before leaving that range. Draft recovery includes pending ranges when enabled.

Page numbers refer to the original file until you save. Save before jumping by line or byte or searching All Pages. **⌘S** commits all ranges together. If another program changes the original, the editor refuses to overwrite it. Keep the tab open and copy your edited text to another document before reloading. If the disk revision has changed, moving to another range also requires the original revision.

Save streams unchanged bytes around the edited ranges to a temporary file in the same folder and checks the disk version again before replacing the original. Leave space for a full copy plus any configured backup. Save As and Save a Copy are unavailable in range mode. Search the file again after saving because offsets may have changed.

**File → Open Log…** opens the latest 64 KiB of a UTF-8 or BOM-marked UTF-16 log. For an unmarked UTF-16 LE or BE, Windows-1252 or Windows-1254 file, open it with the matching encoding first, then turn on monitoring. **View → Monitoring (tail -f)**, the radio icon on the toolbar and **⇧⌘Y** toggle monitoring for the current file. Save any local edits first. Monitoring uses a read-only snapshot and clears editor undo history.

Every live log in the window checks for changes about every half second, including background tabs. It follows the file path through truncation and rotation. If the file temporarily disappears or becomes unreadable, the last good text stays on screen while the editor retries. A partial UTF-8 character, UTF-16 code unit or surrogate pair at the end appears once the remaining bytes arrive. A busy log can advance by more than one screen between checks. Use the original file to inspect earlier output.

| Control | Behavior |
| --- | --- |
| **Pause** | Freeze the current text. Selecting text, opening Find or Go To, and paging also pause monitoring. |
| **Resume** | Return to the latest output. Switching back to a live tab also catches up with the file. |
| **Stop** | Reload the file using the normal editor size limits. Large files stay in the paged viewer. |

Press **⌘G** in the read-only viewer or click the page indicator. **Page** counts from 1. **Offset** counts bytes from 0, including any BOM. Offsets inside the BOM, a UTF-8 character, a UTF-16 code unit or surrogate pair, or a CRLF pair are rejected. The status bar shows the absolute byte offset and file size. It starts with page-local coordinates and computes the file line number in the background when the page settles. While following a log it keeps page-local coordinates. The gutter switches to file line numbers when the background count finishes. Columns stay relative to the loaded text. **Line** scans for CR, LF and CRLF boundaries in the background. The viewer, log tail and all-pages search display a lone CR as LF and keep CRLF together. A line break across a page boundary counts once. Use LF to search for a classic Mac line break in a page. These display changes preserve disk byte offsets and leave the file untouched. Press Escape to cancel the scan. A search result belongs to the revision that produced it. Run the search again if the file changed.

### Window and document controls in 0.9.1

The app draws the macOS window controls in the menu row. Drag the empty title area to move the window. Green toggles full screen, and Option-clicking it zooms the window. The grouped toolbar and document tabs each have their own row. Use View → Toggle Toolbar to recover space.

Window lists the open tabs and provides navigation, movement and sorting commands. Use Window → Windows… (⇧⌘L) for the document list. Click a column to preview the order, click again to reverse it and choose Sort Tabs to apply it. Pinned tabs stay on the left in both sort directions. Each group sorts independently. The active document stays selected in the editor. Size is measured in bytes of editor text or the total file size for paged files. Modified shows the disk timestamp at the last load or save in UTC.

Double-click a row or press Return on a single selection to activate it. Use ⌘-click to toggle rows, Shift to extend a selection, the arrow keys to navigate or ⌘A to select all. Save and Close process the selection in list order. Each modified tab prompts separately on close. Cancel stops the remaining operations. Earlier saves and closes stay in effect.

### Appearance and editor settings

Choose **Settings → Preferences → General → Interface language → Türkçe** to switch the main menus, toolbar tips, welcome screen, core preferences and search controls to Turkish. Return through **Ayarlar → Tercihler → Genel → Arayüz dili → English**. This changes neither syntax mode nor encoding. Some secondary dialogs, system prompts and status text remain in English.

**Import language TSV…** installs one custom interface language. Keep one literal `{}` in translated prompts such as `Enter a page from 1 to {}`. The editor inserts the current limit there and falls back to English if the placeholder is missing or repeated. Start with the [German sample](examples/de.tsv). Each UTF-8 line contains an English label, a tab and its translation. Preserve any shortcut suffix. Each label or translation can occupy up to 1,024 bytes and the complete file up to 256 KiB. Missing keys display in English. Duplicate keys and invalid rows abort the import. Switch back to **Custom** after trying a built-in language. Importing another file replaces the custom language.

Open Settings → Preferences… (⌘,) or click the toolbar gear. Drag the title bar to move Preferences within the editor. Each window remembers the position until it closes. Select a category on the left or use the category menu at the top in narrow windows. Most changes apply immediately. **New Document** sets the language, line ending, encoding and word wrap for future blank tabs. It leaves open files and restored drafts alone. Click Close or press Escape to return. **General → Reset preferences** restores the defaults, including the recent file limit. Reducing the limit trims the list immediately. Recovery and custom shortcuts are managed separately.

Drag the title bar of **Settings → Style Configurator…** to reposition it within the editor. Each window remembers the position independently of Preferences until you close the window. In the dialog, choose Global Styles or a built-in language, then Default Style or a token such as Comment. Enter six hex digits for each color, or leave a color blank to inherit it. Preview bold, italic, underline and strikethrough. Under **Global Styles**, choose the caret, selection, current line, white space, line number margin, saved and modified change markers, vertical edge or smart highlighting to edit its colors. **Apply styles** writes `styles-v1.json` and refreshes the other windows. Closing the dialog discards pending style edits. Theme, font and size changes take effect immediately.

**Import theme XML…** reads Notepad++ XML themes up to 2 MiB in UTF-8 or UTF-16 with a byte order mark. It maps the default style and recognized lexer styles into the available token categories. Several source styles can map to one category. Review **Unmapped or merged** for skipped widgets, font families, sizes and styles that share a token category. The first matching style wins within a category. JavaScript uses standalone lexer styles first and falls back to embedded styles for missing categories. Font family and size remain editor-wide. Check the preview before applying, as applying an import replaces your saved styles.

**Settings → Shortcut Mapper…** filters commands by name or key. Click a command to replace its bindings or choose **Add** to keep the defaults and assign an alternate. Use a Command or Control combination or a function key from F1 through F24. Escape cancels capture. Clear a conflicting assignment before reusing a shortcut. **Clear** removes the bindings and **Reset** restores the defaults. Mappings persist in `shortcuts-v1.json`. Saved macros use their own shortcut controls. **Window → Activate Tab 1** through **Activate Tab 9** refer to positions in the window receiving the shortcut. A missing position does nothing. Next Tab and Previous Tab are also available. Under Run, assigning a key to a named command opens the command for review. Rename keeps the key and deleting the command removes it from all open windows. If a saved shortcut conflicts at startup, Shortcut Mapper displays a warning. Editing a named Run command preserves unrelated skipped assignments on disk. Saving a new key mapping writes the active set.

### Desktop preferences in 0.9.40

Open **Settings → Preferences…**. Buttons and checkboxes take effect immediately. Finish text fields with **Apply**. **General → Reset preferences** restores local defaults for these options and disconnects a synced folder. It leaves backup copies and the portable file in place.

| Page | How to use it |
| --- | --- |
| Default Directory | For Open, Save As and Save a Copy, follow the current file, remember the last document directory or choose a fixed folder. In last-used mode, saving a copy updates the remembered directory without moving the open document. Reopening an existing tab from Finder or the CLI also updates that directory. Switching modes preserves it until you use last-used mode again or reset preferences. A regular Save keeps the current path. |
| Multi-Instance & Date | Route incoming Finder and CLI requests to new windows. Each CLI invocation or group of files delivered together by Finder opens in at most one new window. Finder’s New File command waits for successful creation before opening a text tab. Cancelling the save panel leaves the window count unchanged. Already open files retain their original window. A request containing only open files does not create an empty window. Show the time first in short and long date stamps. Edit the custom date format through **Edit → Insert → Date Time (customized)**. |
| Delimiter | Enter an opening and closing character. Option-double-click inside a pair to select its contents. Nested distinct pairs and optional multiline selection work within 64 KiB on either side. Additional word characters affect double-click and web search word selection. |
| Performance | Choose a threshold of 1–2046 MiB. Select syntax highlighting, completion and smart highlighting independently to disable them above the threshold. Turning off the restriction remembers the threshold across launches. Each feature’s own size limits and paged file restrictions still apply. Reset preferences clears the remembered value. |
| Cloud & Link | Select a folder managed by your sync provider. NotepadRR loads an existing `NotepadRR-settings-v1.json` or creates one from current editor preferences. It reads the file at startup and updates it when editor preferences change. The last writer wins. Keep documents, local paths, context menus, proxy, shortcuts and commands separate. **No Cloud** stops mirroring. Enable ⌘-click to open HTTP and HTTPS links. |
| Search Engine | Choose DuckDuckGo, Google, Yahoo!, Stack Overflow or a custom HTTPS URL with one `$(CURRENT_WORD)` in its query. Only **Search on Internet** submits a query. The command uses the selected text or the word at the caret, up to 4096 UTF-8 bytes. |
| MISC. | Set automatic file reload and scroll behavior, Control-Tab ordering, tab previews, confirmation before Save All and the updater proxy. |
| Context Menus | Toggle commands and use the arrows to reorder them. At least one command stays in each menu. Reset the editor or tab menu independently. Invalid lists revert to their own defaults. The Finder extension has separate menus. |

**File → Open in Default Viewer** checks whether NotepadRR itself owns the file type. **View → Launch in Browser** offers Safari, Chrome, Firefox, Edge and Brave. On Linux, Chromium takes the place of Safari. Both commands require a saved, unchanged tab. They pass a local file URL to the system. The status bar distinguishes a missing browser, a missing default viewer and a file type already assigned to NotepadRR. With automatic reload off, the editor can accept a metadata-only update to a clean, regular UTF-8 file up to 10 MiB after verifying the file identity, modification time and exact bytes. Modified tabs keep the normal conflict warning.

**Format → Random Case** changes the selection or the current line when there is no selection. A changed result uses one editor replacement. The command leaves punctuation and emoji in place. Choose **Settings → Edit Context Menus…** to add it to the editor menu.

### Notepad++ shortcuts.xml

Under **Settings**, choose **Validate shortcuts.xml…** to see a proposed change without applying it. **Import shortcuts.xml…** opens the same review. Only the final Import button changes settings. If another window changes the settings during review, start again. Run commands are saved as text. Use Run to review and launch one separately.

- Windows Ctrl maps to Command and Alt to Option. The editor accepts Command combinations and F1–F24 for imported menu and Run bindings. A macro needs Command or no key. A zero key disables the internal command’s binding. An imported internal key replaces the defaults.
- Supported internal actions cover common file operations, Select All, Find, Replace, Go to Line, Find in Files, Mark, result navigation and tab positions. Run requires an absolute executable path and supported [Run variables](#external-commands). Windows executables and shell associations need manual adaptation.
- Macros can contain caret moves, extending a selection, Select All, typing, backward and forward deletion, common text transforms and single-document Find or Replace actions. An unknown action, a name or key conflict, a nonempty plugin or Scintilla key section, or malformed XML blocks the whole import. XML must be UTF-8 and at most 4 MiB.
- **Export shortcuts.xml…** lists skipped entries before asking for a new filename. Relative edits, some selection-specific transforms, Mac Control bindings and commands without a matching Windows ID cannot be exported. A skipped macro is omitted in full. Keep the original settings as a backup. Review literal text, search patterns and command arguments before sharing the XML.

**View → Show Symbol** lets you display spaces and tabs, line endings, nonprinting characters, control characters and Unicode line separators. **Show All Characters** toggles those groups together. Indent guides and wrap symbols have independent switches. These marks leave saved and copied text unchanged. Paged files display classic Mac line breaks as LF.

**Settings → Preferences → Highlighting** controls selection and tag matching. Select a word to highlight occurrences in both views. You can restrict this to one view, change case and whole-word matching, or use the Find dialog settings. Automatic selection highlighting accepts one nonblank line of up to 1,024 UTF-8 bytes. It skips loaded views over 2 MiB and suppresses results over 10,000 hits. Use Find for longer searches.

In HTML and XML, move the caret into a tag to see the matching tag. Enable **Highlight tag attributes** to include attributes and their values. The matcher skips comments and CDATA and treats HTML script and style bodies as raw text.

| Setting | Options | Default |
|---|---|---|
| Theme | System, Light, Dark | System |
| Toolbar | Hide, small icons or large icons | Small icons |
| Tab Bar | Single row, multiple rows or vertical tabs on the left. Hide the strip, hide a single tab, lock dragging, close on double-click, compact height, active tab stripe, close buttons | Single row with stripe and close buttons |
| Tab Bar → Document Switcher | Control-Tab popup, recent or tab order, preview on hover | Popup in recent order and previews enabled |
| Document List | Show extension and path columns | Extension only alongside the name |
| New Document | Default language, LF, CRLF or classic CR, encoding, word wrap and first-line titles for untitled tabs (up to 64 characters, no change to the save path) | Automatic, LF, UTF-8, wrap and first-line titles off |
| Recent Files History | 0–30 entries, filename only or full path | 20 entries with paths |
| Searching | Seed from selection, word at caret or current directory, monospaced fields, keep dialog open after Find All, result limit | Fill from selection, 500 results |
| Auto-Completion | Language keywords, document words or both, trigger at 1–9 characters | Both after three characters |
| Status bar | Show or hide | Show |
| Editor font | Menlo, Monaco, Courier | Menlo |
| Font size | 10–32 px | 13 px |
| Indentation | Spaces or tabs, width 1–16, language overrides, smart indentation | 4 spaces with smart indentation |
| Editing 1 | Caret width 1–4 px, steady or 250–1000 ms blink that rests after ten seconds without input, wrap alignment, scroll beyond last line, virtual space | 1 px, 500 ms, alignment and scrolling on, virtual space off |
| Margins/Border/Edge | Indent guides, line numbers and a vertical guide at columns 1–512 | Indent guides and line numbers on, vertical guide off |
| Whitespace marks | Show or hide | Hide |

Use ⌘+ or ⌘= to increase the document font size, ⌘− to decrease it and ⌘0 to return to 13 px. Changing indentation affects future input. Existing text stays intact. Editor preferences are stored separately from recovery in `preferences-v1.json` in the GPUI profile. They remain available with recovery off.

In **Indentation**, choose **Default settings** to set the fallback. Select a built-in language to change its width or switch to tabs. Select **Use default value** to remove that override. Changing these settings leaves existing whitespace intact.

**Tab Bar → Multi-line** shows up to three rows before scrolling. **Vertical** puts a strip to the left of each editor group. Disable the Control-Tab popup to switch immediately in tab order. Disable previews to show just the path on hover.

The tab bar scrolls to the selected tab. Hover over a filename for its path and up to nine lines around the caret from the loaded text. Hold Control and press Tab or Shift-Tab to cycle through recently used documents. Release Control to switch or press Escape to cancel. A dot replaces the document icon for unsaved changes. Click the position in the status bar to go to a line, the language to choose a highlighting mode, or the wrap indicator to toggle wrapping for the active tab. The indentation and size indicators open Indentation and Style Configurator. The line ending indicator reports the first break in the loaded text. In a document without breaks it names the one that Enter inserts. A dash means that a page of a large file has none.

### Language tools in 0.9.4

#### User-defined languages

Choose **Language → Define your language…** to create, edit or remove a language. Enter a name, extensions and space-separated literal keywords. You can define a line comment, a pair of block comment markers, a function keyword and case-insensitive matching. The editor uses your current theme for keywords, comments, strings and numbers. To start from an example, import [tasks.xml](examples/tasks.xml) and set the function keyword to `task`.

Import one Notepad++ UserLang definition per XML file, up to 1 MiB. The reader accepts UTF-8 and BOM-marked UTF-16. Imported rules include keyword groups, prefix and case settings, operators, comment and delimiter nesting, and fold markers. Review the group colors before saving. Saving a reimport with the same name updates that definition.

On **Comment & Number**, enter space-separated tokens. For hexadecimal values, put `0x` in **Prefix 2** and `A B C D E F` in **Extras 1**. Enable **Ignore case** to include lowercase letters. For trailing hexadecimal notation use **Suffix 1** with **Extras 2**. **Prefix 1** and **Suffix 2** apply to decimal values. Try `ms` in **Suffix 2** and `..` in **Range** to highlight `5ms..10ms`. Select dot, comma or both for the decimal separator.

Reimport older XML definitions to pick up numeric lists and paired delimiters. Repeated open and close markers with equal counts pair by position. Parenthesized alternatives share their closing markers. Click **Enable advanced rules** to expand a simple language into eight keyword groups, two operator lists and eight delimiter sets. XML imports already use this editor. Put a keyword phrase in double quotes to allow line breaks or single quotes to keep it on one line. Multiline matching looks up to 15 rows either side of the visible range, within a 2 MiB scan window.

Use **Folding** to set open, middle and close markers for two code groups and comments. On **Delimiters**, enter alternatives separated by spaces and select **Pair** to match by position. In **Styles & Nesting**, select a comment or delimiter and choose the token groups allowed inside it. Colors accept six hex digits. Leave blank to use the theme.

**Export XML…** writes a new UTF-8 UserLang 2.1 file. NotepadRR parses it again before writing and refuses a lossy conversion of the supported rules. A simple definition expands into advanced rules on export. The optional `nrrFunction` attribute carries the function keyword between NotepadRR installations. Unknown XML fields, comments, custom fonts and formatting are not preserved.

Manual selection overrides file detection. A custom extension overrides a built-in association. Choose **Automatic** to follow the filename again. Custom names appear under **User Defined** in both Language menus and in **Search Languages**. The language file is independent of draft recovery. It accepts up to 512 KiB total and 2,048 keywords per language.

#### Local completion

In **Preferences → Auto-Completion → Auto-Insert**, toggle bracket and quote pairs for supported languages. Type one opening and one closing character for each custom pair, then click **Apply pairs**. Up to three pairs are available. Clear both fields to remove a pair. The optional **HTML/XML close tag** switch inserts a closing tag when you type `>` at a single caret. It checks up to 64 KiB before the caret and skips self-closing tags and HTML void elements.

The default trigger is three characters. Under **Settings → Preferences → Auto-Completion**, choose one to nine characters, select keywords, nearby words or both, or turn off automatic suggestions. **Edit → Complete Word** (Control-Space) works with automatic suggestions off. Navigate with the arrow keys, press Return to accept or Escape to dismiss.

Completion matches prefixes against up to 32,768 characters on each side of the cursor and the active keyword list, where available. It offers up to 48 matches. Choosing one replaces the identifier around the caret. Plain text uses nearby words. The provider has no network dependency or project-wide type information.

For file completion, type a relative path such as `./src/` in a saved document and press **Control-Space**. Quoted paths, absolute paths and `~/` are also supported. The provider scans at most 8,192 directory entries and returns up to 48 suggestions. It resolves relative paths from the document folder.

**Edit → Function Parameters** (⌥⌘I) shows a local declaration or a known built-in signature and emphasizes the current argument. Use **⌥⌘↑** or **⌥⌘↓** to cycle through up to 32 nearby distinct declarations at the same caret. Hints also appear while typing with auto-completion enabled. Coverage includes Rust, Python, JavaScript, TypeScript, TSX, Go, Swift, Kotlin, Java, C, C++ and C#. The provider uses nearby text and can miss declarations in other files or complex expressions.

#### Import language definitions

Select the intended language on an editable document. Choose **Language → Import completion API XML…** for a Notepad++ AutoComplete file. Keep keyword completion enabled. Call tips support comma-separated arguments in parentheses, overloads, return values and case-insensitive lookup. Use **⌥⌘↑** and **⌥⌘↓** to cycle variants.

Use **Language → Import Function List XML…** for a single parser. Rules can mask comments, delimit classes, filter names in stages and group nested members. Click a result to jump to its name. Built-in detection remains available when the parser returns no results or fails. The regular expression engine supports a subset of Boost syntax.

Use UTF-8 or BOM-marked UTF-16, up to 4 MiB per XML file. The local profile stores up to 16 MiB of serialized definitions. **Language → Reset language imports…** removes both imports for the current language only after confirmation.

#### Function List

Open **View → Function List** (⌥⌘J). Click a symbol or filter by name and press Return to visit the first result. The sort control switches between source order and alphabetical order. The panel follows the active tab. It indexes editable buffers up to 2 MiB and shows at most 2,000 symbols.

Declaration support varies by language. The panel extracts syntax-tree declarations for languages including Rust, Python, JavaScript, C, Go and Java. Additional rules cover common function declarations, SQL definitions, Markdown headings, INI sections and custom function keywords. Some syntax modes have no outline. The panel pauses during comparison.

### Syntax highlighting

The Language menu and the lower-right dropdown offer 171 languages and formats in 17 alphabetical groups. Click or right-click the language in the status bar to open the dropdown. Language → Search Languages… (⌥⌘L) opens a floating search field. Search by language, extension or filename, then press Return for the first match or click a language. Escape closes the picker. Choose Plain Text to turn highlighting off for the tab, or Automatic to resume detection. A dot after the language marks a manual choice. The choice follows the tab through Save As and local session recovery.

Automatic detection checks filenames such as `Cargo.lock`, `Gemfile`, `.bashrc`, `.env.local`, `Dockerfile.dev` and `CMakeLists.txt`, then extensions. If neither matches, it checks the beginning of the file for XML, SVG, PHP, Git diffs and interpreter lines such as `#!/usr/bin/env python3`. Detection runs on open, save and reload. Unknown formats and read-only paged files use plain text.

For ambiguous suffixes, the editor defaults to Objective-C for `.m` and Pascal for `.pp`. A MATLAB function, class or leading percent comment switches `.m` to MATLAB. A Puppet class, node declaration or a path inside `manifests/` selects Puppet for `.pp`. Shell scripts such as `.zshrc` share Bash highlighting. The Language menu can override detection for any editable file.

The picker treats `.tex` as an extension and **TeX** as a language name. A file named `report.tex` defaults to LaTeX, while a leading `\input plain` selects plain TeX. Similarly, header hints can switch `.bas` from Visual Basic to Freebasic, `.cl` from Lisp to Visual Prolog, `.st` from Smalltalk to Structured Text and `.sql` from SQL to Transact-SQL. Fortran uses fixed form for `.f`, `.for` and `.f77`, and free form for `.f90` and `.f95`. Existing custom languages keep their extension priority after an upgrade, even if a new built-in shares the name.

| Engine | Modes | Behavior |
|---|---:|---|
| Tree-sitter | 35 | Incremental parsing. HTML includes JavaScript and CSS, EJS includes JavaScript and ERB includes Ruby. |
| Syntect | 72 | Loads the two-face syntax collection on first use. Documents over 64 KiB are parsed in the background. Folding uses braces. |
| Local rules | 64 | Compiles each ruleset on first use and colors requested lines. Nested constructs and multiline strings may be incomplete. |

AutoIt, COBOL, VHDL, Inno Setup and Intel HEX use line-based folding and outlines in documents up to 2 MiB. Intel HEX groups data records and lists addresses. A valid Intel HEX opening record can also identify an extensionless file.

The [language registry](../gpui/src/editor/languages.rs) lists all 171 modes and their file extensions. Automatic and Plain Text are separate controls. The 35 Tree-sitter languages include Astro, CMake, Diff, EJS, Elixir, ERB, GraphQL, Kotlin, Lua, Makefile, PHP, Protocol Buffers, Scala and Zig, which previously used local rules. Syntect adds AppleScript, Assembly (x86), Fish, Fortran, F#, Groovy, Julia, MATLAB, Sass, SCSS, Solidity, Vue and more.

### Text direction, line endings and diagnostics in 0.9.27

**View → Text Direction RTL** sets a right-to-left paragraph direction for the current tab, including its clone. **Text Direction LTR** sets left-to-right direction. **Automatic Text Direction** returns to the default. These are display settings. They add no directional characters to the document.

Fully loaded documents with only CR line breaks use LF in the editor for line numbering and searching. Save, Save All, Save As and Save a Copy As write CR again. Select **Format → Convert to CR (Classic Mac)** to request this output explicitly. Choose **Convert to LF** or **Convert to CRLF** to switch back. Opening a document with mixed line endings leaves its line breaks intact. Read-only pages keep their original byte offsets.

Choose **Help → About NotepadRR** for the app version and license. **Help → Debug Info…** shows build and system details, available editor features and bundled extensions. It omits document text and paths. Review the report before clicking Copy. The dialog does not submit a report.

### Selection and window controls in 0.9.26

**Preferences → Editing 1 → Enable virtual space** lets you click beyond a line or press Right at its end. With one caret in an editable document, you can move up to 4,096 spaces past the last character. The status bar includes that distance in the column number. Left and Backspace move back without deleting text. Typing or pasting inserts the padding and text together. Undo removes both. Moving away or pressing Enter leaves no trailing spaces. Rectangular selections and multiple cursors keep their own behavior.

**Edit → Begin/End Select** stores the cursor position in the current tab. Navigate to the other end and repeat the same command. The checkmark indicates which mode is waiting for its second endpoint. Editing or reloading the document clears the start position.

Use **Begin/End Select in Column Mode** to select a rectangle in either direction. A tab counts up to its next tab stop and a combined character counts as one column. The selection includes whole tabs at the edges, stops at the end of short lines and never pads the text. Equal columns place one caret per row. The limit is 5,000 lines and 32 MiB of source text.

**Edit → Redact Selection** replaces every selected Unicode code point except CR and LF with `█`. Hold Shift for `●`. Legacy encodings use `#` and `.` so the result remains encodable. One undo restores all affected selections. The command accepts up to 10,000 ranges and 16 MiB of selected text. **Redaction is reversible.** The original may remain in undo history, recovery data, backups, clipboard history or earlier file versions.

**View → Summary…** also opens from the length and line count in the status bar. It reports the file path, available disk metadata, output encoding, characters excluding line endings, Unicode words, lines and UTF-8 bytes. Selection totals cover all nonempty ranges. For a paged file, the text and selection counts cover only the loaded page. The size on disk covers the whole file. **Copy to Clipboard** includes the path.

| View command | Behavior |
| --- | --- |
| Hide Lines (⌃⌥H) | Collapse the current line or selected lines, including the row containing the end of the selection. The first and last document lines stay visible. Expand overlapping folds first. |
| Show All Lines | Expand hidden lines and syntax folds. Hiding lines changes the view only. Refreshing syntax highlighting preserves manually hidden lines. Edits above a hidden range move it with the text. An edit that touches the range or either boundary expands it. |
| Always on Top | Toggle floating level for the current macOS window. Other NotepadRR windows keep their own settings. |
| Post-It Mode (F12) | Float the editor with a thin draggable title strip. Use the exit control, F12 or Escape to return to the previous layout and pin setting. Close an open dialog first if it handles Escape. |

### Editing commands in 0.9.25

**Edit → Copy to Clipboard** lists the current filename, full path and containing directory. **Copy All Filenames** includes untitled tabs. **Copy All File Paths** includes only saved documents. The list follows tab order in this window, with a newline between entries. A clone shares its source entry. A missing path leaves the clipboard unchanged.

**Edit → Insert** offers short and long local timestamps and a customized format. Try `yyyy-MM-dd HH:mm:ss` or `yyyy-MM-dd'T'HH:mm:ssZZZZZ`. The custom field uses macOS date patterns and remembers the last successful format. Cancelling leaves the selection alone.

**Search → Select and Find Next** (⌃F3) and **Select and Find Previous** (⌃⇧F3) use one selection of up to 8,192 bytes or the word under the caret (up to 1,024 bytes). They update Find history and the search text, use Normal mode and honor the open dialog’s case, whole-word and wrap choices. Without an open dialog they wrap and ignore case. Both shortcuts can be reassigned in Shortcut Mapper.

**Search → Find (Volatile) Next** (⌃⌥F3) searches for one selected range of up to 8,192 bytes as literal text. Add Shift for **Previous**. Both commands ignore case, wrap at the end or beginning of the document and preserve the Find dialog. For paged files the scope is the loaded page.

**Edit → Read-Only in NotepadRR** can lock or unlock every eligible tab in the current window. Tabs that are saving, loading, monitoring a log or displaying a read-only page are skipped. The commands leave permissions on disk and other windows unchanged.

**Edit → Paste Special** works with a single selection or cursor.

HTML and RTF accept UTF-8 and Unicode byte order marks, including UTF-16 LE and BE. A byte order mark takes priority. The HTML reader checks the first 4 KiB for a meta charset. The RTF reader checks the first 1 KiB of the header for a code page such as `\ansicpg1254`. RTF with a plain `\ansi` header falls back to Windows-1252 if UTF-8 decoding fails. NotepadRR inserts the source without rendering markup or loading attachments. Both the original data and decoded text must fit within 16 MiB.

| Command | Result |
| --- | --- |
| Paste HTML Content or Paste RTF Content | Insert source text, preserving tags, control words and escapes. Missing, empty or incompatible data leaves the document unchanged. |
| Copy Binary Content or Cut Binary Content | Copy selected UTF-8 text or decode a complete binary data URL to its original bytes. Cut removes the selection only after the clipboard accepts the bytes. |
| Paste Binary Content | Insert UTF-8 text directly. NUL, carriage returns, invalid UTF-8 and input starting with `data:application/octet-stream;base64,` use a visible Base64 data URL. Select the entire URL for binary copy or cut. Saving writes the URL as text. |
| Paste Binary as Hex | Insert two hexadecimal digits per byte. |
| Copy Hex as Binary | Convert hexadecimal pairs back to bytes. Spaces, tabs and line breaks may separate pairs. Invalid input leaves the clipboard alone. |

Binary input is limited to 16 MiB. A Base64 URL can be longer. Hex output is limited to 16 MiB, allowing 8 MiB of input. For example, use **Paste Binary as Hex** to paste the three bytes `00 FF 41` as `00FF41`, select that text and use **Copy Hex as Binary** to recover the original bytes.

### Daily editing in 0.7.0

| Command | Shortcut |
|---|---|
| Go to a file line | ⌘G |
| Show recent files | ⇧⌘O |
| Reopen the last closed file | ⇧⌘T |
| Duplicate lines | ⇧⌘D |
| Delete lines | ⇧⌘K |
| Move lines up or down | ⌥↑ or ⌥↓ |
| Uppercase or lowercase | ⇧⌘U or ⌥⌘U |

Drag a tab onto a different tab to move it to that position while keeping the same active document. Recent Files shows up to 20 paths by default. Change the limit under **Preferences → Recent Files History**. Set it to zero to stop keeping a recent list. Local recovery saves these paths in the session checkpoint. With recovery off, history stays in memory. Reopen Closed Tab reads the latest disk content from up to 32 recently closed paths in this process. Discarded edits and untitled drafts cannot be reopened. Clear history clears both lists and leaves open tabs alone.

Go To accepts line numbers starting at 1. In editable tabs, Offset accepts zero-based byte positions in the UTF-8 editor buffer. A position inside a multibyte character or a CRLF pair is invalid. In the paged viewer, the current offset in Go To uses the original file bytes, including any byte order mark, just like the status bar. For line jumps the read-only viewer scans LF boundaries from the start of the file in a background task. Escape cancels the scan. The gutter still shows page-local lines.

Use Lines for ascending or descending text and numeric sorting, removing duplicate lines and removing whitespace-only lines. These commands use complete selected lines, or the entire document when the selection is empty. A selection ending at the start of another line excludes that line. Text sort is case-sensitive and uses Unicode order. Numeric sort reads the first whitespace-delimited field as a floating-point number and keeps nonnumeric rows at the end. Duplicate removal keeps the first exact occurrence.

**Lines → More Sort Options** sorts in either direction by lowercase text, number of Unicode scalar values or decimal-comma numbers such as `-1,25`. Equal keys retain their original order. **Reverse Line Order** flips the rows. **Remove Consecutive Duplicate Lines** collapses adjacent runs. **Remove Empty Lines** keeps whitespace-only rows. **Blank Operations** trims spaces and tabs from either end of each line.

**Format → Proper Case** capitalizes words. **Sentence case** starts again after a period, exclamation mark, question mark or line break. The blend versions preserve existing capitals inside words or sentences. **Invert Case** swaps letter case. Each command uses the selected text or the current line.

Duplicate, Delete and Move use the current line or complete selected lines. Format → Uppercase and Lowercase use the exact selection or the current line and Unicode default case mapping. Format → Convert to LF or CRLF normalizes the whole document. These text edits require one selection in an editable tab. Each edit uses a single undo transaction. Bookmarks retain their line numbers.

### Character encoding

Choose **File → Open with Encoding** to read a file in a specific character set. If you already opened it, use **Encoding → Reopen with Encoding** on a saved tab. A byte order mark (BOM) takes priority. A successful reload clears Undo and updates the recent file entry. A failed decode leaves the open buffer intact. The paged viewer supports UTF-8 and BOM-marked UTF-16. Log monitoring requires UTF-8.

**Encoding → Convert to…** sets the next save format. The selection travels with unsaved drafts. Use **Save a Copy As…** to preserve the original file. A save is blocked if the chosen encoding cannot reproduce your text. **Preferences → New Document** uses the same 53 output choices.

| Family | Available formats |
| --- | --- |
| Unicode | UTF-8 with or without BOM, UTF-16 LE or BE with BOM |
| Windows | Windows-1250 through Windows-1258, Windows-874 |
| ISO-8859 | Parts 1 through 10 and 13 through 15, including Turkish ISO-8859-9 |
| DOS | 437, 720, 737, 775, 850, 852, 855, 857, 858, 860–863, 865, 866 and 869 |
| Other single-byte formats | KOI8-R, KOI8-U, Macintosh |
| East Asian | Shift_JIS, EUC-JP, EUC-KR, Big5, GB2312, GB18030 |
| Thai | TIS-620 |

The active tab checks disk metadata every two seconds. A banner warns about changes or a missing file. Reload replaces a clean buffer and clears undo history. If you edited the tab, save a copy under a new name or deliberately discard the edits before reopening. The original revision check still runs on save.

Use GB2312 for the original Simplified Chinese character set and TIS-620 for Thai text. These choices reject bytes outside their repertoires. For files that use additional characters, try opening the original with GB18030 or Windows-874 respectively.

### Document List

**View → Document List** shows open tabs in the left sidebar, sharing space with Project and Folder as Workspace. Click a file to activate it. A dot marks unsaved changes. Double-click empty space to create a blank tab. Right-click a row to save or close it. On a saved file, the menu also offers **Copy Full File Path** and **Reveal in Finder**.

Click a header to sort ascending, click again for descending and a third time to return to tab order. Sorting the list leaves the tab strip unchanged. Right-click the header to toggle **Ext.** or **Path**. The same choices appear in **Preferences → General**.

### Advanced Find and editing

In windows narrower than 600 points, the search fields sit above the options and action buttons. In wider windows the buttons stay on the right. Use Tab or Shift-Tab to move between search inputs. In Find in Files the order is Find what, Replace with, Filters and Directory. Find in Projects skips Directory. Replace cycles between the two text fields.

Press **⌘F** for Find, **⌥⌘F** for Replace or **⇧⌘F** for Advanced Find. All three open the same movable panel. Switch tabs to keep the current search text. Drag its title bar to reveal the match underneath. Escape closes the panel.

The match a search selects is highlighted in yellow. It stays visible while you type in a search field or go through the results, until you move the caret or select something else.

The arrows beside Find, Replace, Filters and Directory recall up to 20 entries per field, each up to 8 KiB. History is shared between windows in memory and cleared when you quit. Use the transfer menu to swap the fields or copy text in either direction. Turn on **Two find buttons** for separate backward and forward buttons. With **Transparency** enabled, set opacity from 20% to 100%.

| Tab | How to use it |
| --- | --- |
| Find | Press Return for the next match. Backward direction searches toward the beginning. Wrap around continues at the other end. Count reports the full match count. Find All opens the results below the editor. Click a result to select it or Edit search to return to the panel. |
| Replace | Enter the replacement text. Replace changes a matching selection and advances. Check **Replace and stop** to stay at the edit. If the selection is not a match, Replace selects a match first. Replace All changes the active editable document in one undo step. |
| Find in Files | Type an absolute directory path, use **…** to browse or **≪** to use the current document’s folder. Separate filename patterns with semicolons, for example `*.rs;*.toml`. Clear In all sub-folders to search only that directory. |
| Find in Projects | Use **+** to add files and folders to a panel. Check one or more panels on the right, then choose **Find All**. |
| Mark | Mark All colors matching text. Check Bookmark line to also bookmark matching lines. Purge for each search replaces the previous marks and, when selected, the bookmarks. |

Choose Normal for literal text, Extended for escaped characters and numeric codes, or Regular expression for Rust regex. Regex replacements accept capture groups such as `$1`. The **. matches newline** option also lets a dot match line breaks. **In selection** limits bulk operations to the current selection. Stop cancels a pending search.

| Regular expression | Meaning |
| --- | --- |
| `\R` | Match a line break, including a CRLF pair. |
| `\h`, `\v` | Match horizontal or vertical whitespace. Use `\H` or `\V` for the complement. |
| `^`, `$` | Match line boundaries including Windows CRLF. |
| `\1`, `$1`, `${name}` in Replace | Insert a numbered or named group. Use `$&` for the whole match and `$$` for a dollar sign. |
| `\r`, `\n`, `\t`, `\\` in Replace | Insert a carriage return, line feed, tab or literal backslash. |
| `\U…\E`, `\L…\E` in Replace | Uppercase or lowercase the enclosed text. Use `\u` or `\l` for one character. |

For example, find `^(\w+)\h+(\w+)$` and replace with `\U\2\E, \1` to turn *Ada Lovelace* into *LOVELACE, Ada*. Unknown capture references stop replacement. In loaded text, use positive or negative lookahead, fixed-length lookbehind and numbered or named backreferences. For example, `(?<=user=)\w+` matches the value after `user=`, and `(\w+)\h+\1` finds a repeated word. Patterns that exceed the backtracking limit stop with an error.

### Search encoding and results

**Conditional replacement.** For a regex with a group named `first`, use `(?{first}yes:no)` to choose text by whether the group participated. A captured empty string counts as participation. Both `(?1yes:no)` and `?{1}yes:no` test group 1. Parentheses delimit a condition within a longer replacement. Nest conditions up to 32 levels. Escape literal punctuation with `\?`, `\:`, `\(` and `\)`. Unknown conditions and malformed groups stop the edit. Use Normal mode to replace with literal control syntax. This covers a subset of Boost replacement syntax.

**Extended mode.** Find and Replace decode `\r`, `\n`, `\t`, `\0` and `\\` in one pass. Each of `\b01000001`, `\o101`, `\d065`, `\x41` and `\u0041` means `A`. Adjacent UTF-16 surrogate escapes can represent a supplementary character. Incomplete and unknown escapes stay literal. `\\n` searches for a backslash followed by n. The text writer still rejects embedded NUL.

**Result grouping.** The **Show one entry per matching line** preference under **Searching** applies to new searches. With grouping enabled, a counter such as **2/3** shows the current hit within the line. Click the row again to advance or use F4 and ⇧F4. With grouping disabled each hit gets its own row. The result limit counts matches in either view.

**Search results.** Find All groups matches by file in the bottom panel. Click the search heading or a file heading to collapse or expand it. Click a line to jump to the match. **F4** moves to the next hit and **⇧F4** to the previous one, reopening folded groups as needed. Both commands wrap around. **Search → Search Results Window** hides or shows the last result set. It stays in memory until another Find All or the end of the session.

**Search → Find in Search Results…** opens a second search on the listed documents. Enable **Search only in found lines** to search the complete lines containing the earlier hits. For example, find `ERROR` across a folder and then look for `timeout` on those lines. Normal, Extended and regular expression modes are available within the existing limits for each file type. A zero-hit search keeps the current results. **Previous results** returns through up to eight earlier sets. Use **Next results** to go forward. Starting another search replaces the forward history.

In the results panel, use ↑ and ↓ to select, ← and → to fold or expand, Return to activate and Escape to return to the editor. ⌘C copies a hit, group or search. Delete removes the selected entry from the list only. Right-click for copy, delete and folding commands. **Copy** includes the source and line number. **Copy Selected Line(s)** keeps the original indentation and trailing spaces and copies a matching line once even if it has several hits. Copies use full lines with LF separators and a 16 MiB limit. A stale source or oversized copy leaves the clipboard unchanged.

**Copy Selected Pathname(s)** and **Open Selected Pathname(s)** use the selected hit, file or search. Each path appears once. Untitled tabs have no path. Opening more than ten paths asks for confirmation. **Clear all results** removes the history. **Purge for every search** starts a fresh list on each search. **Word wrap long lines in results** wraps previews within the panel. Both switches are also in **Preferences → Searching**. If a source changed or the original results were truncated, rerun the original search with the desired limit.

**Preferences → Searching** can fill a new dialog from a single-line selection or the word at the caret, up to 1,024 UTF-8 bytes. The directory option fills an empty directory field from the current file. Opening Find in Files from the folder tree uses the folder you clicked. You can also keep Find open above the results and use a monospaced font for search and replacement text.

On paged tabs, Find All in All Pages searches the entire file in the background. Current page only and In selection search loaded text. Find All in All Opened Documents includes entire paged files. Clicking a hit loads all pages needed to select the whole match.

All Pages streams bounded patterns. For an open-ended match like `BEGIN.*END`, lookaround or a backreference, NotepadRR can decode the entire file up to 64 MiB on disk. Backtracking limits still apply. Above that size, a regular expression such as `BEGIN.*END` can stream if it cannot consume a newline or depend on an absolute file anchor, and each line fits in the scan window. The window starts at 1 MiB and grows to 8 MiB of file data as needed. For longer lines, use a literal or bounded expression such as `ERROR.{0,80}`. Lookaround, backreferences and unbounded multiline patterns still need the whole-file fallback. Bounded expressions can have a calculated maximum match width of up to 1 MiB in UTF-8 bytes, including when the file uses UTF-16. The regex compiler’s own size limit still applies. Current page only and In selection accept unbounded regex on the loaded text. Set the Find All result limit to 100, 500, 1,000 or 5,000 in **Preferences → Searching**. The viewer checks file identity and version before jumping to a result.

### Folders and Document Map

**File → Open Folder as Workspace…** adds one or more folders to the left sidebar. **View → Folder as Workspace** hides or reopens it. The sidebar shares space with the Project Panels. Local recovery remembers the folder paths.

Double-click a file to open it. Click a disclosure arrow to expand a folder. Right-click a folder for **Find in Files…** with the directory filled in. Use **Locate current file** to expand the path to the active tab. Right-click a root for **Add**, **Remove** or **Remove All**. Removing a folder from the sidebar keeps its files on disk.

While the sidebar is open, the editor checks expanded directories for changes every two seconds. Right-click a folder and choose **Refresh** to rescan immediately. The tree skips dotfiles and symbolic links. It shows up to 20,000 rows and stops descending at depth 64. Collapse unrelated branches to make room.

**View → Document Map** shares the right sidebar with Function List. The monochrome preview follows the active editor’s wrapped and folded lines. The shaded region marks the visible text and the orange line marks the caret. Click outside the shaded region to center a row, drag to scroll through the document or use the scroll wheel. These actions preserve the selection. For long documents the preview scrolls with the editor. On paged files it shows only the loaded page.

### Project panels and workspace XML

Open **View → Project → Project Panel 1**. The bottom tabs switch between three independent workspaces. Closing the sidebar keeps its contents. With local recovery enabled, the editor remembers the workspace trees and unsaved changes in its private session. Use **Workspace → Save** to update the XML file itself.

| Task | Steps |
| --- | --- |
| Open an existing workspace | Choose **Workspace → Open Workspace…**. Try [workspace.xml](examples/workspace.xml) inside the repository. Double-click a file to open it. |
| Build a tree | Choose **Workspace → Add New Project**. Enter a name and press Return. Select a project or folder and choose **Edit → Add Folder** for a virtual folder. Escape cancels a name edit. |
| Add files | Use **Edit → Add Files…** for individual files or **Add Files from Directory…** to import the current folder structure. Directory imports skip hidden entries, symbolic links and common build directories. The imported list is a snapshot. Add new files explicitly. |
| Move between folders | Drag a file or virtual folder onto another folder or project in the same panel. It moves to the end of that group. Project roots stay at the top level and files stay in place on disk. |
| Organize items | Select an item and use **Edit** or its context menu. **Move Up** and **Move Down** move whole branches among siblings. **Rename** changes a project or virtual folder name. **Remove** only removes references from the workspace. |
| Relink a file | Choose **Edit → Modify File Path…** and select its local copy. Windows drive letters and UNC paths stay in the XML until you relink them. A missing file blocks search in its panel until relinked or removed. |
| Save a copy | **Save As…** switches to a new file. **Save a Copy As…** leaves the original workspace active. Choose an unused filename for either operation. **Reload Workspace** reads the original from disk. |

Workspaces use the Notepad++ XML structure with a `NotepadPlus` root and named `Project`, `Folder` and `File` elements. Relative paths start at the XML file’s directory. Both slash styles work. The editor writes UTF-8 XML, using relative paths for files under the workspace directory. It preserves tree order and virtual folders. Comments, formatting and custom XML attributes are not preserved. The limits are 4 MiB of XML, 20,000 items and 24 levels.

Folders restored from 0.9.6 carry a **↗** marker. They continue to search the live directory. **Edit → Import Folder Contents** converts a live folder to an explicit tree. An XML export snapshots its contents while the local live folder stays linked.

### Replacing across documents

**Open tabs.** On the Replace tab, clear **In selection** and choose **Replace All in All Opened Documents**. Confirm the count to edit each matching document in one undo step. Switch to a tab and press **⌘Z** to undo its change. The editor leaves the documents unsaved and skips paged tabs and tabs with multiple selections.

**Project panels.** Open [a workspace](#project-panels-and-workspace-xml) or choose **+** on the Find in Projects tab to add files and folders to the first project in a panel. A new panel starts with a project named Project. The checkboxes on the right determine the search scope. Collapsing a folder leaves its files in scope.

**Files on disk and open tabs.** Find in Files and Find in Projects search the disk by default. In **Preferences → Searching**, turn off **Prefer disk over open documents in this window** to search the current text of matching file-backed tabs, including unsaved edits. Folder filters still apply. Untitled tabs are outside the folder scan. Paged files and files open only in other windows still use disk content. Run the search again after editing a matching tab. **Find All** keeps individual matches up to the configured result limit. **Replace in Files** and **Replace in Projects** count every match, including repeated matches on the same line. Overlapping folders are scanned once. Open files, loaded workspace XML files and protected files are skipped during disk replacement. To change open files, use the Replace tab.

Review the count and sample paths in the confirmation dialog. **Cancel** leaves every file untouched. **Replace** saves directly to disk and cannot be undone in the editor. The app checks all file versions before starting, then checks each again during its individual atomic save. If a later save fails, earlier saves stay in place. The error reports how many files were saved.

Folder scans exclude symlinks, hidden files, common build folders and simple per-directory `.gitignore` matches. **In hidden folders** includes hidden subfolders in Find in Files. Version control folders remain excluded during traversal.

**Find in Files** and **Find in Projects** read UTF-8 and BOM-marked UTF-16. Set **Fallback encoding** to **Windows-1254** or **Windows-1252** for legacy text. The default is **None**. The fallback applies only to invalid UTF-8 without a BOM, below 10 MiB with every line under 256 KiB. Choose the code page that matches the folder. Both can decode the same bytes differently. Valid UTF-8 and files with a BOM retain their own encoding. Files must round-trip exactly before a fallback edit, and unencodable replacements abort the plan. At 10 MiB and above, they use the same streaming and whole-file rules as All Pages. For example, use `ERROR.{0,80}` to limit the match. Click a result to load its page. The status and results header report skipped files, including unsupported data, changed or unreadable files and patterns too wide for streaming. Hover over the summary to read the full text.

**Replace in Files** and **Replace in Projects** use full buffers through 32 MiB. Above that size, the preview stores changed byte ranges for bounded matches and supported single-line expressions. The summary reports incompatible patterns and unreadable files. Replacements on disk exclude open and protected files. Save creates a temporary copy and rechecks the original revision. Replacement preserves encoding and untouched line endings. Each file has a 50,000-match limit and a 16 MiB expansion budget.

Search stops at 50,000 directory entries. Disk replacement refuses an incomplete scan at this limit, more than 500 changed files, more than 250,000 streamed edits or more than 64 MiB of planned output. This counts complete buffered results and the new bytes in streamed edits. The same 64 MiB output limit applies to replacing across tabs.

| Command | Shortcut |
|---|---|
| Toggle a bookmark | Click the line number or press ⌘F2 |
| Next or previous bookmark | F2 or ⇧F2 |
| Add one caret per selected line | ⌥⌘C |
| Number selected lines from 1 | ⌥⌘N |
| Place additional cursors | Option-click |
| Select a rectangular block | Option-Shift-drag |

The quick column commands (⌥⌘C and ⌥⌘N) take the first selected character's column, clamp to shorter lines and allow up to 5,000 lines. A selection ending at the beginning of a line excludes that line. Bookmarks on editable tabs are stored with local recovery. Lines → Clear Bookmarks clears the active tab.

### Column Editor and selection commands

Press **⇧⌘C** with a caret to insert down to the last content line, or select lines to limit the edit. Option-Shift-drag to replace a rectangle. Choose text or a sequence of numbers. Enter the start and increment in the chosen base (decimal, hexadecimal, octal or binary), then set the repeat count and optional leading zeros or spaces. Short lines receive padding. One Undo reverses the column edit. The limit is 5,000 rows.

Use **Edit → Occurrences** to select the next or all matches, skip a match or undo a selection. Choose case and whole-word matching independently. **Edit → Comments** uses the language’s line or block markers. **Edit → Tabs and Spaces** follows your indentation width. **Lines** can split at the view width, join lines, sort integers, sort by locale or shuffle. **Search → Matching Braces** navigates or selects by delimiter pairs, including delimiters inside comments and strings.

### Highlighting, incremental search and bookmarks

**Search → Incremental Search** (⇧⌘I) updates the selection as you type. **Find Characters in Range…** takes decimal Unicode values. Both operate on the loaded page in a paged tab.

Use **Search → Style One Token** or **Style All Occurrences of Token** on a fully loaded document. Each of five styles supports up to 50,000 ranges. Jump between ranges, copy styled text or clear one style from **Search**. Mark All uses its own color. Highlights follow edits and appear in Clone View. They reset when the buffer is replaced.


Use **⌘F → Mark**, select **Bookmark line** and press **Mark All** to mark lines in the active editable tab. Choose **In selection** to restrict matching to one continuous selection. Search Mode, Match case and Match whole word only work as they do in Find All. A multiline match marks every line it touches. A match ending with a newline leaves the following line alone.

Each line gets one bookmark, even if it matches several times. Run another search to add its matches, or choose **Search → Bookmark → Clear Bookmarks** first to start fresh. The panel reports marked matches and the total bookmark count. With Purge for each search turned off, an empty result leaves existing bookmarks in place.

| Search → Bookmark | Effect on the whole active tab |
| --- | --- |
| Invert Bookmarks | Swap marked and unmarked lines. |
| Copy Bookmarked Lines | Copy marked lines in document order. |
| Cut Bookmarked Lines | Copy marked lines and remove them from the tab. |
| Paste to (Replace) Bookmarked Lines | Replace each marked line’s contents with the full clipboard text. Keep its original line ending and bookmark the start of the replacement. |
| Remove Bookmarked Lines | Delete marked lines without changing the clipboard. |
| Remove Unmarked Lines | Keep only marked lines. Those lines stay bookmarked. |

Paste accepts nonempty text without NUL characters. A multiline replacement repeats in full at each bookmark. The combined replacement text is limited to 16 MiB.

Copy and edit commands use complete lines, even when the search covered only a selection. They preserve each line’s LF or CRLF and leave an unterminated last line as it is. A trailing newline adds no extra line to these commands. With no bookmarked lines, the commands leave both text and clipboard alone. Use one cursor for edits. One **⌘Z** restores the text. Bookmarks have no separate undo history.

Mark All with Bookmark line and Invert Bookmarks allow up to 10,000 resulting bookmarks. If an operation would exceed that limit it stops without applying a partial result. The configured result preview limit applies only to Find All. Paged files do not support bookmarks. Use **Settings → Shortcut Mapper…** to assign keys to the bookmark commands.

### Multiple windows and Clone View

The window header gives menus priority over the document title. When space runs out, the filename stays visible on its tab. Look under **…** for menus that no longer fit. The macOS menu bar keeps its full set of menus.

- **File → New Window** (⇧⌘N) opens a separate welcome screen. Open files from Finder in the active window. If a file is already open, NotepadRR brings its window and tab forward.
- Right-click a tab or open the **Window** menu. **Move Tab to New Window** detaches the live editor. **Move Tab to Other Window…** lists destinations by their current tab, or opens a new window if this is the only one. Finish saves and comparisons before moving a tab.
- **View → Move to Other View** moves a tab to the other group. Drag a tab between strips or double-click unused space to create a document in that group. Drag the divider to resize. **View → Rotate Views** switches between side-by-side and stacked panes.
- **View → Clone to Other View** shows the same document in both groups. Press ⌥⌘O to switch sides. Edits, undo and saving operate on one document. Changing tabs preserves clones. Closing one copy leaves the other open. Paged and monitored files cannot be cloned. Press ⌥⌘2 to join the panes.
- **Save All** applies to the current window. Disk replacements protect open documents and project files across all windows. Settings, custom keyboard shortcuts and user-defined languages are shared.
- Use **⌘Q** to keep all windows together with local recovery enabled. Each window reopens with its own tabs, active document, folder roots and projects. Split and clone layouts retain both panes, the active side and scroll positions when the referenced tabs can be restored. Closing a window while others remain removes it from the session. NotepadRR asks before discarding unsaved changes in that window.

### View controls and panels

- Right-click a tab and choose **Tab Color**. Five colors and **No Color** are available. Colors follow tabs through local recovery and saved sessions.
- In a split or cloned view, choose **View → Synchronize Views**. Horizontal and vertical linking start off. Align the documents first, enable an axis, then scroll the active editor. The other pane keeps its initial relative offset where possible. Zoom is linked by default. Turn it off to change each pane independently with the zoom commands.
- **View → Fold Level** and **Unfold Level** act on one nesting depth from 1 to 8. **Distraction Free Mode** hides toolbars, tabs and panels. Press Escape or use the title bar to return.
- **Edit → Clipboard History** keeps up to 24 different text selections copied or cut in this app. Double-click to paste into an editable tab. History is shared across windows in memory and cleared on quit. The limits are 256 KiB per entry and 1 MiB total. Use **Clear** to remove sensitive text immediately.
- **Edit → Character Panel** displays the first 256 code points. Click a value to insert its representation, or type a decimal value, `U+1F980` or `0x1F980` to insert a Unicode character.

### Saved sessions

**File → Load Session…** also recognizes Notepad++ XML. **File → Export Notepad++ Session…** writes a new XML file with file references, selected tabs, views, scroll positions, selections, bookmarks, folds and tab colors. Save your documents before exporting a session. Session files omit drafts and backup contents. XML paths may be absolute Mac paths or relative to the XML folder. Normal loading skips Windows drive letters and UNC paths. The two-pane model restores the active pair or a clone when possible. A changed document, different wrapping or an unavailable fold can shift the restored view.

**File → Relink Session…** opens a moved NotepadRR or Notepad++ session under a new root. Choose the session, check the old common folder shown in the prompt and choose its local counterpart. For example, if the prompt shows `C:\work\demo`, select the Mac copy of `demo`. A file at `src\main.rs` within that project must still be in `src/main.rs`. With one file, select its enclosing folder. Save another session to keep the new paths. The original session remains unchanged.

For XML sessions, choose a separate folder for each Windows drive or UNC share. **Skip this folder** leaves that location out. Missing files and links outside the chosen folder are skipped. Paths containing `..` are rejected. Relinking uses the folder structure, so check that you have the right project before editing.

Choose **File → Save Session…** and select an unused filename such as `work.nrrsession`. The file records the current window’s absolute file paths, active document, cursor and scroll positions, page numbers, bookmarks, read-only locks, pins, wrapping, language overrides, decoding hints and pane layout. It omits untitled tabs, unsaved text, file contents, project trees and recent history. Save edits separately if you want to open them later. Anyone who reads this file can see the saved paths.

Use **File → Load Session…**, the welcome screen or `nrr --session work.nrrsession` to add the saved files to a window. The editor reads the latest contents from disk. Existing tabs stay open. Already open and unavailable files are skipped, with a count in the status bar. For a separate window use `nrr -n --session work.nrrsession`. A session supports up to 256 files, 4 MiB of metadata and 128 MiB of loaded text. Large files count only their loaded page.

**File → Close All** applies to the current window, including pinned tabs. **Close Multiple Documents** lets you keep the active document, keep pinned tabs, close tabs to the left or right, or close unchanged files. Only the keep-pinned command explicitly exempts every pin. Save prompts appear for modified tabs. Cancelling leaves the remaining tabs open. Tabs already closed stay closed.

Right-click a tab and choose **Pin Tab** or **Unpin Tab**. Pinned tabs stay at the left of the strip, hide their close button and ignore double-click closing. You can still close them with ⌘W or the context menu. Automatic recovery stores pins, pane layout and draft text separately from saved session files.

### Split editors, comparison and macros

| Command | Shortcut |
|---|---|
| Split or join the current view | ⌥⌘2 |
| Focus the other editor | ⌥⌘O |
| Compare the two editors or cancel | ⌥⌘D |
| Leave comparison | Escape or ⌘W |
| Start or stop recording text edits | ⌥⌘R |
| Play the last recording | ⌥⌘P |
| Open saved macros | ⇧⌘M |

Split pairs the active tab with its previous neighbor, or with the next tab when the first is active. If only one tab is open, Split creates a blank second tab. Click a pane to work in it. Join keeps all documents open. Local recovery and saved NotepadRR sessions retain group membership, shared documents and orientation when both selected documents are restored. The divider size and the extra cursor of a background clone are temporary.

Compare reads the current text including unsaved edits. Choose Unified or Side by side and use Previous or Next to move between changes. Done returns to editing. Carriage returns appear as ␍ and a literal marker is escaped with ␛. This is a read-only text comparison, limited to 2 MiB and 50,000 lines per editable tab. Paged files are excluded. Changing either tab invalidates a pending comparison.

Record **Find Next**, **Replace** and **Replace All** to replay a search on new text. The macro stores the pattern, mode, options and replacement. Selection-scoped Replace All uses the selection at playback. Each search runs in the document selected by the preceding steps. A single search across multiple tabs and disk writes are excluded. A missing Find Next match cancels playback so the next command cannot edit the wrong text.

Case changes, sorting, trimming, joining, line movement, duplicate removal and tab conversions replay as commands. For example, record Find Next followed by Uppercase. Running it again capitalizes the new match even if it has a different length. A command recorded on a selection requires a selection at that step. Search and text commands share a 64 MiB scan budget per playback. NotepadRR computes the changes in the background and cancels if you edit the document or move the selection in the meantime.

Record a keyboard movement or selection and replay it on new text. For example, start at a word, press Option-Shift-Right, type a replacement and stop recording. Start playback at a longer word. The new selection follows the word boundary. Arrow keys, line and document boundaries, word movement and Select All are supported. Vertical playback uses logical lines and character columns. A single deletion works on a grapheme, including combining marks. Mouse gestures, folding and file operations are outside the movement recorder.

**Bookmark navigation.** Press F2 or Shift-F2 during a recording to move to the next or previous bookmark. Playback starts from the caret, wraps at the ends and uses the bookmarks in the target document. Adding or removing lines during a run moves the corresponding bookmark positions. If there are no bookmarks, playback stops before making changes.

**Tab and split navigation.** Use **Window → Next Tab** or **Previous Tab** to move in display order. Assign a shortcut to **Activate Tab 1** through **Activate Tab 9** for a specific position. The Control-Tab chooser records the confirmed position within the first nine tabs. Cancelling the chooser adds no step. Use **Focus Other Editor** (⌥⌘O) to switch between two separate documents in a split view. A direct click on another document ends the recording.

For example, select a word in one tab and a placeholder in the next. In the first tab, record Copy, Next Tab and Paste. When you replay it, the two current selections supply the source and destination. Use a fixed repeat count for macros that switch documents. Review the current tab order first. The recording stores positions and directions without filenames. Navigation to or from a cloned document is unsupported because it has two independent carets.

**Cancelling playback.** Press Escape while playback is pending. Before applying changes, NotepadRR checks the tab order, split view, document revisions, selections and bookmarks. All visited documents must be editable, fully loaded and have a single cursor. A missing or read-only target cancels the entire operation, including clipboard writes.

Record **Copy**, **Cut** or **Paste** with a single cursor in an editable tab. Copy and Cut require a selection. Paste uses the clipboard at the start of playback or the result of an earlier Copy or Cut in the same run. Each clipboard action accepts up to 1 MiB of text. A failed playback leaves the system clipboard untouched. The macro stores these commands without their clipboard contents. Text you type and search strings are still stored.

For other edits, Record captures insertions, deletions and distances between edits in the current document. Typing replaces the current selection. Older relative edits use their recorded distances and deletion lengths in Unicode scalar values. Use Undo once in each edited document. Movements outside the target or inside a CRLF cancel the entire operation. The last recording remains in memory until a new recording, Macro → Clear Recording or quit. The limit is 1,024 steps, 1 MiB of inserted text and search strings and a 1 MiB replacement span in the original document. Normal document recovery still applies to edited text.

Choose **Macro → Run a Macro Multiple Times…**. Enter a count from 1 to 10,000, then click **Run last recording** or **Run** next to a saved macro. **Until end of file** requires each pass to reduce the text remaining after the cursor. For insertion-only macros use a count. The editor simulates the entire batch before applying one undoable change per edited document. Limits across all documents are 10,000 runs, 50,000 steps, 1 MiB inserted and a combined 1 MiB of original replacement spans. The simulation also limits bookmark updates to one million per batch. If any step fails or a limit is exceeded, all documents stay unchanged.

To keep a recording, stop it, open Macros (⇧⌘M), enter a unique name and press Return or Save recording. Run starts a saved macro in the current document without replacing the last temporary recording. Delete asks for confirmation. Up to 64 named macros fit in an 8 MiB library. Names can contain up to 64 characters.

Saved recordings appear by name at the bottom of the **Macro** menu. Choose one to run it once. In **Saved Macros…**, click **Rename** or **Duplicate**, edit the name and press Return. Renaming preserves the shortcut. A duplicate starts without a shortcut. Neither operation changes the last temporary recording.

Choose **Set shortcut** next to a saved macro, then press an unused key combination. The shortcut runs when the editor has focus. Use **Change shortcut** or **Clear shortcut** to revise it.

Saved macros include inserted text and search strings in plain text. Avoid saving sensitive edits. The editor loads the private `macros-v1.json` file in the GPUI profile at startup for keyboard shortcuts. Turning off session recovery or clearing the temporary recording leaves explicitly saved macros intact. A damaged library is left untouched.

### Verification

```sh
cargo test --locked --offline
scripts/gpui.sh test --locked
scripts/gpui.sh clippy --locked --all-targets -- -D warnings
```

## AppKit fallback

The remaining sections describe the earlier AppKit build with bundle ID `me.ymg.notepadrr.appkit`.

From this directory, with full Xcode, stable Rust 1.95 and Python 3 installed, run the following. On a new machine with an empty registry cache, first run `cargo fetch --locked --target "$(rustc --print host-tuple)"` with internet access.

```sh
scripts/build.sh
scripts/run.sh
# or open an explicit file
scripts/run.sh README.md
```

The build produces a locally ad hoc signed app in dist. Open it in Finder. A copy in the user's Applications folder can be indexed by Spotlight. No installer, background process, global associations, network service, telemetry, publication, Developer ID or notarization.

## Editing

- Use ⌘N/O/S/W, ⇧⌘S, ⇧⌘T and Control-Tab for documents. Drag tabs to reorder. ⌘, opens settings. View includes zoom, wrapping, whitespace, system/light/dark modes and toolbar visibility.
- ⇧⌘P filters commands. Navigate with arrows and Return. Control-G jumps to a line. Click a line number to bookmark it. See Lines for editing commands. Option-click adds an insertion point. Option-Shift-drag selects columns on unwrapped lines. The two column commands use the beginning of the selection as their insertion column.
- ⌘F opens Find, ⌥⌘F opens Replace. ⌘G and ⇧⌘G navigate. Select File, Selection, Open Tabs or Folder, then use All. ⇧⌘F selects Folder. Press Escape to cancel. Regex uses Rust regex with multiline anchors and Unicode, $1 and ${name} capture expansion. No Boost lookaround, backreferences in patterns or PCRE2. Escaped mode interprets backslash n, t and r.
- The Encoding menu separates reopening from conversion. A BOM wins. Reopen discards edits only after confirmation and successful reading. Protected files can be edited in memory then saved elsewhere. If the status says Changed on disk, use Save As or reload. The status EOL is sampled on load.
- Logs at or above 100 MiB and lines reaching 256 KiB open in a read-only 64 KiB page viewer. Use ⌘[ and ⌘] for pages, ⇧⌘E for the last page, ⇧⌘B for the first. Find advances by case-sensitive UTF-8 literal. Line numbers are page-local.
- Private settings, manifest and drafts are under ~/Library/Application Support/me.ymg.notepadrr.appkit. Drafts are local plaintext protected by filesystem permissions, with one prior generation. Recovery checkpoints after 750 ms idle, every five seconds and at quit. Turning off recovery stops new checkpoints. Use Clear recovery history to remove prior records. Quit prompts for unsaved work when recovery is off.

## Engineering and verification

Rust owns file I/O, strict codecs, checked sibling replacement, positional pages, search and cancellation. The Swift shell calls the static library through a JSON C ABI. NSTextStorage is the only mutable document text. Cocoa UTF-16 offsets are used for selections. The line index updates affected rows and shifts later offsets. The layout manager applies temporary colors only around visible text. Code is in src and mac. The requested GPUI Kit and Tree-sitter crates were absent from the offline registry. This AppKit build is a functional fallback. It does not validate the GPUI design.

```sh
export CARGO_NET_OFFLINE=true
cargo fmt --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
xcrun swift-format lint --strict mac/*.swift
scripts/build.sh
scripts/probe.sh
python3 scripts/fixtures.py
scripts/check-ui.sh --standalone
scripts/check-ui.sh --standalone bench
scripts/check-ui.sh --standalone logs
scripts/check-ui.sh --standalone idle
python3 scripts/summary.py
python3 scripts/fixtures.py clean
```

Use a normal macOS graphical login for testing. Omit --standalone where the test host permits bundle registration. The standalone harness compares the copied executable byte for byte. It uses isolated test-* profiles, insertText, an explicit finishLaunching and a main run loop. It never simulates input in a user's other apps. SIGKILL is sent only to the test process after a confirmed checkpoint. The harness writes synthetic data under target and timings under benchmarks. Large fixtures consume roughly 1.15 GiB before cleanup. See [PERFORMANCE.md](../PERFORMANCE.md) for limitations and collected evidence.

