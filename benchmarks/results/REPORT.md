# Phase 0 · Astra 1 · 16 December 2026

## Scope

Windows 11 25H2 26200.9974, Revision - Ultra Performance, Rust 1.100.0
x86_64-pc-windows-gnu, Release, no debugger. Follow [reproduction steps](../README.md).
This is an exploratory engine comparison on a shared machine. Other work,
including compilation, overlapped some trials. A zero-budget check was added
during the run. All measurements used a positive 16,384-byte budget.

Windows Notepad 11.2609.11.0 remained inaccessible from the isolated desktop.
The first two hidden probes exited without an owned window
([package](probe.json), [system](system.json)). A subsequent [visible alias
probe](alias.json) polled for a matching window across launch handoffs after
Astra 2 released the session. No process appeared in 75 polls. The elapsed
probe times describe failure detection. [All reference metrics](reference.csv)
remain blocked. No reboot, settings change or keyboard injection was performed.
No claim about speed relative to Windows Notepad is possible.

## What the measurements include

- [File trials](files.csv.gz) measure a first-line UTF-16 slice from a prefix
  of at most 16 KiB, a separate full UTF-8 read, literal search using Rust
  str::matches, a synchronized write to a fresh file, and full index creation.
  Input hashing warms the file cache. The prefix ends on known block boundaries
  in these synthetic inputs. Production streaming needs incomplete UTF-8 and
  grapheme carryover. Private bytes are process commit snapshots taken before
  opening and immediately after indexing. No UI, atomic replacement, stabilized
  memory or peak memory was measured.
- [Slices](slices.csv.gz) cover 200 evenly spaced line or horizontal positions
  per trial. Each read checks UTF-16 round trips and compares decoded bytes
  with the seed. No drawing or keyboard latency is included.
- [Edits](edits.csv.gz) time metadata changes for identical immutable byte
  ranges in a flat piece vector and a rope implemented as a randomized binary
  tree with subtree byte counts. Each trace inserts 4,096 references to the same
  six-byte token, then deletes in reverse order. Seed 12345 selects positions
  aligned with fixture block boundaries across the file or within 8 KiB near
  its center. Verified original spans and insertion ranks after insertion,
  then checked complete restoration. The separate randomized test checks
  every replacement against a vector model. Timings exclude token allocation,
  line indexing, history and rendering. No piece coalescing in either store.
  One trace per combination measures increasing fragmentation. These are
  correlated edits, not independent runs.
- [Summary](summary.csv) reports time in nanoseconds and memory in bytes.
  Standard files have ten repetitions. Each 1 GiB case is a single stress
  pass, so file-level median and p95 there are the same observation. Repeated
  content and fixed block spacing limit generalization to arbitrary documents.

## Decision for Neon

Prefer a rope with immutable piece references and cached subtree lengths.
Its random insertion p95 was lower for every measured workload. Keep the
flat vector as a correctness oracle. The next comparison should include
copy-on-write snapshots, incremental newline counts across CRLF boundaries,
UTF-16 aggregates and memory per edit. The prototype viewport uses a separate
immutable String index and does not yet maintain those counts during edits.

| Input | Local flat / rope p95 (µs) | Random flat / rope median (µs) | Random flat / rope p95 (µs) |
| --- | ---: | ---: | ---: |
| Mixed 100 MiB | 5.8 / 0.7 | 6.3 / 0.9 | 17.3 / 1.6 |
| Single line 100 MiB | 6.9 / 1.1 | 6.6 / 1.5 | 15.9 / 2.3 |
| Mixed 1 GiB | 6.9 / 0.8 | 7.7 / 1.4 | 23.0 / 2.8 |
| Single line 1 GiB | 11.3 / 1.2 | 10.4 / 1.6 | 24.3 / 2.5 |

All 174 file trials passed byte round trips, line and UTF-16 counts and search
counts. The independent audit verified 34,800 slices and 131,072 edit timings
against the matrix and recalculated every summary quantile.

For 100 MiB mixed input the median initial slice took 0.230 ms, full read
190.36 ms, full index 183.86 ms, literal search 40.86 ms and synchronized
write 323.68 ms. Median private commit after indexing was 105.93 MiB.
The 100 MiB single line reached a 107.1 µs slice p95 but had a 48.0 ms
first-slice outlier and a 6.55 s synchronized-write outlier. With ten trials
p95 is the maximum. Repeat on an idle dedicated host before setting targets.
