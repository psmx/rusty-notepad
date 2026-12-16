# Native editor verification

Run from the workspace root. The tests use hidden Win32 windows and synthetic documents. They do not use global keyboard injection or change the clipboard.

~~~powershell
cargo test -p notepad-ui --offline
cargo clippy -p notepad-ui --all-targets --offline -- -D warnings
cargo fmt --check
cargo test -p notepad-app --offline
cargo test -p notepad-ui --release --lib typing_200 --offline -- --ignored
~~~

The last command writes %TEMP%\neon-notepad-test-profile\typing-ui.csv. The automatic suite skips this manual timing probe. A timing sample starts at local WM_CHAR dispatch and ends when Direct2D EndDraw returns. It excludes hardware input, IME preedit, the OS queue, compositor latency and screen capture. The test uses a hidden 1017 × 599 editor at 96 DPI with Consolas 12 pt, wrap off and a 10 MiB document from the mixed fixture. Each of 200 alternating English and Arabic characters must increase the expected UTF-8 byte count and create one layout. The benchmark uses the same controller as the window. It has no live Windows Notepad baseline.

| Raw CSV | Configuration |
| --- | --- |
| typing-before-debug.csv | Re-read each visible slice after editing |
| typing-after-debug.csv | Reuse unchanged line slices |
| typing-full-debug.csv | Separate dispatch timing from full repaint |
| typing-clipped-debug.csv | Retain unchanged pixels and clip the changed line |
| typing-scroll-debug.csv | Leave horizontal space ahead of the caret |
| typing-release.csv | First release run after the scrolling change |
| typing-final-release.csv | Release run after preview and selection fixes |

## Coverage and remaining checks

- A2-01 and A2-02. Native window creation, EN and AR layout, empty and long documents, synthetic WM_CHAR dispatch, surrogate and ZWJ input, direction independence, one-line invalidation, stale results, lost-save prevention and hidden preview transitions. Design references are in design/study.html. Reference-app inspection remains blocked as recorded in design/observations.csv.
- A2-03. Tab identity, duplicate paths, sorting, close, reopen, file drop, optional window launcher, in-memory recent files and single-window recovery. A secondary --new-window instance falls back to close prompts. The controller checks the stored manifest before replacing a previously loaded session. There is no cross-process transaction or arbitrary transfer of dirty tabs between running instances.
- A2-04. Find and replace, case, words and regex controls, goto, F3 after goto, plain paste, Ctrl+Shift direction deferral, real core undo and redo, exact .LOG detection. Empty paste is simulated to protect the real clipboard.
- A2-05. The host persists AppSettings. Font, theme, status visibility, wrapping, focus and zoom are configurable. Counts use UTF-16 including line endings pending verification against the installed reference. Native child controls follow Windows styling. A separate high-contrast palette is used for editor text.
- A2-06. Tests exercise page ranges, header/footer symbols and mixed Arabic pagination. Open File > Print preview and use Page Up, Page Down or the wheel. Escape returns to the editor. Preview uses a logical page and printer output can vary with driver metrics. The spooler is disabled on the test machine. Printer output, hardware margins and PDF page breaks require a printer-enabled test session.
- A2-07. The UIA provider exposes a read-only value backed by an immutable snapshot up to 16 MiB. Full TextPattern, Narrator reading and editing, real IME composition, touch hardware and transitions across monitors at 100–300% still require work or interactive checks.
- A2-08. Optional syntax and spelling workers discard superseded document generations. Tests cover stale decoration cancellation, absent spelling services, formatting rollback and plain text isolation. Explicit Markdown preview is read-only. No text is sent to an external service.

## Manual safety checks

Open a synthetic document with an isolated --profile-dir. Switch between RTL and LTR while selecting across wrapped lines. Verify search focus, Tab, Shift+Tab, F6 and Escape. Use Ctrl+Shift+S and cancel the picker. Confirm paragraph direction and dirty state survive. Change the file externally and verify that save failure leaves the tab open. On shutdown verify that a restored draft is present after relaunch, or that cancellation preserves the unsaved document when recovery is off. Keep separate records for live IME, Narrator, multi-monitor and printer results.
