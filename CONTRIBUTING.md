# Contributing to notepad-rust-rust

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
```

## Adding a language

1. Add a mode to [the language registry](gpui/src/editor/languages.rs). Choose a stable ID because recovery files remember it.
2. Check for conflicting filenames and extensions. Include a detection test for ambiguous names.
3. Add a small source fragment that exercises a language-specific token. Verify the colors in both themes and include non-ASCII text where practical.

## Reporting a problem

Include your macOS version, chip, app version or commit, the shortest steps that reproduce the problem, and what you expected. For encoding and search bugs, specify the encoding and line endings. Use invented text in samples. Keep recovery files, private paths and real documents out of public issues.

## Pull requests

Keep changes focused. Explain what you tested. For interface changes, include a screenshot of the affected area in light and dark mode if possible. For speed claims, include the workload, build profile and hardware so someone else can reproduce the measurement.
