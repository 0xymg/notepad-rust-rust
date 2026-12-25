# Optimization plan

Each step starts from a measurement, changes one thing, passes the tests and is
committed alone. See [the method](BENCHMARK_METHODOLOGY.md).

| Step | State |
| --- | --- |
| 1. Probe and baseline | Done |
| 2. File watching and saved state | Done |
| 3. Full-edit memory: copies | Done |
| 4. Full-edit memory: line records | Open, see below |
| 5. First key after full edit | Open regression at 10 MiB |
| 6. Typing, search and save | Not started |
| 7. Recovery: stream drafts instead of building one string each | Not started |
| 8. Startup and idle memory, including LTO and codegen settings | Not started |
| 9. Competitor comparison on a quiet machine | Not started |

## Next: line records

After full edit of a 100 MiB file the live heap is about 120 MB of rope and 87 MB
of line records, 107 bytes for each of 819,200 lines. A record stores its row
ranges as machine words even when the line does not wrap. Storing 32-bit lengths
and allocating ranges only for wrapped lines should save an estimated 40 MB, which
would meet the 50 and 100 MiB targets. This is an estimate, not a measurement.
