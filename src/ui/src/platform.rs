use crate::contracts::*;
use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};
use windows::Win32::Graphics::Gdi::*;
use windows::{
    Win32::{
        Foundation::*,
        Globalization::*,
        System::{DataExchange::*, Memory::*},
        UI::{Controls::Dialogs::*, Shell::*, WindowsAndMessaging::*},
    },
    core::{Error, PCWSTR, PWSTR, Result, w},
};
pub fn choose_font(h: HWND, a: &mut AppearanceSettings, dpi: u32) {
    let mut font = LOGFONTW {
        lfHeight: -(a.font_size_pt * dpi as f32 / 72.).round() as i32,
        lfWeight: a.font_weight as i32,
        lfItalic: (a.font_style != FontStyle::Normal) as u8,
        lfCharSet: DEFAULT_CHARSET,
        ..Default::default()
    };
    for (out, u) in font.lfFaceName[..31]
        .iter_mut()
        .zip(a.font_family.encode_utf16())
    {
        *out = u
    }
    let mut dialog = CHOOSEFONTW {
        lStructSize: std::mem::size_of::<CHOOSEFONTW>() as u32,
        hwndOwner: h,
        lpLogFont: &mut font,
        Flags: CF_SCREENFONTS | CF_INITTOLOGFONTSTRUCT | CF_FORCEFONTEXIST,
        ..Default::default()
    };
    if unsafe { ChooseFontW(&mut dialog) }.as_bool() {
        a.font_family = String::from_utf16_lossy(
            &font.lfFaceName[..font.lfFaceName.iter().position(|c| *c == 0).unwrap_or(32)],
        );
        a.font_weight = font.lfWeight.clamp(100, 900) as u16;
        a.font_size_pt = (dialog.iPointSize as f32 / 10.).clamp(6., 72.);
        a.font_style = if font.lfItalic != 0 {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        };
    }
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn value(h: HWND) -> String {
    unsafe {
        let mut b = vec![0; GetWindowTextLengthW(h) as usize + 1];
        let n = GetWindowTextW(h, &mut b) as usize;
        String::from_utf16_lossy(&b[..n])
    }
}
pub fn set(h: HWND, s: &str) {
    unsafe {
        let _ = SetWindowTextW(h, PCWSTR(wide(s).as_ptr()));
    }
}
pub fn timestamp() -> String {
    let (t, d) = clock_parts();
    format!("{t} {d}")
}
pub fn clock_parts() -> (String, String) {
    let (mut a, mut b) = ([0; 128], [0; 128]);
    unsafe {
        let t = GetTimeFormatEx(None, TIME_NOSECONDS, None, None, Some(&mut a));
        let d = GetDateFormatEx(None, DATE_SHORTDATE, None, None, Some(&mut b), None);
        (
            String::from_utf16_lossy(&a[..(t - 1).max(0) as usize]),
            String::from_utf16_lossy(&b[..(d - 1).max(0) as usize]),
        )
    }
}
pub fn rtl(dir: ParagraphDirection, text: &[u16]) -> bool {
    if dir != ParagraphDirection::Auto {
        return dir == ParagraphDirection::Rtl;
    }
    for chunk in text.chunks(128) {
        let mut types = [0; 128];
        // GetStringTypeW writes one classification per input code unit.
        if unsafe { GetStringTypeW(CT_CTYPE2, chunk, types.as_mut_ptr()) }.is_ok() {
            for kind in &types[..chunk.len()] {
                match *kind as u32 {
                    C2_LEFTTORIGHT => return false,
                    C2_RIGHTTOLEFT => return true,
                    _ => {}
                }
            }
        }
    }
    false
}
pub fn pick(owner: HWND, save: bool) -> Vec<PathBuf> {
    let mut buf = vec![0u16; 65536];
    let mut data = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrDefExt: w!("txt"),
        Flags: OFN_EXPLORER
            | OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | OFN_DONTADDTORECENT
            | if save {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST | OFN_ALLOWMULTISELECT
            },
        ..Default::default()
    };
    let ok = unsafe {
        if save {
            GetSaveFileNameW(&mut data)
        } else {
            GetOpenFileNameW(&mut data)
        }
    };
    if !ok.as_bool() {
        return vec![];
    }
    let mut paths = buf
        .split(|u| *u == 0)
        .take_while(|p| !p.is_empty())
        .map(|p| PathBuf::from(OsString::from_wide(p)));
    let Some(first) = paths.next() else {
        return vec![];
    };
    let files: Vec<_> = paths.map(|p| first.join(p)).collect();
    if files.is_empty() { vec![first] } else { files }
}
pub fn dropped(drop: HDROP) -> Vec<PathBuf> {
    unsafe {
        let n = DragQueryFileW(drop, u32::MAX, None);
        let files = (0..n)
            .filter_map(|i| {
                let mut b = vec![0; DragQueryFileW(drop, i, None) as usize + 1];
                let k = DragQueryFileW(drop, i, Some(&mut b)) as usize;
                (k > 0).then(|| PathBuf::from(OsString::from_wide(&b[..k])))
            })
            .collect();
        DragFinish(drop);
        files
    }
}
const UNICODE: u32 = 13;
struct Clipboard;
impl Drop for Clipboard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}
pub fn copy(owner: HWND, text: &str) -> Result<()> {
    if text.contains('\0') {
        return Err(Error::from_hresult(E_INVALIDARG));
    }
    let b = wide(text);
    unsafe {
        OpenClipboard(Some(owner))?;
        let _guard = Clipboard;
        let mem = GlobalAlloc(GMEM_MOVEABLE, b.len() * 2)?;
        let p = GlobalLock(mem).cast::<u16>();
        if p.is_null() {
            let _ = GlobalFree(Some(mem));
            return Err(Error::from_thread());
        }
        p.copy_from_nonoverlapping(b.as_ptr(), b.len());
        let _ = GlobalUnlock(mem);
        // Windows takes ownership only on success.
        if let Err(e) =
            EmptyClipboard().and_then(|_| SetClipboardData(UNICODE, Some(HANDLE(mem.0))))
        {
            let _ = GlobalFree(Some(mem));
            return Err(e);
        }
        Ok(())
    }
}
pub fn clipboard_has_text() -> bool {
    unsafe { IsClipboardFormatAvailable(UNICODE).is_ok() }
}
pub fn paste(owner: HWND) -> Result<String> {
    unsafe {
        if IsClipboardFormatAvailable(UNICODE).is_err() {
            return Ok(String::new());
        }
        OpenClipboard(Some(owner))?;
        let _guard = Clipboard;
        let mem = HGLOBAL(GetClipboardData(UNICODE)?.0);
        let n = GlobalSize(mem) / 2;
        let p = GlobalLock(mem).cast::<u16>();
        if p.is_null() {
            return Err(Error::from_thread());
        }
        let b = std::slice::from_raw_parts(p, n);
        let text = String::from_utf16(&b[..b.iter().position(|&u| u == 0).unwrap_or(n)]);
        let _ = GlobalUnlock(mem);
        text.map_err(|_| Error::from_hresult(E_INVALIDARG))
    }
}
#[derive(Default)]
pub struct Input(Option<u16>);
impl Input {
    pub fn push(&mut self, u: u16) -> Option<char> {
        let first = self.0.take();
        match u {
            0xd800..=0xdbff => {
                self.0 = Some(u);
                None
            }
            0xdc00..=0xdfff => {
                char::from_u32(0x10000 + ((first? as u32 - 0xd800) << 10) + (u as u32 - 0xdc00))
            }
            _ => char::from_u32(u as u32),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn direction() {
        for (s, b) in [("123 — عَمّان A", true), ("1. ABC العربية", false)] {
            let text: Vec<_> = s.encode_utf16().collect();
            assert_eq!(rtl(ParagraphDirection::Auto, &text), b);
            assert!(rtl(ParagraphDirection::Rtl, &text));
            assert!(!rtl(ParagraphDirection::Ltr, &text));
        }
    }
    #[test]
    fn input() {
        let mut decoder = Input::default();
        let s = "A👩🏽‍💻 عَمّان";
        assert_eq!(
            s.encode_utf16()
                .filter_map(|u| decoder.push(u))
                .collect::<String>(),
            s
        );
        assert_eq!(decoder.push(0xdc00), None);
    }
}
