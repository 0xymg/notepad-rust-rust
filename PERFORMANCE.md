# Launch and editing diagnostics

Opening, editing, searching, saving, recovery, memory at rest and the
comparison with other editors have their own pages in `docs/performance`: the
[results](docs/performance/OPTIMIZATION_RESULTS.md) against the
[baseline](docs/performance/BASELINE.md), the
[method](docs/performance/BENCHMARK_METHODOLOGY.md), the
[plan and decisions](docs/performance/OPTIMIZATION_PLAN.md) and the
[regression report](docs/performance/REGRESSION_REPORT.md). Where they differ
from a section below, the newer measurement applies. This page keeps the
history of launch times and the desktop measurements with many tabs.

## Keyboard layout confirmation · 2026-12-22

The [confirmation run](benchmarks/p1/keyboard-confirm/samples.json) used
the same two modes of the diagnostic app at a lower one-minute system
load average of 3.73–6.71. All 12 pairs had foreground activation,
focus, valid layout metadata, Metal pipeline reuse and a verified edit.
The separate [warm-up](benchmarks/p1/keyboard-confirm/warmup.json) is
excluded. Each width contributed six pairs.

| Median (ms) | Normal | Deferred | Paired change | Deferred faster |
| --- | ---: | ---: | ---: | ---: |
| First callback | 179.49 | 176.45 | −6.02 | 8/12 |
| Layout lookup plus key dispatch | 0.589 | 0.602 | +0.023 | 4/12 |
| Layout lookup plus key to next callback | 12.26 | 10.87 | −0.80 | 6/12 |
| Start through first edit callback | 261.63 | 252.07 | −12.79 | 10/12 |

The decision to use deferred lookup in the local build is based on
time through the first verified edit. It improved in five of six pairs
at each width. Paired median first callback time increased by 1.21 ms
at 1,000 pt and decreased by 7.64 ms at 440 pt. The longest explicit
layout lookup took 0.012 ms. Dispatch including lookup cost slightly
more, and the next callback was earlier in only half the pairs. The
100 ms first callback goal remains open.

The [macOS platform patch](scripts/patches/gpui_platform_macos-input.patch)
shares one initial keyboard snapshot between the layout and shortcut
mapper. Bindings with remapping disabled skip the lookup. A system
layout change invalidates any pending startup snapshot and continues
through GPUI's existing change handler. The production version removes
the experiment switch and timing logs. Physical input, live layout
changes and IME composition still need an interactive check.

The [eight workloads](benchmarks/p1/keyboard-confirm/workloads.json)
include two runs of each mode at each width. Each run verified all 120
characters and all 120 scroll steps of 48 pixels each. The table shows
medians across the four runs per mode, including the median of each
run's p95. The RSS readings are cumulative across the five checkpoints.

| Metric | Normal | Deferred |
| --- | ---: | ---: |
| Empty window RSS (MiB) | 94.75 | 95.17 |
| One edited tab RSS (MiB) | 102.84 | 103.35 |
| 20 tabs RSS (MiB) | 106.52 | 106.90 |
| 20 tabs plus paged 64 MiB file RSS (MiB) | 111.35 | 111.90 |
| RSS after scrolling (MiB) | 112.94 | 114.43 |
| Typing callback p95 (ms) | 8.35 | 8.35 |
| Scroll callback p95 (ms) | 8.40 | 8.70 |
| Typing / scroll intervals over 12.5 ms | 0 / 2 | 1 / 0 |

This sample shows no memory improvement. Further memory work should
separate private allocations from shared pages and repeat measurements
after closing tabs. RSS alone cannot identify retained editor buffers.

## Deferred keyboard layout lookup · 2026-12-22

All [24 launches](benchmarks/p1/keyboard-samples.json) retained the first
character and had focus, foreground activation, valid layout metadata and
Metal pipeline reuse. The [warm-up](benchmarks/p1/keyboard-warmup.json)
is separate. The one-minute system load average ranged from 61.36 to
87.70. Compare the 12 matched pairs within this run. The absolute times
are unsuitable for comparison with the earlier idle measurements.

The experimental build shares a lazy layout and shortcut mapper until
the input source changes. Both modes explicitly resolve the keyboard
layout before the synthetic keystroke. The longest deferred lookup at
that point took 0.024 ms. AppKit may have initialized input services
earlier in the launch.

| Median (ms) | Normal | Deferred | Paired change | Deferred faster |
| --- | ---: | ---: | ---: | ---: |
| GPUI application creation | 183.70 | 159.77 | −24.09 | 9/12 |
| First callback | 385.00 | 353.27 | −30.69 | 7/12 |
| Layout lookup plus key dispatch | 0.631 | 0.821 | +0.190 | 2/12 |
| Layout lookup plus key to next callback | 18.92 | 11.81 | −4.11 | 8/12 |
| Start through first edit callback | 565.32 | 499.88 | −17.52 | 8/12 |

Paired changes use the median of differences matched by round and width.
The key callback already includes dispatch. Start through first edit
already includes lookup, so only the two key intervals add lookup time.

The editor rendered during dispatch on 3 of 12 normal launches and 5 of
12 deferred launches. For the six pairs without synchronous rendering on
either side, the median dispatch difference was +0.020 ms before layout
lookup. This is a descriptive subset. It does not establish causality.
Keep the normal build unchanged pending a quieter comparison of first-key
cost, repeated typing and scrolling. A synthetic key cannot verify
physical input or input method composition. The 100 ms goal remains open.

## macOS startup and pasteboards · 2026-12-22

All [20 launches](benchmarks/p1/platform-samples.json) had foreground
activation, editor focus, Metal pipeline reuse and a verified edit. The
[warm-up](benchmarks/p1/platform-warmup.json) is separate. This run used
a single instrumented binary. The candidate defers acquiring both the
general and Find pasteboard handles until first use. Neither variant
reads clipboard contents for the benchmark.

| Median (ms) | Normal | Deferred | Paired change | Deferred faster |
| --- | ---: | ---: | ---: | ---: |
| First callback | 216.31 | 233.47 | +9.23 | 4/10 |
| Start through first edit callback | 348.36 | 351.68 | −7.64 | 6/10 |

The median paired change uses differences within the same round and
width. It can have a different sign from the difference of the group
medians. Keep the existing pasteboard setup. It took 0.29 ms at the
median, with a maximum of 0.56 ms. Deferring it gave no consistent
improvement. Compare timings within this run because the baseline
varied appreciably across runs.

Of the 102.21 ms median spent creating the GPUI application, the largest
measured interval covered the initial macOS keyboard layout and shortcut
mapper setup (56.50 ms). Other intervals included shared application and
delegate lookup (30.96 ms) and display setup (11.43 ms). These intervals
include the first use of shared OS services, so removing one call may
simply shift its cost to a later call.

For keyboard experiments, pass `--probe-layout` to
`scripts/benchmark-startup.py` with two instrumented diagnostic bundles.
The probe resolves the system layout and shortcut mapping before
dispatching the first synthetic keystroke. It reports elapsed time and
requires a valid ID and display name without logging either value. This
time is included in start through first edit. Physical keyboard input,
input method composition and live layout switching need separate checks.

## P1 results · 2026-12-22

All [16 measured launches](benchmarks/p1/startup.json) had editor focus,
foreground activation, Metal pipeline reuse and a verified first edit.
The separate [warm-up](benchmarks/p1/warmup.json) took 623.89 ms to the
first callback. It did not reuse Metal pipelines. One warm-up is
insufficient to estimate cold startup.

| Median (ms) | Normal | Early session read | Paired change | Early faster |
| --- | ---: | ---: | ---: | ---: |
| First callback | 167.93 | 170.75 | +0.50 | 4/8 |
| Start through first edit callback | 263.23 | 265.87 | −1.92 | 4/8 |

The paired change is the median of within-pair differences. Keep normal
session scheduling. The empty profile experiment showed no consistent
advantage. The normal build spent a median 81.71 ms creating the GPUI
application, 29.39 ms entering the launch callback and 31.37 ms opening
the window. The 100 ms warm first callback goal remains open.

The [wide](benchmarks/p1/events-1000.json) and
[narrow](benchmarks/p1/events-440.json) runs verified every character
and moved 48 pixels on each of 120 scroll steps per window. Each row
summarizes one run. The file readiness time includes the wait for the
next polling callback.

| Workload | [1,000 pt](benchmarks/p1/summary-1000.json) | [440 pt](benchmarks/p1/summary-440.json) |
| --- | ---: | ---: |
| Key dispatch median / p95 (ms) | 1.00 / 1.60 | 0.87 / 1.86 |
| Key to callback median / p95 (ms) | 8.33 / 8.71 | 8.33 / 8.35 |
| Scroll to callback median / p95 (ms) | 8.33 / 8.65 | 8.33 / 8.36 |
| Key / scroll intervals over 12.5 ms | 1 / 1 | 0 / 2 |
| 64 MiB paged tab ready (ms) | 8.30 | 8.33 |
| Empty window RSS (MiB) | 95.47 | 95.75 |
| 20 tabs RSS (MiB) | 98.52 | 107.23 |
| 20 tabs plus paged file RSS (MiB) | 103.30 | 111.81 |
| RSS after scrolling (MiB) | 105.48 | 114.22 |

A callback can cross the 8.33 ms threshold by a few microseconds.
Report intervals longer than 12.5 ms (1.5 times the nominal budget)
alongside the strict counts and maximum. Four of 480 intervals crossed
12.5 ms. Neither counter measures dropped display frames.

## P1 desktop measurements

Use a fresh diagnostic build in an interactive macOS session. Leave the
test windows in front and avoid typing or moving the pointer during the run.

```sh
scripts/package-gpui.sh --diagnostics
# Supply the path printed by the packager.
python3 scripts/benchmark-p1.py /path/to/NotepadRRCheck.app
```

The runner saves one warm-up separately and then alternates launch order
for four pairs at each of 1,000 and 440 points. Both variants use the
same binary. The baseline starts the session read in the launch callback.
The candidate starts that single read just before entering the AppKit run
loop. Each process gets a fresh profile and a temporary copy of the app.
This tests repeat launches with empty profiles. Restoring a real session
and launching via Finder are separate scenarios.

Timing starts inside the executable, before GPUI application creation.
The ten intervals in `stages_ms` add up to the first GPUI frame callback.
The launch interval includes entering the run loop and display setup.
The prepare interval covers scheduling, while the actual read runs on a
worker. Compare paired changes in both first callback and first verified
edit. Only pairs with two foreground samples count.

The second part runs once per width using the baseline launch path.
Use `--workload-only` to repeat just this part. The runner records the
following in a new `target/p1-results-*` directory.

- Each of 120 synthetic letters must leave the expected text in the
  focused editor. The first 20 tabs comprise that document and 19
  additional 4 KiB scratch documents.
- The editor opens a generated 64 MiB plain text file through its normal
  asynchronous file loader. File readiness ends when the paged tab becomes
  active. Then 120 scroll events target the middle of the window, each
  requesting 48 pixels of movement. Check the distance and stationary
  steps alongside the timing results.
- RSS samples cover the empty window after 30 callbacks, one edited tab,
  20 tabs, the additional large file and the end of scrolling. These
  samples measure current process residency, including shared memory.
- Each event reports dispatch time and elapsed time from dispatch start
  to the next GPUI callback in microseconds. Summaries give medians and
  p95 in milliseconds. The 8.33 ms threshold represents a 120 Hz budget.
  Callback timing alone cannot establish the panel refresh rate, actual
  frame presentation, or hardware input latency.

## Queued pointer hide experiment · 2026-12-22

The v10 build combines the v8 changes
with a main-thread task that asks AppKit to hide the pointer after
key delivery. It coalesces repeated requests. Pointer activity or a key
window change restores GPUI's visibility flag and cancels a pending hide
unless another key has arrived. The text caret keeps its own blink timer.

The [16 launches](benchmarks/startup-p0-pointer.json) compared v5 and
v10 diagnostic bundles with four pairs per width (1,000 and 440 pt).
Each launch used a temporary copy of NotepadRRCheck and a fresh profile.
The installed RC1 app was outside the comparison. All launches had focus
and foreground activation and retained the test character.

| Metric (ms) | v5 median | v10 median | Median paired change | v10 faster |
| --- | ---: | ---: | ---: | ---: |
| First frame callback | 371.06 | 359.11 | −6.32 | 5/8 |
| Dispatch | 3.82 | 0.62 | −3.23 | 8/8 |
| Key to next callback | 25.99 | 16.92 | −3.72 | 4/8 |
| Start to first edit callback | 567.65 | 537.42 | −26.72 | 5/8 |

Dispatch took less than 1 ms in six v10 launches. The other two wide
launches still rendered synchronously. All eight v5 launches rendered
synchronously. The paired change compares the same width and round.
Only dispatch improved in every pair. The next callback arrived sooner
in half the pairs, so this run cannot establish lower display latency.
The comparison covers the combined changes and cannot isolate the
effect of queuing the pointer hide.

The normal build now applies the same changes to the staged
[window dispatch](scripts/patches/gpui-input.patch),
[editor caret](scripts/patches/gpui-base-input.patch) and
[AppKit pointer handling](scripts/patches/gpui_platform_macos-input.patch)
sources. The patches apply to the locked crates in the build directory.
The Cargo registry remains unchanged. The diagnostic runner still works
only with isolated check bundles and never installs them.

## Where first-key dispatch spends time · 2026-12-22

A separate instrumented build of v8 (v9) recorded [four synthetic
edits](benchmarks/startup-p0-dispatch.json). All four were in active
windows. Each stage records nanoseconds since the previous marker.
The outer timer includes formatting and writing the markers, so these
launches are excluded from the paired benchmarks.

| Width | Synchronous root renders | Dispatch (ms) | Pointer stage (ms) | Share of dispatch |
| ---: | ---: | ---: | ---: | ---: |
| 1,000 pt | 1 | 2.62 | 0.59 | 23% |
| 440 pt | 0 | 5.10 | 4.46 | 87% |
| 440 pt | 0 | 3.79 | 3.20 | 85% |
| 1,000 pt | 0 | 5.34 | 4.67 | 87% |

The `cursor` stage covers key-down bookkeeping, cloning the keystroke
and asking AppKit to hide the mouse pointer until it moves. The text
caret is separate. The first run also spent 1.45 ms on a synchronous
redraw, so the clean-window path is not universal. To test whether the
pointer call blocks input, queue it on the main thread and compare both
dispatch and the next callback. A faster return alone can move work
elsewhere in the same frame.

## First edit with a visible caret · 2026-12-22

The [v5 and v8 comparison](benchmarks/startup-p0-first-edit.json) has
four matched pairs at each of 1,000 and 440 pt. All 16 launches had
foreground focus, retained the test character and used normal frame
scheduling with no extra focus wait. Each installed the menu once.

The v8 experiment makes the caret visible on the first focused editor
frame, schedules the full accessibility refresh at the next frame before
painting, and defers the keyboard styling refresh for plain printable
input when the focused text handler is current and the window is clean.
The three changes were tested together.

| Root editor renders | v5 median | v8 median | Pairs with fewer in v8 |
| --- | ---: | ---: | ---: |
| Before the key | 3 | 3 | 0/8 |
| Inside dispatch | 1 | 0 | 8/8 |
| Key through next callback, including dispatch | 2 | 1 | 8/8 |
| Launch through next callback | 5 | 4 | 7/8 |

One wide baseline launch had only two pre-key renders, so the total was
unchanged for that pair. It was also the only baseline launch where menu
installation overlapped the key. Its paired candidate was the only launch
without Metal pipeline reuse. All pairs are included below.

| Metric (ms) | v5 median | v8 median | Median paired change | v8 faster |
| --- | ---: | ---: | ---: | ---: |
| First frame callback | 194.01 | 194.77 | −0.10 | 4/8 |
| Dispatch | 5.03 | 5.60 | +0.74 | 2/8 |
| Key to next callback | 16.29 | 16.88 | +0.58 | 3/8 |
| Start to first edit callback | 292.41 | 281.40 | −6.73 | 5/8 |

Each paired change is v8 minus v5 for the same width and round. Start to
first edit changed by +3.25 ms at 1,000 pt and −11.38 ms at 440 pt.
Fewer renders were consistent across widths. The sample does not establish
a latency improvement. v5 remained the comparison baseline for the follow-up
dispatch experiment. The synthetic key does not test VoiceOver or IME
composition.

## First keystroke redraw experiment · 2026-12-22

The v6 experiment deferred GPUI's switch to keyboard styling
until after dispatch for printable input in a clean, focused text field.
It did not eliminate a single synchronous root render. All 64 launches
rendered the editor once inside dispatch and once more before the next
frame callback. Both builds had a median of five renders through that
callback, including the work preceding the key.

[Batch 1](benchmarks/startup-p0-keyboard-1.json) and
[batch 2](benchmarks/startup-p0-keyboard-2.json) each contain eight
pairs at 1,000 pt and eight at 440 pt. All windows were active and
focused, with no extra focus frames or forced refreshes. Each change
below is the median of v6 minus v5 within the same batch, width and
round. Taking the difference of the two group medians instead would
reverse the apparent direction of the dispatch result.

| Metric (ms) | v5 median | v6 median | Median paired change | v6 faster |
| --- | ---: | ---: | ---: | ---: |
| First frame callback | 205.89 | 204.41 | +0.08 | 16/32 |
| Native menu installation | 6.34 | 6.41 | +0.22 | 14/32 |
| Start to synthetic key dispatch | 303.34 | 295.70 | +6.94 | 15/32 |
| Dispatch itself | 5.11 | 4.70 | +0.10 | 15/32 |
| Key to next callback | 16.41 | 16.51 | +0.20 | 11/32 |
| Start to first edit callback | 312.90 | 312.10 | +6.90 | 14/32 |

Each build installed the menu once per launch. In both builds this
overlapped the key interval in 3 of 32 launches. Menu scheduling can
still vary. Two separate diagnostic launches (one per width) showed
that the window already needed a refresh before the input modality
changed. The editor had focus and the correct text handler in both
traces. The clean-window condition therefore prevented deferral.

The first notification came from the editor's blink cursor observer.
A second, full refresh came from an asynchronous GPUI window callback.
The optimized stack did not identify that callback uniquely. The trace
build records call stacks and is excluded from all timing comparisons.

## Native menu scheduling · 2026-12-22

The [32 launches](benchmarks/startup-p0-menu.json) compare the previous
P0 build (v4) with the menu changes (v5). Both used the same first-edit
probe. All windows were active and focused without waiting extra frames.
Both builds reused Metal pipelines on 15 of 16 launches. The medians below
include all launches, including the first wide pair.

| Metric (ms) | v4 median | v5 median | Median paired change | v5 faster |
| --- | ---: | ---: | ---: | ---: |
| Native menu installation | 9.07 | 6.32 | −2.11 | 13/16 |
| Menu installation during the key interval | 9.07 | 0.00 | −9.07 | 16/16 |
| Start to synthetic key dispatch | 247.66 | 260.64 | +8.74 | 7/16 |
| Dispatch itself | 3.42 | 4.34 | +0.75 | 3/16 |
| Key to next callback | 24.71 | 16.01 | −9.62 | 16/16 |
| Start to first edit callback | 273.12 | 268.94 | −5.57 | 9/16 |

Both versions installed the native menu once per launch. In v5 this work
finished before dispatch in all 16 samples of this comparison. These intervals overlap and
should not be added. Each paired change compares runs at the same width
in the same round. The paired median for key to next callback fell by
13.15 ms at 1,000 pt and 8.61 ms at 440 pt. The corresponding change
from start to first edit was +0.27 ms and −9.12 ms, respectively.

The first key reached the next callback consistently sooner. Total startup
through the first edit was less consistent, and dispatch itself took longer
in 13 pairs. Both versions rendered the root twice during the key interval,
including once inside dispatch. This probe does not measure physical
key-to-display latency, sustained typing or repeated window activation.

## Interleaved P0 comparison · 2026-12-22

The [32 launches](benchmarks/startup-p0-interleaved.json) used the same
welcome artwork and normal frame scheduling in both builds. Each round
tested both window sizes, alternating which build ran first. All windows
were active and focused, and all retained the single test character.
The experimental build reused prepared Metal pipelines in all 16 launches.
This run used the v3 probes, before the focus-wait and toolbar fixes.

Each cell is the median paired difference in milliseconds, experimental
minus baseline. Negative values mean the experimental build took less time.

| Width | First callback | App run to first callback | Dispatch | Key to next callback | Menu time within key interval |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1,000 pt | −5.86 | +0.20 | −0.99 | +0.07 | −0.02 |
| 440 pt | −3.99 | −0.16 | +0.29 | −0.44 | +0.84 |

At each width the experimental build reached the callback after the key
sooner in four of eight pairs. The earlier narrow-window slowdown did
not repeat consistently. The first callback advantage largely disappeared
when timing from the application run callback.

Every launch installed the macOS menu once during the first edit interval
after opening a scratch tab. Across all launches the median installation
took 9.93 ms within a median key interval of 31.38 ms. Each launch rendered
the editor twice in that interval, once during dispatch. This measures
startup work overlapping a synthetic first edit. It does not show that
typing rebuilds the menu on every key or that removing this work would
save the full installation time.

## First P0 comparison · 2026-12-21

The [24 launches](benchmarks/startup-p0.json) compare RC1 with an experimental
build that overlaps profile loading with window setup, reuses prepared Metal
resources and embeds a smaller welcome image. Both optimized builds used the
same first-edit probe. All 24 launches had focus and foreground activation,
and retained exactly one character. The candidate reused Metal pipelines on
11 of 12 launches. Times below are medians in milliseconds over six runs.

| Width | Build | First callback | Key start | Dispatch | Key to next callback |
| ---: | --- | ---: | ---: | ---: | ---: |
| 1,000 pt | RC1 | 203.24 | 293.99 | 4.05 | 30.99 |
| 1,000 pt | P0 | 180.60 | 260.17 | 5.49 | 33.33 |
| 440 pt | RC1 | 243.90 | 342.81 | 4.75 | 35.41 |
| 440 pt | P0 | 267.79 | 372.67 | 6.36 | 39.50 |

The candidate reached the first callback earlier in five of six wide pairs
and two of six narrow pairs. Both input medians increased at both widths.
This run does not establish an overall speedup. It tested all wide windows
first. Even the time to enter the application run callback varied between
groups. The harness now interleaves widths to reduce that source of bias.
Keep this run separate from subsequent measurements.

### What changed within each pair

The table gives the median of candidate minus baseline for each matched
round, in milliseconds. Negative means the candidate reached the milestone
sooner. Compute each interval for a single process before comparing pairs.

| Width | First callback | From app run callback to first callback | Dispatch | Key to next callback | Start to first edit callback |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1,000 pt | −21.37 | −7.57 | +1.61 | +0.80 | −27.64 |
| 440 pt | +4.59 | +0.79 | +1.77 | +1.57 | +41.20 |

Most of the narrow-window difference between group medians disappears
when matching runs. The first edit still took longer in four of six narrow
pairs. Startup includes platform initialization before the editor asks
for window bounds. A width-specific cause remains unconfirmed.

The original probe called `Window::refresh` after opening the scratch tab
and dispatching the key. This forces GPUI to bypass cached views during the
next draw. The current probe relies on normal editor invalidation and
`on_next_frame`, which schedules its own callback. Use matching probes on
both builds. A change in the probe can change the measured interval.

## Comparing startup and the first edit

Build both revisions with the same diagnostic probe and release settings.
Keep the two bundles in separate directories. The original RC1 binary lacks
the first-edit probe, so use the RC1 sources with the probe backported for
the baseline. Run the comparison from Terminal in an idle graphical session.

```sh
python3 scripts/benchmark-startup.py "$BASELINE_APP" "$CANDIDATE_APP" --pairs 6
```

The script interleaves window sizes and alternates launch order for six pairs
at 1,000 points and six pairs at 440 points. Each process uses a fresh profile and a copy of the
diagnostic app. System caches stay warm. The timer starts inside the process,
after argument parsing. App copying, process creation and the update check
are excluded.

- `frame_callback_ms` ends at the first GPUI frame callback.
- `key_start_ms` includes session restore, diagnostic logging and opening a blank tab.
- `dispatch_ms` measures delivery of a synthetic `x` to the focused editor.
- `key_frame_ms` runs from dispatch start to the next GPUI frame callback.
- `renders_before_key` counts root editor renders up to dispatch.
- `renders_in_dispatch` counts root editor renders triggered inside key delivery.
- `renders_during_key_frame` also includes renders between dispatch and the callback.
- `renders_through_key_frame` in the paired summary adds the pre-key count
  to the key interval count. The latter already includes synchronous renders.
- `native_menu_during_key_ms` measures time spent installing the macOS menu
  during this interval. That work can overlap other reported timings.

The probe checks the text immediately after dispatch and again at the next
callback. It records foreground activation separately in `os_active`. GPUI
can accept synthetic input while Terminal remains in front. Keep those
samples separate when assessing foreground behavior. Measuring physical
key-to-display latency requires a presentation trace or a high-speed camera.
The paired summary excludes both launches of a pair if either window was
inactive. It rejects mixed refresh modes and incomplete or duplicate pairs.
The `overall` rows pool the per-pair differences across both widths. A
baseline and candidate must share the same width and round. The pooled
median gives each eligible pair equal weight.

When testing the first keyboard event after mouse input, compare synchronous
renders and total renders through the callback together. GPUI 0.3.0 changes
focus and hover styling when the input modality changes. It also redraws a
dirty dispatch tree before routing the key. Use the same probe on both
builds without an extra wait or a warm-up keystroke.

The printed results directory contains `samples.json` after the first
successful launch. A complete default comparison contains 24 rows. If a
probe fails, inspect the failed run's directory for the error and any
stage timings. Six launches per group make nearest-rank p95 the maximum.

## RC1 measurements · 2026-12-21

[Recorded samples](benchmarks/rc1.json) · [Tested revision](https://github.com/0xymg/notepadrr/commit/a0a6c052363cceb0b1c04cbf956a2fd21cac6d2a) · macOS 27.3 arm64 · Rust 1.95.0, optimized

### Desktop startup

The [desktop suite](scripts/test-desktop.sh) measured time from the in-process timer to the first frame callback. Each width used a separate temporary home. All six windows had focus at initialization and at the callback. Finder selection validation, transfer and replay passed.

| Window width | First launch | Second | Third | Median |
| --- | ---: | ---: | ---: | ---: |
| 1,000 pt | 825.48 ms | 280.34 ms | 220.66 ms | 280.34 ms |
| 440 pt | 198.93 ms | 185.25 ms | 207.09 ms | 198.93 ms |

The desktop suite overlapped the last few editor benchmarks. The first 1,000-point launch spent 784.52 ms reaching window creation. Repeat with an idle machine before comparing releases. These samples do not measure first input or scrolling.

### Editing and highlighting

Run `scripts/gpui.sh test --locked benchmark_ -- --ignored --nocapture --test-threads=1` in 20 separate processes. The table summarizes the 20 process results, using nearest-rank p95. Each highlighting result is the median across the sample languages in that process.

| Workload | Median | p95 |
| --- | ---: | ---: |
| 100 indexed positions on one 4.2 MB Unicode line | 30.65 µs | 61.75 µs |
| Same positions via linear scan | 490.52 ms | 671.73 ms |
| Language menu construction | 7.77 µs | 15.88 µs |
| Local lexer, first pass | 0.641 ms | 1.068 ms |
| Local lexer, repeat pass | 8.27 µs | 15.17 µs |
| Syntect, first pass | 5.22 ms | 7.44 ms |
| Syntect, repeat pass | 104.10 µs | 256.38 µs |

Both position methods returned identical results. First-pass timings varied by language. Fortran (`f90`) was slowest in 15 of 20 processes. Sass had the largest individual sample at 239.67 ms.

### Large files and log monitoring

The 1 GiB UTF-8 test passed in 3.12 s with peak test-process RSS of 6.84 MiB. It includes fixture creation, range edits, recovery, save and byte verification. Reproduce with `cargo test --release --locked --lib multi_range_one_gib_utf8 -- --ignored --test-threads=1`.

The [log benchmark](examples/log_bench.rs) ran in two batches. Each used a fresh 1 GiB file shared between versions, one warm-up per version and five A–B–B–A rounds. Each column summarizes 20 processes. A is the saved 0.9.36 benchmark and B is RC1.

| Workload | 0.9.36 median | RC1 median | 0.9.36 p95 | RC1 p95 |
| --- | ---: | ---: | ---: | ---: |
| CPU time for 1,000 snapshots | 31.10 ms | 34.17 ms | 51.76 ms | 43.83 ms |
| CPU time for 10,000 unchanged polls | 22.39 ms | 21.15 ms | 41.69 ms | 43.69 ms |
| Time to cancellation check 129 | 1,610.5 µs | 777.5 µs | 2,527 µs | 1,438 µs |
| Peak benchmark process RSS | 2.99 MiB | 2.89 MiB | 3.02 MiB | 2.92 MiB |

Each cancellation sample is the median of 21 synthetic searches. The amount of work between checks can vary. The benchmark excludes UI interaction and full application memory.

## Earlier measurements

Local MacBook Pro, Apple M3 Pro, 18 GB RAM, arm64, macOS 27.3 (26C62), SDK 26.1, Rust 1.95 stable release and Swift 6.2.1 -O whole-module. Deployment target 14.0. Storage type and display refresh not independently verified. No Git revision was available. Executable checksum follows.

80d2b40d302e3c377e64b32e5a2c12a57a419d1a2dd28c91bf9dbcf7876539da  dist/rustpad.app/Contents/MacOS/rustpad

## Graphical launches on 0.9.50, 2026-12-21

The local build 71 diagnostic app recorded focus at initialization and the first frame callback on all seven launches. The first launch with an empty profile at 1,000 points took 1,353.645 ms to reach the callback. The next six restored two unsaved tabs in split view, first at 440 points and then at 1,000 points.

| Width in points | Run 1 (ms) | Run 2 (ms) | Run 3 (ms) | Median (ms) |
| --- | ---: | ---: | ---: | ---: |
| 440 | 320.310 | 308.348 | 169.499 | 308.348 |
| 1,000 | 272.327 | 254.987 | 165.615 | 254.987 |

The [probe](scripts/gpui-probe.py) validated the seven in-process samples with `--collect-only`. The command-line launch test could not reach HIServices. These graphical launches used a different session and workload from the build 68 suite. Repeat the empty-profile measurement under controlled conditions before drawing conclusions about the slower first launch.

## Log monitoring on 0.9.49, 2026-12-21

The [log benchmark](examples/log_bench.rs) used the same 1 GiB file on one Mac. After one warm-up per version, five rounds in A–B–B–A order yielded ten samples per version. The table shows medians.

| Measurement | 0.9.36 | 0.9.49 |
| --- | ---: | ---: |
| CPU time for 1,000 snapshots | 39.64 ms | 36.31 ms |
| CPU time for 10,000 unchanged polls | 22.22 ms | 24.20 ms |
| Time to cancellation check 129 | 1,955.5 µs | 894 µs |
| Peak benchmark process RSS | 3.00 MiB | 2.85 MiB |

Idle polling used about 0.20 µs more CPU per call. Each cancellation sample is the median of 21 searches. The amount of work between checks can vary by version. These figures measure the core only. Desktop input latency, scrolling, cancellation after a click and full app memory still need a matched graphical run.

## Desktop launch on 0.9.47, 2026-12-20

The [desktop suite](scripts/test-desktop.sh) ran the build 68 diagnostic executable three times per width, with a separate temporary home for each width. All six windows had focus at initialization and at the first frame callback. Times are milliseconds from the in-process timer to that callback.

| Window width in points | Run 1 | Run 2 | Run 3 | Median |
| --- | ---: | ---: | ---: | ---: |
| 1,000 | 535.929 | 153.630 | 159.955 | 159.955 |
| 440 | 172.062 | 175.140 | 157.598 | 172.062 |

The first 1,000-point launch took longer than the other five. The window creation stage ended at 504.692 ms on that run. Three samples per width cannot isolate a width effect or distinguish cold and warm starts. The probe exits at the first frame, so typing latency, scrolling, cancellation and memory still need a separate comparison against 0.9.36.

## Pre-RC regression on 0.9.47, 2026-12-20

Repeated the [1 GiB log benchmark](examples/log_bench.rs) with the saved 0.9.36 executable. Both ran on the same warm file in ten processes each, alternating in groups of baseline, candidate, candidate, baseline. Values are medians.

| Core | CPU for 1,000 snapshots | CPU for 10,000 idle polls | Time to cancellation checkpoint 129 | Peak process RSS |
| --- | ---: | ---: | ---: | ---: |
| 0.9.36 | 25.070 ms | 16.655 ms | 1.431 ms | 2.813 MiB |
| 0.9.47 | 25.340 ms | 16.570 ms | 0.674 ms | 2.672 MiB |

Snapshot CPU increased by 0.27 µs per open. The cancellation checks cover different amounts of data. They cannot establish interactive response time. The release editor took 23.667 µs for 100 indexed lookups on a single 4,200,000-byte line. The Quick Look provider read and decoded the bounded prefix of a warm sparse 1 GiB fixture in 0.025 ms at the median. Finder startup and rendering are excluded.

## 0.9.46 release regression, 2026-12-20

The [log benchmark](examples/log_bench.rs) ran against the saved 0.9.36 baseline and the 0.9.46 candidate on the same Mac. Each column reports the median of ten process runs per build on a warm 1 GiB file of repeated 16-byte lines. Run order alternated in groups of baseline, candidate, candidate, baseline.

| Core | CPU for 1,000 snapshots | CPU for 10,000 idle polls | Time to cancellation checkpoint 129 | Peak process RSS |
| --- | ---: | ---: | ---: | ---: |
| 0.9.36 | 28.770 ms | 17.755 ms | 1.680 ms | 2.977 MiB |
| 0.9.46 | 30.805 ms | 18.010 ms | 0.764 ms | 2.844 MiB |

The candidate used about 2.04 µs more CPU per snapshot and 0.026 µs more per idle poll. Search checks for cancellation more frequently now, so the two builds can process different amounts of data before check 129. These timings cannot establish a change in search throughput or keyboard response.

In the release editor benchmark, 100 position lookups on a single 4,200,000-byte line took 35.875 µs with the index and 471.97 ms with the reference scan. The language menu median was 7.459 µs. Warm lexer and Syntect medians were 4.834 µs and 56.834 µs respectively. Quick Look's read and decode medians were 0.014 ms for a warm 4 KiB file and 0.027 ms for the bounded preview of a warm sparse 1 GiB file. Graphical startup, first input, typing, scrolling, cancellation and whole-editor memory still require a desktop session.

## 1 GiB log benchmark, 2026-12-20

The [benchmark program](examples/log_bench.rs) ran against the [0.9.36 core](https://github.com/0xymg/notepadrr/commit/7d6447ded38ab28f154810ce49de8090cb818ed4) and [0.9.39](https://github.com/0xymg/notepadrr/commit/a779269b0cbe0457d891ffce5ce1a32ec73dc315). Both used the same locked dependencies and arm64 release configuration. The source and manifests for the earlier version matched GitHub. Verify the two builds in separate Cargo target directories. Copy the example into the older checkout before building.

The file contains 1 GiB of repeated 16-byte UTF-8 lines. Each process reads the last 64 KiB 1,000 times and polls the unchanged file 10,000 times. It then searches for an absent literal 21 times, requesting cancellation at check 129. The cancellation value includes scanning the first 128 windows and returning the cancellation error. It measures elapsed time to that checkpoint, not a GUI response time.

| Core | CPU for 1,000 snapshots | CPU for 10,000 idle polls | Time to cancellation | Peak process RSS |
| --- | ---: | ---: | ---: | ---: |
| 0.9.36 | 41.56 ms | 19.28 ms | 1.806 ms | 2.984 MiB |
| 0.9.39 | 42.93 ms | 20.66 ms | 1.776 ms | 3.039 MiB |

Compared with 0.9.36, snapshot CPU rose by about 1.4 µs per open and idle polling by 0.14 µs per check. Peak RSS increased by 56 KiB. Time to the cancellation checkpoint fell by 0.030 ms. The two distributions overlap, so these small differences do not establish an overall speed improvement.

Each column reports the median of ten process runs per build, alternating in groups of 0.9.36, 0.9.39, 0.9.39, 0.9.36. CPU includes user and system time from `getrusage`. The file was warm. RSS includes the benchmark process and excludes the graphical editor. The test does not measure storage throughput, a full-file scan or rendering. Repeat locally with `cargo run --release --locked --example log_bench -- /tmp/nrr-bench-1g.log` using a new disposable path for the first run and the same file for subsequent runs.

## GPUI 0.9.36 cursor position benchmark, 2026-12-20

In a release build, the benchmark looks up 100 positions near the end of one 4,200,000-byte line of repeated `İ🦀a`. It times the previous prefix scan and the indexed byte-to-character conversion against the same rope, then checks every result for equality.

| Method | First run, 100 lookups | Verification run, 100 lookups |
| --- | ---: | ---: |
| Count characters from the start of the line | 941.72 ms | 948.20 ms |
| Use the rope index | 24.63 µs | 29.71 µs |

The timings exclude document construction, text layout and rendering. They measure only position conversion. Run `scripts/gpui.sh test --locked benchmark_long_line_positions -- --ignored --nocapture` to repeat the comparison.

## GPUI 0.6.0 desktop comparison, 2026-12-18

The [synchronous build](benchmarks/gpui-0.6-sync.json) and [parallel build](benchmarks/gpui-0.6-parallel.json) each ran 30 times on the same Mac. Each pair launched one of each build. The first pair started with synchronous setup and the order reversed each pair. The first run used a new private profile per build, followed by 29 restores of one empty tab. All 60 launches reported window focus at both checkpoints. Times are cumulative milliseconds from Rust main. The nearest-rank p95 includes the first launch.

| Checkpoint | Sync median | Parallel median | Sync p95 | Parallel p95 |
|---|---:|---:|---:|---:|
| Application run callback | 104.36 | 97.45 | 136.81 | 138.68 |
| GPUI Kit initialized | 112.02 | 103.16 | 143.86 | 144.37 |
| Window builder entered | 175.02 | 159.79 | 226.64 | 224.22 |
| Editor constructed | 176.56 | 161.18 | 228.10 | 226.02 |
| First next-frame callback | 202.51 | 182.50 | 261.97 | 256.88 |

The parallel build reached the next-frame callback earlier in 23 of 30 pairs. The median paired improvement was 16.40 ms. The difference between the two overall medians was 20.01 ms (9.9%). The callback also varied before window creation, and the logs do not count worker reuse. This comparison measures the overall build behavior. The earlier 0.5.0 measurements were taken in another session. Even the fastest parallel callback took 159.45 ms. The 100 ms goal remains open. Work before main, actual screen presentation and physical typing latency are outside this measurement.

The normal build now starts a worker to prepare the device and pipelines. The renderer uses only a finished result for the same device and otherwise initializes synchronously. Window, layer and command queue creation remain on the window thread. Generate isolated bundles sequentially with `RSPAD_PARALLEL_METAL=0 scripts/package-gpui.sh --diagnostics` and `scripts/package-gpui.sh --diagnostics`. After 30 desktop launches of a bundle, run `python3 scripts/gpui-probe.py /path/to/rustpadCheck.app --collect-only` to validate the three logs and write desktop.json beside the bundle. Without that flag the script launches the app itself from a graphical terminal and reports process lifetime including shutdown separately.

## GPUI 0.5.0 diagnostic build

The [30 samples](benchmarks/gpui-0.5.json) use separate graphical launches of an isolated release bundle. The first launch used a new profile, followed by 29 empty session restores. All 30 logged a focused window at both the editor and next-frame checkpoints. Each time is cumulative from Rust main. The p95 is the nearest rank, including the first launch.

| Checkpoint | Median ms | p95 ms | Min ms | Max ms |
|---|---:|---:|---:|---:|
| Application run callback | 88.18 | 101.94 | 68.99 | 203.16 |
| GPUI Kit initialized | 94.72 | 109.11 | 74.06 | 214.32 |
| Window builder entered | 145.02 | 165.23 | 121.54 | 703.19 |
| Editor constructed | 146.37 | 166.64 | 123.11 | 705.85 |
| First next-frame callback | 166.00 | 185.08 | 144.13 | 738.07 |

Native menu installation now runs in a next-frame callback. Key bindings remain available during startup. The empty session reuses the initial editor. All measurement writes occur after the final timestamp. The additional stages.tsv file contains the first three checkpoints in microseconds. The median next-frame callback was 12.33 ms earlier than in 0.4.0. The diagnostic write order changed and run-to-run variance remains, so the difference cannot be attributed to a single change. The window builder alone was reached after 100 ms in every sample. The visible first character target remains open. Work before main, screen presentation and physical keystrokes are outside this measurement. The final CRLF handling and pending comparison controls postdate these samples.

## GPUI 0.4.0 diagnostic build

The [thirty launch samples](benchmarks/gpui-0.4.json) came from opening and quitting the isolated diagnostic bundle at the graphical desktop. The first launch started a new profile and later launches restored one empty tab. Every sample reported a focus handle at both checkpoints. Timings start inside main. The callback is a rendering proxy. Startup before main, visible character latency and actual screen presentation are unmeasured. The 100 ms target remains open.

| Checkpoint | Median ms | p95 ms | Min ms | Max ms |
|---|---:|---:|---:|---:|
| Editor constructed and window focus checked | 157.94 | 237.77 | 143.33 | 369.58 |
| First GPUI next-frame callback | 178.33 | 271.29 | 160.65 | 392.25 |

The p95 uses the nearest rank. Measurements include a diagnostic file append between checkpoints. The last cursor refresh and minor UI adjustments postdate this run. The separate AppKit results below start at different points.

Build with `scripts/package-gpui.sh --diagnostics`. This creates a separate bundle identifier, disposable profile, init.tsv and frames.tsv under target/test-gpui-*. Times in those logs are microseconds. The packaged binary for normal use omits diagnostics. For repeat runs from a terminal with access to the macOS window server, pass the diagnostic bundle path to `python3 scripts/gpui-probe.py`. The managed shell could not connect to the graphical service, so the recorded run used desktop launches.

## AppKit results

Numbers below are AppKit diagnostics. The macOS desktop launched the ad hoc signed bundle. Under the managed command runner the bundled process aborted at LaunchServices registration, so the automated suite used a byte-identical copy outside the bundle. That copy ran with an explicit finishLaunching and test run loop. System service warnings and the test loop can change timings. No claim of production performance.

| Interval | Runs | Median ms | p95 ms |
|---|---:|---:|---:|
| Process request to window | 30 | 130.97 | 139.11 |
| Process request to focus | 30 | 143.60 | 153.65 |
| Process request to insert | 30 | 154.92 | 165.17 |
| Process request to drawProxy | 30 | 157.14 | 167.24 |
| newtab to focus | 20 | 2.89 | 4.08 |
| switch to focus | 40 | 1.25 | 1.43 |
| Request to buffer ready, 100.log | 5 | 202.47 | 226.07 |
| Request to buffer ready, 1024.log | 5 | 201.80 | 203.64 |
| Request to buffer ready, single.json | 5 | 219.17 | 222.94 |
| Request to buffer ready, sample.rs | 5 | 185.13 | 199.63 |
| shell probe to window | 5 | 59.41 | 60.22 |
| plain probe to window | 5 | 121.14 | 122.41 |
| plain probe to input | 5 | 131.29 | 131.96 |
| syntax probe to window | 5 | 126.09 | 128.26 |
| syntax probe to input | 5 | 135.05 | 138.73 |

After 30 s settling and 63.0 s sampling, CPU averaged 0.051% of one core. Final physical footprint was 17.83 MiB.

## Interpretation

- Warm repeated separate processes, no cache flushing. The external request clock is Python monotonic_ns before spawning. Swift DispatchTime uptime is recorded at process entry. The summary checks their offsets, then adds internal elapsed time. The window milestone precedes ordering. Insert uses programmatic insertText on the focused view. Every run verified one retained character 120 ms later. The draw proxy calls displayIfNeeded. It does not measure screen presentation.
- Deferring creation of search controls and toolbar icons and avoiding redundant restyling reduced request-to-insert median from 193.13 ms to 154.92 ms. This proxy exceeds the 100 ms warm visible-character budget even before presentation. The raw baseline is benchmarks/before-lazy.json. The smaller standalone probes time from entry, not spawn. Their plain editor alone consumed 131 ms median through insertion. Syntax probe only prepares a small set of regex patterns. No GPUI comparison was possible.
- Tab timings end when the expected view owns keyboard focus, measured in one process with small buffers. Both p95 values fall below 10 ms. These are isolated focus operations. The 30-tab fixture was verified separately. Compared with the earlier single smoke run, new-tab p95 rose from 3.12 to 4.08 ms. More matched runs are needed to distinguish noise from a repeatable regression.
- Fixture sizes are 100 MiB, 1 GiB, a 50 MiB JSON line and a short Rust source file. Each log has 128-byte rows and UTF-8 crossing the first 64 KiB boundary. Samples include process startup and end at a nonempty buffer, polled at 10 ms intervals. The log timings cannot certify the running-app scrollable display targets of 500 and 1000 ms. No full-size log was inserted into NSTextStorage.
- The process CPU and footprint sample is within the 0.5 percent and 50 MiB budgets for this harness. CPU uses process clock over elapsed uptime, footprint uses TASK_VM_INFO at the end. The requested 60 s dispatch timer fired after about 63 s.
- First install timing, five separate reboot launches, 120 Hz key-to-display p95, time to presented text and new windows in an existing process remain unmeasured. To collect these, run the signed bundle in a normal login with a clean temporary profile and synthetic files. Align an external monotonic request marker and high-speed video or presentation trace, validate the first changed pixels show exactly one test character, and retain every sample. Reboot independently for each cold sample. Never flush system caches to simulate cold starts.

Raw timings in benchmarks/*.json and benchmarks/probe.txt are nanoseconds unless the field gives another unit. The summary uses nearest-rank p95. See scripts/summary.py.
