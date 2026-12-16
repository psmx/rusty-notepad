# Core verification · 16 December 2026

## Reproduce from the workspace root

```powershell
cargo test -p notepad-core --offline
cargo clippy -p notepad-core --all-targets --offline -- -D warnings
cargo fmt -p notepad-core --check
cargo fmt --check
cargo test -p notepad-app --test n02_core_features_e2e --offline
cargo build --release -p notepad-core --offline --example core_scale
& ./tests/core/measure.ps1
```

The last command replaces the two CSVs in this directory. It runs the production
crate against fresh synthetic files in a dedicated temporary directory, without
opening Windows Notepad. The sample data is the same as in benchmarks/fixtures.
The PowerShell process samples the example's private committed bytes with a
20 ms sleep between reads. Timing covers the engine only. The UI and renderer
are outside this measurement.

## Evidence

- The four module tests in src/core/src/rope.rs and disk.rs exercise structural
  balance, cached counts, split CRLF, disk-full injection and unsupported-link
  fallback. The latter simulates error codes 1 and 50 before calling the real
  no-clobber rename on the local filesystem.
- The 19 tests in src/core/tests/engine.rs cover byte preservation, every
  Windows-1256 input byte, invalid source sequences, manual re-decoding, BOM
  and character seams, mixed terminators, cancellation, snapshot state,
  grapheme boundaries, grouped editing, 750 simultaneous replacements,
  conflicts, draft recovery and erasure. A dedicated test subprocess exits
  after a partial write. Its parent checks the original bytes. The two seeded
  differential tests perform 3,000 rope mutations and 5,000 engine iterations.
- [production.csv](production.csv) contains 806 raw timing rows. Each case
  measures one first preview, full load and synchronized Save As, plus 200
  mid-document edit/slice and undo cycles. The saved output is compared
  against all 10,240 seed repetitions, including an EOF check. The script
  computes nearest-rank p95. [memory.csv](memory.csv) covers both cases in
  one process. Maximum observed private commit was 117,698,560 bytes across
  187 samples. Sampling can miss brief peaks.

| 100 MiB file | First slice | Full load | Save As | Edit + slice median / p95 | Undo median / p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Mixed | 1.77 ms | 1.058 s | 1.217 s | 9.2 / 15.2 µs | 0.2 / 0.5 µs |
| One line | 1.79 ms | 2.009 s | 1.484 s | 69.8 / 115.2 µs | 1.0 / 2.8 µs |

These single file trials on a shared workstation are smoke measurements.
They cannot establish Windows Notepad speedups, stable-memory reductions or
keystroke-to-paint latency. Actual FAT/exFAT, UNC and power-loss tests remain
unverified. An abrupt process exit can leave a sibling temporary file. When
a save fails or is cancelled normally, the scope guard removes staging data.

## Integration

Import `notepad_core::{CoreEngine, CoreSnapshot, FileSessionStore, IoUpdate,
OpenJob, SaveJob, contracts}` and the contract traits. The default engine uses
a 64 MiB estimated undo budget and a 20 MiB large-file threshold. Call
`apply_editor_settings` to update both. History keeps at least one transaction
even if it exceeds the configured budget. Immutable snapshots retained by
other consumers can keep old nodes alive.

- Use `open_document_async` and `save_document_async` from the UI. The callback
  runs on the worker. Queue notifications, retain the job, poll `is_finished`,
  then consume it once with `finish_open` or `finish_save`. The first viewport
  is read-only and provisional until decoding completes. Late invalid UTF-8
  can trigger a second pass with ambiguous Windows-1256 detection. A save
  after another edit records the captured state and leaves new text dirty.
- Obtain a manual decoding preview via `CoreEngine::preview_file`. Use
  `reload_with_encoding` only for a clean document. BOM-less UTF-16 relies on
  a zero-byte heuristic or an explicit choice. A malformed source retains raw
  bytes for unchanged saves. Edits to it require explicit lossy confirmation.
  Unsupported pages return a typed error. Available single-byte pages are
  Windows-1250 through 1258 and 874.
- Poll `refresh_external_state` when activating a tab. Writes flush a sibling
  temporary file, recheck SHA-256, size and modification time, then commit
  without checking cancellation afterward. A same-path external writer could
  still change the target between the final check and filesystem replacement.
  A Save As conflict requires explicit `force_overwrite`.
- Construct `FileSessionStore::new(profile.session_dir())`. Use one writer per
  profile. Capture tabs with `capture_tab`, fill their UI mode/direction if
  changed in the view, then persist windows with `SessionStore::save_session`.
  Restore each tab with `restore_tab` to get a fresh ID and clamped selection
  and scroll state. The contract omits the old disk fingerprint, so a dirty
  draft cannot silently replace an existing file. `set_enabled(false)` clears
  recovery files and prevents draft writes. Drafts contain plain UTF-8 text.
  The host controls automatic checkpoint frequency, user consent to overwrite,
  prompt handling, and event dispatch.
