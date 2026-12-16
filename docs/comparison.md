# Rusty Notepad v1.0.0 vs. Original Windows 11 Notepad

An honest, reproducible, head-to-head comparison between **Rusty Notepad v1.0.0** (100% pure Rust, `Win32` + `Direct2D` + `DirectWrite`) and **Microsoft Windows 11 Notepad (`Microsoft.WindowsNotepad 11.2609.11.0`)**.

---

## 1. Test Environment & Methodology

- **OS:** Microsoft Windows 11 Pro (`10.0.26200`) x64
- **CPU:** Intel Core i5-8365U @ 1.60 GHz
- **RAM:** 15.82 GB
- **Measured binaries:**
  - **Rusty Notepad v1.0.0:** `target\release\RustyNotepad.exe` (`4,187,700` bytes / `3.99 MiB`)
  - **Windows 11 Notepad:** `Microsoft.WindowsNotepad 11.2609.11.0` (`18,462,934` bytes / `17.61 MiB` across `258` MSIX files; `Notepad.exe` = `3,212,128` bytes + WinUI 3 / Windows App SDK runtime DLLs)
- **Script:** [`benchmarks/compare_vs_windows_notepad.ps1`](../benchmarks/compare_vs_windows_notepad.ps1)
- **Raw data:** [`docs/benchmark_vs_windows_notepad.json`](benchmark_vs_windows_notepad.json)
- **Protocol:** Warmed up once each, then run in **strictly alternating order** (`Rusty -> Windows -> Windows -> Rusty ...`) to eliminate cache bias. Startup timing measures from process launch until the main window is visible (`IsWindowVisible`) and loaded with the target filename; RAM is summed across **all** processes spawned by the app after settling.

---

## 2. Live Performance & Footprint Benchmark

| Benchmark Scenario | **Rusty Notepad v1.0.0** | **Windows 11 Notepad (`11.2609.11.0`)** | Result |
|---|---:|---:|---|
| **Installed Package Footprint** | **3.99 MiB** (`1` `.exe`) | **17.61 MiB** (`258` files + WinAppSDK) | **4.4× smaller** |
| **Spawned Processes (Untitled)** | **1** | **2** | **50% fewer processes** |
| **Blank Window Startup (Median, 8 runs)** | **31.34 ms** | **193.58 ms** | **6.2× faster** |
| **Blank Window Startup (p95, 8 runs)** | **39.74 ms** | **212.71 ms** | **5.4× faster** |
| **Idle Working Set RAM** | **37.32 MiB** | **119.07 MiB** | **3.2× less RAM** |
| **Idle Private Bytes RAM** | **15.34 MiB** | **44.93 MiB** | **2.9× less RAM** |
| **Open 10 MiB UTF-8 Mixed File (Median, 5 runs)** | **93.02 ms** | **3,624.32 ms** (`3.62 s`) | **39.0× faster** |
| **10 MiB Working Set RAM** | **49.50 MiB** | **172.59 MiB** | **3.5× less RAM** |
| **10 MiB Private Bytes RAM** | **27.27 MiB** | **96.95 MiB** | **3.6× less RAM** |
| **Open 50 MiB UTF-8 Mixed File (Median, 3 runs)** | **735.55 ms** (`0.74 s`) | **17,939.82 ms** (`17.94 s`) | **24.4× faster** |
| **50 MiB Working Set RAM** | **120.38 MiB** | **371.91 MiB** | **3.1× less RAM** |
| **50 MiB Private Bytes RAM** | **99.36 MiB** | **299.66 MiB** | **3.0× less RAM** |

### Core Engine Stress Metrics (100 MiB Files)
From `notepad-core` production benchmarks (`tests/core/production.csv` & `memory.csv`):
- **First viewport slice (100 MiB file):** `1.77 ms`
- **Edit + viewport re-slice (p95, 100 MiB mixed file):** `15.2 µs`
- **Edit + viewport re-slice (p95, 100 MiB single-line file):** `115.2 µs`
- **Undo / Redo (p95):** `0.5 µs`
- **Private memory after closing 100 MiB tab:** drops from `117.7 MiB` back down to `2.01 MiB` (no leak).

---

## 3. Feature-by-Feature Comparison

| Feature Area | **Rusty Notepad v1.0.0** | **Windows 11 Notepad (`11.2609.11.0`)** |
|---|---|---|
| **Windows 11 Fluent Chrome & Tabs in Titlebar** | Full native DWM Dark/Light/High-Contrast + rounded active tabs, drag-to-reorder, dirty `•` dot, middle-click close | Full WinUI 3 Mica + TabView |
| **Custom Dark/Light Menus & Settings Page** | Fluent Direct2D popups + in-window Settings page with live font preview | WinUI 3 menus & Settings page |
| **Floating Find & Replace (`Ctrl+F` / `Ctrl+H`)** | Yes + **Regex (`.*`)** + Whole Word (`ab`) + Match Case (`Aa`) + Wrap + Live match count & highlights | Plain text Find/Replace (no native Regex) |
| **Large File Handling (10–100 MiB)** | **Persistent AVL Rope** + bounded 16 KiB viewport slices + automatic 20 MiB guard | Slows down sharply past 10 MiB (`17.9 s` for 50 MiB) |
| **Atomic Crash-Safe Save & Conflict Detection** | Atomic temp-file swap + SHA-256/metadata external conflict check | Direct file write |
| **Encodings & Line Endings** | UTF-8, UTF-8 BOM, UTF-16 LE/BE, Windows-1256/1252, CRLF/LF/CR/Mixed byte-exact roundtrip + clickable status bar pickers | UTF-8, UTF-8 BOM, UTF-16 LE/BE, ANSI, CRLF/LF/CR |
| **Session Restore & Unsaved Draft Recovery** | Local `FileSessionStore` with toggle & one-click wipe | Local session restore |
| **Syntax Highlighting & Code Mode** | **17 lazy JSON language packs** + optional line-number gutter (zero cost in plain text) | None |
| **Markdown Support** | Source mode, Bold/Italic/Strikethrough shortcuts, built-in Direct2D Preview | Rich Markdown formatting in recent builds |
| **Arabic RTL & BiDi** | Full RTL UI mirroring, 6-category CLDR Arabic plurals, BiDi caret, 17 Unicode control chars | Full RTL UI, BiDi caret, 17 Unicode control chars |
| **Portable Mode** | **Yes** (`portable.flag` keeps everything in `.\data\`) | No (MSIX-only) |
| **Privacy & Network Egress** | **Zero telemetry, zero cloud accounts, zero AI network calls** | Microsoft account / Copilot features |
| **Code Signing & Store Updates** | Currently **Unsigned** open-source build (verify via `SHA256SUMS.txt`) | Microsoft-signed MSIX via Microsoft Store |
| **Windows Screen Reader (UIA)** | Basic `IValueProvider` read access (up to 16 MiB); full `ITextProvider` planned | Full `ITextProvider` / Narrator caret & selection |
| **Live Spellcheck & Autocorrect** | Integrated with Windows `ISpellCheckerFactory` (optional, off for code files) | Built-in spellcheck & autocorrect |
| **Windows 11 Snap Layouts on Max Button** | Native window dragging/Aero Snap (`HTCAPTION`); Snap Layouts hover popup on Maximize button planned | Native Snap Layouts hover popup |

---

## 4. Honest Summary

- **Choose Rusty Notepad v1.0.0** if you want the exact Windows 11 Notepad look and shortcuts, **6× faster launch**, **3× lower RAM**, **24–39× faster large-file opening**, **Regex search**, **optional syntax highlighting**, **portable mode**, **atomic crash-safe saves**, and **100% offline privacy** in a tiny pure-Rust binary.
- **Keep Windows 11 Notepad** if you specifically depend on Microsoft Store auto-updates, Authenticode-signed enterprise binaries, Copilot AI cloud rewriting, or full Narrator `ITextProvider` screen-reader range tracking (which is on Rusty Notepad's post-v1.0 roadmap).
