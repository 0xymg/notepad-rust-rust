# Results

Baseline `62f6369` against `c94ff4f`. Three interleaved pairs per size on the
machine and load described in [BASELINE.md](BASELINE.md). Median, maximum in
brackets. Raw data: [still.json](../../benchmarks/open/still.json).

| Measurement | Before | After |
| --- | ---: | ---: |
| Peak RSS, 10 MiB full edit (MiB) | 169.69 (171.72) | 132.50 (132.83) |
| Peak RSS, 50 MiB full edit (MiB) | 445.38 (448.48) | 229.62 (229.88) |
| Peak RSS, 100 MiB full edit (MiB) | 786.75 (788.83) | 350.88 (350.89) |
| Full-edit ready, 10 MiB (ms) | 39.87 (41.01) | 25.47 (28.84) |
| Full-edit ready, 50 MiB (ms) | 134.76 (142.24) | 66.55 (92.52) |
| Full-edit ready, 100 MiB (ms) | 288.88 (294.42) | 139.89 (154.22) |
| First key after 10 MiB full edit (ms) | 5.01 (7.03) | **9.36 (9.64)** |
| Undo restores the clean state | 0/12 | 12/12 |

## Against the targets

Three samples cannot establish a p95. The maximum is shown instead.

| Target | Observed maximum | Status |
| --- | ---: | --- |
| 1 MiB warm open ≤ 500 ms | 10.94 ms | Within, callback only |
| Full edit 10 / 50 / 100 MiB ≤ 1 / 1.5 / 2.5 s | 0.03 / 0.09 / 0.15 s | Within, callback only |
| 100 MiB paged peak ≤ 100 MiB | 105.16 MiB | **Missed** |
| 50 MiB full-edit peak ≤ 220 MiB | 229.88 MiB | **Missed** |
| 100 MiB full-edit peak ≤ 350 MiB | 350.89 MiB | **Missed by 1 MiB** |
| Key dispatch p95 ≤ 2 ms | 2.8 to 5.1 ms per run | **Missed** |
| Blank footprint ≤ 100 MiB | about 140 MiB | **Missed**, not started |
| Startup targets | not measured | Not started |

## What changed

1. **Decode in place.** UTF-8 bytes become the string without a copy.
2. **Metadata is not content.** A changed ctime is adopted only if device,
   inode, size, mtime and the APFS data generation all match.
3. **Undo returns to clean.** Each undo entry names its contents, and the saved
   name is compared with the current one.
4. **Streamed full edit.** The file is decoded in 1 MiB pieces into the editor's
   rope on a background thread. Before this, up to three copies of the text and
   a 37 MiB row vector were freed but stayed resident.

## Known limits

- The first key after a 10 MiB full edit is slower in all three pairs. 50 and
  100 MiB do not show it. The cause has not been found.
- A program that writes through a live shared mapping and also restores mtime is
  not noticed until it unmaps the file. Small unedited UTF-8 files are still
  compared byte for byte.
- Volumes without a data generation keep the old warning behaviour.
- A document made clean by undo can be reloaded automatically when the file
  changes on disk. That discards its redo steps.
- Undo inside a cloned view does not clear the unsaved mark.

## Not measured

Comparison with Nextpad++ and NotepadNext, startup, 250 MiB to 1 GiB files, long
lines, non-UTF-8 encodings, search, save, recovery and display latency.
