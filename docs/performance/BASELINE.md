# Baseline

Commit `62f6369` with only the probe added, measured on 2026-12-25 on an Apple M3 Pro
with 18 GB and macOS 27.3. Twenty runs per size, in turns with the current build, at a
one-minute load of 4.3 to 8.8 Median, 95th percentile in brackets. Window above others
without the keyboard, warm file cache, new process each time. Raw data:
[pairs.json](../../benchmarks/open/pairs.json), [method](BENCHMARK_METHODOLOGY.md).

| Stage | 1 MiB | 10 MiB | 50 MiB | 100 MiB |
| --- | ---: | ---: | ---: | ---: |
| Process start to document ready (ms) | 338 (368) | 334 (359) | 329 (347) | 326 (370) |
| Full-edit request to ready (ms) | n/a | 37 (49) | 98 (129) | 174 (191) |
| First key handled (ms) | 8.0 (8.4) | 3.8 (6.6) | 3.8 (4.7) | 3.8 (4.0) |
| Key handled, p95 of 60 keys (ms) | 4.7 (4.8) | 3.9 (4.9) | 4.0 (5.3) | 4.3 (5.2) |
| Redraws for 60 keys | 120 | 120 | 120 | 120 |
| Peak RSS while editing (MiB) | 101 (101) | 158 (158) | 391 (392) | 684 (684) |
| Peak RSS after a recovery write (MiB) | 102 (102) | 165 (165) | 443 (444) | 785 (786) |
| Undo restores the clean state | 0/20 | 0/20 | 0/20 | 0/20 |

Files of 10 MiB and more open as read-only pages first, so their open time does not
grow with the size.

## Reported problems

| Report | Finding |
| --- | --- |
| False "File changed on disk" | Reproduced. Opening a file from Finder and any change of an attribute move ctime, and the stamp treated that as new contents. Full editing was refused as well. |
| Undo leaves the document unsaved | Reproduced in every run. The mark followed a counter that only grows. |
| 589 MiB peak while a large file is switched to full editing | Reproduced, and higher: 684 MiB for 100 MiB. The text existed up to three times, and every line had a record of about 60 bytes. |
| 131 MiB footprint of a blank window | Reproduced: 129 MiB in front. About 90 MiB are memory the graphics driver keeps for every process that draws, and the blinking caret never let it go. The live heap is near 12 MiB. |
| 7.06 s of CPU time for the first 1 MiB file | **Not reproduced as reported.** The report does not name the language. Files without a highlighter and those Tree-sitter colors take 0.2 to 0.6 s. A 1 MiB SCSS file took 10.5 s, reStructuredText 17.6 s and PHP 6.1 s, all in Syntect. That is the likely cause. |
| | A second cost adds to it: with an assistive tool connected, a 1 MiB document took 80 ms of CPU time for every second in which the caret blinked. |

An earlier version of this page gave 170, 445 and 787 MiB for 10, 50 and 100 MiB. Those
runs had activated the window while an assistive tool was connected.
