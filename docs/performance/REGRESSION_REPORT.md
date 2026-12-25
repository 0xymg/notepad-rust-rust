# Regression report

State at `c94ff4f`.

| Check | Result |
| --- | --- |
| Core tests | 149 passed, 1 ignored |
| Application tests | 313 passed, 4 ignored |
| Undo name tests | 17 passed |
| False warning after attribute changes | None in 1 run at 1 MiB, 1 at 10 MiB and 2 at 100 MiB. One earlier 100 MiB run timed out without a verdict, as did the baseline beside it |
| Overwrite with restored mtime | Reported in 6 of 6 runs at 1, 10 and 100 MiB |
| Core clippy, `-D warnings` | Clean |
| Application clippy, `-D warnings` | One `large_enum_variant` error on `WindowSource`, also present at `62f6369` |
| Release build without a debug override | Packages and passes the probe at 1 and 100 MiB |
| Builds without default features | Check passes. `editor` only: 285 passed, 2 ignored |

## New tests

- Streamed and whole decoding accept, reject and produce the same text across
  1 MiB boundaries for UTF-8 and UTF-16, including truncated input and NUL.
- Both routes to a full buffer agree on text, offset, stamp and refusals.
- Attribute changes during and after a read are accepted. A same-size write with
  a restored mtime is not.
- Undo, redo, save during undo, coalescing and history eviction name contents
  consistently. Recovered drafts and pending ranges never become clean.

## Build fix

rustc strips release proc macros with an objcopy that can misalign their string
table. dyld on macOS 27 refuses to load them and the build fails with "can't find
crate". `gpui/Cargo.toml` now skips stripping for build tools.
