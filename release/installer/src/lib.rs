//! Shared Windows installer / uninstaller helpers: registry, shortcuts, safe extraction, i18n.

use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize, IPersistFile,
};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
    RegCreateKeyExW, RegDeleteKeyValueW, RegDeleteTreeW, RegSetValueExW,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::core::{Interface, PCWSTR, PWSTR};

pub const APP_DISPLAY_NAME: &str = "Rusty Notepad";
pub const APP_PUBLISHER: &str = "Rusty Notepad Project";
pub const APP_EXE_NAME: &str = "RustyNotepad.exe";
pub const UNINSTALL_EXE_NAME: &str = "uninstall.exe";
pub const UNINSTALL_REG_SUBKEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\RustyNotepad";
pub const OPEN_WITH_APP_SUBKEY: &str = r"Software\Classes\Applications\RustyNotepad.exe";

const EDIT_VERB: &str = r"Software\Classes\*\shell\RustyNotepad";
fn notify_shell() {
    use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
    unsafe {
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
}

const REGISTERED: &str = r"Software\RegisteredApplications";
const CAPS: &str = r"Software\RustyNotepad\Capabilities";
const PROG_KEY: &str = r"Software\Classes\RustyNotepad.Text";
pub const SUPPORTED_EXTENSIONS: &[&str] = &[
    ".txt",
    ".md",
    ".log",
    ".json",
    ".xml",
    ".yaml",
    ".yml",
    ".rs",
    ".c",
    ".cpp",
    ".h",
    ".cs",
    ".py",
    ".js",
    ".ts",
    ".html",
    ".css",
    ".java",
    ".sql",
    ".ps1",
    ".sh",
    ".ini",
    ".cfg",
    ".conf",
    ".csv",
    ".tsv",
    ".toml",
    ".bat",
    ".cmd",
    ".htm",
    ".jsx",
    ".tsx",
    ".env",
    ".tex",
    ".rst",
    ".srt",
    ".vtt",
    ".lua",
    ".go",
    ".php",
    ".hpp",
    ".properties",
    ".jsonl",
    ".markdown",
    ".text",
];

pub fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

pub fn is_arabic_ui() -> bool {
    // Primary language ID 0x01 == LANG_ARABIC
    let lang_id = unsafe { GetUserDefaultUILanguage() };
    (lang_id & 0x03FF) == 0x01
}

pub fn default_install_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Programs").join("RustyNotepad")
}

pub fn start_menu_shortcut_path() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    Some(
        PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Rusty Notepad.lnk"),
    )
}

pub fn desktop_shortcut_path() -> Option<PathBuf> {
    let profile = std::env::var_os("USERPROFILE")?;
    Some(
        PathBuf::from(profile)
            .join("Desktop")
            .join("Rusty Notepad.lnk"),
    )
}

/// Validates relative payload paths to prevent path traversal (`..` or rooted components).
pub fn safe_join(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let rel_path = Path::new(rel);
    let mut out = root.to_path_buf();
    for comp in rel_path.components() {
        match comp {
            Component::Normal(seg) => out.push(seg),
            Component::CurDir => {}
            _ => return Err(format!("Unsafe payload path rejected: {rel}")),
        }
    }
    Ok(out)
}

/// Atomically writes a payload file via sibling temp file + swap so upgrades never leave corrupt binaries.
pub fn write_file_atomic(target: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create_dir_all failed: {e}"))?;
    }
    let tmp = target.with_extension(format!("install_tmp_{}", std::process::id()));
    {
        let mut f = File::create(&tmp).map_err(|e| format!("create temp failed: {e}"))?;
        f.write_all(bytes)
            .map_err(|e| format!("write temp failed: {e}"))?;
        f.sync_all().map_err(|e| format!("sync temp failed: {e}"))?;
    }
    let bak = target.with_extension(format!("install_bak_{}", std::process::id()));
    let existed = target.exists();
    if existed {
        let _ = fs::remove_file(&bak);
        fs::rename(target, &bak).map_err(|e| format!("backup existing failed: {e}"))?;
    }
    match fs::rename(&tmp, target) {
        Ok(()) => {
            if existed {
                let _ = fs::remove_file(&bak);
            }
            Ok(())
        }
        Err(e) => {
            if existed {
                let _ = fs::rename(&bak, target);
            }
            let _ = fs::remove_file(&tmp);
            Err(format!("replace target failed: {e}"))
        }
    }
}

fn reg_set_sz(subkey: &str, name: Option<&str>, value: &str) -> Result<(), String> {
    let subkey_w = to_wide(subkey);
    let mut hkey = Default::default();
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey_w.as_ptr()),
            Some(0),
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
    };
    if status.is_err() {
        return Err(format!("RegCreateKeyExW({subkey}) failed: {status:?}"));
    }
    let name_w = name.map(to_wide);
    let name_ptr = name_w
        .as_ref()
        .map_or(PCWSTR::null(), |w| PCWSTR(w.as_ptr()));
    let val_w = to_wide(value);
    let bytes = unsafe { std::slice::from_raw_parts(val_w.as_ptr().cast::<u8>(), val_w.len() * 2) };
    let set_status = unsafe { RegSetValueExW(hkey, name_ptr, Some(0), REG_SZ, Some(bytes)) };
    let _ = unsafe { RegCloseKey(hkey) };
    if set_status.is_err() {
        return Err(format!("RegSetValueExW({subkey}) failed: {set_status:?}"));
    }
    Ok(())
}

fn reg_set_dword(subkey: &str, name: &str, value: u32) -> Result<(), String> {
    let subkey_w = to_wide(subkey);
    let mut hkey = Default::default();
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey_w.as_ptr()),
            Some(0),
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
    };
    if status.is_err() {
        return Err(format!("RegCreateKeyExW({subkey}) failed: {status:?}"));
    }
    let name_w = to_wide(name);
    let bytes = value.to_le_bytes();
    let set_status = unsafe {
        RegSetValueExW(
            hkey,
            PCWSTR(name_w.as_ptr()),
            Some(0),
            REG_DWORD,
            Some(&bytes),
        )
    };
    let _ = unsafe { RegCloseKey(hkey) };
    if set_status.is_err() {
        return Err(format!(
            "RegSetValueExW({subkey}/{name}) failed: {set_status:?}"
        ));
    }
    Ok(())
}

/// Registers Rusty Notepad in Windows "Open with" menu (HKCU) WITHOUT hijacking `.txt` default (`N-04`).
pub fn register_open_with(install_dir: &Path) -> Result<(), String> {
    let exe = install_dir.join(APP_EXE_NAME);
    let exe_str = exe.to_string_lossy();
    let cmd = format!("\"{exe_str}\" \"%1\"");

    reg_set_sz(
        OPEN_WITH_APP_SUBKEY,
        Some("FriendlyAppName"),
        APP_DISPLAY_NAME,
    )?;
    reg_set_sz(
        &format!(r"{OPEN_WITH_APP_SUBKEY}\shell\open\command"),
        None,
        &cmd,
    )?;
    reg_set_sz(PROG_KEY, None, "Rusty Notepad document")?;
    reg_set_sz(
        &format!(r"{PROG_KEY}\DefaultIcon"),
        None,
        &format!(r#""{exe_str}",0"#),
    )?;
    reg_set_sz(&format!(r"{PROG_KEY}\shell\open\command"), None, &cmd)?;
    reg_set_sz(
        &format!(r"{PROG_KEY}\Application"),
        Some("ApplicationName"),
        APP_DISPLAY_NAME,
    )?;
    reg_set_sz(CAPS, Some("ApplicationName"), APP_DISPLAY_NAME)?;
    reg_set_sz(
        CAPS,
        Some("ApplicationDescription"),
        "Edit text files, logs, configuration and source code.",
    )?;
    reg_set_sz(CAPS, Some("ApplicationIcon"), &format!(r#""{exe_str}",0"#))?;
    let supported_key = format!(r"{OPEN_WITH_APP_SUBKEY}\SupportedTypes");
    for ext in SUPPORTED_EXTENSIONS {
        reg_set_sz(
            &format!(r"{CAPS}\FileAssociations"),
            Some(ext),
            "RustyNotepad.Text",
        )?;
        reg_set_sz(&supported_key, Some(ext), "")?;
    }
    reg_set_sz(EDIT_VERB, None, "Open with Rusty Notepad")?;
    reg_set_sz(EDIT_VERB, Some("Icon"), &format!(r#""{exe_str}",0"#))?;
    reg_set_sz(&format!(r"{EDIT_VERB}\command"), None, &cmd)?;
    reg_set_sz(REGISTERED, Some(APP_DISPLAY_NAME), CAPS)?;
    notify_shell();
    Ok(())
}

/// Registers Add/Remove Programs uninstall entry under HKCU.
pub fn register_uninstall_entry(
    install_dir: &Path,
    version: &str,
    estimated_kb: u32,
) -> Result<(), String> {
    let exe = install_dir.join(APP_EXE_NAME);
    let uninst = install_dir.join(UNINSTALL_EXE_NAME);
    reg_set_sz(UNINSTALL_REG_SUBKEY, Some("DisplayName"), APP_DISPLAY_NAME)?;
    reg_set_sz(UNINSTALL_REG_SUBKEY, Some("DisplayVersion"), version)?;
    reg_set_sz(UNINSTALL_REG_SUBKEY, Some("Publisher"), APP_PUBLISHER)?;
    reg_set_sz(
        UNINSTALL_REG_SUBKEY,
        Some("InstallLocation"),
        &install_dir.to_string_lossy(),
    )?;
    reg_set_sz(
        UNINSTALL_REG_SUBKEY,
        Some("DisplayIcon"),
        &format!("{},0", exe.to_string_lossy()),
    )?;
    reg_set_sz(
        UNINSTALL_REG_SUBKEY,
        Some("UninstallString"),
        &format!("\"{}\"", uninst.to_string_lossy()),
    )?;
    reg_set_sz(
        UNINSTALL_REG_SUBKEY,
        Some("QuietUninstallString"),
        &format!("\"{}\" /S", uninst.to_string_lossy()),
    )?;
    reg_set_dword(UNINSTALL_REG_SUBKEY, "EstimatedSize", estimated_kb)?;
    reg_set_dword(UNINSTALL_REG_SUBKEY, "NoModify", 1)?;
    reg_set_dword(UNINSTALL_REG_SUBKEY, "NoRepair", 1)?;
    Ok(())
}

pub fn unregister_all_hkcu() {
    unsafe {
        let _ = RegDeleteKeyValueW(
            HKEY_CURRENT_USER,
            PCWSTR(to_wide(REGISTERED).as_ptr()),
            PCWSTR(to_wide(APP_DISPLAY_NAME).as_ptr()),
        );
    }
    for key in [
        UNINSTALL_REG_SUBKEY,
        OPEN_WITH_APP_SUBKEY,
        CAPS,
        PROG_KEY,
        EDIT_VERB,
    ] {
        let key_w = to_wide(key);
        let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(key_w.as_ptr())) };
    }
    notify_shell();
}

/// Creates a standard Windows `.lnk` shortcut using COM `IShellLinkW` + `IPersistFile`.
pub fn create_shortcut(lnk_path: &Path, target_exe: &Path, work_dir: &Path) -> Result<(), String> {
    if let Some(parent) = lnk_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create shortcut dir failed: {e}"))?;
    }
    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let need_uninit = hr.is_ok();
        let res = (|| -> Result<(), String> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("CoCreateInstance(ShellLink) failed: {e}"))?;
            let target_w = to_wide(&target_exe.to_string_lossy());
            let dir_w = to_wide(&work_dir.to_string_lossy());
            let desc_w = to_wide(APP_DISPLAY_NAME);
            link.SetPath(PCWSTR(target_w.as_ptr()))
                .map_err(|e| format!("SetPath failed: {e}"))?;
            link.SetWorkingDirectory(PCWSTR(dir_w.as_ptr()))
                .map_err(|e| format!("SetWorkingDirectory failed: {e}"))?;
            link.SetDescription(PCWSTR(desc_w.as_ptr()))
                .map_err(|e| format!("SetDescription failed: {e}"))?;
            let persist: IPersistFile = link
                .cast()
                .map_err(|e| format!("cast IPersistFile failed: {e}"))?;
            let lnk_w = to_wide(&lnk_path.to_string_lossy());
            persist
                .Save(PCWSTR(lnk_w.as_ptr()), true)
                .map_err(|e| format!("IPersistFile::Save failed: {e}"))?;
            Ok(())
        })();
        if need_uninit {
            CoUninitialize();
        }
        res
    }
}

#[allow(dead_code)]
pub fn read_window_text(hwnd: windows::Win32::Foundation::HWND) -> String {
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowTextLengthW, GetWindowTextW};
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len as usize) + 1];
        let copied = GetWindowTextW(hwnd, &mut buf);
        String::from_utf16_lossy(&buf[..copied as usize])
    }
}

#[allow(dead_code)]
pub fn as_pwstr(buf: &mut [u16]) -> PWSTR {
    PWSTR(buf.as_mut_ptr())
}
