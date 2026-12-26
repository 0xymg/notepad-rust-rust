# Optimization plan

Each step starts from a measurement, changes one thing, passes the tests and is
committed alone. See [the method](BENCHMARK_METHODOLOGY.md) and
[the results](OPTIMIZATION_RESULTS.md).

| Step | State |
| --- | --- |
| 1. Probe and baseline | Done |
| 2. File watching and saved state | Done |
| 3. Full-edit memory: copies and line records | Done |
| 4. Typing, search, replace and save | Done |
| 5. Syntax colors | Done |
| 6. Recovery: write and read drafts in pieces | Done, unchanged drafts are still written again |
| 7. Idle memory and work | Done |
| 8. Startup | Measured, the 100 ms target is below what AppKit alone needs |
| 9. Accessibility | Done |
| 10. Comparison with other editors | Done |
| 11. Order of the code in the executable | Done, for releases built with `NRR_ORDER=1` |

## How the causes were found

| Question | Tool | Example of what it showed |
| --- | --- | --- |
| Where does the time go? | `sample` on the running application | 80% of Syntect's time in rules that match nowhere. For a key, a copy of the whole description for assistive tools |
| How much work is it, on a busy computer too? | Instructions from `proc_pid_rusage`, for each stage | The first key in a 10 MiB document takes longer than in the baseline although it needs fewer instructions |
| How often does it draw? | A counter in the diagnostics build | Two drawings for every key, one of them for an empty list of suggestions |
| What holds the memory? | `vmmap`, `heap` and the footprint after each stage | 60 to 70 bytes for every line, and the text of a document that was already closed |
| Is it ours or the system's? | A program with one window that does only that | An empty AppKit window takes about 130 ms. One Metal square keeps 90 MiB as long as it is drawn |

## Decisions

- **Patch the libraries at build time.** The editor widget, GPUI and Syntect are copied
  from the registry and changed by scripts and patches that fail when the source is not
  the expected one. A fork would hide what differs from the release.
- **Name contents instead of hashing them.** The undo history gives every state of the
  text a name. The document is clean when the name equals the saved one.
- **Believe the file system, not the clock.** A changed ctime is accepted only if device,
  inode, size, mtime and the APFS data generation are all the same.
- **Move text in pieces.** Opening for full editing, searching, replacing, saving and
  recovery read or write the rope chunk by chunk. No step holds the document as one string
  unless its result depends on it.
- **Store lines only where the text does not say it.** Lines with one row share a record.
  The text knows how long each one is.
- **Ask a cheaper question first.** Before Syntect tries a rule at every position, an
  automaton looks for a position where it could match at all.
- **Prepare a language once.** Compiling the queries that color a language takes up to
  100 ms. One thread does it, all documents share the result, and the text appears without
  waiting for it. Until the first parse has ended a key only shifts the tree.
- **Draw only when something changed.** An answer without suggestions and a resting caret
  draw nothing, so the graphics driver can give its memory back.
- **Link the code in the order it runs.** The packager builds a copy that counts the
  calls of its functions and links the release in that order. The list is made anew for
  every build, because the names of the symbols contain a hash of the build. For such a
  build a test copy gets its diagnostics code through the build script instead of the
  feature, which keeps its names equal to those of the release.
- **Leave the limits alone.** Files from 10 MiB still open as pages, and 128 MiB is still
  the most that can be edited as a whole.

## Tried and rejected

| Experiment | Result |
| --- | --- |
| Thin LTO with one codegen unit | Startup 171 instead of 179 ms, within the noise. Typing needs 3% fewer instructions, coloring SCSS 2% fewer. A build takes 265 s |
| `strip -x` | 7 MB less on disk, no difference in memory. Crash reports lose their names |
| Warming up fonts, menus or Metal on other threads | First callback 2.4 and 3.1 ms later, or 1.2 ms earlier |
| `BufRead::skip_until` to find line ends | No faster than `str::find`. The time went into merging records |
| An order list of names without the hash of the build, which needs no counting build | Generic functions share such names. It selected 10.5 MiB of code instead of 4.6 and lowered the peak RSS by 4.8 MiB in eight pairs, about half as much. The samples were not kept |
| Instance buffers of the renderer that start at 256 KiB instead of 2 MiB | 1.9 MiB less footprint in the front window in eight pairs, the same RSS. Not adopted yet, the samples were not kept |

## Open

- Turning on word wrap in a 100 MiB document stops the window for 0.8 seconds.
- Each checkpoint writes every unsaved document again, also those without a new change.
  Leaving them out needs another file format, which older versions could not read.
- A pattern that can match a line break or looks around still reads the whole text into
  one string.
- Saving classic Mac line endings or a legacy encoding still copies the text.
- Nothing measures when a frame reaches the display.
