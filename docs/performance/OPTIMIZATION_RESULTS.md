# Results

Baseline `62f6369` against `5b21a9b`, measured on 2026-12-25 on an Apple M3 Pro with
18 GB and macOS 27.3. Twenty runs per build and size in turns, no failures. Median,
95th percentile in brackets. The window was above the others without the keyboard, the
file cache warm and every sample a new process. See [the method](BENCHMARK_METHODOLOGY.md)
and the raw data in [pairs.json](../../benchmarks/open/pairs.json).

Linux, Intel Macs and faster word wrap came after these runs. In five pairs the build of
`cd3a938`, which has all of them, took the same times, instructions and memory
([steps.json](../../benchmarks/open/steps.json)).

Since `36b731c` a release built with `NRR_ORDER=1` has the functions of a launch side by
side. With a 100 MiB file that lowers the peak RSS by 7 to 9 MiB at every stage, see
[what was found and changed](#what-was-found-and-changed). The other numbers on this page
were not measured again. `steps.json` names the change `4558348`: its two series were
measured on a copy of it directly on `e79cfe3`, before `5b1b1e0`, which replaces
`chunks_exact` with `as_chunks`, came between them. That copy is not in this repository.

| Measurement | 1 MiB | 10 MiB | 50 MiB | 100 MiB |
| --- | ---: | ---: | ---: | ---: |
| Process start to document ready (ms) | 338 (368) → 332 (357) | 334 (359) → 326 (410) | 329 (347) → 313 (331) | 326 (370) → 319 (346) |
| Full-edit request to ready (ms) | n/a | 37 (49) → 41 (45) | 98 (129) → 60 (74) | 174 (191) → 79 (84) |
| First key handled (ms) | 8.0 (8.4) → 3.9 (4.1) | 3.8 (6.6) → 6.9 (9.6) | 3.8 (4.7) → 3.2 (3.4) | 3.8 (4.0) → 3.3 (4.0) |
| Key handled, p95 of 60 keys (ms) | 4.7 (4.8) → 0.3 (0.3) | 3.9 (4.9) → 0.3 (0.4) | 4.0 (5.3) → 0.4 (0.6) | 4.3 (5.2) → 0.3 (0.4) |
| CPU time for 60 keys (ms) | 442 (494) → 316 (362) | 361 (508) → 227 (371) | 365 (518) → 320 (399) | 382 (518) → 254 (372) |
| Instructions for 60 keys (million) | 967 (971) → 602 (604) | 955 (957) → 591 (594) | 1,042 (1,045) → 637 (641) | 1,045 (1,046) → 635 (637) |
| Drawings for 60 keys | 120 → 60 | 120 → 60 | 120 → 60 | 120 → 60 |
| Peak RSS after opening (MiB) | 91 (93) → 94 (94) | 89 (89) → 92 (92) | 89 (89) → 92 (92) | 89 (89) → 92 (92) |
| Peak RSS while editing (MiB) | 101 (101) → 99 (100) | 158 (158) → 113 (114) | 391 (392) → 172 (173) | 684 (684) → 244 (245) |
| Peak RSS after a recovery write (MiB) | 102 (102) → 100 (100) | 165 (165) → 114 (114) | 443 (444) → 172 (173) | 785 (786) → 244 (245) |
| Undo restores the clean state | 0/20 → 20/20 | 0/20 → 20/20 | 0/20 → 20/20 | 0/20 → 20/20 |

Full editing starts from pages that are already on the screen. Without the keyboard GPUI
draws every 33 ms, which hides what is left of the work in small files. Files below 10 MiB open in
the editor directly, so the first column has no value there. The peak after opening is a
little higher because the application now starts with a blank document instead of a
welcome screen.

The first key in a 10 MiB document takes longer although it needs fewer instructions, 26
instead of 32 million. The processor runs them at half the speed, 3.8 instead of 8.2
billion per second. Full editing now ends before the processor has speeded up.

## With the keyboard

Twenty runs per build and size in the front window, where GPUI draws up to 120 times a
second ([active.json](../../benchmarks/open/active.json)).

| Measurement | 1 MiB | 10 MiB | 50 MiB | 100 MiB |
| --- | ---: | ---: | ---: | ---: |
| Full-edit request to ready (ms) | n/a | 14 (17) → 8 (8) | 75 (87) → 31 (35) | 150 (167) → 59 (60) |
| Key handled, p95 of 60 keys (ms) | 1.03 (1.24) → 0.12 (0.18) | 2.81 (3.33) → 0.36 (0.52) | 2.75 (3.07) → 0.38 (0.43) | 2.59 (2.80) → 0.36 (0.40) |
| Key to next callback, p95 of 60 keys (ms) | 8.34 (8.40) → 8.36 (8.38) | 8.35 (9.21) → 8.38 (10.94) | 8.34 (8.45) → 8.35 (9.66) | 8.35 (8.36) → 8.34 (8.44) |
| Instructions for 60 keys (million) | 971 (976) → 662 (665) | 940 (945) → 579 (581) | 1,026 (1,078) → 627 (677) | 1,028 (1,079) → 623 (674) |
| Peak RSS after opening (MiB) | 100 (100) → 102 (103) | 95 (96) → 100 (101) | 95 (97) → 100 (101) | 95 (97) → 100 (100) |
| Peak RSS while editing (MiB) | 109 (109) → 108 (109) | 166 (167) → 123 (123) | 400 (400) → 181 (182) | 692 (693) → 253 (254) |

## Against the targets

| Target | Measured | |
| --- | --- | --- |
| First window callback, median ≤ 100 ms | 198 ms | Missed, see [limits](#known-limits) |
| First visible window, median ≤ 400 ms, p95 ≤ 700 ms | 198 and 222 ms, seen from outside | Met |
| Footprint of a resting blank window ≤ 100 MiB, stretch 80, long term 60 | 31 MiB | Met |
| 1 MiB file editable, p95 ≤ 500 ms from the request, ≤ 1 s from the process start | 33 and 357 ms | Met |
| 10, 50 and 100 MiB ready for full editing, p95 ≤ 1, 1.5 and 2.5 s | 0.05, 0.07 and 0.08 s | Met |
| Peak RSS in full editing, 50 MiB ≤ 220 MiB, 100 MiB ≤ 350 MiB, stretch 300 | 181 and 253 MiB | Met |
| Peak RSS of 100 MiB opened as pages ≤ 100 MiB | With the order of `36b731c`: 82 MiB when the document is ready and 87 MiB 0.3 s later. In the front window 92 and 97 MiB, and 103.5 MiB in one run of ten. Before: 90 and 95 MiB, in the front window 100 and 104 MiB | Met at the median |
| Key handled, p95 ≤ 2 ms | 0.1 to 0.6 ms in plain text, 0.9 to 1.1 ms in source code with the keyboard | Met |
| Callback after a key, p95 ≤ 8.33 ms | 8.34 to 8.38 ms | Missed by up to 0.05 ms. The display itself refreshes every 8.33 ms |
| No byte of a document changes by itself | No difference in any run, see the [regression report](REGRESSION_REPORT.md) | Met |

## What was found and changed

| Finding | Change | Before → after |
| --- | --- | --- |
| Opening a file from Finder or changing a tag moves ctime. The application took that for new contents and refused full editing | Compare the APFS data generation as well (`db266dc`) | No false warning, and a real change is still reported |
| The unsaved mark followed a counter that only grows | Name every state in the undo history (`9a5cbfd`) | Undo restores the clean state in 0 → 100% of the runs |
| Full editing held the text up to three times | Decode 1 MiB at a time into the rope (`13fe797`, `f13257b`) | 100 MiB: peak RSS 588 → 350 MiB, ready after 234 → 126 ms |
| Every line had a record of 60 to 70 bytes | Smaller records (`b5601df`), then one for up to 128 lines that do not wrap (`ae2db94`) | 100 MiB: 337 → 240 MiB. 10 MiB with ten million empty lines: 717 → 119 MiB |
| Each key drew the window twice, because an answer without suggestions drew it again | Draw only when the menu changes (`e6b896d`) | 120 → 60 drawings for 60 keys, key handled in 3.2 → 0.4 ms (p95, 1 MiB) |
| Every search copied the whole text into one string | Search blocks of lines, nearest first (`2a91b50`) | Find Next in 100 MiB: 246 → 4 ms of CPU time, 102 → 0 MiB of extra memory |
| Replace All replaced the whole document | Apply the matches as a list of small edits (`a666e85`) | 100 MiB: pause 188 → 43 ms, extra memory 490 → 36 MiB |
| Saving joined the text and encoded it into a second buffer | Encode piece by piece into the temporary file (`fa36209`) | 100 MiB: 333 → 110 ms, extra memory 169 → 0 MiB |
| Recovery held a second copy of an unsaved document while writing it and up to four while reading it | Write and read drafts in pieces (`8c76365`, `3830ba6`) | 100 MiB: footprint while writing 445 → 143 MiB, peak RSS after a restart 537 → 336 MiB |
| Syntect parsed the file again from the first line after every key | Keep the state each line ends in (`5083682`) | 52 KiB of SCSS: first key 1,162 → 24 ms, 60 keys 24.9 → 0.4 s of CPU time |
| 80% of Syntect's time went into rules that match nowhere | Ask an automaton first, compile rules only when needed (`6c83ccd`) | 1 MiB of SCSS: 10.5 → 1.5 s of CPU time. All 199 syntaxes, 128 KiB each: 32.7 → 9.3 s |
| Two rules in Syntect's JavaScript could repeat forever, for example at `x++ /* note */` in a Vue file | Go on with the next character when a state repeats (`8d27df0`) | The editor froze for good → it goes on |
| The queries that color a language were compiled for every document on the main thread, and those of an embedded language again with every key until the first pause | Compile them once, off the main thread, and leave the first parse to the background (`5b21a9b`) | 200 KiB of Rust, typed into right after opening: a key takes 18.6 → 2.2 ms (median), 60 keys 59 → 1.4 billion instructions |
| Turning on word wrap wrapped the text twice, first at the width of the whole window | Start with the width beside the line numbers and read the text once (`cd3a938`) | 100 MiB, against the baseline: 1,211 → 791 ms, peak RSS 828 → 373 MiB |
| The blinking caret kept about 90 MiB of graphics driver memory in use | Let the caret rest after ten seconds without input (`8ae2cae`) | Blank window in front: 129 → 42 MiB, about 9 → less than 1 ms of CPU time per second |
| With an assistive tool, every frame described the whole document again | Describe and send only the lines that changed (`4f9ee6e`) | 1 MiB: 60 keys 16.1 → 1.4 billion instructions, first key 28 → 15 ms |
| The window held the text of the last closed document | Release it when the focus moves (`a3fafa2`) | Live heap after closing 50 MiB: 81 → 13 MB |
| Files above 128 MiB could not be edited at all. The view made their ranges read-only again with every drawing | Ask whether the page is read-only (`1c66f61`) | Typing did nothing → it works, and both ends of a 1 GiB file are saved correctly |
| The 6,800 functions that run at launch and while a document opens lay on 1,009 of the 1,541 pages of the code, and every page one of them touches stays in memory | Count the calls in a second build and link the functions in that order (`36b731c`) | They share 290 pages. 100 MiB as pages, peak RSS in ten pairs: 99.8 → 92.4 MiB in the front window, 89.8 → 81.7 MiB without the keyboard, in full editing 253.0 → 244.7 and 244.1 → 235.2 MiB. The first key after the switch needs 5% fewer instructions. Footprint and the other instructions stay within their spread. So do the times, with two that lean one way, see below |

These numbers come from the runs made for each step, mostly one or two pairs, against the
build before it ([steps.json](../../benchmarks/open/steps.json)). The commit messages
describe the evidence and the trade-offs.

The order was measured with test copies on a Mac with Apple silicon. The release and the
build for Intel Macs were made the same way and checked for their layout, not measured.
Intel Macs have pages of 4 KiB, where functions that lie apart cost less, so the gain
should be smaller there. Linux packages are not ordered.

Two times lean one way in the front window. `full_draft.ms` is 952 instead of 936 ms and
higher in all ten pairs, and `full_typed.callback_p95_ms` is 8.41 instead of 8.37 ms and
higher in nine. Without the keyboard the first is 930 instead of 952 ms and lower in seven
pairs of ten, and the second does not move.

## Work on a 100 MiB document

Before is the build that first had this benchmark (`cc84477`). It already had the smaller
memory for opening. Medians of 5 runs per build, in turns
([operations.json](../../benchmarks/open/operations.json)). The longest pause is the
longest time without an answer from the window.

| Operation | CPU time (ms) | Longest pause (ms) | Extra peak memory (MiB) |
| --- | ---: | ---: | ---: |
| Find the last match | 65 → 63 | 18 → 20 | 108 → 7 |
| Find Next | 222 → 14 | 4 → 4 | 101 → 0 |
| Find Previous | 224 → 16 | 6 → 8 | 100 → 0 |
| Count | 214 → 209 | 7 → 7 | 100 → 1 |
| Count with a pattern | 62 → 47 | 7 → 7 | 100 → 0 |
| Find All | 55 → 50 | 6 → 11 | 100 → 0 |
| Scroll 60 pages | 528 → 463 | 9 → 11 | 0 → 0 |
| Insert 10 MiB | 38 → 30 | 29 → 22 | 40 → 35 |
| Undo it | 48 → 11 | 38 → 4 | 0 → 0 |
| Delete half of the text | 44 → 18 | 35 → 10 | 100 → 50 |
| Undo it | 87 → 58 | 79 → 52 | 60 → 60 |
| Type at 1,000 carets | 33 → 27 | 20 → 19 | 11 → 8 |
| Undo it | 50 → 41 | 31 → 25 | 7 → 4 |
| Replace one match | 64 → 46 | 4 → 3 | 100 → 0 |
| Replace All, 8,192 matches | 216 → 89 | 143 → 45 | 488 → 17 |
| Undo it | 133 → 67 | 125 → 61 | 78 → 18 |
| Redo it | 134 → 69 | 126 → 65 | 0 → 0 |
| Save | 82 → 60 | 5 → 6 | 100 → 0 |

Some short pauses grew by 2 to 5 ms: Find All, Find Previous, the search for the last
match and scrolling.

## Sizes

Three runs each, warm file cache ([sizes.json](../../benchmarks/open/sizes.json)). Files
from 10 MiB open as pages, and files above 128 MiB are edited in ranges. That is why
their numbers do not grow with the size. This series ran before the deleted copies described
[below](#launch-and-many-tabs) were removed, so every launch took about 170 ms longer.

| Size | Opens as | Process start to ready (ms) | Full-edit request to ready (ms) | Peak RSS opened (MiB) | Peak RSS edited (MiB) | Key handled p95 (ms) |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 0.001 MiB | editor | 484 | n/a | 98 | 102 | 0.24 |
| 0.1 MiB | editor | 440 | n/a | 98 | 104 | 0.23 |
| 1 MiB | editor | 509 | n/a | 101 | 106 | 0.20 |
| 4 MiB | editor | 486 | n/a | 108 | 114 | 0.21 |
| 9 MiB | editor | 503 | n/a | 121 | 126 | 0.19 |
| 9.99 MiB | editor | 485 | n/a | 123 | 129 | 0.21 |
| 10 MiB | pages | 502 | 41 | 99 | 121 | 0.23 |
| 25 MiB | pages | 496 | 41 | 99 | 143 | 0.25 |
| 50 MiB | pages | 533 | 74 | 99 | 179 | 0.24 |
| 100 MiB | pages | 489 | 76 | 99 | 251 | 0.20 |
| 127.9 MiB | pages | 501 | 94 | 99 | 291 | 0.20 |
| 128 MiB | pages | 470 | 108 | 99 | 291 | 0.26 |
| 128.1 MiB | pages | 505 | 8 | 99 | 105 | 0.22 |
| 250 MiB | pages | 467 | 8 | 99 | 105 | 0.21 |
| 500 MiB | pages | 486 | 8 | 99 | 105 | 0.28 |
| 1024 MiB | pages | 460 | 8 | 99 | 106 | 0.30 |

## Kinds of documents

1 MiB if not stated otherwise, two pairs each, without the keyboard
([documents.json](../../benchmarks/open/documents.json)).

| Document | Key handled, p95 (ms) | Instructions for 60 keys (million) | CPU time until settled (ms) | Peak RSS while editing (MiB) |
| --- | ---: | ---: | ---: | ---: |
| Plain log | 3.04 → 0.25 | 958 → 600 | 386 → 272 | 108 → 103 |
| Rust | 0.78 → 3.29 | 36,088 → 814 | 2,490 → 622 | 132 → 108 |
| JavaScript | 0.77 → 3.47 | 36,634 → 837 | 2,455 → 625 | 127 → 106 |
| TypeScript | 0.84 → 2.63 | 35,921 → 969 | 2,493 → 565 | 132 → 110 |
| JSON | 0.87 → 0.22 | 39,469 → 642 | 2,413 → 390 | 128 → 106 |
| XML | 4.95 → 0.26 | 1,457 → 906 | 607 → 428 | 108 → 107 |
| Markdown | 0.72 → 0.20 | 37,658 → 530 | 2,578 → 506 | 135 → 105 |
| Empty lines | 2.83 → 0.19 | 673 → 462 | 358 → 240 | 277 → 105 |
| Two bytes per line | 2.78 → 0.27 | 604 → 413 | 355 → 287 | 192 → 101 |
| One endless line | 3.24 → 0.66 | 1,180 → 1,006 | 553 → 449 | 113 → 111 |
| Characters outside ASCII | 2.30 → 0.24 | 1,197 → 961 | 428 → 386 | 112 → 108 |
| UTF-16 | 2.49 → 0.19 | 912 → 661 | 358 → 281 | 106 → 104 |
| CRLF | 3.45 → 0.25 | 916 → 660 | 419 → 337 | 108 → 105 |
| CR | 3.27 → 0.18 | 913 → 664 | 408 → 338 | 108 → 106 |
| 10 MiB, empty lines | 2.97 → 0.20 | 676 → 454 | 780 → 303 | 1,894 → 128 |
| 10 MiB, two bytes per line | 2.84 → 0.31 | 600 → 404 | 567 → 370 | 1,021 → 122 |
| 10 MiB, one endless line | 7.49 → 2.06 | 6,781 → 6,096 | 860 → 880 | 782 → 753 |

1 MiB of SCSS, which Syntect colors, takes 1.3 s of CPU time until its colors and folds are
complete. They equal those of a parse of the whole text after every pause in typing. A key
takes 1.0 ms meanwhile (p95). The baseline needed 10.5 s.

Source code opens without waiting until its language is prepared. Up to 256 KiB a key
parses at once, above that the background does it. The first key comes one frame after
the document has opened. Medians, and the 95th percentile of the keys of a run
([code.json](../../benchmarks/open/code.json), [active.json](../../benchmarks/open/active.json)).

| Document | Opened (ms) | Key handled, p95 (ms) | Instructions for 60 keys (million) | CPU time for 60 keys (ms) |
| --- | ---: | ---: | ---: | ---: |
| Rust, 20 KB | 83 → 67 | 5.4 → 4.1 | 1,232 → 1,015 | 539 → 455 |
| Rust, 200 KB | 108 → 63 | 17.2 → 1.6 | 47,099 → 817 | 3,044 → 254 |
| Rust, 1 MiB | 67 → 67 | 0.8 → 3.3 | 36,197 → 816 | 2,285 → 417 |
| TypeScript, 20 KB | 92 → 67 | 2.3 → 1.9 | 1,200 → 955 | 329 → 279 |
| TypeScript, 200 KB | 124 → 67 | 17.8 → 3.7 | 45,134 → 958 | 3,011 → 401 |
| TypeScript, 1 MiB | 86 → 67 | 0.8 → 1.7 | 36,008 → 961 | 2,274 → 267 |
| Rust, with the keyboard, 20 KB | 67 → 50 | 1.6 → 1.1 | 1,233 → 1,016 | 165 → 143 |
| Rust, with the keyboard, 200 KB | 96 → 50 | 17.3 → 0.9 | 46,571 → 873 | 3,060 → 131 |
| Rust, with the keyboard, 1 MiB | 51 → 32 | 1.1 → 1.0 | 9,076 → 826 | 685 → 139 |

Without the keyboard, a key in 1 MiB of source code takes longer than before, although
the new build does 2% of the work. It is nearly idle, and macOS runs it slowly in the
background: 2 million instructions in a millisecond of CPU time instead of 16. With the
keyboard the difference is gone.

## Launch and many tabs

Ten launches per build and width, median and 95th percentile. The tabs are the median of
5 rounds, the late callbacks their mean
([desktop.json](../../benchmarks/open/desktop.json)).

| Window | Before | After |
| --- | ---: | ---: |
| First frame callback (ms), 1000 pt | 203 (244) | 200 (229) |
| First frame callback (ms), 440 pt | 202 (231) | 195 (231) |
| First verified edit (ms), 1000 pt | 285 (329) | 273 (306) |
| First verified edit (ms), 440 pt | 281 (311) | 272 (318) |

macOS keeps deleted applications in its list of applications, and every benchmark run had
added one. With 2,000 of them both builds took 434 ms until the first callback, and 204 ms
in the next run without them. The scripts now remove their copies.

| 20 tabs and a 64 MiB file, medians | Before | After |
| --- | ---: | ---: |
| Key handled, p95 (ms), 1000 pt | 2.11 | 0.34 |
| Key handled, p95 (ms), 440 pt | 2.16 | 0.35 |
| Key to next callback, p95 (ms), 1000 pt | 8.45 | 8.41 |
| Key to next callback, p95 (ms), 440 pt | 8.46 | 8.48 |
| Instructions for a key (million), 1000 pt | 6.7 | 4.5 |
| Instructions for a key (million), 440 pt | 5.8 | 4.1 |
| Instructions for a scroll event (million), 1000 pt | 8.6 | 8.7 |
| Instructions for a scroll event (million), 440 pt | 7.9 | 7.9 |
| Scroll event to next callback, p95 (ms), 1000 pt | 8.40 | 8.39 |
| Scroll event to next callback, p95 (ms), 440 pt | 8.45 | 8.38 |
| Callbacks after more than 12.5 ms, of 120, 1000 pt | 0.6 | 0.6 |
| Callbacks after more than 12.5 ms, of 120, 440 pt | 2.2 | 0.4 |
| RSS with everything open (MiB), 1000 pt | 108 | 108 |
| RSS with everything open (MiB), 440 pt | 107 | 106 |

## Compared with other editors

Twenty launches per application and size, in rotating order. All three hold the whole
text: from 10 MiB on, NotepadRR switches to full editing by itself. Its last column is
what people get when they open such a file, a read-only page. The times are seen from
outside, from the start of the process until the window looks as it does at the end. The
CPU time runs until the process is quiet. Median, 95th percentile in brackets
([applications.json](../../benchmarks/open/applications.json)).

| Contents shown (ms) | NotepadRR | Nextpad++ | NotepadNext | NotepadRR, pages |
| --- | ---: | ---: | ---: | ---: |
| None | 198 (222) | 390 (428) | 267 (296) |  |
| 1 MiB | 230 (254) | 465 (500) | 277 (295) |  |
| 10 MiB | 268 (284) | 473 (553) | 287 (302) | 229 (254) |
| 100 MiB | 300 (323) | 587 (634) | 374 (395) | 227 (258) |

| CPU time until quiet (ms) | NotepadRR | Nextpad++ | NotepadNext | NotepadRR, pages |
| --- | ---: | ---: | ---: | ---: |
| None | 164 | 370 | 252 |  |
| 1 MiB | 171 | 437 | 287 |  |
| 10 MiB | 183 | 449 | 297 | 169 |
| 100 MiB | 242 | 548 | 387 | 168 |

| Peak footprint (MiB) | NotepadRR | Nextpad++ | NotepadNext | NotepadRR, pages |
| --- | ---: | ---: | ---: | ---: |
| None | 124 | 145 | 40 |  |
| 1 MiB | 128 | 170 | 47 |  |
| 10 MiB | 142 | 206 | 70 | 127 |
| 100 MiB | 272 | 582 | 264 | 127 |

NotepadRR shows its window and the document first at every size and needs the least CPU
time. NotepadNext has the lowest peak without a document and up to 10 MiB, and nearly the
same one with 100 MiB. At rest NotepadRR needs the least memory, once the graphics driver
has given its share back.

| Footprint after 1, 5 and 30 s (MiB) | NotepadRR | Nextpad++ | NotepadNext | NotepadRR, pages |
| --- | ---: | ---: | ---: | ---: |
| None | 124 / 31 / 31 | 144 / 48 / 52 | 40 / 41 / 39 |  |
| 1 MiB | 128 / 36 / 36 | 164 / 164 / 167 | 44 / 46 / 43 |  |
| 100 MiB | 272 / 273 / 180 | 576 / 576 / 579 | 262 / 263 / 263 | 127 / 35 / 34 |

| Idle CPU time (ms per s) | NotepadRR | Nextpad++ | NotepadNext | NotepadRR, pages |
| --- | ---: | ---: | ---: | ---: |
| None | 0.6 | 6.1 | 4.6 |  |
| 1 MiB | 0.7 | 14.4 | 31.6 |  |
| 100 MiB | 5.2 | 14.9 | 35.4 | 0.7 |

An earlier series of the day is in the same file. macOS then still listed the deleted test
copies of NotepadRR, which slowed down its launch alone. It needed 238 to 335 ms, and
NotepadNext was 11 ms faster with 1 MiB and 37 ms faster with 10 MiB.

## Compared with Sublime Text

Sublime Text 4 (build 4215) against a diagnostics build of NotepadRR 1.0.0, measured as
above on 2026-12-26: twenty launches per application and size, in rotating order, each
begun after 30 seconds without a key or pointer event. The script leaves out a launch
during which somebody used the keyboard or the pointer or other windows hid the test
window. It left out none of these. Both hold the whole text. NotepadRR opens a file of
10 MiB or more as a read-only page, which is the last column, and holds it in full in the
first because a switch of the diagnostics build asks for full editing. Sublime Text builds
caches for its syntaxes when it first runs, so its caches stayed between the launches.
The rest of its profile was new each time, like the profile of NotepadRR. Sublime Text
wraps the lines of a plain text file unless told otherwise and NotepadRR does not, so
the third column has Sublime Text with word wrap turned off, measured alone right after
the others. `Contents shown` is the first moment from which the middle of the window
looks as it does at the end. Median, 95th percentile in brackets
([sublime.json](../../benchmarks/open/sublime.json)).

| Contents shown (ms) | NotepadRR | Sublime Text | Sublime Text, no word wrap | NotepadRR, pages |
| --- | ---: | ---: | ---: | ---: |
| None | 214 (297) | 326 (551) | 309 (447) |  |
| 1 MiB | 247 (306) | 356 (504) | 335 (904) |  |
| 10 MiB | 280 (375) | 398 (436) | 382 (458) | 249 (396) |
| 100 MiB | 309 (529) | 1252 (1794) | 1120 (1562) | 229 (402) |

| CPU time until quiet (ms) | NotepadRR | Sublime Text | Sublime Text, no word wrap | NotepadRR, pages |
| --- | ---: | ---: | ---: | ---: |
| None | 167 | 350 | 335 |  |
| 1 MiB | 179 | 403 | 395 |  |
| 10 MiB | 191 | 478 | 461 | 182 |
| 100 MiB | 259 | 1382 | 1238 | 170 |

| Peak footprint (MiB) | NotepadRR | Sublime Text | Sublime Text, no word wrap | NotepadRR, pages |
| --- | ---: | ---: | ---: | ---: |
| None | 124 | 274 | 275 |  |
| 1 MiB | 128 | 304 | 305 |  |
| 10 MiB | 142 | 314 | 319 | 127 |
| 100 MiB | 272 | 415 | 420 | 127 |

The window of NotepadRR is on the screen after 205 to 215 ms, that of Sublime Text after
315 to 336 ms. A document of 1 MiB is shown 109 ms earlier in NotepadRR and one of 10 MiB
118 ms earlier. With 100 MiB its window looks final after 309 ms, that of Sublime Text
after 1,252 ms, or after 1,120 ms without word wrap. What the window of Sublime Text shows until then was not
recorded. NotepadRR needs half the CPU time or less, a fifth with 100 MiB. At its peak
it needs less than half the memory up to 10 MiB and two thirds with 100 MiB.

| Footprint after 1, 5 and 30 s (MiB) | NotepadRR | Sublime Text | NotepadRR, pages |
| --- | ---: | ---: | ---: |
| None | 124 / 31 / 31 | 275 / 104 / 104 |  |
| 1 MiB | 128 / 36 / 35 | 301 / 112 / 111 |  |
| 100 MiB | 272 / 273 / 180 | 419 / 228 / 228 | 127 / 35 / 34 |

| Idle CPU time (ms per s) | NotepadRR | Sublime Text | NotepadRR, pages |
| --- | ---: | ---: | ---: |
| None | 0.6 | 0.7 |  |
| 1 MiB | 0.6 | 0.8 |  |
| 100 MiB | 5.0 | 0.7 | 0.7 |

These two tables come from three runs per application and size, in which Sublime Text
ran with word wrap and peaked at 301 MiB with 1 MiB and at 419 MiB with 100 MiB. One run
of Sublime Text without a document is left out, because a key or the pointer was used.
At rest NotepadRR holds a third of the memory without a document and with 1 MiB, and
both idle below 1 ms per second. With 100 MiB held in full, Sublime Text is ahead:
it holds less after 5 s, 228 against 273 MiB, and idles at 0.7 ms per second where
NotepadRR needs 5.0. After 30 s NotepadRR holds 180 MiB against 228.

What the numbers leave out and how they were made:

- NotepadRR ran as a diagnostics build of 1.0.0, which the script needs, not as the
  published application. That build keeps its profile beside itself, writes four small
  files of timings at its first frame and has the switch for full editing. It leaves out
  two steps that the published application takes at its first frame: the link for `nrr`
  on a first launch from Applications and the startup check of the Finder integration.
  Their cost was not measured.
- Both applications ran as copies with an identifier of their own and a new signature.
- Sublime Text runs its plugins and its crash reporter in processes of their own. Their
  time and memory are not counted.
- The tables show Sublime Text between a first launch and a later one: caches kept, the
  rest of the profile new. With the whole `Library` folder of its test home kept from one
  launch to the next, and both applications in turns again, its window came after
  296 (329) ms and a document of 1 MiB after 303 (335) ms, against 197 (237) and
  231 (250) ms for NotepadRR. That profile holds what the test launches left: the
  settings Sublime Text comes with and no licence. With no caches either, as on the
  first launch after installing, Sublime Text needs 375 (419) ms and 789 ms of CPU time,
  and 1,296 ms for 100 MiB.
- Every application opens at its own size and with its own settings: Sublime Text at 800
  by 633 points with a minimap, NotepadRR at 1,000 by 685 without one. NotepadRR with
  word wrap was not measured. Turning it on in a 100 MiB document stops the window of
  NotepadRR for 0.8 seconds, see [Known limits](#known-limits).
- The test folder lies in a Git checkout. When a document is open, Sublime Text looks up
  the branch and counts the changed files of that checkout for its status bar, and
  NotepadRR shows neither. As far as that work runs in its main process, it is in the
  figures of Sublime Text, and it would not arise outside a repository.
- NotepadRR asks GitHub for the newest release at every launch. That request is part of
  every launch here.
- Only the launch and the opening of a document were compared, not editing, searching or
  scrolling.
- Other programs, among them a simulator of another project, kept the load average of
  the Mac between 4.7 and 9.6 during the twenty launches per size, at 6.9 in the middle.
  It reached 15.5 while Sublime Text ran without word wrap and lay between 1.7 and 5.9
  during the memory runs.
- An earlier attempt of every series but the one without word wrap is in the same file.
  Most of it was made before the script marked launches, partly while somebody used the
  Mac. In its first six launches per size, five with 100 MiB, the window of NotepadRR
  drew nothing and the documents were never loaded, which made NotepadRR look faster
  than it is. Its memory series lost two runs of NotepadRR
  that ended before their 30 seconds were over. No crash report exists for them. The
  likely cause of both is the person at the Mac: a key meant for another window can
  close a test window, a pointer over one makes it draw, and a window that others hide
  stops drawing.

## Known limits

- The first window needs 198 ms until its first callback. An empty window made with
  AppKit alone needs about 130 ms on the same Mac, so 100 ms are out of reach for this design.
- While the window is drawn, macOS counts about 90 MiB for the graphics driver. Only a
  window that rests gets below 100 MiB.
- A document that is one endless line of 10 MiB still peaks at 750 MiB.
- Turning on word wrap in a 100 MiB document stops the window for 0.8 seconds.
- A search that can match a line break, or that looks around, still copies the text.
- Saving classic Mac line endings or a legacy encoding still copies the text.
- Each checkpoint writes every unsaved document again, also the unchanged ones.
- A program that writes through a live shared mapping and also restores mtime is not
  noticed until it unmaps the file. Volumes without a data generation keep the old
  warning behaviour.
- Undo inside a cloned view does not clear the unsaved mark.

## Not measured

- When a frame reaches the display. Callbacks and pictures from outside are not that.
- A cold disk cache, memory pressure and other Macs.
- Physical keyboards, input methods and VoiceOver itself. Keys were sent to the window,
  and the description was read through the same interface VoiceOver uses.

## What to do next

1. Wrap large documents in the background, viewport first.
2. Write only the drafts that changed. This needs a new format for the recovery file.
3. Measure frames with the display link instead of callbacks.
