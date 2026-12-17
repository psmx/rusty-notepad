# Changelog — Rusty Notepad

## v1.2.0

- Per-user WiX MSI with Windows Installer upgrades and optional signing.
- Background loading for large command-line files, Snap Layouts hit testing, and Arabic and English accessibility notifications.
- Windows x64 and ARM64 build and test workflow.

## v1.1.0 (2026-12-16) — Bug-Fix, Polish, Performance & UX Overhaul

### Editor, Rendering & Stability Fixes
- **Fixed wrapped-line text overlap & viewport jumps:** Fixed `scroll_y` loop initialization, added recursion guard, smoothed incremental bottom scrolling when arrowing down, and raised slice re-anchoring threshold (`768` -> `4096`) so wrapped paragraphs never clip their top lines.
- **Fixed horizontal highlight detachment & blank-line selections:** Computed highlights and match boxes in row-local coordinates applied after final `scroll_x` settles; added glyph-accurate `HitTestTextRange` selection plus `8px` newline pills so blank lines highlight clearly during multi-line selection.
- **Fixed `Ctrl+A` / `Edit -> Select all` scroll jump:** Selecting all text now keeps the viewport cleanly anchored instead of jumping to the bottom of the document.
- **Fixed Find highlights disappearing on off-screen jumps:** Removed viewport bounds from `FindCacheKey` and switched per-line lookup to `O(log M)` binary search, so active and passive amber match highlights appear immediately across any `Find Next`, `Find Prev`, or wrap-around jump.
- **Fixed vertical caret column & double-click word selection:** Added preferred horizontal X tracking (`pos_content_x` + `hit_line_at_x`) so `Up`/`Down` preserves visual column across blank lines and proportional fonts; added accurate `word_range_at` so double-clicking selects only the target word.
- **Fixed 1 MiB single-line scrolling & navigation:** Supports smooth wrapped byte-level scrolling and `Ctrl+End` navigation on massive single-line documents.
- **Fixed drag-selection performance & edge auto-scroll:** Eliminated redundant per-mousemove search refreshes and added a smooth 40 ms edge auto-scroll timer when dragging past the editor bounds.
- **Fixed editing safety & code-mode polish:** Honored pending EOL (`CRLF`/`LF`/`CR`) on `Enter` before save, wired code-mode `auto_indent` and `insert_spaces`, and blocked `WM_CHAR`/`WM_IME_COMPOSITION` edits while Print Preview or Markdown Preview is open.

### Search, Menus, Overlays & Arabic RTL Fixes
- **Upgraded Find to single-pass `O(N)` bounded search (`SearchService::find_bounded`):** Eliminated `O(N²)` lag on files with many matches, added `+` truncation indicator, clear (`×`) button, inline `"Invalid regex"` indicator, and strict keyboard isolation so keys pressed in Find/Replace never leak into the document.
- **Upgraded overlay `TextBox` inputs (Find, Replace, Go to line):** Added 48-step undo/redo, exact click caret positioning, mouse drag selection, double-click word selection, right-click context menu (`Cut`/`Copy`/`Paste`/`Delete`/`Select all`), and fixed the 10,000px RTL text positioning glitch.
- **Fixed Fluent popup menus:** Replaced character-count width guessing with real DirectWrite text measurement, aligned RTL menu bar popups cleanly under their buttons, fixed RTL submenu placement with monitor-edge flipping, opened status bar popups **upward** above the status bar, enabled Left/Right menu switching & submenu navigation, removed sharp 90° border artifacts over rounded DWM corners, and dismissed popups cleanly on window move/resize/deactivation.
- **Accurate Edit menu state:** Wired real `can_undo` / `can_redo` from `DocumentEngine` + clipboard text check so `Undo`, `Redo`, `Cut`, `Copy`, `Delete`, and `Paste` reflect true availability.
- **Full Arabic RTL & live Language switcher:** Localized Settings, Find/Replace, and all Fluent modals into Arabic & English; prevented BiDi flipping of `.*`/`Aa`/`ab` and shortcuts; added instant **Language** selector (`System` / `English (US)` / `العربية`) directly in Settings.

### Window, Settings, Installer & Updates
- **Settings page polish:** Added interactive drag-scrollable Fluent scrollbar, keyboard navigation (`Up`/`Down`/`PageUp`/`PageDown`/`Home`/`End`), responsive non-overlapping Font controls, **Clear session** button, **Check for updates** button, and calm inactive titlebar tab styling while Settings is open.
- **Titlebar & window bounds:** Enforced `440×280` DPI-scaled minimum window size via `WM_GETMINMAXINFO`, added `<` `>` tab overflow scroll chevrons + mouse-wheel tab scrolling, responsive status bar segment hiding on narrow widths, mouse-up button activation with pressed visual feedback, fixed rapid-click `WM_LBUTTONDBLCLK` drops on buttons, and persisted real window position & maximized state via `GetWindowPlacement`.
- **Windows Default Apps & non-blocking Fluent update notifications:** Installer registers **Rusty Notepad** cleanly in Windows Default Apps & "Open with" without hijacking `.txt`; in-app GitHub release check verifies HTTP 200 and surfaces updates via a native Fluent modal (`RUSTY_DISABLE_UPDATES=1` opts out completely).
- **Verified v1.1.0 Head-to-Head Benchmark vs. Windows 11 Notepad (`11.2609.11.0`):**
  - `4.15 MiB` single binary vs `17.61 MiB` (`258` MSIX files) — **4.2× smaller**.
  - `30.58 ms` vs `228.58 ms` blank startup (**7.5× faster**), `35.50 MiB` vs `117.58 MiB` idle RAM (**3.3× less**).
  - `93.82 ms` vs `5,033.27 ms` on `10 MiB` (**53.6× faster**); `1,371.60 ms` vs `22,177.88 ms` on `50 MiB` (**16.2× faster**).

---

## v1.0.1 (2026-12-16) — Rusty Notepad Clean Branding Release
- Removed all remaining internal legacy branding identifiers from license files, temp/session paths, comments, environment variables, and release documentation.

## v1.0.0 (2026-12-16) — First Public Release (`Rusty Notepad`)
- First public release of **Rusty Notepad** (`RustyNotepad.exe`, `RustyNotepadSetup-v1.0.0-win64.exe`, `RustyNotepad-v1.0.0-win64-portable.zip`, `RustyNotepad-v1.0.0-source.zip`) with 1-by-1 Windows 11 Fluent UI in 100% pure Rust (`Win32` + `DWM` + `Direct2D` + `DirectWrite`), Persistent AVL Rope text engine, Thompson NFA regex search, 17 syntax packs, Markdown preview, bilingual `en-US`/`ar-SA` support, and native Windows Setup + Portable ZIP.
