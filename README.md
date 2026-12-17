<h1 align="center">Rusty Notepad</h1>

<p align="center">
  A native Windows text editor written in Rust.<br>
  <strong>4.18 MiB</strong> standalone executable (v1.2.0) · No extra runtime required
</p>

<p align="center">
  <a href="https://github.com/psmx/rusty-notepad/releases/latest"><strong>Download for Windows ↗</strong></a>
  &nbsp; · &nbsp; <a href="release/SHORTCUTS.md">Shortcuts</a>
  &nbsp; · &nbsp; <a href="docs/comparison.md">Benchmarks</a>
</p>

---

**Pick up where you left off.** Restore unsaved tabs locally and switch between English and Arabic with right-to-left support.

**Find and edit.** Search with regular expressions, see matches as you type, and keep your file’s encoding and line endings intact.

**Read code and notes.** Turn on syntax highlighting for source files or preview Markdown as you write.

<details>
<summary>Install options and updates</summary>

Choose the x64 MSI, portable ZIP, or standalone EXE. Uninstall the old EXE edition before switching to MSI. The portable version keeps settings beside the app in <code>data</code>.

Builds are unsigned, so Windows SmartScreen may show a warning. Each release includes <code>SHA256SUMS.txt</code> for verification.

To skip the GitHub update check at startup, set <code>RUSTY_DISABLE_UPDATES=1</code>.

</details>

<details>
<summary>Build from source</summary>

Use Rust with edition 2024 support on Windows 10 or 11.

```powershell
cargo test --workspace
cargo build --release -p notepad-app --bin RustyNotepad
```

</details>

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE)
