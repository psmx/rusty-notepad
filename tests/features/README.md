# Astra 3 feature checks

Run these commands from the workspace root. The first three target the production package. The last Rust command runs the separate Phase 0 experiments.

```powershell
cargo test -p notepad-features --offline
cargo clippy -p notepad-features --all-targets --offline -- -D warnings
cargo fmt -p notepad-features --check
py -X utf8 tests/features/check_search_cases.py
py -X utf8 tests/features/check_catalogs.py
cargo test --manifest-path tests/features/bridge/Cargo.toml --locked --offline
cargo test -p notepad-app --offline
cargo test --manifest-path tests/features/prototype/Cargo.toml --locked --offline --release -- --include-ignored
& ./tests/features/probe-spelling.ps1
```

The feature tests use a synthetic snapshot reader. Validate actual stale edit rejection, undo, and preservation of file encodings through the core integration suite. Proofing availability is specific to the Windows installation. The probe checks support without downloading packages. A null pack requirement means the probe could not establish whether a suitable pack exists.

## Host integration

- Import `LocalizationService` and `SearchService` from `notepad_contracts`. Construct `notepad_features::CatalogLocalization::new(preference, system_locale)` once per language change. Pass the Windows display language as a BCP 47 tag. The preference can be `System`. The active catalog determines layout direction independently of paragraph direction.
- `new` checks the executable's adjacent `locales` directory. Pass `None` to `load(preference, system_locale, None)` for embedded data only. The two starter catalogs may be overridden by matching JSON files. Blank labels and incompatible placeholders fall back to embedded values. Unavailable languages use English. Use `command_key("FileOpen")` to resolve a command label and `format_plural` for counts. Pass raw values into named placeholders once. The service inserts Unicode isolates.
- Instantiate `notepad_features::FeatureSearchEngine` directly. The origin is a UTF-8 byte offset in the same snapshot. Use `find_after` with a previous hit to advance past empty results. Both directions use leftmost non-overlapping results. Empty plain queries return `InvalidEditRange`.
- Use `count_matches` for a count without retaining results. `find_all` allocates one record per match. Exact search carries a matched prefix across UTF-8 chunks. Case-insensitive search uses Unicode simple folding. Whole words exclude adjacent Unicode word characters. Search does no normalization.
- Pass the live selection to `plan_with_selection` when available. The contract's `build_replace_all_batch` has no selection argument and defaults to a caret at byte zero. Both return edits in ascending byte order. Skip empty batches. Apply the entire batch through the document engine, which owns revision checks and undo. Reject stale results before changing the selection.
- `prototype/` remains excluded from the production workspace. Its language fixtures and mock replacement checks support design review. The production tests use the real feature service and do not depend on prototype code.

## Phase 2 checks

The independent `bridge/` test package imports the real core and features. It exercises stamped edits, stale rejection, undo, immutable Markdown previews and highlighting. It keeps the core out of the production feature dependency graph.

### Regular expressions

Use `SearchMode::Regex { timeout_ms }`. The monotonic deadline covers pattern compilation, streaming and reporting matches. A zero budget fails immediately. Parsing runs off the caller thread with at most four in-flight compilers. The parser cannot be interrupted internally, so a timed-out compile may finish in the background without access to the document. Snapshot callbacks are synchronous. Checkpoints enforce cancellation and the deadline during processing and on return from those callbacks. A blocking host callback can delay return.

Patterns use the Rust regex dialect. Input is capped at 256 KiB and the compiled automaton at 4 MiB. The scanner retains ordered Thompson states and offsets across chunks. A deferred match may require rereading part of an immutable snapshot if a higher-priority branch fails later. Empty matches advance by Unicode scalar. Replacement text is literal. Backreferences, lookaround and replacement capture expansion are unavailable.

### Optional services

- `FeatureSyntaxEngine` loads a grammar on first highlight. Pass the previous and new revision to `edited` with the first changed line. If the host omits this hint, a new revision invalidates previous checkpoints. Use `close_document` when retiring tabs. See [pack definitions](../../docs/programming_languages.md).
- `FeatureMarkdown::initial_mode` keeps TXT in source mode. Formatted and preview share the same read-only text blocks. Preserve the original snapshot when switching views. Links and images remain inert. Formatting actions require the host to commit an explicit batch. The preview covers common Markdown constructs and does not implement the full CommonMark specification.
- Syntax, proofing and preview default to a 20 MiB guard. The per-line helper rejects lines larger than 1 MiB. Leave the document editable as plain text when analysis is suspended or unavailable.
- `WindowsProofing::new(profile_dir)` defers COM and dictionary reads to a proofing request. Configure extensions before calling `configure_document`. The personal dictionary uses one word per line in UTF-8. The service proposes a correction only when enabled and a single suggestion exists. The caller owns the actual edit.
- Run `cargo test -p notepad-features --offline windows_live_proofing -- --ignored` in an interactive test profile with English proofing. On 2026-12-16 the installed factory accepted en-US but checker creation returned 0x80070005 in the managed session. Keep the native test blocked until it succeeds. The dictionary test is independent.
- `CatalogLocalization::system_locale()` returns a display language for the existing constructor. Arabic and US English have complete starter resources. 83 tags have 12 draft labels in `locales/partial.json` plus per-key English fallback. en-GB keeps the existing en-US fallback. Coverage counts do not imply human review or clipping verification.
