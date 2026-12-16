# Known Issues, Limitations & Signing Status — Rusty Notepad v1.1.0

## 1. Digital Signing Status
- **Status:** **Unsigned** open-source release (no Authenticode code-signing certificate is currently attached to pre-built binaries).
- **Verification:** Every release ships with `SHA256SUMS.txt` and the complete source archive (`RustyNotepad-v1.1.0-source.zip`). On first launch, Windows SmartScreen may display an unknown publisher prompt; verify the SHA-256 hash or build directly from source.

## 2. Tested Platforms & Architectures
- **Supported & verified:** Windows 11 (`x86_64`, `10.0.26200` / 25H2).
- **Not yet formally tested:** Windows 10 and Windows ARM64 (the Win32 / Direct2D / DirectWrite / DWM stack is standard Win64 API, with graceful fallbacks for pre-Windows 11 DWM attributes).

## 3. Known Limitations & Roadmap
- **UI Automation (Screen Readers):** Basic `IValueProvider` read access is implemented (up to 16 MiB); full `ITextProvider` / `TextPattern` range tracking for Narrator caret/selection announcements is planned for a future release.
- **Snap Layouts Hover Popup:** Standard Aero Snap, window dragging (`HTCAPTION`), and `Win+Arrow` tiling work natively; Windows 11 hover Snap Layouts popup on the custom Maximize button is not yet implemented.
- **Additional UI Languages:** English (`en-US`) and Arabic (`ar-SA`, full RTL + 6-category CLDR plurals) are 100% complete (`191/191` keys). The remaining 83 locales in `locales/partial.json` ship with partial translations and fall back cleanly to English.
- **Large File Async Load from CLI:** Opening 100 MiB+ files from the command line currently loads synchronously before first paint (10 MiB opens in ~90 ms; 50 MiB in ~0.7 s); wiring `CoreEngine::open_document_async` for instant first-chunk display on 100 MiB+ files is planned.
- **Markdown Rich Editing:** Source mode, live Direct2D Preview, and Bold/Italic/Strikethrough formatting shortcuts are included; interactive table/image insertion helpers are planned.
- **Printing & Live Windows Proofing in Headless CI:** Printing layout, headers/footers, and Print Preview are unit-tested and interactive; physical `Spooler` / `ISpellCheckerFactory` COM behavior requires an interactive Windows desktop session.
