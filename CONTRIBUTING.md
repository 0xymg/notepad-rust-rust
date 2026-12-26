# Contributing to NotepadRR

## Test a release

You can help without building the app. Pick a [help wanted issue](https://github.com/0xymg/notepadrr/issues?q=is%3Aissue+is%3Aopen+label%3A%22help+wanted%22) and leave a comment with your Mac model and macOS version or your Linux distribution and desktop, the NotepadRR build and the result. A reproducible failure or a successful check on another computer is useful.

- Start with a scratch document and a temporary directory. Save important work first. For tests that change defaults or replace the app, use a separate macOS login.
- When reporting an issue, include exact steps and a small synthetic example. For a layout problem include the language, window size and appearance. Redact personal paths and never submit recovery data.
- For a fix, reference the issue, add a focused regression test where possible and describe what you verified. Keep unrelated formatting out of the patch.

## Build and test locally

Start with the build on [macOS](README.md#build-on-macos) or [Linux](README.md#build-on-linux). The Rust core and GPUI application have separate manifests and lockfiles. Run these checks from the repository root.

```sh
cargo fmt --all --check
cargo fmt --manifest-path gpui/Cargo.toml --all --check
cargo test --locked
python3 scripts/test-undo-state.py # after any scripts/gpui.sh command
cargo clippy --locked --all-targets -- -D warnings
scripts/gpui.sh test --locked
scripts/gpui.sh clippy --locked --all-targets -- -D warnings
scripts/gpui.sh clippy --locked --all-targets --features diagnostics -- -D warnings
scripts/gpui.sh check --locked --no-default-features
scripts/gpui.sh test --locked --no-default-features --features editor
scripts/test-document-actions.sh
python3 scripts/test-installation.py
python3 scripts/test-benchmark-open.py
python3 scripts/test-order-file.py
```

On Linux, leave out `test-document-actions.sh` and `test-installation.py`. They check the parts for Finder and Launch Services. Code for one system can fail on the other, so check a change to shared code on both if you can. For Linux, a virtual machine is enough.

For changes to saving or recovery, also fill a volume. Two tests check that a save and a recovery snapshot fail without harm when there is no room: the file, the unsaved ranges and the last two snapshots stay as they were. They fill the volume they are given, so make a small one for them and never name a disk in use.

```sh
hdiutil create -size 480m -fs APFS -volname Small target/small.dmg
hdiutil attach -nobrowse -mountpoint target/small target/small.dmg
NRR_SMALL_VOLUME=$PWD/target/small cargo test --locked --lib -- --ignored --test-threads=1 without_room
hdiutil detach target/small
```

On Linux, `sudo mkdir -p /mnt/small && sudo mount -t tmpfs -o size=480m,uid=$(id -u) tmpfs /mnt/small` makes such a volume. With `TMPDIR` set to it, the other tests of the core keep their files there too.

## Update a local Developer ID installation

For maintainers with the installed app's Developer ID Application identity,
`python3 scripts/install-local.py` builds and tests the project, signs a
staged copy with a timestamp and replaces `/Applications/NotepadRR.app`.
Run it from a graphical login with write access to Applications. Save open
work first. The installer requests a normal quit and stops if the editor
stays open. It preserves a verified copy under `dist/local-backups/`.

The installer checks the signed app, the CLI and the extension registrations.
It reports the default text editor without changing existing associations.
This command does not notarize a release or publish anything to GitHub.
Use the diagnostic runner below for benchmarks without installing the app.

## Desktop regression checks

Run these checks in a graphical macOS login. Use a trusted diagnostic build of the current version. The script starts a separate receiver for the Finder selection test and requires a working private pasteboard. It launches three short-lived windows at 1,000 points and three at 440 points, with an isolated home per width. Leave focus on the test windows until they close. The report directory contains the timing samples and error output. A missing pasteboard service or failed launch fails this suite.

```sh
scripts/package-gpui.sh --diagnostics
# Use the app path printed by the preceding command
bash scripts/test-desktop.sh /path/to/NotepadRRCheck.app
```

For changes to loading, editing, file watching, undo, recovery or the patches under `scripts/`, also run the document checks. Each command fails if a document comes out wrong, a file is reported as changed for no reason or a closed document stays in memory. Keep the test window visible.

```sh
app=/path/to/NotepadRRCheck.app
python3 scripts/benchmark-open.py $app --mib 1 10 100 130 --pairs 1
python3 scripts/benchmark-open.py $app --mib 1 10 100 --pairs 1 --control
python3 scripts/benchmark-open.py $app --mib 1 100 --pairs 1 --operations
python3 scripts/benchmark-open.py $app --mib 1 100 130 --pairs 1 --restore
python3 scripts/benchmark-open.py $app --mib 1 50 --pairs 1 --reopen
python3 scripts/benchmark-open.py $app --mib 1 --pairs 1 --accessibility
python3 scripts/benchmark-open.py $app --mib 1 --pairs 1 --extension scss
python3 scripts/benchmark-open.py $app --mib 0.02 0.2 --pairs 1 --quick --extension rs
```

Compare instructions and memory with the [recorded results](docs/performance/OPTIMIZATION_RESULTS.md), or pass a build of the previous commit first to measure both in turns. The [method](docs/performance/BENCHMARK_METHODOLOGY.md) explains the options and how to read the numbers.

For repeat launches, sustained typing, large-file scrolling and current memory use, follow the [P1 desktop measurements](PERFORMANCE.md#p1-desktop-measurements) with the same diagnostic app.

For the CLI, Finder and Quick Look tests, point `NRR_TEST_APP` at a verified copy of the app from the DMG. The CLI installer needs a writable location outside the mounted volume. Use a disposable directory. By default these scripts use the local packaging output in `dist/gpui`. The native tests run on the processor the app was built for. See [how to build for Intel Macs](docs/guide.md#building-for-another-processor).

```sh
(
  export NRR_TEST_APP=/path/to/NotepadRR.app
  scripts/test-cli.sh && scripts/test-finder.sh && scripts/test-quicklook.sh
)
```

These checks exercise the executable, bundle resources and native test harnesses. Check live extension registration, Finder menus, Quick Look and user defaults separately in a test login.

The installation unit tests simulate PlugInKit records. For the [live installation checks](docs/parity.md#installation-checks-in-0952), run `python3 scripts/check-installation.py --expect 1.0.0 85` from Terminal in the test login, substituting the exact release and build under test. An unavailable PlugInKit connection leaves the check incomplete.

## Rehearse updates

Use a trusted stable image and its adjacent `.dmg.sha256` file. With Python 3 and OpenSSL on PATH, run the following from the repository root. Choose a new directory for each saved download.

```sh
python3 scripts/test-updates.py dist/NotepadRR-0.9.47-68-arm64-notarized.dmg --save-to target/update-check
```

The Python client fetches GitHub-shaped metadata and both files from a temporary HTTPS server on loopback. Only that client trusts the temporary certificate. The script compares the SHA-256 digest before and after transfer, then passes the downloaded metadata to the Rust test for release selection and retry. Omit `--save-to` to discard the download. Check signatures and notarization separately.

To exercise the interface, copy the saved `release.json` as `update-response.json` beside `NotepadRRCheck.app` in the generated `test-gpui-*` directory. Start the diagnostic app and choose **Help → Check for Updates…**. An empty file simulates a connection failure. Replace it with JSON and choose **Retry** to test a second response. Remove the file to restore network requests. This override only exists in diagnostic builds. Test the public feed and manual installation separately.

## Adding a language

1. Add a mode to [the language registry](gpui/src/editor/languages.rs). Choose a stable ID because recovery files remember it.
2. Check for conflicting filenames and extensions. Include a detection test for ambiguous names.
3. Add a small source fragment that exercises a language-specific token. Verify the colors in both themes and include non-ASCII text where practical.

## Panel layout

Use the corresponding Notepad++ dialog as the layout reference for every new or changed panel. Check the [upstream dialog resources](https://github.com/notepad-plus-plus/notepad-plus-plus/tree/master/PowerEditor/src) for the order of tabs, labels, fields, option groups and actions. Implement the layout in GPUI with the editor’s existing colors and macOS shortcuts. Keep shared controls in the same position when switching tabs. Leave unsupported actions out and document the gap.

Check the panel at the default window size and at the minimum width of 440 points. To start a diagnostics bundle at minimum width, create an empty file named `narrow-window` next to the generated `NotepadRRCheck.app`. Remove the file before collecting normal launch measurements. Verify that long labels fit, keyboard focus reaches the first field, Escape returns to the editor and clicks inside the panel never edit the document behind it.

## Reporting a problem

Include your macOS version and chip or your Linux distribution and desktop, the app version or commit, the shortest steps that reproduce the problem, and what you expected. For encoding and search bugs, specify the encoding and line endings. Use invented text in samples. Keep recovery files, private paths and real documents out of public issues.

## Pull requests

For release work, use the existing task ID in the [release plan](ROADMAP.md). Include the failing case, the result after the change and any remaining checks. Keep incomplete tasks open and update the [verification log](ROADMAP.md#verification-log) when the evidence is available.

Keep changes focused. Explain what you tested. For interface changes, include a screenshot of the affected area in light and dark mode if possible. For speed claims, include the workload, build profile and hardware so someone else can reproduce the measurement.
