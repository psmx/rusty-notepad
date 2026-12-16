# Rusty Notepad — User & Build Guide (v1.1.0)

A fast, lightweight, 1-by-1 Windows 11 Notepad clone written in 100% pure Rust (`Win32` + `DWM` + `Direct2D` + `DirectWrite`), with full English (LTR) & Arabic (RTL) support, byte-exact encodings and line endings, atomic crash-safe saves, and zero-cost optional developer tools.

## Installation & Running

### Windows Installer (`RustyNotepadSetup-v1.1.0-win64.exe`)
- **Interactive Setup:** Double-click to choose install folder, Start Menu / Desktop shortcuts, and Windows Default Apps / "Open with" registration. Never hijacks `.txt` silently.
- **Silent Install:** `RustyNotepadSetup-v1.1.0-win64.exe /S /D="C:\Path\To\RustyNotepad"`
- **Uninstall:** Remove cleanly from **Windows Settings -> Apps** or run `uninstall.exe`. Personal documents and settings in `%LOCALAPPDATA%\RustyNotepad` are always preserved.

### Portable ZIP (`RustyNotepad-v1.1.0-win64-portable.zip`)
- Extract anywhere and launch `RustyNotepad.exe`.
- The included `portable.flag` file keeps all settings and session data inside an adjacent `data\` folder.

## Command-Line Options
- `RustyNotepad.exe [file1] [file2 ...]` — Open one or more files (full Unicode/Arabic path and space support).
- `--profile-dir <path>` — Use an isolated settings and session directory.
- `--lang <en-US|ar-SA|System>` — Override the UI language for this launch.
- `--new-window` — Force opening a new window.
- `--perf-log <path>` — Emit microsecond startup/frame telemetry (`JSONL`).
- Set `RUSTY_DISABLE_UPDATES=1` in the environment to disable GitHub release checks completely.

## Building from Source
Requires Rust (`stable-x86_64-pc-windows-gnu` or `msvc`, edition `2024`) on Windows 10/11:
```powershell
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo build --release -p notepad-app --bin RustyNotepad
powershell -ExecutionPolicy Bypass -File .\release\build_release.ps1 -Version 1.1.0
```
