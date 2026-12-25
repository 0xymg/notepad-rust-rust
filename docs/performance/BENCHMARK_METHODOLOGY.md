# Benchmark methodology

## Tools

| Script | Measures |
| --- | --- |
| `scripts/benchmark-open.py` | Open, first key, 60 keys, undo, watcher verdict, full-edit promotion |
| `scripts/benchmark-startup.py` | First callback and first key, paired builds |
| `cargo run --release --example open_bench` | Core loading alone, without a window |
| `scripts/test-undo-state.py` | Correctness of the names undo entries give to contents |

## Running the document benchmark

```sh
scripts/package-gpui.sh --diagnostics          # prints the bundle path
scripts/benchmark-open.py BASELINE CANDIDATE --mib 1 10 50 100 --pairs 3 --still
scripts/benchmark-open.py CANDIDATE --mib 1 10 100 --pairs 1
scripts/benchmark-open.py CANDIDATE --mib 1 10 100 --pairs 1 --control
```

- Each sample is a new process with a disposable profile and its own clone of a
  synthetic file with 128-byte lines. Build order alternates between pairs.
- Without `--still`, an extended attribute changes every second. A warning is
  then a false one. A run counts only if a change fell between opening and the
  verdict, at least one watcher poll before it.
- `--control` overwrites bytes in place and restores the modification time.
  Every build has to warn, which shows the check can fail.
- Builds from before the metadata fix cannot promote a file whose attributes
  changed. Use `--still` to compare their timing and memory.
- The original file must hash the same after every run that does not save.

## Reading the numbers

- `ms` ends at an application callback once the focused editor holds the
  expected text. It is not display latency. Nothing here measures presentation.
- `peak_rss` is the process lifetime maximum. `footprint` is the current value.
  macOS lowers the footprint by roughly 90 MiB when the window is not frontmost,
  so compare it only at stages that receive input.
- The window must stay focused. Closing it or typing in it spoils the sample.
- Files are in the page cache. These are warm opens.
- The first promotion follows a five second pause for the watcher. `ms` restarts
  at the promotion request, `process_ms` does not.
