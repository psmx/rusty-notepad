# Astra 1 · Phase 0 performance protocol

See [the Phase 0 report](results/REPORT.md) for engine measurements and reference blockers. On 2026-12-16 in Amman,
Get-AppxPackage Microsoft.WindowsNotepad reported 11.2609.11.0 on Windows
25H2 build 26200.9974. The active scheme was Revision - Ultra Performance
(6a93ec26-284d-4943-9fc4-c9616def55c6). Recheck in Neon's isolated profile
before each session. Never reuse a personal session or change file associations.

## Inputs and correctness

Use a fresh working copy per trial. The five files under fixtures are synthetic.
fixtures.csv records SHA-256 and expected results for the four nonempty seeds.
empty.txt has zero bytes. Each seed repeats one 256-byte UTF-8 block 40 times
without a BOM. Repeat its first 256 bytes exactly matrix.csv blocks times in a
stream to produce each larger input. No separators. Sizes are binary. Run the
four 1 GiB cases separately. The repeated blocks deliberately make counts
auditable but can favor caching and compression. Interpret results per case.

Verify the input hash before opening. Record the generated hash once per size.
Compare the loaded text with the expected UTF-16 length and content outside the
timed interval, accounting for any control-specific newline representation.
Search literally, case sensitive, whole word off, starting at offset zero.
Compare the full count with matches. Check unchanged saves byte for byte and
edited saves against an independently edited copy. Verify each insertion at
the expected logical offset, then undo and check the original. Never write
back to a seed. A mismatch fails the trial even if the timing meets its goal.

## Paired runs

Use Release builds without a debugger on the same machine. Record versions,
power, monitor Hz, DPI, window and client sizes, font and Arabic fallback,
wrap, optional features and capture method in a run manifest. Proposed with
Astra 2 in #005: 960×600 physical editor pixels at 100%, Consolas 12 pt,
plain text with wrap off. Match outer window sizes as well where possible.
Flag any differences before comparing.

- Alternate which application runs first across pairs. For each app collect
  five cold starts, each first after a separate test boot, and twenty warm
  starts after a priming launch. Record boot ID and confirm process exit.
  Treat a reused process separately. Never reboot a user's active session.
- Repeat each file operation ten times per app and case. Record open request
  to first visible correct content accepting an edit, and full load separately.
  Use independent trials if the edit would change the load measurement.
  Time full search to final count and save to completed write. Measure a
  fixed ten-page scroll to the final presented page and verify its text.
- Sample process private bytes every 50 ms from launch, record observed peak,
  then median over five seconds after load and ten seconds of inactivity.
  Record idle CPU time delta over the same five seconds. Identify all included
  app processes. Keep raw samples. Sampling may miss short peaks.
- Collect 200 individual key trials per typing case. Record QPC immediately
  before input and the first captured frame showing the correct glyph,
  excluding caret-only changes. Keep the caret in view. Log actual cadence,
  capture overhead and dropped frames. Startup ends at first confirmed input
  acceptance. Record paint separately. If a signal is unavailable, mark the
  metric blocked. A window handle alone cannot establish readiness.
- For the joint prototype compare the same visible slice, middle insertion,
  deletion and undo on mixed Arabic and single-line inputs. Separate engine
  time from frame latency. Use the same offsets and verify identical output
  before recommending a text structure or renderer to Neon.

## Evidence

Copy samples.header.csv to a fresh run directory. Append one row per metric
and trial or sample with QPC frequency in Hz. Use ms for duration and bytes
for memory. Keep failed and blocked rows with reasons and any actual timing.
No synthetic timings. Retain each run manifest and hashes with its rows.

Group by build, environment, case, size, operation, metric and start class.
Report attempted, passed, failed and blocked counts. For successful trials
use the middle sorted value (mean of the middle pair for even counts) and
nearest-rank p95 at ceil(0.95 × count), rank 190 for 200 keys. Flag incomplete
series. Only compare complete matching series with positive reference values.
Reduction = 100 × (reference − candidate) / reference. If the reference fails,
publish candidate time alone alongside the failure. Apply TASKS.md thresholds
per case and investigate regressions above 5% in save, scroll, idle or cold start.

## Reproduction on Windows x64

Run from the project root. The engine runner replaces the three compressed
CSV files and summary.csv in benchmarks/results. Archive the old run before
repeating. Use an idle machine with at least 3 GiB of free scratch space.
The stress cases actually read and write 1 GiB files in TEMP.

```powershell
$manifest = 'benchmarks/proto_editor/Cargo.toml'
cargo test --manifest-path $manifest --locked --offline --release
cargo fmt --manifest-path $manifest --check
cargo clippy --manifest-path $manifest --locked --offline --all-targets -- -D warnings
cargo build --manifest-path $manifest --locked --offline --release --bins
py -X utf8 benchmarks/run.py
py -X utf8 benchmarks/verify.py
```

The reference probe is separate. Coordinate its exclusive slot in ai_handoff.md
before running it on the interactive test desktop. With no existing Notepad
process or saved tabs, run `& ./benchmarks/reference.ps1`. It requests one
synthetic file via the visible WindowsApps alias and checks for a new window
whose title includes the unique file token. It sends no keyboard events and
only requests closure after rechecking the matched process and title.
The output is a readiness check. Timing the polling loop cannot establish
input acceptance. The cold trials require separate boots on a dedicated host.

The initial integration fixture generation command was
`py integration/fixtures/generate_fixtures.py --include-1gb --out <fresh-temp-directory>`.
It created 18 inputs and a manifest, then printing an Arabic path failed on
the cp1252 console. Use `py -X utf8` to print all paths. The official benchmark
matrix uses the seeds in this directory per Neon #010.
