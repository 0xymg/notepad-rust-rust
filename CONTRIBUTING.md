# Contributing to NotepadRR

Start with the [macOS build](README.md#build-on-macos). The Rust core and GPUI application have separate manifests and lockfiles. Run these checks from the repository root.

```sh
cargo fmt --all --check
cargo fmt --manifest-path gpui/Cargo.toml --all --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
scripts/gpui.sh test --locked
scripts/gpui.sh clippy --locked --all-targets -- -D warnings
scripts/gpui.sh check --locked --no-default-features
scripts/gpui.sh test --locked --no-default-features --features editor
scripts/test-document-actions.sh
```

## Adding a language

1. Add a mode to [the language registry](gpui/src/editor/languages.rs). Choose a stable ID because recovery files remember it.
2. Check for conflicting filenames and extensions. Include a detection test for ambiguous names.
3. Add a small source fragment that exercises a language-specific token. Verify the colors in both themes and include non-ASCII text where practical.

## Panel layout

Use the corresponding Notepad++ dialog as the layout reference for every new or changed panel. Check the [upstream dialog resources](https://github.com/notepad-plus-plus/notepad-plus-plus/tree/master/PowerEditor/src) for the order of tabs, labels, fields, option groups and actions. Implement the layout in GPUI with the editor’s existing colors and macOS shortcuts. Keep shared controls in the same position when switching tabs. Leave unsupported actions out and document the gap.

Check the panel at the default window size and at the minimum width of 440 points. To start a diagnostics bundle at minimum width, create an empty file named `narrow-window` next to the generated `NotepadRRCheck.app`. Remove the file before collecting normal launch measurements. Verify that long labels fit, keyboard focus reaches the first field, Escape returns to the editor and clicks inside the panel never edit the document behind it.

## Reporting a problem

Include your macOS version, chip, app version or commit, the shortest steps that reproduce the problem, and what you expected. For encoding and search bugs, specify the encoding and line endings. Use invented text in samples. Keep recovery files, private paths and real documents out of public issues.

## Pull requests

For release work, use the existing task ID in the [release plan](ROADMAP.md). Include the failing case, the result after the change and any remaining checks. Keep incomplete tasks open and update the [verification log](ROADMAP.md#verification-log) when the evidence is available.

Keep changes focused. Explain what you tested. For interface changes, include a screenshot of the affected area in light and dark mode if possible. For speed claims, include the workload, build profile and hardware so someone else can reproduce the measurement.
