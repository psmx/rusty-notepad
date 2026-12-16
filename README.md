<div align="center">

# Rusty Notepad

**A 1-by-1 Windows 11 Notepad clone written in 100% pure Rust — faster, leaner, and built for real work.**

[![Release](https://img.shields.io/github/v/release/psmx/rusty-notepad?style=flat-square&color=0078D4&label=Release)](https://github.com/psmx/rusty-notepad/releases/latest)
[![Platform](https://img.shields.io/badge/Windows%2011-x64-0078D4?style=flat-square&logo=windows11&logoColor=white)](#download--install)
[![Pure Rust](https://img.shields.io/badge/100%25%20Pure%20Rust-Win32%20%2B%20Direct2D-DEA584?style=flat-square&logo=rust&logoColor=white)](#architecture)
[![Binary Size](https://img.shields.io/badge/Single%20Binary-4.15%20MiB-2EA043?style=flat-square)](#benchmarks-vs-windows-11-notepad)
[![License](https://img.shields.io/badge/License-MIT%20%2F%20Apache--2.0-blue?style=flat-square)](LICENSE)

[Download Latest](https://github.com/psmx/rusty-notepad/releases/latest) · [Benchmarks](#benchmarks-vs-windows-11-notepad) · [Screenshots](#screenshots) · [Features](#why-rusty-notepad) · [Shortcuts](#keyboard-shortcuts--cli) · [Build from Source](#building-from-source)

<br/>

<img src="docs/screenshots/dark-editor.png" alt="Rusty Notepad Dark Mode" width="900" />

</div>

---

## Why Rusty Notepad?

No Electron. No WebView2. No WinAppSDK runtime. No forced cloud AI or telemetry.  
**Rusty Notepad** renders directly on **Win32 + DWM + Direct2D + DirectWrite** in a single **`4.15 MiB`** executable that matches Windows 11 Notepad pixel-for-pixel while outperforming it across startup, RAM, and large files:

- **7.5× Faster Launch & 3.3× Less RAM:** Opens in **`30.6 ms`** using **`35.5 MiB`** RAM in a single process (vs. `228.6 ms` and `117.6 MiB` across 2 processes in Windows 11 Notepad).
- **Handles Giant Files Effortlessly:** Backed by a **Persistent AVL Rope** with bounded DirectWrite slicing — opens `10 MiB` in **`93.8 ms`** (**53.6× faster**), `50 MiB` in **`1.37 s`** (**16.2× faster**), and scrolls smoothly through 1 MiB single-line files.
- **1-by-1 Windows 11 Fluent UI:** Native DWM Dark, Light, and High-Contrast chrome (`DWMWCP_ROUND`), rounded titlebar tabs with overflow chevrons & drag-to-reorder, DWM-rounded popup menus, floating Find & Replace, drag-scrollable in-window Settings, and clickable status bar pickers.
- **Regex Search That Never Freezes:** Linear-time **Ordered Thompson NFA** regex engine (`.*`, `Aa`, `ab`, `Wrap`) with instant single-pass `O(N)` match counting, live amber highlighting, inline syntax validation, and atomic Replace All.
- **Zero-Cost Code & Markdown Mode:** 17 lazy-loaded syntax packs (`Rust`, `Python`, `JS/TS`, `C/C++`, `C#`, `JSON`, `HTML`, `CSS`, `SQL`, `PowerShell`, `Bash`, `YAML`, `XML`, `Java`, `Markdown`), optional line-number gutter, auto-indent, and built-in Direct2D Markdown preview. Plain text pays zero cost.
- **Atomic Crash-Safe Saves & Exact Encodings:** Byte-exact roundtrip for `UTF-8`, `UTF-8 BOM`, `UTF-16 LE/BE`, and Windows code pages (`Windows-1256`, `Windows-1252`, etc.), `CRLF`/`LF`/`CR`/mixed line endings, atomic temp-file swap saves, lossy-encoding protection, and SHA-256 external modification conflict detection.
- **First-Class English (LTR) & Arabic (RTL):** Live in-app Language switcher (`System` / `English (US)` / `العربية`), full RTL chrome & menu mirroring, 6-category CLDR Arabic plurals, BiDi caret navigation, IMM32 IME support, and all 17 Windows Unicode control characters.
- **Portable & Private by Default:** Runs as a clean native installer (with optional Windows Default Apps registration) or a zero-footprint Portable ZIP (`portable.flag` -> `.\data\`). Zero telemetry, zero cloud accounts, zero AI network calls.

---

## Benchmarks vs. Windows 11 Notepad

Measured head-to-head in strictly alternating runs on the same PC (`Windows 11 Pro 25H2 10.0.26200` · `Intel Core i5-8365U @ 1.60 GHz` · `15.82 GB RAM`) against **`Microsoft.WindowsNotepad 11.2609.11.0`**.  
Reproduce locally with [`benchmarks/compare_vs_windows_notepad.ps1`](benchmarks/compare_vs_windows_notepad.ps1) · Raw JSON: [`docs/benchmark_vs_windows_notepad.json`](docs/benchmark_vs_windows_notepad.json) · Full breakdown: [`docs/comparison.md`](docs/comparison.md).

| Metric | **Rusty Notepad v1.1.0** | **Windows 11 Notepad (`11.2609.11.0`)** | Advantage |
|---|---:|---:|---:|
| **Disk Footprint** | **4.15 MiB** (`1` `.exe`) | `17.61 MiB` (`258` MSIX files) | **4.2× smaller** |
| **Idle Processes** | **1** process | `2` processes | **50% fewer** |
| **Blank Startup (Median, 8 runs)** | **30.58 ms** (`p95: 36.96 ms`) | `228.58 ms` (`p95: 389.98 ms`) | **7.5× faster** |
| **Idle RAM (Working Set / Private)** | **35.50 / 15.02 MiB** | `117.58 / 44.54 MiB` | **3.3× less RAM** |
| **Open 10 MiB UTF-8 File (5 runs)** | **93.82 ms** (`47.78 MiB` WS) | `5,033.27 ms` (`170.99 MiB` WS) | **53.6× faster** |
| **Open 50 MiB UTF-8 File (3 runs)** | **1,371.60 ms** (`118.37 MiB` WS) | `22,177.88 ms` (`371.70 MiB` WS) | **16.2× faster** |
| **Native Regex & Syntax Highlighting** | **Yes** (Thompson NFA + 17 languages) | No | Built-in, zero overhead |
| **Portable Mode** | **Yes** (`portable.flag`) | No (MSIX-only) | Zero-footprint USB/folder |
| **Telemetry / Cloud Account / Forced AI** | **None** | Optional Microsoft Account / Copilot | Strictly local |

---

## Screenshots

<table>
  <tr>
    <td width="50%" valign="top">
      <strong>Light Mode & Fluent Chrome</strong><br/>
      <img src="docs/screenshots/light-editor.png" alt="Rusty Notepad Light Mode" />
    </td>
    <td width="50%" valign="top">
      <strong>Floating Find & Replace with Live Match Highlights</strong><br/>
      <img src="docs/screenshots/find-replace.png" alt="Floating Find and Replace" />
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <strong>Native DWM-Rounded Dark Popup Menus</strong><br/>
      <img src="docs/screenshots/file-menu.png" alt="Fluent Dark Mode File Menu" />
    </td>
    <td width="50%" valign="top">
      <strong>Optional Code Syntax Highlighting & Line Gutter</strong><br/>
      <img src="docs/screenshots/code-syntax.png" alt="Rust Syntax Highlighting and Line Numbers" />
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <strong>In-Window Settings, Language Switcher & Font Preview</strong><br/>
      <img src="docs/screenshots/settings.png" alt="In-Window Settings Page" />
    </td>
    <td width="50%" valign="top">
      <strong>Full Arabic RTL Mirroring (<code>--lang=ar-SA</code>)</strong><br/>
      <img src="docs/screenshots/arabic-rtl.png" alt="Arabic RTL UI and Mirrored File Menu" />
    </td>
  </tr>
</table>

---

## What's New in v1.1.0

- **30+ UI, Editor & RTL Bug Fixes:** Eliminated text-overlap/viewport-jump glitches on wrapped lines and `Ctrl+A`, fixed horizontal highlight detachment, restored glyph-accurate blank-line selection pills, fixed Find highlight updates across off-screen jumps, and made double-click word selection and preferred horizontal `Up`/`Down` caret column work accurately.
- **O(N) Single-Pass Find & Strict Input Isolation:** Replaced repeated search passes with bounded single-pass scanning, added inline invalid-regex feedback, added full TextBox undo/redo/mouse-drag/context menus inside Find/Replace/Go-To-Line, and prevented keystrokes from leaking into the document.
- **Complete Arabic RTL Polish:** Pixel-aligned RTL dropdowns & submenus, un-flipped `.*`/`Aa`/`ab` icons and shortcuts, 100% Arabic-localized Settings, Find bar, and modals, plus a live **Language** switcher inside Settings.
- **UX & Window Polish:** Drag-scrollable Settings scrollbar, tab-strip overflow `<` `>` chevrons + wheel scrolling, upward-opening status bar popups, `440×280` minimum window enforcement, saved/restored window placement, accurate Undo/Redo menu enablement, Windows Default Apps registration in Setup, and non-blocking Fluent GitHub update notifications.

> Full release notes: [`release/CHANGELOG.md`](release/CHANGELOG.md)

---

## Download & Install

Grab the latest **`v1.1.0`** binaries from **[GitHub Releases](https://github.com/psmx/rusty-notepad/releases/latest)**:

| Package | File | Best For |
|---|---|---|
| **Windows Installer** *(Recommended)* | `RustyNotepadSetup-v1.1.0-win64.exe` | Start Menu / Desktop shortcuts, clean uninstall, Windows **Default Apps** & **Open with** integration |
| **Portable ZIP** | `RustyNotepad-v1.1.0-win64-portable.zip` | USB drives or zero-install folders (includes `portable.flag` -> stores data in `.\data\`) |
| **Standalone Executable** | `RustyNotepad.exe` | Drop-in single binary with zero setup |

**Installer Notes:**
- **Set as Default (Optional):** Leave the defaults option checked in Setup to open Windows **Default Apps**, where you can assign `.txt` or other text formats to **Rusty Notepad** without silent file-association hijacking.
- **Silent Install CLI:** `RustyNotepadSetup-v1.1.0-win64.exe /S /D=C:\Path\To\RustyNotepad`
- **Clean Uninstall:** Remove via **Windows Settings -> Apps** or `uninstall.exe`. Personal files and `%LOCALAPPDATA%\RustyNotepad` settings are never deleted.
- **Unsigned Binary Notice:** Pre-built binaries are currently unsigned open-source builds, so Windows SmartScreen may prompt on first run. Verify any download with `SHA256SUMS.txt` or build from source below.

**Update Check Policy:**  
At startup and every 6 hours while open, Rusty Notepad sends a single anonymous HTTPS `GET` to GitHub's latest release endpoint for `psmx/rusty-notepad` (no document data, paths, or identifiers are ever sent). If a newer stable version exists, a non-blocking Fluent dialog offers to open the release page; downloads are always manual. Set `RUSTY_DISABLE_UPDATES=1` to disable update checks completely.

---

## Keyboard Shortcuts & CLI

<details>
<summary><strong>Click to expand Keyboard Shortcuts & Command-Line Flags</strong></summary>

### Essential Shortcuts
| Category | Action | Shortcut |
|---|---|---|
| **Tabs & Files** | New tab / New window | `Ctrl+N` (`Ctrl+T`) / `Ctrl+Shift+N` |
| | Open / Save / Save as / Save all | `Ctrl+O` / `Ctrl+S` / `Ctrl+Shift+S` / `Ctrl+Alt+S` |
| | Close tab / Reopen closed tab | `Ctrl+W` / `Ctrl+Shift+T` |
| | Switch tabs / Jump to tab `1..9` | `Ctrl+Tab` / `Ctrl+Shift+Tab` / `Ctrl+1`..`9` |
| | Print / Close window | `Ctrl+P` / `Ctrl+Shift+W` (`Alt+F4`) |
| **Editing** | Undo / Redo | `Ctrl+Z` / `Ctrl+Y` (`Ctrl+Shift+Z`) |
| | Cut / Copy / Paste / Paste plain | `Ctrl+X` / `Ctrl+C` / `Ctrl+V` / `Ctrl+Shift+V` |
| | Select all (preserves viewport) | `Ctrl+A` |
| | Delete word left / right | `Ctrl+Backspace` / `Ctrl+Delete` |
| | Time & Date / Go to line | `F5` / `Ctrl+G` |
| | Paragraph RTL / LTR direction | `Ctrl+RightShift` / `Ctrl+LeftShift` |
| **Search & View** | Find / Replace | `Ctrl+F` / `Ctrl+H` |
| | Find next / previous | `F3` / `Shift+F3` (or `Down` / `Up` in Find) |
| | Zoom in / out / reset `100%` | `Ctrl++` / `Ctrl+-` / `Ctrl+0` / `Ctrl+Wheel` |
| | Word wrap / Focus mode | `Alt+Z` / `F11` |
| | Open File / Edit / View menus | `Alt+F` / `Alt+E` / `Alt+V` |
| | Markdown Bold / Italic / Strike | `Ctrl+B` / `Ctrl+I` / `Ctrl+Shift+X` |

> Full bilingual shortcut reference: [`release/SHORTCUTS.md`](release/SHORTCUTS.md)

### Command-Line Options
```powershell
RustyNotepad.exe [file1] [file2 ...]       # Open one or more files (Unicode/Arabic paths supported)
RustyNotepad.exe --lang=ar-SA              # Override UI language (en-US, ar-SA, System)
RustyNotepad.exe --profile-dir C:\MyProf   # Isolated settings & session directory
RustyNotepad.exe --new-window              # Force opening in a new window
RustyNotepad.exe --perf-log perf.jsonl     # Emit microsecond startup/frame metrics
```

</details>

---

## Architecture

Strict acyclic 5-crate Rust workspace + standalone pure-Rust Win32 installer:

```text
contracts/          # Shared types, commands, offsets, settings (#![forbid(unsafe_code)])
src/core/           # Persistent AVL Rope, encodings, atomic saves, session store
src/features/       # Streaming search, Thompson NFA regex, 86-locale i18n, 17 syntax packs, Markdown
src/ui/             # Pure-Rust Win32 + DWM + Direct2D + DirectWrite Fluent UI shell
integration/app/    # Composition root, CLI args, BOM-safe settings, pure-Rust icon generator
release/installer/  # Native Windows Setup & Uninstaller in pure Rust
```

---

## Building from Source

Requires Rust (`stable-x86_64-pc-windows-gnu` or `msvc`, edition `2024`) on Windows 10/11:

```powershell
# Run workspace tests & clippy with -D warnings
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

# Build optimized Release binary (target\release\RustyNotepad.exe)
cargo build --release -p notepad-app --bin RustyNotepad

# Build & E2E-verify full v1.1.0 release bundle (App + Setup + Portable ZIP + Source ZIP + SHA256SUMS)
powershell -ExecutionPolicy Bypass -File .\release\build_release.ps1 -Version 1.1.0
```

---

## License

Dual-licensed under **[MIT OR Apache-2.0](LICENSE)**. All Rust crate dependencies use verified permissive open-source licenses (`MIT`, `Apache-2.0`, `BSD`, `Unicode-3.0`, `Zlib`).
