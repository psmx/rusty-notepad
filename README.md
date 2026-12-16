# Rusty Notepad

**A fast, lightweight, 1-by-1 Windows 11 Notepad clone written in 100% pure Rust (`Direct2D` + `DirectWrite` + `DWM` + `Win32`).**

No Electron. No WebView2. No WinAppSDK bloat. No forced cloud AI or telemetry. Just a single `3.99 MiB` native Windows executable that looks and feels like Windows 11 Notepad — while launching **6.2× faster**, using **3.2× less RAM**, and opening **10–50 MiB files 24–39× faster**.

![Rusty Notepad Dark Mode](docs/screenshots/dark-editor.png)

---

## Comparison vs. Original Windows 11 Notepad

Measured head-to-head in alternating runs on the same PC (`Windows 11 Pro 25H2 10.0.26200` • `Intel Core i5-8365U @ 1.60 GHz` • `15.82 GB RAM`) against installed **`Microsoft.WindowsNotepad 11.2609.11.0`**. Reproduce on your own machine with [`benchmarks/compare_vs_windows_notepad.ps1`](benchmarks/compare_vs_windows_notepad.ps1) (raw results in [`docs/benchmark_vs_windows_notepad.json`](docs/benchmark_vs_windows_notepad.json)).

| Metric | **Rusty Notepad v1.0.0** | **Windows 11 Notepad (`11.2609.11.0`)** | Difference |
|---|---:|---:|---:|
| **Language & UI Stack** | Pure Rust (`Win32` + `Direct2D` + `DirectWrite`) | C++ / WinUI 3 / Windows App SDK (MSIX) | Zero runtime framework overhead |
| **Disk Footprint** | **3.99 MiB** (`1` standalone `.exe`) | **17.61 MiB** (`258` MSIX files + WinAppSDK) | **4.4× smaller** |
| **Processes Spawned (Idle)** | **1** process | **2** processes | **Half the processes** |
| **Blank Startup (Median, 8 runs)** | **31.34 ms** (`p95: 39.74 ms`) | **193.58 ms** (`p95: 212.71 ms`) | **6.2× faster** |
| **Idle Working Set RAM** | **37.32 MiB** | **119.07 MiB** | **3.2× less RAM** |
| **Idle Private Bytes RAM** | **15.34 MiB** | **44.93 MiB** | **2.9× less RAM** |
| **Open 10 MiB Mixed UTF-8 File (5 runs)** | **93.02 ms** | **3,624.32 ms** (`3.62 s`) | **39.0× faster** |
| **10 MiB RAM (Working Set / Private)** | **49.50 / 27.27 MiB** | **172.59 / 96.95 MiB** | **3.5× less RAM** |
| **Open 50 MiB Mixed UTF-8 File (3 runs)** | **735.55 ms** (`0.74 s`) | **17,939.82 ms** (`17.94 s`) | **24.4× faster** |
| **50 MiB RAM (Working Set / Private)** | **120.38 / 99.36 MiB** | **371.91 / 299.66 MiB** | **3.1× less RAM** |
| **Telemetry / Cloud Account / Forced AI** | **None** (100% offline, zero network egress) | Optional Copilot / Microsoft account integration | Strict local privacy |

> See the full feature-by-feature breakdown and honest trade-offs in **[`docs/comparison.md`](docs/comparison.md)**.

---

## Screenshots

<table>
  <tr>
    <td width="50%">
      <strong>Light Mode & Fluent Scrollbar</strong><br/>
      <img src="docs/screenshots/light-editor.png" alt="Light Mode" />
    </td>
    <td width="50%">
      <strong>Floating Find & Replace (Ctrl+F / Ctrl+H)</strong><br/>
      <img src="docs/screenshots/find-replace.png" alt="Floating Find and Replace" />
    </td>
  </tr>
  <tr>
    <td width="50%">
      <strong>Fluent Dark Mode Popup Menus</strong><br/>
      <img src="docs/screenshots/file-menu.png" alt="Fluent File Menu" />
    </td>
    <td width="50%">
      <strong>In-Window Settings & Live Font Preview</strong><br/>
      <img src="docs/screenshots/settings.png" alt="Settings Page" />
    </td>
  </tr>
  <tr>
    <td colspan="2" align="center">
      <strong>Full Arabic RTL Support & BiDi Mirroring (<code>--lang=ar-SA</code>)</strong><br/>
      <img src="docs/screenshots/arabic-rtl.png" alt="Arabic RTL UI" width="75%" />
    </td>
  </tr>
</table>

---

## Key Features

- **1-by-1 Windows 11 Fluent Design:** Integrated rounded tabs in the titlebar (`DWMWA_USE_IMMERSIVE_DARK_MODE`, `DWMWCP_ROUND`), seamless active tab + menu bar, unsaved `•` dot morphing to `×` on hover, drag-to-reorder tabs, middle-click close, custom Fluent popup menus, thin scrollbars, and clean clickable status bar (`Ln/Col`, character count, zoom, line endings, encoding).
- **Persistent AVL Rope Text Engine (`notepad-core`):** Sub-millisecond edits and `O(log N)` line indexing even on 100 MiB documents, streaming chunk readers, and memory-bounded undo/redo.
- **Byte-Exact Encodings & Crash-Safe Atomic Saves:** Full support for `UTF-8`, `UTF-8 BOM`, `UTF-16 LE`, `UTF-16 BE`, and Windows code pages (`Windows-1256`, `Windows-1252`, etc.), `CRLF`/`LF`/`CR`/mixed line endings, external modification conflict detection, lossy-encoding guard, and atomic temp-file swap saves.
- **Session Recovery & Privacy:** Automatically restores unsaved tabs and cursor positions on relaunch (configurable in Settings), with explicit session wipe and zero network telemetry.
- **Fast Streaming Search & Regex (`notepad-features`):** Linear-time Thompson NFA regex engine (ReDoS-safe with timeout & cancellation), live match counter, visible match highlighting, Replace & Replace All with single atomic undo.
- **Zero-Cost Optional Programmer & Markdown Tools:** 17 lazy-loaded JSON syntax highlighting packs (`Rust`, `Python`, `JS/TS`, `C/C++`, `C#`, `JSON`, `HTML`, `CSS`, `SQL`, `PowerShell`, `YAML`, etc.), optional line-number gutter, Markdown preview & bold/italic/strikethrough shortcuts, and automatic large-file guard (`20 MiB`). Plain text pays zero cost.
- **Full Bilingual & International Support:** Complete `en-US` (LTR) and `ar-SA` (RTL with 6-category CLDR Arabic plurals) catalogs plus 86-locale fallback manifest, full IMM32 IME composition, and all 17 Windows Notepad Unicode control characters.
- **Native Windows Setup & Portable Mode:** Standalone Win32 installer (`RustyNotepadSetup-v1.0.0-win64.exe`, interactive or `/S /D=...` silent mode) registers in Windows "Open with" without hijacking your default `.txt` app; portable ZIP stores all settings cleanly in `.\data\` when `portable.flag` is present.

---

## Download & Install (v1.0.0)

Grab the latest release from **[GitHub Releases](../../releases/latest)**:

1. **Windows Installer (Recommended):** Run `RustyNotepadSetup-v1.0.0-win64.exe`
   - Silent install: `RustyNotepadSetup-v1.0.0-win64.exe /S /D=C:\Path\To\RustyNotepad`
   - Uninstall cleanly anytime from Windows Settings → Apps or `uninstall.exe` (preserves all your personal files and settings).
2. **Portable ZIP:** Extract `RustyNotepad-v1.0.0-win64-portable.zip` anywhere and launch `RustyNotepad.exe`.
3. **Standalone Executable:** Run `RustyNotepad.exe` directly with zero installation.

> **Note:** Pre-built `v1.0.0` binaries are currently unsigned (self-built open-source release); Windows SmartScreen may show an unknown publisher prompt on first run. You can verify every download against `SHA256SUMS.txt` or build directly from source below.

---

## Essential Shortcuts

| Action | Shortcut | Action | Shortcut |
|---|---|---|---|
| New tab / New window | `Ctrl+N` / `Ctrl+Shift+N` | Find / Replace | `Ctrl+F` / `Ctrl+H` |
| Open / Save / Save as / Save all | `Ctrl+O` / `Ctrl+S` / `Ctrl+Shift+S` / `Ctrl+Alt+S` | Find next / previous | `F3` / `Shift+F3` |
| Close tab / Reopen closed tab | `Ctrl+W` / `Ctrl+Shift+T` | Go to line | `Ctrl+G` |
| Switch tabs | `Ctrl+Tab` / `Ctrl+Shift+Tab` / `Ctrl+1..9` | Time / Date | `F5` |
| Undo / Redo | `Ctrl+Z` / `Ctrl+Y` (`Ctrl+Shift+Z`) | Word wrap | `Alt+Z` |
| Delete word left / right | `Ctrl+Backspace` / `Ctrl+Delete` | Zoom in / out / reset | `Ctrl++` / `Ctrl+-` / `Ctrl+0` |
| Print | `Ctrl+P` | Focus mode | `F11` |

---

## Architecture

Strict acyclic 5-crate Rust workspace:

```text
contracts/          # Shared types, commands, offsets, settings (#![forbid(unsafe_code)])
src/core/           # Persistent AVL Rope, encodings, atomic save, session store
src/features/       # Streaming search, Thompson NFA regex, 86-locale i18n, 17 syntax packs, Markdown
src/ui/             # Pure-Rust Win32 + DWM + Direct2D + DirectWrite Fluent UI shell
integration/app/    # Composition root, CLI args, BOM-safe settings persistence, pure-Rust icon build.rs
release/installer/  # Native Windows Setup & Uninstaller in pure Rust
```

---

## Building from Source

Requires Rust (`stable-x86_64-pc-windows-gnu` or `msvc`, edition `2024`) on Windows 10/11:

```powershell
# Run full test suite & clippy
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

# Build optimized Release binary (target\release\RustyNotepad.exe)
cargo build --release -p notepad-app --bin RustyNotepad

# Build complete v1.0.0 release bundle (App + Setup + Portable ZIP + Source ZIP + SHA256SUMS)
powershell -ExecutionPolicy Bypass -File .\release\build_release.ps1 -Version 1.0.0
```

---

## License

Dual-licensed under **[MIT OR Apache-2.0](LICENSE)**. All external Rust crate dependencies are verified permissive open-source licenses (`MIT`, `Apache-2.0`, `BSD`, `Unicode-3.0`, `Zlib`).
