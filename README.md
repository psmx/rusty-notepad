# Rusty Notepad

A native Windows 11 Notepad clone written in pure Rust using Win32, DWM, Direct2D, and DirectWrite. Single 4.15 MiB executable with no external runtime dependencies.

![Rusty Notepad dark mode](docs/screenshots/dark-editor.png)

## Download

Get the latest build from [Releases](https://github.com/psmx/rusty-notepad/releases/latest):

- **Installer:** `RustyNotepadSetup-v1.1.0-win64.exe` (adds shortcuts, uninstaller, and Windows Default Apps registration without silently taking over `.txt`; silent install: `/S /D=C:\Path`)
- **Portable:** `RustyNotepad-v1.1.0-win64-portable.zip` (stores settings next to the executable in `.\data\` via `portable.flag`)
- **Standalone:** `RustyNotepad.exe`

Binaries are unsigned, so SmartScreen may warn on first run. Checksums are in `SHA256SUMS.txt`. On startup, the app checks GitHub Releases for newer versions (no user data is sent); set `RUSTY_DISABLE_UPDATES=1` to disable it.

## Benchmark vs. Windows 11 Notepad

Measured in alternating runs on Windows 11 Pro 25H2 (`10.0.26200`), Intel Core i5-8365U, 16 GB RAM, against `Microsoft.WindowsNotepad 11.2609.11.0`. Reproduce locally with `benchmarks/compare_vs_windows_notepad.ps1` ([raw JSON](docs/benchmark_vs_windows_notepad.json), [full comparison](docs/comparison.md)).

| | Rusty Notepad v1.1.0 | Windows 11 Notepad |
|---|---:|---:|
| Disk footprint | 4.15 MiB (1 exe) | 17.61 MiB (258 files) |
| Idle processes | 1 | 2 |
| Blank startup (median / p95) | 30.6 ms / 37.0 ms | 228.6 ms / 390.0 ms |
| Idle RAM (working set / private) | 35.5 MiB / 15.0 MiB | 117.6 MiB / 44.5 MiB |
| Open 10 MiB UTF-8 file | 93.8 ms (47.8 MiB RAM) | 5,033.3 ms (171.0 MiB RAM) |
| Open 50 MiB UTF-8 file | 1,371.6 ms (118.4 MiB RAM) | 22,177.9 ms (371.7 MiB RAM) |

## What it does

- Matches the Windows 11 Notepad UI: titlebar tabs (drag reorder, middle-click close, overflow arrows), light/dark/high-contrast themes, DWM-rounded popup menus, floating Find & Replace, in-window Settings, and clickable status bar pickers.
- Backed by a persistent AVL rope and bounded DirectWrite text slicing, so 10–50 MiB files and 1 MiB single-line files open and scroll without freezing.
- Find & Replace supports match case, whole word, wrap-around, and linear-time regex (`.*`) with live match highlighting.
- Preserves UTF-8, UTF-8 BOM, UTF-16 LE/BE, Windows-1252/1256, and CRLF/LF/CR line endings byte-for-byte, with atomic saves and external-change conflict checks.
- Optional syntax highlighting for 17 languages with a line-number gutter, plus basic Markdown preview. Plain text files skip all of it.
- Full English (LTR) and Arabic (RTL) UI with an in-app language switch in Settings, BiDi caret movement, IME support, and the 17 Unicode control characters.
- Local session restore for unsaved tabs (configurable and clearable in Settings). No telemetry, no account login, no cloud AI.

## Screenshots

| Light mode | Find & Replace |
|---|---|
| ![Light mode](docs/screenshots/light-editor.png) | ![Find & Replace](docs/screenshots/find-replace.png) |

| Menus | Syntax highlighting |
|---|---|
| ![Menus](docs/screenshots/file-menu.png) | ![Syntax highlighting](docs/screenshots/code-syntax.png) |

| Settings | Arabic (RTL) |
|---|---|
| ![Settings](docs/screenshots/settings.png) | ![Arabic RTL](docs/screenshots/arabic-rtl.png) |

## Shortcuts & CLI

See [release/SHORTCUTS.md](release/SHORTCUTS.md) for the full shortcut list. Supported CLI flags:

```powershell
RustyNotepad.exe file1.txt file2.txt
RustyNotepad.exe --lang=ar-SA
RustyNotepad.exe --profile-dir C:\path\to\profile
RustyNotepad.exe --new-window
```

## Building from source

Requires Rust (edition 2024, `x86_64-pc-windows-gnu` or `msvc`) on Windows 10/11:

```powershell
cargo test --workspace
cargo build --release -p notepad-app --bin RustyNotepad
```

To package the installer, portable zip, source zip, and checksums:

```powershell
powershell -ExecutionPolicy Bypass -File .\release\build_release.ps1 -Version 1.1.0
```

Workspace layout:
- `contracts/`: shared types, commands, settings (`#![forbid(unsafe_code)]`)
- `src/core/`: AVL rope, encodings, atomic file I/O, session store
- `src/features/`: search, regex, localization, syntax packs, markdown
- `src/ui/`: Win32, DWM, Direct2D, and DirectWrite UI
- `integration/app/`: entry point, CLI, settings loader, icon generation
- `release/installer/`: standalone Win32 installer and uninstaller

## License

Dual-licensed under [MIT or Apache-2.0](LICENSE).
