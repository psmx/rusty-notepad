# Contributing to Rusty Notepad

Use Windows and stable Rust with edition 2024 support. Build from the repository root.

```powershell
cargo run --locked -p notepad-app --bin RustyNotepad -- --profile-dir .\target\dev-profile
cargo fmt --all -- --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

Keep pull requests focused. Include a regression test for fixes and list the Windows build and architecture you tested. For editor changes, exercise Arabic and English text, undo, save and reopen. For UI changes, check both layout directions and keyboard navigation.

Use synthetic examples in bug reports. Keep personal files, settings, signing keys and build outputs out of commits.

See the [release guide](release/README.md) for MSI packaging.
