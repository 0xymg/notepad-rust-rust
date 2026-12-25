# Baseline

Commit `62f6369` with only the probe added, measured on 2026-12-25. Apple M3 Pro,
18 GB, macOS 27.3. The desktop was in use, with a one-minute load of 5.6 to 13.4.
Median of three runs, maximum in brackets. Raw data:
[still.json](../../benchmarks/open/still.json).

| Stage | 1 MiB | 10 MiB | 50 MiB | 100 MiB |
| --- | ---: | ---: | ---: | ---: |
| Open request to editor ready (ms) | 10.92 (16.69) | 8.35 (16.68) | 8.55 (8.87) | 8.32 (8.34) |
| Full-edit request to ready (ms) | n/a | 39.87 (41.01) | 134.76 (142.24) | 288.88 (294.42) |
| Peak RSS after full edit (MiB) | 109.75 (110.31) | 169.69 (171.72) | 445.38 (448.48) | 786.75 (788.83) |
| Undo restores the clean state | 0/3 | 0/3 | 0/3 | 0/3 |

Files of 10 MiB and more open as read-only pages first, so their open time does
not grow with size.

## Reported problems

| Report | Finding |
| --- | --- |
| False "File changed on disk" | Reproduced. Finder and any attribute change move ctime, and the stamp treated that as new contents. Full editing was refused as well. |
| Undo leaves the document unsaved | Reproduced in every run. |
| High memory at 100 MiB full edit | Reproduced, and higher than reported. |
| 7.06 s CPU for the first 1 MiB file | **Not reproduced.** Total process CPU was 0.22 to 0.55 s for `.log`, `.txt`, `.rs`, `.md`, `.json`, `.xml` and `.csv`, one run each. The cause is unknown. |
| 131 MiB blank footprint | Partly explained. About 140 MiB in front and 46 MiB behind another window, with a live heap near 19 MiB. Most of the rest is graphics memory. |
