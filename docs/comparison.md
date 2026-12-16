# Rusty Notepad v1.1.0 vs. Original Windows 11 Notepad

An honest, reproducible, head-to-head comparison between **Rusty Notepad v1.1.0** (100% pure Rust, `Win32` + `DWM` + `Direct2D` + `DirectWrite`) and **Microsoft Windows 11 Notepad (`Microsoft.WindowsNotepad 11.2609.11.0`)**.

---

## 1. Test Environment & Methodology

- **OS:** Microsoft Windows 11 Pro (`10.0.26200`) x64
- **CPU:** Intel Core i5-8365U @ 1.60 GHz
- **RAM:** 15.82 GB
- **Measured binaries:**
  - **Rusty Notepad v1.1.0:** `target\release\RustyNotepad.exe` (`4,353,778` bytes / `4.15 MiB`)
  - **Windows 11 Notepad:** `Microsoft.WindowsNotepad 11.2609.11.0` (`18,462,934` bytes / `17.61 MiB` across `258` MSIX files; `Notepad.exe` = `3,212,128` bytes + WinUI 3 / Windows App SDK runtime DLLs)
- **Script:** [`benchmarks/compare_vs_windows_notepad.ps1`](../benchmarks/compare_vs_windows_notepad.ps1) (`RUSTY_DISABLE_UPDATES=1` set for offline measurement)
- **Raw data:** [`docs/benchmark_vs_windows_notepad.json`](benchmark_vs_windows_notepad.json)
- **Protocol:** Warmed up once each, then run in **strictly alternating order** (`Rusty -> Windows -> Windows -> Rusty ...`) to eliminate cache bias. Startup timing measures from process launch until the main window is visible (`IsWindowVisible`) and loaded with the target filename; RAM is summed across **all** processes spawned by the app after settling.

---

## 2. Live Performance & Footprint Benchmark

| Benchmark Scenario | **Rusty Notepad v1.1.0** | **Windows 11 Notepad (`11.2609.11.0`)** | Result |
|---|---:|---:|---|
| **Installed Package Footprint** | **4.15 MiB** (`1` `.exe`) | **17.61 MiB** (`258` files + WinAppSDK) | **4.2× smaller** |
| **Spawned Processes (Untitled)** | **1** | **2** | **50% fewer processes** |
| **Blank Window Startup (Median, 8 runs)** | **30.58 ms** | **228.58 ms** | **7.5× faster** |
| **Blank Window Startup (p95, 8 runs)** | **36.96 ms** | **389.98 ms** | **10.6× faster** |
| **Idle Working Set RAM** | **35.50 MiB** | **117.58 MiB** | **3.3× less RAM** |
| **Idle Private Bytes RAM** | **15.02 MiB** | **44.54 MiB** | **3.0× less RAM** |
| **Open 10 MiB UTF-8 Mixed File (Median, 5 runs)** | **93.82 ms** | **5,033.27 ms** (`5.03 s`) | **53.6× faster** |
| **10 MiB Working Set RAM** | **47.78 MiB** | **170.99 MiB** | **3.6× less RAM** |
| **10 MiB Private Bytes RAM** | **27.18 MiB** | **96.46 MiB** | **3.5× less RAM** |
| **Open 50 MiB UTF-8 Mixed File (Median, 3 runs)** | **1,371.60 ms** (`1.37 s`) | **22,177.88 ms** (`22.18 s`) | **16.2× faster** |
| **50 MiB Working Set RAM** | **118.37 MiB** | **371.70 MiB** | **3.1× less RAM** |
| **50 MiB Private Bytes RAM** | **99.05 MiB** | **299.52 MiB** | **3.0× less RAM** |

### Core Engine Stress Metrics (100 MiB Files)
From `notepad-core` production benchmarks (`tests/core/production.csv` & `memory.csv`):
- **First viewport slice (100 MiB file):** `1.77 ms`
- **Edit + viewport re-slice (p95, 100 MiB mixed file):** `15.2 µs`
- **Edit + viewport re-slice (p95, 100 MiB single-line file):** `115.2 µs`
- **Undo / Redo (p95):** `0.5 µs`
- **Private memory after closing 100 MiB tab:** drops from `117.7 MiB` back down to `2.01 MiB` (no leak).

---

## 3. Feature-by-Feature Comparison

| Feature Area | **Rusty Notepad v1.1.0** | **Windows 11 Notepad (`11.2609.11.0`)** |
|---|---|---|
| **Windows 11 Fluent Chrome & Tabs in Titlebar** | Full native DWM Dark/Light/High-Contrast + rounded active tabs, overflow `<` `>` scroll chevrons, drag-to-reorder, dirty `•` dot, middle-click close | Full WinUI 3 Mica + TabView |
| **Custom Dark/Light Menus & Settings Page** | DWM-rounded Direct2D popups (smart monitor/upward flipping) + drag-scrollable in-window Settings page with live font preview & live Language switcher | WinUI 3 menus & Settings page |
| **Floating Find & Replace (`Ctrl+F` / `Ctrl+H`)** | Yes + **Linear-time Regex (`.*`)** + Whole Word (`ab`) + Match Case (`Aa`) + Wrap + Single-pass `O(N)` live match counter, amber highlights & inline regex validation | Plain text Find/Replace (no native Regex) |
| **Large File & Long Line Handling (10–100 MiB)** | **Persistent AVL Rope** + bounded 16 KiB viewport slices + 1 MiB single-line wrapped scrolling + automatic 20 MiB guard | Slows down sharply past 10 MiB (`22.2 s` for 50 MiB) |
| **Atomic Crash-Safe Save & Conflict Detection** | Atomic temp-file swap + SHA-256/metadata external conflict check | Direct file write |
| **Encodings & Line Endings** | UTF-8, UTF-8 BOM, UTF-16 LE/BE, Windows-1256/1252, CRLF/LF/CR/Mixed byte-exact roundtrip + upward clickable status bar pickers | UTF-8, UTF-8 BOM, UTF-16 LE/BE, ANSI, CRLF/LF/CR |
| **Session Restore & Window Placement** | Local `FileSessionStore` with toggle, one-click wipe, and real window position/maximized persistence | Local session restore |
| **Syntax Highlighting & Code Mode** | **17 lazy JSON language packs** + line-number gutter + auto-indent + tab-as-spaces (zero cost in plain text) | None |
| **Markdown Support** | Source mode, Bold/Italic/Strikethrough shortcuts, built-in scrollable Direct2D Preview | Rich Markdown formatting in recent builds |
| **Arabic RTL & BiDi** | Full RTL UI mirroring, live in-app EN/AR switcher, 6-category CLDR Arabic plurals, BiDi caret, 17 Unicode control chars | Full RTL UI, BiDi caret, 17 Unicode control chars |
| **Portable Mode & Default Apps** | **Yes** (`portable.flag` -> `.\data\`) + optional Windows Default Apps registration via Setup | No (MSIX-only) |
| **Privacy & Network Egress** | **Zero telemetry, zero cloud accounts, zero AI calls** (optional anonymous GitHub release check; `RUSTY_DISABLE_UPDATES=1` for 100% offline) | Microsoft account / Copilot features |
| **Code Signing & Store Updates** | Currently **Unsigned** open-source build (verify via `SHA256SUMS.txt`) + in-app Fluent release notification | Microsoft-signed MSIX via Microsoft Store |
| **Windows Screen Reader (UIA)** | Basic `IValueProvider` read access (up to 16 MiB); full `ITextProvider` planned | Full `ITextProvider` / Narrator caret & selection |
| **Live Spellcheck & Autocorrect** | Integrated with Windows `ISpellCheckerFactory` (optional, off for code files) | Built-in spellcheck & autocorrect |
| **Windows 11 Snap Layouts on Max Button** | Native window dragging / Aero Snap (`HTCAPTION`); hover Snap Layouts popup planned | Native Snap Layouts hover popup |

---

## 4. Honest Summary

- **Choose Rusty Notepad v1.1.0** if you want the exact Windows 11 Notepad look and shortcuts with **7.5× faster launch**, **3.3× lower RAM**, **16–53× faster large-file opening**, **linear-time Regex search**, **17 syntax packs**, **live EN/AR RTL switching**, **portable mode**, **atomic crash-safe saves**, and **zero telemetry/AI bloat** in a `4.15 MiB` pure-Rust binary.
- **Keep Windows 11 Notepad** if you specifically require Microsoft Store automatic silent updates, Authenticode-signed enterprise binaries, Copilot AI cloud rewriting, or full Narrator `ITextProvider` range tracking (planned for a future release).
