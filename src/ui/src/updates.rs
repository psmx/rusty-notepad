use std::{ffi::c_void, ptr, sync::mpsc, time::Duration};
use windows::{
    Win32::{
        Foundation::HWND,
        Networking::WinHttp::*,
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    },
    core::{PCWSTR, w},
};

struct Handle(*mut c_void);
impl Handle {
    fn new(raw: *mut c_void) -> Option<Self> {
        (!raw.is_null()).then(|| Self(raw))
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

fn fetch() -> Option<Vec<u8>> {
    let ua = super::platform::wide(concat!("RustyNotepad/", env!("CARGO_PKG_VERSION")));
    unsafe {
        let session = Handle::new(WinHttpOpen(
            PCWSTR(ua.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            None,
            None,
            0,
        ))?;
        WinHttpSetTimeouts(session.0, 5000, 5000, 5000, 5000).ok()?;
        let host = Handle::new(WinHttpConnect(session.0, w!("api.github.com"), 443, 0))?;
        let req = Handle::new(WinHttpOpenRequest(
            host.0,
            w!("GET"),
            w!("/repos/psmx/rusty-notepad/releases/latest"),
            None,
            None,
            ptr::null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        WinHttpSendRequest(
            req.0,
            Some(&super::platform::wide("Accept: application/vnd.github+json\r\n")[..37]),
            None,
            0,
            0,
            0,
        )
        .ok()?;
        WinHttpReceiveResponse(req.0, ptr::null_mut()).ok()?;

        let mut status: u32 = 0;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            None,
            Some((&raw mut status).cast()),
            &mut status_len,
            ptr::null_mut(),
        )
        .ok()?;
        if status != 200 {
            return None;
        }

        let mut data = Vec::new();
        let mut buf = [0u8; 8192];
        while data.len() < 1024 * 1024 {
            let mut n = 0;
            WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n).ok()?;
            if n == 0 {
                return Some(data);
            }
            data.extend_from_slice(&buf[..n as usize]);
        }
        None
    }
}

fn version(tag: &str) -> Option<[u32; 3]> {
    let mut parts = tag.strip_prefix(['v', 'V']).unwrap_or(tag).split('.');
    let mut numbers = [0; 3];
    for n in &mut numbers {
        let part = parts.next()?;
        if part.is_empty() || !part.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        *n = part.parse().ok()?;
    }
    parts.next().is_none().then_some(numbers)
}

fn newer(data: &[u8], current: &str) -> Option<String> {
    let info: serde_json::Value = serde_json::from_slice(data).ok()?;
    if info["draft"] != false || info["prerelease"] != false {
        return None;
    }
    let tag = info["tag_name"].as_str()?;
    (version(tag)? > version(current)?).then(|| tag.to_owned())
}

pub fn start() -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    if std::env::var_os("RUSTY_DISABLE_UPDATES").is_none() {
        let _ = std::thread::Builder::new()
            .name("release-check".into())
            .spawn(move || {
                let mut last = String::from(env!("CARGO_PKG_VERSION"));
                loop {
                    if let Some(tag) = fetch().and_then(|data| newer(&data, &last)) {
                        last = tag.clone();
                        if tx.send(tag).is_err() {
                            break;
                        }
                    }
                    std::thread::sleep(Duration::from_secs(6 * 3600));
                }
            });
    }
    rx
}

#[derive(Clone, Debug)]
pub enum ManualCheckResult {
    UpdateAvailable(String),
    UpToDate,
    OfflineOrFailed,
}

pub fn check_once_async() -> mpsc::Receiver<ManualCheckResult> {
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new()
        .name("release-check-manual".into())
        .spawn(move || {
            let res = match fetch() {
                None => ManualCheckResult::OfflineOrFailed,
                Some(data) => match newer(&data, env!("CARGO_PKG_VERSION")) {
                    Some(tag) => ManualCheckResult::UpdateAvailable(tag),
                    None => ManualCheckResult::UpToDate,
                },
            };
            let _ = tx.send(res);
        });
    rx
}

pub fn open_release_page(hwnd: HWND) {
    unsafe {
        ShellExecuteW(
            Some(hwnd),
            w!("open"),
            w!("https://github.com/psmx/rusty-notepad/releases/latest"),
            None,
            None,
            SW_SHOWNORMAL,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_newer_stable_releases() {
        let data = br#"{"tag_name":"v1.10.0","draft":false,"prerelease":false}"#;
        assert_eq!(newer(data, "1.9.9").as_deref(), Some("v1.10.0"));
        assert_eq!(newer(data, "1.10.0"), None);
        assert_eq!(newer(data, "2.0.0"), None);
        assert_eq!(
            newer(
                br#"{"tag_name":"v2.0.0","draft":false,"prerelease":true}"#,
                "1.0.0"
            ),
            None
        );
        assert_eq!(newer(b"offline", "1.0.0"), None);
        assert_eq!(version("v2.0.0-beta"), None);
        assert_eq!(version("v.."), None);
    }
}
