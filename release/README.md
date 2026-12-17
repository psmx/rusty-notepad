# Rusty Notepad for Windows

The x64 MSI installs for the current user. It creates Start menu and desktop shortcuts and registers the editor in Default Apps. Choose your preferred file associations in Windows Settings.

Remove the previous EXE installation before switching to MSI. Back up open notes first. Future MSI upgrades use Windows Installer. The portable ZIP keeps settings in its own data folder.

```powershell
msiexec /i RustyNotepad-v1.2.0-x64.msi
msiexec /x RustyNotepad-v1.2.0-x64.msi
```

Add `/qn /norestart` for silent operation. The old EXE switches do not apply.

## Build and verify

Use a clean Git checkout on x64 Windows, Rust stable, Python 3 and PowerShell. Run `./release/build_release.ps1`. The script verifies a pinned WiX 3.14.1 download or accepts a local `-WixBin` directory. The source ZIP is generated from HEAD.

For signed builds, set `RUSTY_SIGNING_THUMBPRINT` to a trusted code signing certificate with its private key in the current user's Personal store. The script signs the application and MSI and verifies timestamping before hashing. Without a certificate the build is unsigned.

For native ARM64 use the Windows ARM64 CI artifact or build with the ARM64 MSVC toolchain. The MSI is x64 only.
