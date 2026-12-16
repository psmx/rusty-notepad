#![cfg_attr(not(test), windows_subsystem = "windows")]
//! Standalone Native Windows Setup Wizard & Silent Installer (`RustyNotepadSetup.exe`).
//! Supports interactive bilingual Arabic RTL / English LTR Win32 UI and silent `/S /D=<dir>` mode.

mod payload {
    include!(concat!(env!("OUT_DIR"), "/payload_gen.rs"));
}

use rusty_notepad_installer::{
    APP_DISPLAY_NAME, APP_EXE_NAME, create_shortcut, default_install_dir, desktop_shortcut_path,
    is_arabic_ui, read_window_text, register_open_with, register_uninstall_entry, safe_join,
    start_menu_shortcut_path, to_wide, write_file_atomic,
};
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    COLOR_WINDOW, CreateFontW, DEFAULT_CHARSET, DEFAULT_PITCH, FF_SWISS, HBRUSH,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, BS_DEFPUSHBUTTON, BS_PUSHBUTTON, CreateWindowExW,
    DefWindowProcW, DestroyWindow, DispatchMessageW, ES_AUTOHSCROLL, GetDlgItem, GetMessageW,
    HMENU, IDC_ARROW, LoadCursorW, MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MSG, MessageBoxW,
    PostQuitMessage, RegisterClassW, SW_SHOW, SendMessageW, ShowWindow, TranslateMessage,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_COMMAND, WM_CREATE, WM_DESTROY, WM_SETFONT, WNDCLASSW,
    WS_BORDER, WS_CAPTION, WS_CHILD, WS_EX_LAYOUTRTL, WS_MINIMIZEBOX, WS_SYSMENU, WS_TABSTOP,
    WS_VISIBLE,
};
use windows::core::PCWSTR;

const ID_PATH_EDIT: i32 = 101;
const ID_CHK_START: i32 = 102;
const ID_CHK_DESKTOP: i32 = 103;
const ID_CHK_OPENWITH: i32 = 104;
const ID_CHK_LAUNCH: i32 = 105;
const ID_BTN_INSTALL: i32 = 106;
const ID_BTN_CANCEL: i32 = 107;
const BST_CHECKED_VAL: usize = 1;

#[derive(Debug, Clone)]
pub struct InstallOptions {
    pub silent: bool,
    pub target_dir: PathBuf,
    pub create_start_menu: bool,
    pub create_desktop: bool,
    pub register_open_with: bool,
    pub no_registry: bool,
    pub launch_after: bool,
    pub force_arabic: Option<bool>,
}

impl Default for InstallOptions {
    fn default() -> Self {
        Self {
            silent: false,
            target_dir: default_install_dir(),
            create_start_menu: true,
            create_desktop: false,
            register_open_with: true,
            no_registry: false,
            launch_after: true,
            force_arabic: None,
        }
    }
}

impl InstallOptions {
    pub fn parse<I: IntoIterator<Item = String>>(args: I) -> Self {
        let mut opts = Self::default();
        for arg in args.into_iter().skip(1) {
            if arg.eq_ignore_ascii_case("/S") || arg.eq_ignore_ascii_case("--silent") {
                opts.silent = true;
                opts.launch_after = false;
            } else if arg.eq_ignore_ascii_case("/NO_REG=1") {
                opts.no_registry = true;
                opts.create_start_menu = false;
                opts.create_desktop = false;
                opts.register_open_with = false;
            } else if arg.eq_ignore_ascii_case("/START_MENU=0") {
                opts.create_start_menu = false;
            } else if arg.eq_ignore_ascii_case("/START_MENU=1") {
                opts.create_start_menu = true;
            } else if arg.eq_ignore_ascii_case("/DESKTOP=1") {
                opts.create_desktop = true;
            } else if arg.eq_ignore_ascii_case("/DESKTOP=0") {
                opts.create_desktop = false;
            } else if arg.eq_ignore_ascii_case("/OPEN_WITH=0") {
                opts.register_open_with = false;
            } else if arg.eq_ignore_ascii_case("/OPEN_WITH=1") {
                opts.register_open_with = true;
            } else if arg.eq_ignore_ascii_case("--lang=ar") {
                opts.force_arabic = Some(true);
            } else if arg.eq_ignore_ascii_case("--lang=en") {
                opts.force_arabic = Some(false);
            } else if let Some(rest) = arg.strip_prefix("/D=").or_else(|| arg.strip_prefix("/d=")) {
                let trimmed = rest.trim_matches('"');
                if !trimmed.is_empty() {
                    opts.target_dir = PathBuf::from(trimmed);
                }
            }
        }
        opts
    }
}

pub fn perform_install(opts: &InstallOptions) -> Result<usize, String> {
    let dir = &opts.target_dir;
    if !cfg!(test)
        && ![APP_EXE_NAME, "uninstall.exe"].iter().all(|name| {
            payload::PAYLOAD_FILES
                .iter()
                .any(|(path, data)| path == name && data.starts_with(b"MZ"))
        })
    {
        return Err(
            "Missing application payload. Build setup with release/build_release.ps1.".into(),
        );
    }
    if !dir.is_absolute() {
        return Err("Choose an absolute installation path.".into());
    }
    if dir.is_dir()
        && !dir.join("install_manifest.txt").is_file()
        && std::fs::read_dir(dir)
            .map_err(|e| e.to_string())?
            .next()
            .is_some()
    {
        return Err("Select an empty folder or an existing Rusty Notepad installation.".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("Failed to create target dir: {e}"))?;

    let mut total_bytes: u64 = 0;
    let mut manifest_lines = Vec::with_capacity(payload::PAYLOAD_FILES.len());

    for &(rel, bytes) in payload::PAYLOAD_FILES {
        let dest = safe_join(dir, rel)?;
        write_file_atomic(&dest, bytes)?;
        total_bytes = total_bytes.saturating_add(bytes.len() as u64);
        manifest_lines.push(rel);
    }

    let manifest_bytes = manifest_lines.join("\r\n").into_bytes();
    write_file_atomic(&dir.join("install_manifest.txt"), &manifest_bytes)?;

    if !opts.no_registry {
        let estimated_kb = ((total_bytes / 1024).max(1)) as u32;
        register_uninstall_entry(dir, payload::APP_VERSION, estimated_kb)?;
        if opts.register_open_with {
            register_open_with(dir)?;
        }
        let exe_path = dir.join(APP_EXE_NAME);
        if opts.create_start_menu
            && let Some(lnk) = start_menu_shortcut_path()
        {
            create_shortcut(&lnk, &exe_path, dir)?;
        }
        if opts.create_desktop
            && let Some(lnk) = desktop_shortcut_path()
        {
            create_shortcut(&lnk, &exe_path, dir)?;
        }
    }

    if opts.launch_after {
        let exe_path = dir.join(APP_EXE_NAME);
        if exe_path.exists() {
            let _ = Command::new(&exe_path).spawn();
        }
    }

    Ok(payload::PAYLOAD_FILES.len())
}

static UI_ARABIC: OnceLock<bool> = OnceLock::new();
static INITIAL_DIR: OnceLock<String> = OnceLock::new();

fn is_checked(hwnd: HWND, id: i32) -> bool {
    unsafe {
        GetDlgItem(Some(hwnd), id)
            .map(|h| {
                SendMessageW(h, BM_GETCHECK, Some(WPARAM(0)), Some(LPARAM(0))).0
                    == BST_CHECKED_VAL as isize
            })
            .unwrap_or(false)
    }
}

fn set_checked(hwnd: HWND, id: i32, checked: bool) {
    unsafe {
        if let Ok(h) = GetDlgItem(Some(hwnd), id) {
            let state = usize::from(checked);
            SendMessageW(h, BM_SETCHECK, Some(WPARAM(state)), Some(LPARAM(0)));
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ar = *UI_ARABIC.get().unwrap_or(&false);
    match msg {
        WM_CREATE => unsafe {
            let font_face = to_wide("Segoe UI");
            let font = CreateFontW(
                -15,
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                windows::Win32::Graphics::Gdi::OUT_DEFAULT_PRECIS,
                windows::Win32::Graphics::Gdi::CLIP_DEFAULT_PRECIS,
                windows::Win32::Graphics::Gdi::CLEARTYPE_QUALITY,
                (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
                PCWSTR(font_face.as_ptr()),
            );

            let add =
                |class: &str, text: &str, style: u32, x: i32, y: i32, w: i32, h: i32, id: i32| {
                    let cls_w = to_wide(class);
                    let txt_w = to_wide(text);
                    if let Ok(ctrl) = CreateWindowExW(
                        WINDOW_EX_STYLE(0),
                        PCWSTR(cls_w.as_ptr()),
                        PCWSTR(txt_w.as_ptr()),
                        WINDOW_STYLE(WS_CHILD.0 | WS_VISIBLE.0 | style),
                        x,
                        y,
                        w,
                        h,
                        Some(hwnd),
                        Some(HMENU(id as isize as *mut core::ffi::c_void)),
                        None,
                        None,
                    ) {
                        SendMessageW(
                            ctrl,
                            WM_SETFONT,
                            Some(WPARAM(font.0 as usize)),
                            Some(LPARAM(1)),
                        );
                    }
                };

            let heading = if ar {
                format!("تثبيت {APP_DISPLAY_NAME} — الإصدار {}", payload::APP_VERSION)
            } else {
                format!(
                    "Install {APP_DISPLAY_NAME} — Version {}",
                    payload::APP_VERSION
                )
            };
            add("STATIC", &heading, 0, 20, 16, 460, 26, 200);
            add(
                "STATIC",
                if ar {
                    "مجلد التثبيت:"
                } else {
                    "Install folder:"
                },
                0,
                20,
                52,
                460,
                22,
                201,
            );
            let dir_text = INITIAL_DIR.get().map(String::as_str).unwrap_or("");
            add(
                "EDIT",
                dir_text,
                WS_BORDER.0 | WS_TABSTOP.0 | ES_AUTOHSCROLL as u32,
                20,
                76,
                460,
                28,
                ID_PATH_EDIT,
            );
            add(
                "BUTTON",
                if ar {
                    "إنشاء اختصار في قائمة ابدأ"
                } else {
                    "Create Start Menu shortcut"
                },
                WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32,
                20,
                118,
                460,
                24,
                ID_CHK_START,
            );
            add(
                "BUTTON",
                if ar {
                    "إنشاء اختصار على سطح المكتب"
                } else {
                    "Create Desktop shortcut"
                },
                WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32,
                20,
                148,
                460,
                24,
                ID_CHK_DESKTOP,
            );
            add(
                "BUTTON",
                if ar {
                    "اختيار رستي لفتح .txt وملفات النص في إعدادات Windows"
                } else {
                    "Choose defaults for .txt and other text files in Windows Settings"
                },
                WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32,
                20,
                178,
                460,
                24,
                ID_CHK_OPENWITH,
            );
            add(
                "BUTTON",
                if ar {
                    "تشغيل Rusty Notepad بعد التثبيت"
                } else {
                    "Launch Rusty Notepad after installation"
                },
                WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32,
                20,
                208,
                460,
                24,
                ID_CHK_LAUNCH,
            );
            add(
                "BUTTON",
                if ar { "تثبيت" } else { "Install" },
                WS_TABSTOP.0 | BS_DEFPUSHBUTTON as u32,
                270,
                256,
                100,
                32,
                ID_BTN_INSTALL,
            );
            add(
                "BUTTON",
                if ar { "إلغاء" } else { "Cancel" },
                WS_TABSTOP.0 | BS_PUSHBUTTON as u32,
                380,
                256,
                100,
                32,
                ID_BTN_CANCEL,
            );

            set_checked(hwnd, ID_CHK_START, true);
            set_checked(hwnd, ID_CHK_DESKTOP, false);
            set_checked(hwnd, ID_CHK_OPENWITH, true);
            set_checked(hwnd, ID_CHK_LAUNCH, true);
            LRESULT(0)
        },
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as i32;
            if id == ID_BTN_CANCEL {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                return LRESULT(0);
            }
            if id == ID_BTN_INSTALL {
                let target = unsafe {
                    GetDlgItem(Some(hwnd), ID_PATH_EDIT)
                        .map(read_window_text)
                        .unwrap_or_default()
                };
                let target_dir = if target.trim().is_empty() {
                    default_install_dir()
                } else {
                    PathBuf::from(target.trim())
                };
                let opts = InstallOptions {
                    silent: false,
                    target_dir,
                    create_start_menu: is_checked(hwnd, ID_CHK_START),
                    create_desktop: is_checked(hwnd, ID_CHK_DESKTOP),
                    register_open_with: is_checked(hwnd, ID_CHK_OPENWITH),
                    no_registry: false,
                    launch_after: is_checked(hwnd, ID_CHK_LAUNCH),
                    force_arabic: Some(ar),
                };
                match perform_install(&opts) {
                    Ok(count) => {
                        let title = to_wide(APP_DISPLAY_NAME);
                        let msg = to_wide(&if ar {
                            format!(
                                "تم تثبيت {APP_DISPLAY_NAME} ({count} ملفات) بنجاح في:\n{}",
                                opts.target_dir.display()
                            )
                        } else {
                            format!(
                                "{APP_DISPLAY_NAME} ({count} files) installed successfully to:\n{}",
                                opts.target_dir.display()
                            )
                        });
                        unsafe {
                            MessageBoxW(
                                Some(hwnd),
                                PCWSTR(msg.as_ptr()),
                                PCWSTR(title.as_ptr()),
                                MB_OK | MB_ICONINFORMATION,
                            );
                            if opts.register_open_with {
                                use windows::{Win32::UI::Shell::ShellExecuteW, core::w};
                                let result = ShellExecuteW(
                                    Some(hwnd),
                                    w!("open"),
                                    w!("ms-settings:defaultapps?registeredAppUser=Rusty%20Notepad"),
                                    None,
                                    None,
                                    SW_SHOW,
                                );
                                if result.0 as isize <= 32 {
                                    MessageBoxW(
                                        Some(hwnd),
                                        w!(
                                            "Open Settings > Apps > Default apps and select Rusty Notepad."
                                        ),
                                        PCWSTR(title.as_ptr()),
                                        MB_OK,
                                    );
                                }
                            }
                            let _ = DestroyWindow(hwnd);
                        }
                    }
                    Err(err) => {
                        let title = to_wide(APP_DISPLAY_NAME);
                        let msg = to_wide(&err);
                        unsafe {
                            MessageBoxW(
                                Some(hwnd),
                                PCWSTR(msg.as_ptr()),
                                PCWSTR(title.as_ptr()),
                                MB_OK | MB_ICONERROR,
                            );
                        }
                    }
                }
                return LRESULT(0);
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn run_gui(opts: &InstallOptions) -> i32 {
    let ar = opts.force_arabic.unwrap_or_else(is_arabic_ui);
    let _ = UI_ARABIC.set(ar);
    let _ = INITIAL_DIR.set(opts.target_dir.to_string_lossy().into_owned());

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let cls_w = to_wide("RustyNotepadSetupWindow");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinst,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hbrBackground: HBRUSH((COLOR_WINDOW.0 + 1) as isize as *mut core::ffi::c_void),
            lpszClassName: PCWSTR(cls_w.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let title_w = to_wide(if ar {
            "مثبّت Rusty Notepad"
        } else {
            "Rusty Notepad Setup"
        });
        let ex_style = if ar {
            WS_EX_LAYOUTRTL
        } else {
            WINDOW_EX_STYLE(0)
        };
        let Ok(hwnd) = CreateWindowExW(
            ex_style,
            PCWSTR(cls_w.as_ptr()),
            PCWSTR(title_w.as_ptr()),
            WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_VISIBLE,
            240,
            180,
            516,
            345,
            None,
            None,
            Some(hinst),
            None,
        ) else {
            return 1;
        };
        let _ = ShowWindow(hwnd, SW_SHOW);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        0
    }
}

fn main() {
    let opts = InstallOptions::parse(std::env::args());
    if opts.silent {
        match perform_install(&opts) {
            Ok(_) => std::process::exit(0),
            Err(err) => {
                eprintln!("Install failed: {err}");
                std::process::exit(1);
            }
        }
    } else {
        std::process::exit(run_gui(&opts));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silent_install_and_upgrade_preserve_user_files() {
        let dir = std::env::temp_dir().join(format!("rusty-setup-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let opts = InstallOptions {
            silent: true,
            target_dir: dir.clone(),
            create_start_menu: false,
            create_desktop: false,
            register_open_with: false,
            no_registry: true,
            launch_after: false,
            force_arabic: None,
        };

        let count = perform_install(&opts).expect("initial install");
        assert!(count >= 1);
        assert!(dir.join("install_manifest.txt").exists());

        // User note inside folder should survive upgrade re-install
        let user_note = dir.join("user_personal_note.txt");
        std::fs::write(&user_note, "ملاحظة شخصية لا تُحذف").unwrap();
        perform_install(&opts).expect("upgrade install");
        assert_eq!(
            std::fs::read_to_string(&user_note).unwrap(),
            "ملاحظة شخصية لا تُحذف"
        );

        // Path traversal rejected
        assert!(safe_join(std::path::Path::new("C:\\App"), "..\\evil.exe").is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
