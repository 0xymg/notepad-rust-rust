# Launch and editing diagnostics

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
