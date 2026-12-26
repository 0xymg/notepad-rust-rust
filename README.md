<p align="center">
  <img src="assets/svg/NotepadRR-crab.svg" width="144" alt="NotepadRR crab holding a pencil">
</p>

<h1 align="center">NotepadRR</h1>

<p align="center"><strong>Notepad++ for Mac and Linux, rewritten in Rust.</strong></p>

<p align="center">
  <a href="https://github.com/0xymg/notepadrr/releases/tag/v1.0.0"><img src="https://img.shields.io/badge/release-1.0.0-e45522" alt="Release 1.0.0"></a>
  <a href="#install"><img src="https://img.shields.io/badge/macOS-14%2B-24292f?logo=apple" alt="macOS 14 or later"></a>
  <a href="#linux"><img src="https://img.shields.io/badge/Linux-Wayland%20%7C%20X11-24292f?logo=linux&amp;logoColor=white" alt="Linux with Wayland or X11"></a>
  <a href="#build-on-macos"><img src="https://img.shields.io/badge/Rust-1.95%2B-24292f?logo=rust" alt="Rust 1.95 or later"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-27864b" alt="MIT license"></a>
</p>

<p align="center">
  <strong><a href="#install">Download for macOS and Linux</a></strong> ·
  <a href="docs/guide.md">Documentation</a> ·
  <a href="#benchmarks">Benchmarks</a> ·
  <a href="CHANGELOG.md">Changelog</a> ·
  <a href="CONTRIBUTING.md">Contribute</a>
</p>

NotepadRR brings the familiar Notepad++ tabs, menus and editing tools to macOS and Linux. Search a folder, record a macro, or open the same file in two panes. When you quit, the editor remembers your tabs, unsaved text and scroll positions.

![Rust syntax highlighting in NotepadRR’s dark theme](assets/screenshots/editor-dark.png)

## Install

### macOS

NotepadRR runs on **Apple Silicon and Intel** Macs with **macOS 14 or later**. Install it with [Homebrew](https://brew.sh):

```sh
brew install 0xymg/tap/notepadrr
```

Or use the disk image:

1. Download the DMG for [Apple Silicon](https://github.com/0xymg/notepadrr/releases/download/v1.0.0/NotepadRR-1.0.0-85-arm64-notarized.dmg) or [Intel](https://github.com/0xymg/notepadrr/releases/download/v1.0.0/NotepadRR-1.0.0-85-x86_64-notarized.dmg).
2. Open it, drag **NotepadRR** to **Applications**, then eject the disk image.

Launch NotepadRR from Applications. To enable Finder shortcuts or make it your default text editor, open **Settings → Preferences → File Association**. The app is signed with Developer ID and notarized by Apple.

### Linux

NotepadRR runs on Wayland and X11. Download the package for your distribution:

| Distribution | x86_64 | arm64 |
| --- | --- | --- |
| Debian and Ubuntu | [deb](https://github.com/0xymg/notepadrr/releases/download/v1.0.0/NotepadRR-1.0.0-85-linux-x86_64.deb) | [deb](https://github.com/0xymg/notepadrr/releases/download/v1.0.0/NotepadRR-1.0.0-85-linux-arm64.deb) |
| Fedora and openSUSE | [rpm](https://github.com/0xymg/notepadrr/releases/download/v1.0.0/NotepadRR-1.0.0-85-linux-x86_64.rpm) | [rpm](https://github.com/0xymg/notepadrr/releases/download/v1.0.0/NotepadRR-1.0.0-85-linux-arm64.rpm) |
| Others | [AppImage](https://github.com/0xymg/notepadrr/releases/download/v1.0.0/NotepadRR-1.0.0-85-linux-x86_64.AppImage) | [AppImage](https://github.com/0xymg/notepadrr/releases/download/v1.0.0/NotepadRR-1.0.0-85-linux-arm64.AppImage) |

Install it with `sudo apt install ./NotepadRR-*.deb` or `sudo dnf install ./NotepadRR-*.rpm`, on openSUSE with `sudo zypper install --allow-unsigned-rpm ./NotepadRR-*.rpm`. Make the AppImage executable and run it, or use Homebrew as above.

To get new versions together with the updates of your system, add the [package repository](https://github.com/0xymg/linux-packages#readme) for `apt`, `dnf` or `zypper` instead. The guide lists [the differences from the Mac](docs/guide.md#linux).

Every download has a SHA-256 checksum next to it in the [release](https://github.com/0xymg/notepadrr/releases/tag/v1.0.0).

## Features

- **[Find and replace](docs/guide.md#advanced-find-and-editing)** across open tabs and entire folders. Use regular expressions, bookmark matches and jump from results to the source.
- **[Split view and macros](docs/guide.md#split-editors-comparison-and-macros)** let you compare files, clone a tab into another pane and replay edits across documents.
- **[Syntax highlighting](docs/language-coverage.md)** covers 171 modes. Press <kbd>⌥</kbd> <kbd>⌘</kbd> <kbd>L</kbd> to search by language or file extension.
- **[Large files and logs](docs/guide.md#monitoring-and-large-files)** open in a paged viewer. Follow a growing log or edit selected ranges of a large file.
- **[Finder and Quick Look](docs/guide.md#finder-integration)** let you create a text file from the context menu and preview a file with the space bar.
- **[Sessions](docs/guide.md#saved-sessions)** keep groups of files and their window layouts together. Import a Notepad++ session or save your own.

![TypeScript and JSON side by side in NotepadRR’s light theme](assets/screenshots/split-light.png)

> [!NOTE]
> Local recovery saves unsaved text in plain text by default, under `~/Library/Application Support/me.ymg.notepadrr` or on Linux under `~/.local/share/notepadrr`. To turn it off, choose **File → Toggle Local Recovery**.

## Command line

Homebrew and the Linux packages install the `nrr` command together with the app. If you used the disk image, NotepadRR sets up `~/.local/bin/nrr` on first launch from Applications unless an existing command is found. Make sure `~/.local/bin` is on your `PATH`. To reinstall the command, choose **Settings → Install nrr Command…**.

```sh
nrr                          # Open NotepadRR or bring it to the front
nrr .                        # Show this folder in the workspace panel
nrr README.md                # Open a file
nrr --new-window .           # Open this folder in another window
nrr --goto 42:5 src/lib.rs   # Jump to a line and column
nrr --log server.log         # Follow a log
git diff | nrr -             # Read from standard input
```

See the [command line guide](docs/guide.md#terminal-command) for more examples.

## Benchmarks

We tested the development build on an Apple silicon MacBook Pro running macOS 27.3. The first two rows are medians of 20 warm launches.

| Measurement | Result |
| --- | ---: |
| Launch to first frame callback | 198 ms |
| Launch to first verified edit | 272 ms |
| Key handled in a 100 MiB document (p95) | 0.4 ms |
| Typing / scrolling to next frame callback with 20 tabs (p95) | 8.4 / 8.4 ms |
| Switching a 100 MiB file to full editing | 59 ms |
| Memory of an empty window at rest | 31 MiB |
| Peak memory while editing a 100 MiB file | 253 MiB |
| Memory with 20 tabs and a 64 MiB file open in the paged viewer | 108 MiB |

Startup timing begins inside the app. Memory at rest is the physical footprint. The other memory figures show resident set size (RSS). The table is from 1.0.0-rc.3. Since 1.0.0-rc.4 the functions that run at launch lie side by side in the application, and the peak while editing a 100 MiB file was 245 MiB in a later series of ten runs. See the [results, the comparison with other editors and the raw data](docs/performance/OPTIMIZATION_RESULTS.md) and the [earlier launch measurements](PERFORMANCE.md).

Against Sublime Text 4 (build 4215) on the same Mac, a diagnostics build of NotepadRR 1.0.0 has its window on the screen after 214 ms instead of 326. A 100 MiB file looks final in it after 309 ms instead of 1,252, or 1,120 with word wrap turned off in Sublime Text. NotepadRR needs half the CPU time or less while it starts. Up to 10 MiB it peaks at less than half the memory, and without a document or with 1 MiB it rests at a third. With 100 MiB held in full it peaks at 272 MiB instead of 415, but Sublime Text then idles lower and holds less memory five seconds later. The [comparison](docs/performance/OPTIMIZATION_RESULTS.md#compared-with-sublime-text) has the tables and says what they leave out.

## Build on macOS

Install Rust 1.95 or later, Python 3 and the full version of Xcode.

```sh
git clone https://github.com/0xymg/notepadrr.git
cd notepadrr
xcodebuild -downloadComponent MetalToolchain
cargo fetch --manifest-path gpui/Cargo.toml --target "$(rustc --print host-tuple)" --target x86_64-unknown-linux-gnu
scripts/gpui.sh build
scripts/package-gpui.sh
open dist/gpui/NotepadRR.app
```

The first build prepares local GPUI dependencies. See the [build notes](docs/guide.md#gpui-kit-100) for caching and the [contributing guide](CONTRIBUTING.md#build-and-test-locally) for tests.

## Build on Linux

Install Rust 1.95 or later and the libraries. These are their names on Debian and Ubuntu:

```sh
sudo apt install build-essential git libfontconfig-dev libxcb1-dev libxkbcommon-x11-dev patch pkg-config python3
git clone https://github.com/0xymg/notepadrr.git
cd notepadrr
cargo fetch --manifest-path gpui/Cargo.toml --target "$(rustc --print host-tuple)" --target aarch64-apple-darwin
scripts/gpui.sh build
gpui/target/release/rspad-gpui
```

See the guide for [the differences from the Mac](docs/guide.md#linux) and for [building packages](docs/guide.md#building-linux-packages).

## Contributing

Start with a [good first issue](https://github.com/0xymg/notepadrr/labels/good%20first%20issue), [report a bug](https://github.com/0xymg/notepadrr/issues/new?template=report.md), or check the [roadmap](ROADMAP.md).

Want to translate the editor? Pick a [European](https://github.com/0xymg/notepadrr/issues/21) or [Asian](https://github.com/0xymg/notepadrr/issues/22) language and translate the [12 sample labels](docs/examples/de.tsv). You can test them in **Preferences → General → Interface language → Import language TSV…** without compiling Rust.

## License and credits

NotepadRR is an independent project under the [MIT license](LICENSE). It is unaffiliated with the [Notepad++ team](https://github.com/notepad-plus-plus/notepad-plus-plus).

Built with [GPUI](https://www.gpui.rs/), [GPUI Component](https://github.com/longbridge/gpui-component), [Tree-sitter](https://tree-sitter.github.io/tree-sitter/) and [Syntect](https://github.com/trishume/syntect). The [crab](assets/svg/NotepadRR-crab.svg) in the [app icon](assets/svg/AppIcon.svg) is a nod to [Ferris](https://rustacean.net/).
