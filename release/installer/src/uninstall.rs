#![cfg_attr(not(test), windows_subsystem = "windows")]
//! Native Windows Uninstaller for Rusty Notepad (`uninstall.exe`).
//! Removes binaries, shortcuts, and HKCU registrations while strictly preserving user documents
//! and `%LOCALAPPDATA%\RustyNotepad\` settings/sessions.

use rusty_notepad_installer::{
    APP_DISPLAY_NAME, default_install_dir, desktop_shortcut_path, is_arabic_ui, safe_join,
    start_menu_shortcut_path, to_wide, unregister_all_hkcu,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use windows::Win32::UI::WindowsAndMessaging::{
    IDYES, MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_YESNO, MessageBoxW,
};
use windows::core::PCWSTR;

const MANAGED_FILES: &[&str] = &[
    "RustyNotepad.exe",
    "LICENSE.txt",
    "README.md",
    "README.txt",
    "SHORTCUTS.md",
    "CHANGELOG.md",
    "KNOWN_ISSUES.md",
    "install_manifest.txt",
];

#[derive(Debug, Default)]
struct UninstallArgs {
    silent: bool,
    no_reg: bool,
    target_dir: Option<PathBuf>,
}

impl UninstallArgs {
    fn parse() -> Self {
        let mut out = Self::default();
        for arg in std::env::args().skip(1) {
            if arg.eq_ignore_ascii_case("/S") || arg.eq_ignore_ascii_case("--silent") {
                out.silent = true;
            } else if arg.eq_ignore_ascii_case("/NO_REG=1") {
                out.no_reg = true;
            } else if let Some(rest) = arg.strip_prefix("/D=").or_else(|| arg.strip_prefix("/d=")) {
                out.target_dir = Some(PathBuf::from(rest.trim_matches('"')));
            }
        }
        out
    }
}

fn uninstall_directory(install_dir: &Path, no_reg: bool) -> Result<(), String> {
    // Remove explicitly listed installed files from manifest (if present) + known app files.
    let manifest = install_dir.join("install_manifest.txt");
    if let Ok(content) = fs::read_to_string(&manifest) {
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("uninstall.exe") {
                continue;
            }
            if let Ok(path) = safe_join(install_dir, trimmed) {
                let _ = fs::remove_file(path);
            }
        }
    }
    for name in MANAGED_FILES {
        let _ = fs::remove_file(install_dir.join(name));
    }
    let locales_dir = install_dir.join("locales");
    if locales_dir.is_dir() {
        let _ = fs::remove_dir_all(&locales_dir);
    }

    if !no_reg {
        unregister_all_hkcu();
        if let Some(lnk) = start_menu_shortcut_path() {
            let _ = fs::remove_file(lnk);
        }
        if let Some(lnk) = desktop_shortcut_path() {
            let _ = fs::remove_file(lnk);
        }
    }
    Ok(())
}

fn schedule_self_cleanup(install_dir: &Path) {
    if let Ok(exe) = std::env::current_exe()
        && exe.starts_with(install_dir)
    {
        let script = format!(
            "ping 127.0.0.1 -n 2 > nul & del /f /q \"{}\" & rmdir \"{}\"",
            exe.display(),
            install_dir.display()
        );
        let _ = Command::new("cmd.exe").args(["/C", &script]).spawn();
    }
}

fn main() {
    let args = UninstallArgs::parse();
    let ar = is_arabic_ui();
    let install_dir = args.target_dir.unwrap_or_else(|| {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(PathBuf::from))
            .unwrap_or_else(default_install_dir)
    });

    if !args.silent {
        let title = to_wide(if ar {
            "إزالة تثبيت Rusty Notepad"
        } else {
            "Uninstall Rusty Notepad"
        });
        let msg = to_wide(if ar {
            "هل تريد إزالة Rusty Notepad من هذا الجهاز؟\nسيتم الاحتفاظ بملفاتك وإعداداتك الشخصية بأمان."
        } else {
            "Uninstall Rusty Notepad from this computer?\nYour personal documents and settings will be preserved."
        });
        let choice = unsafe {
            MessageBoxW(
                None,
                PCWSTR(msg.as_ptr()),
                PCWSTR(title.as_ptr()),
                MB_YESNO | MB_ICONQUESTION,
            )
        };
        if choice != IDYES {
            return;
        }
    }

    if let Err(err) = uninstall_directory(&install_dir, args.no_reg) {
        if !args.silent {
            let title = to_wide(APP_DISPLAY_NAME);
            let msg = to_wide(&err);
            unsafe {
                MessageBoxW(None, PCWSTR(msg.as_ptr()), PCWSTR(title.as_ptr()), MB_OK);
            }
        }
        std::process::exit(1);
    }

    schedule_self_cleanup(&install_dir);

    if !args.silent {
        let title = to_wide(APP_DISPLAY_NAME);
        let msg = to_wide(if ar {
            "تمت إزالة Rusty Notepad بنجاح مع الاحتفاظ بملفاتك وإعداداتك."
        } else {
            "Rusty Notepad has been uninstalled. Your personal files and settings were kept."
        });
        unsafe {
            MessageBoxW(
                None,
                PCWSTR(msg.as_ptr()),
                PCWSTR(title.as_ptr()),
                MB_OK | MB_ICONINFORMATION,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uninstall_removes_app_files_and_preserves_user_data() {
        let dir = std::env::temp_dir().join(format!("rusty-uninstall-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("locales")).unwrap();
        fs::write(dir.join("RustyNotepad.exe"), b"bin").unwrap();
        fs::write(dir.join("locales").join("ar-SA.json"), b"{}").unwrap();
        fs::write(
            dir.join("install_manifest.txt"),
            "RustyNotepad.exe\r\nlocales/ar-SA.json\r\n",
        )
        .unwrap();
        fs::write(dir.join("user_document.txt"), "ملف المستخدم").unwrap();

        uninstall_directory(&dir, true).expect("uninstall ok");

        assert!(!dir.join("RustyNotepad.exe").exists());
        assert!(!dir.join("locales").exists());
        assert!(!dir.join("install_manifest.txt").exists());
        assert_eq!(
            fs::read_to_string(dir.join("user_document.txt")).unwrap(),
            "ملف المستخدم"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
