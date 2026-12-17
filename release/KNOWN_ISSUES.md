# Rusty Notepad v1.2.0

- Unsigned builds may prompt Windows SmartScreen. Check SHA256SUMS.txt against the downloaded file.
- The MSI is for x64. Uninstall the legacy EXE version first. Windows 10 and ARM64 need interactive testing.
- Screen readers can query ValuePattern up to 16 MiB and receive caret and selection notifications. Full UIA TextPattern range navigation remains unavailable.
- Windows 11 controls Snap Layouts availability. Enable Snap windows in system settings.
- Files of 100 MiB or more passed on the command line load in the background. The tab appears after decoding completes. Opening through the file picker remains synchronous.
- English and Arabic have complete translations. Other locales may fall back to English.
- Physical printing, live spelling, Narrator and interactive Markdown editing need additional manual testing.
