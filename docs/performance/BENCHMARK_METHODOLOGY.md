# Benchmark methodology

## Tools

| Script | Measures |
| --- | --- |
| `scripts/benchmark-open.py` | One document in the application: opening, typing, undo, full editing, recovery and more, see below |
| `scripts/benchmark-startup.py` | First callback and first key, paired builds |
| `scripts/benchmark-p1.py` | Typing and scrolling with 20 tabs and a 64 MiB file |
| `scripts/benchmark-apps.py` | NotepadRR and other editors from outside: window, contents, memory, idle CPU |
| `cargo run --release --example open_bench` | Core loading alone, without a window |
| `scripts/test-undo-state.py` | Correctness of the names undo entries give to contents |

## Running the document benchmark

```sh
scripts/package-gpui.sh --diagnostics          # prints the bundle path
NRR_ORDER=1 scripts/package-gpui.sh --diagnostics   # the same, linked like a release
scripts/benchmark-open.py BASELINE CANDIDATE --mib 1 10 50 100 --pairs 20 --quick
scripts/benchmark-open.py CANDIDATE --mib 1 10 100 --pairs 1
scripts/benchmark-open.py CANDIDATE --mib 1 10 100 --pairs 1 --control
```

Each sample is a new process with a disposable profile and its own clone of the
document. With two builds the order alternates between pairs. A run fails if a
stage ends without the expected text, or if the SHA-256 of the document on disk is not
the expected one. Runs of the current build also fail if undoing every change leaves
the document unsaved. Files above 128 MiB are edited in ranges. There the run ends by
saving one key in the first and one in the last range.

The results folder gets every sample as JSON and `summary.md` with the median, the
95th percentile, the minimum and the maximum. Both name the machine and the commit
of each build. `scripts/test-benchmark-open.py` checks the script itself.

| Option | Adds or changes | The run fails if |
| --- | --- | --- |
| none | An extended attribute changes every second | The application reports that the file changed, or no change fell between opening and that verdict |
| `--control` | The bytes change in place, with the old modification time | No warning appears. This shows that the check can fail |
| `--still` | The file is left alone. Needed for builds from before the metadata fix, which refuse full editing after an attribute change | |
| `--quick` | Like `--still`, without the five seconds of rest for the file watcher and the graphics driver, so that twenty runs per size take minutes | |
| `--operations` | Search, replace, paste, delete, 1,000 carets, undo, redo and save instead of typing | A result, or the SHA-256 of the saved file, differs from the same change made in Python |
| `--reopen` | Opens, edits, undoes and closes the document 12 times | Closing frees less than half the size of the text, or later rounds add memory |
| `--restore` | Kills the process while one key is unsaved and starts another one | The key or the text of the file is missing |
| `--accessibility` | The window describes itself as it does for a screen reader, and 300 random keys follow | What a screen reader gets differs from the document after any key |
| `--wrap` | Wraps lines in a narrow window | |
| `--active` | Gives the window the keyboard | |
| `--extension rs` and `js`, `ts`, `json`, `xml`, `md` | A document of valid text in that language. Use `--mib 0.02 0.2 1`: up to 256 KiB a key parses at once, above that in the background. | |
| `--extension scss` | A language Syntect colors, and typing with pauses | The colors or folds differ from a parse of the whole text |
| `--text empty` and `short`, `long`, `unicode`, `utf-16`, `crlf`, `cr` | One repeated row: empty lines, two bytes per line, one endless line, other encodings and line ends | |

## Comparing applications

```sh
scripts/benchmark-apps.py BUNDLE /Applications/Other.app --runs 10 --settle 0 --idle 60
scripts/benchmark-apps.py BUNDLE /Applications/Other.app --runs 2 --settle 30 --idle 60
```

Every application is copied and gets an identifier of its own, because the macOS
settings service would otherwise read and write the settings of the installed one.
Use a diagnostics build for NotepadRR. The order rotates between runs.

The script starts the executable and takes small pictures of the window until the
process is quiet. `contents shown` is the first picture that looks like the last one.
It includes the zoom with which macOS opens a window and about 20 ms for the picture.
Look at the saved pictures, since a dialog over the document spoils the numbers.

NotepadRR opens files of 10 MiB and more as read-only pages, while the others load
the whole file. Add `--full-edit` to compare the same work. The diagnostics build then
switches to full editing by itself as soon as the first page is there, and `contents
shown` is the picture without the page controls. One run that fills the caches is not
counted. The first three counted runs were as fast as the later ones, so more of them
would not change the result. The command fails if one of the runs failed and was not
marked as disturbed.

Every launch starts with an empty home folder. An editor that builds caches when it first
runs then pays for them each time, which nobody who uses it does. `--keep` names a folder
below the home folder of the other applications that stays between the launches, for
Sublime Text `--keep "Library/Caches/Sublime Text"`. `--seed` names a folder whose
contents go into that home folder before every launch, for example settings. The profile
of NotepadRR lies beside its copy and is new at every launch. With `--calm 3` the script
waits while the load average of the last minute is above 3, as `--idle` waits for a
keyboard at rest. Every sample records the load average read once its launch is over.

A launch is marked `disturbed` and left out of the tables and of the count of failures
when somebody used the keyboard or the pointer during it, or when other windows hid the
test window. A key meant for another window can close the test window, a pointer over it
makes it draw again, and an application stops drawing a window that nobody can see, so
its document never appears.

Files above 128 MiB are edited in ranges. There the `full_promoted` stage of the document
benchmark ends when the range around the first page is ready.

## Raw data

`benchmarks/open` keeps the samples behind [the results](OPTIMIZATION_RESULTS.md). Every
file has a title and a list of series. A series names its machine, builds and options,
lists failed runs, and gives one row per run under the names in `columns`. Memory is in
bytes. This prints one column of the first series:

```sh
python3 -c "
import json
s = json.load(open('benchmarks/open/pairs.json'))['series'][0]
i = s['columns'].index('typed.dispatch_p95_ms')
print([row[i] for row in s['rows']])"
```

## Reading the numbers

- `ms` ends at an application callback once the focused editor holds the expected
  text. It is not display latency.
- `instructions` differ by a few percent between runs of one build. Times differ by
  half on a busy computer, so compare builds by instructions first.
- `peak_rss` is the process lifetime maximum. `footprint` is the current value. It
  includes about 90 MiB that the graphics driver holds until one or two seconds after
  the last drawing, so compare it at stages in the same state.
- GPUI draws an inactive window about 30 times a second. Use `--active` to compare
  frame callbacks, and leave the computer alone meanwhile.
- The window must stay visible. Closing it or typing in it spoils the sample.
- macOS keeps deleted applications in its list of applications, and every run starts a new
  copy. With 2,000 dead copies NotepadRR took twice as long to launch, so the scripts take
  theirs out of the list again.
- The first key comes one frame after the document has opened, before a language is
  prepared and the text is parsed for the first time.
- Files are in the page cache. These are warm opens in a cold process.
- `ms`, `cpu_ms` and `instructions` count from the last request to open the file or to
  switch to full editing. The work of the 60 keys is `typed` minus `edited`.
- An assistive tool that connects during a run adds work of its own. Without
  `--accessibility` this shows up as an outlier in active windows.
