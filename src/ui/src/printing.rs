//! Shared pagination for print preview and Win32 printer DCs. Dimensions in 96 dpi logical units.
use super::{platform::*, *};
use std::mem::size_of;
use windows::{
    Win32::{Foundation::*, Graphics::Gdi::*, Storage::Xps::*, UI::Controls::Dialogs::*},
    core::PCWSTR,
};
fn page_range(from: u16, to: u16, total: usize) -> EditorResult<std::ops::Range<usize>> {
    let start = from.saturating_sub(1) as usize;
    let end = (to as usize).min(total);
    if start >= end {
        return Err(printer_error());
    }
    Ok(start..end)
}
fn printer_error() -> EditorError {
    error(ErrorKind::PrinterUnavailable)
}
fn dip(mm: f32) -> i32 {
    (mm * 96. / 25.4).round() as i32
}
fn parts(pattern: &str, file: &str, page: usize, date: &str, time: &str) -> [String; 3] {
    let mut fields: [String; 3] = Default::default();
    let mut side = 1;
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        if c != '&' {
            fields[side].push(c);
            continue;
        }
        let Some(k) = chars.next() else {
            fields[side].push('&');
            break;
        };
        match k.to_ascii_lowercase() {
            'l' => side = 0,
            'c' => side = 1,
            'r' => side = 2,
            'f' => fields[side].push_str(file),
            'p' => fields[side].push_str(&page.to_string()),
            'd' => fields[side].push_str(date),
            't' => fields[side].push_str(time),
            '&' => fields[side].push('&'),
            _ => {
                fields[side].push('&');
                fields[side].push(k)
            }
        }
    }
    fields
}
struct Font(HFONT);
impl Drop for Font {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.0.into());
        }
    }
}
struct Dc(HDC);
impl Drop for Dc {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.0);
        }
    }
}
#[derive(Default)]
pub struct Printer {
    mode: HGLOBAL,
    names: HGLOBAL,
}
impl Drop for Printer {
    fn drop(&mut self) {
        unsafe {
            for h in [self.mode, self.names] {
                if !h.is_invalid() {
                    let _ = GlobalFree(Some(h));
                }
            }
        }
    }
}
impl Printer {
    pub fn setup(&mut self, h: HWND, s: &mut PageSetupSettings) -> EditorResult<()> {
        let mut d = PAGESETUPDLGW {
            lStructSize: size_of::<PAGESETUPDLGW>() as u32,
            hwndOwner: h,
            hDevMode: self.mode,
            hDevNames: self.names,
            Flags: PSD_MARGINS | PSD_INHUNDREDTHSOFMILLIMETERS,
            rtMargin: RECT {
                left: (s.margin_left_mm * 100.) as i32,
                top: (s.margin_top_mm * 100.) as i32,
                right: (s.margin_right_mm * 100.) as i32,
                bottom: (s.margin_bottom_mm * 100.) as i32,
            },
            ..Default::default()
        };
        let ok = unsafe { PageSetupDlgW(&mut d) }.as_bool();
        self.mode = d.hDevMode;
        self.names = d.hDevNames;
        if !ok {
            return if unsafe { CommDlgExtendedError() }.0 == 0 {
                Ok(())
            } else {
                Err(printer_error())
            };
        }
        s.margin_left_mm = d.rtMargin.left as f32 / 100.;
        s.margin_top_mm = d.rtMargin.top as f32 / 100.;
        s.margin_right_mm = d.rtMargin.right as f32 / 100.;
        s.margin_bottom_mm = d.rtMargin.bottom as f32 / 100.;
        let (w, h) = (d.ptPaperSize.x, d.ptPaperSize.y);
        s.orientation = if w > h {
            PageOrientation::Landscape
        } else {
            PageOrientation::Portrait
        };
        s.paper_size = format!("{}x{}", w.min(h), w.max(h));
        Ok(())
    }
    pub fn print(&mut self, h: HWND, book: &Book) -> EditorResult<()> {
        unsafe {
            let max = book.pages.len().min(65535) as u16;
            let mut d = PRINTDLGW {
                lStructSize: size_of::<PRINTDLGW>() as u32,
                hwndOwner: h,
                hDevMode: self.mode,
                hDevNames: self.names,
                Flags: PD_NOSELECTION | PD_RETURNDC | PD_USEDEVMODECOPIESANDCOLLATE,
                nMinPage: 1,
                nMaxPage: max,
                nFromPage: 1,
                nToPage: max,
                nCopies: 1,
                ..Default::default()
            };
            let ok = PrintDlgW(&mut d).as_bool();
            self.mode = d.hDevMode;
            self.names = d.hDevNames;
            if !ok {
                return if CommDlgExtendedError().0 == 0 {
                    Ok(())
                } else {
                    Err(printer_error())
                };
            }
            let dc = Dc(d.hDC);
            let pages = if d.Flags.contains(PD_PAGENUMS) {
                page_range(d.nFromPage, d.nToPage, book.pages.len())?
            } else {
                0..book.pages.len()
            };
            let title = wide(&book.name);
            let info = DOCINFOW {
                cbSize: size_of::<DOCINFOW>() as i32,
                lpszDocName: PCWSTR(title.as_ptr()),
                ..Default::default()
            };
            if StartDocW(dc.0, &info) <= 0 {
                return Err(printer_error());
            }
            for page in pages {
                let caps = |index| GetDeviceCaps(Some(dc.0), index);
                let area = RECT {
                    left: -caps(PHYSICALOFFSETX),
                    top: -caps(PHYSICALOFFSETY),
                    right: caps(PHYSICALWIDTH) - caps(PHYSICALOFFSETX),
                    bottom: caps(PHYSICALHEIGHT) - caps(PHYSICALOFFSETY),
                };
                if StartPage(dc.0) <= 0
                    || book.draw(dc.0, area, page).is_err()
                    || EndPage(dc.0) <= 0
                {
                    AbortDoc(dc.0);
                    return Err(printer_error());
                }
            }
            if EndDoc(dc.0) <= 0 {
                return Err(printer_error());
            }
            Ok(())
        }
    }
}
pub struct Book {
    pub pages: Vec<Vec<Vec<u16>>>,
    pub page: usize,
    width: i32,
    height: i32,
    left: i32,
    top: i32,
    right: i32,
    line: i32,
    name: String,
    settings: PageSetupSettings,
    font: Font,
    font_family: String,
    date: String,
    time: String,
    dir: ParagraphDirection,
}
impl Book {
    pub fn new(
        s: &impl DocumentSnapshotReader,
        cfg: &AppSettings,
        name: String,
        dir: ParagraphDirection,
    ) -> EditorResult<Self> {
        if s.byte_len() > cfg.editor.large_file_guard_mb as u64 * 1024 * 1024 {
            return Err(error(ErrorKind::UnsupportedFeature));
        }
        let a = &cfg.appearance;
        let settings = cfg.page_setup.clone();
        let (mut width, mut height) = match settings.paper_size.as_str() {
            "Letter" => (816, 1056),
            "Legal" => (816, 1344),
            "A3" => (dip(297.), dip(420.)),
            other => other
                .split_once('x')
                .and_then(|(w, h)| {
                    Some((
                        dip(w.parse::<f32>().ok()? / 100.),
                        dip(h.parse::<f32>().ok()? / 100.),
                    ))
                })
                .unwrap_or((dip(210.), dip(297.))),
        };
        if settings.orientation == PageOrientation::Landscape {
            std::mem::swap(&mut width, &mut height)
        }
        if !(64..=20000).contains(&width) || !(64..=20000).contains(&height) {
            return Err(printer_error());
        }
        let left = dip(settings.margin_left_mm).max(0);
        let right = width - dip(settings.margin_right_mm).max(0);
        let top = dip(settings.margin_top_mm).max(0);
        let bottom = height - dip(settings.margin_bottom_mm).max(0);
        if right <= left || bottom <= top {
            return Err(printer_error());
        }
        let mut pages = vec![vec![]];
        let font = Font(unsafe {
            CreateFontW(
                -(a.font_size_pt * 96. / 72.).round() as i32,
                0,
                0,
                0,
                a.font_weight as i32,
                (a.font_style != FontStyle::Normal) as u32,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                DEFAULT_QUALITY,
                0,
                PCWSTR(wide(&a.font_family).as_ptr()),
            )
        });
        if font.0.is_invalid() {
            return Err(printer_error());
        }
        let dc = Dc(unsafe { CreateCompatibleDC(None) });
        let mut metrics = TEXTMETRICW::default();
        unsafe {
            SelectObject(dc.0, font.0.into());
            if !GetTextMetricsW(dc.0, &mut metrics).as_bool() {
                return Err(printer_error());
            }
        }
        let line = (metrics.tmHeight + metrics.tmExternalLeading + 2).max(1);
        let count = ((bottom - top) / line) as usize;
        if count == 0 {
            return Err(printer_error());
        }
        for i in 0..s.line_count() {
            let l = LineIndex(i);
            let range = s.line_byte_range(l).ok_or_else(invalid)?;
            let mut start = range.start;
            loop {
                let pos = s.byte_to_line_utf16(start).ok_or_else(invalid)?;
                let slice = s
                    .line_viewport_slice(l, pos.col.0, MAX_LAYOUT_SLICE_BYTES)
                    .ok_or_else(invalid)?;
                let text = &slice.utf16_text;
                let mut n = text.len() as i32;
                if !text.is_empty() {
                    let mut size = SIZE::default();
                    if !unsafe {
                        GetTextExtentExPointW(
                            dc.0,
                            PCWSTR(text.as_ptr()),
                            n,
                            right - left,
                            Some(&mut n),
                            None,
                            &mut size,
                        )
                    }
                    .as_bool()
                    {
                        return Err(printer_error());
                    }
                }
                let end = if n as usize >= text.len() {
                    slice.slice_byte_end
                } else {
                    let p = LineUtf16Pos {
                        line: l,
                        col: LineUtf16Col(pos.col.0 + n.max(0) as u32),
                    };
                    let b = s.clamp_to_valid_caret(
                        s.line_utf16_to_byte(p).ok_or_else(invalid)?,
                        MoveBias::Backward,
                    );
                    if b <= start {
                        s.clamp_to_valid_caret(ByteOffset(start.0 + 1), MoveBias::Forward)
                    } else {
                        b
                    }
                };
                let len = s.byte_to_line_utf16(end).ok_or_else(invalid)?.col.0 - pos.col.0;
                if pages.last().is_some_and(|p| p.len() == count) {
                    pages.push(vec![])
                }
                pages
                    .last_mut()
                    .unwrap()
                    .push(text[..len as usize].to_vec());
                if end == range.end {
                    break;
                }
                if end <= start {
                    return Err(invalid());
                }
                start = end;
            }
        }
        let (time, date) = clock_parts();
        Ok(Self {
            pages,
            page: 0,
            width,
            height,
            left,
            top,
            right,
            line,
            name,
            settings,
            font,
            font_family: a.font_family.clone(),
            date,
            time,
            dir,
        })
    }
    pub fn aspect_ratio(&self) -> f32 {
        (self.width.max(1) as f32) / (self.height.max(1) as f32)
    }

    pub fn font_family(&self) -> &str {
        &self.font_family
    }

    pub fn header_parts(&self, page: usize) -> [String; 3] {
        parts(
            &self.settings.header,
            &self.name,
            page + 1,
            &self.date,
            &self.time,
        )
    }

    pub fn footer_parts(&self, page: usize) -> [String; 3] {
        parts(
            &self.settings.footer,
            &self.name,
            page + 1,
            &self.date,
            &self.time,
        )
    }

    pub fn draw(&self, dc: HDC, r: RECT, page: usize) -> EditorResult<()> {
        let rows = self.pages.get(page).ok_or_else(invalid)?;
        let scale = ((r.right - r.left) as f32 / self.width as f32)
            .min((r.bottom - r.top) as f32 / self.height as f32);
        let w = (self.width as f32 * scale) as i32;
        let h = (self.height as f32 * scale) as i32;
        if w <= 0 || h <= 0 {
            return Err(printer_error());
        }
        unsafe {
            let saved = SaveDC(dc);
            if saved == 0 {
                return Err(printer_error());
            }
            SetMapMode(dc, MM_ANISOTROPIC);
            let _ = SetWindowExtEx(dc, self.width, self.height, None);
            let _ = SetViewportExtEx(dc, w, h, None);
            let _ = SetViewportOrgEx(
                dc,
                (r.left + r.right - w) / 2,
                (r.top + r.bottom - h) / 2,
                None,
            );
            SelectObject(dc, self.font.0.into());
            FillRect(
                dc,
                &RECT {
                    left: 0,
                    top: 0,
                    right: self.width,
                    bottom: self.height,
                },
                HBRUSH(GetStockObject(WHITE_BRUSH).0),
            );
            let draw = |text: &[u16], top: i32, flags: DRAW_TEXT_FORMAT| {
                let mut r = RECT {
                    left: self.left,
                    right: self.right,
                    top,
                    bottom: top + self.line,
                };
                let mut line = text.to_owned();
                line.is_empty()
                    || DrawTextW(dc, &mut line, &mut r, flags | DT_SINGLELINE | DT_NOPREFIX) > 0
            };
            let mut success = true;
            for (i, row) in rows.iter().enumerate() {
                success &= draw(
                    row,
                    self.top + i as i32 * self.line,
                    if rtl(self.dir, row) {
                        DT_RTLREADING | DT_RIGHT
                    } else {
                        DT_LEFT
                    },
                );
            }
            for (pattern, y) in [
                (&self.settings.header, (self.top / 2 - self.line / 2).max(0)),
                (
                    &self.settings.footer,
                    self.height - self.line - dip(self.settings.margin_bottom_mm) / 3,
                ),
            ] {
                for (field, align) in parts(pattern, &self.name, page + 1, &self.date, &self.time)
                    .iter()
                    .zip([DT_LEFT, DT_CENTER, DT_RIGHT])
                {
                    success &= draw(&field.encode_utf16().collect::<Vec<_>>(), y, align);
                }
            }
            let _ = RestoreDC(dc, saved);
            if !success {
                return Err(printer_error());
            }
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranges() {
        assert_eq!(page_range(0, 50, 7).unwrap(), 0..7);
        assert!(page_range(20, 12, 24).is_err());
        assert!(page_range(1, 0, 5).is_err())
    }
    #[test]
    fn tokens() {
        assert_eq!(
            parts("&l&f && &c&p&r&D &T", "a.txt", 12, "date", "time"),
            ["a.txt & ", "12", "date time"]
        )
    }
    #[test]
    fn pagination() {
        let mut app = UiApp::new(
            notepad_core::CoreEngine::new(),
            notepad_features::CatalogLocalization::new("ar-SA", "ar-SA").unwrap(),
            notepad_features::FeatureSearchEngine,
            AppSettings::default(),
        );
        let line = "عَمّان 👩🏽‍💻 ".repeat(30);
        app.insert_text(&format!("{line}\r\n").repeat(100)).unwrap();
        let book = Book::new(
            &app.snapshot().unwrap(),
            app.settings(),
            "test".into(),
            ParagraphDirection::Auto,
        )
        .unwrap();
        assert!(book.pages.len() > 1);
        let all: Vec<_> = book.pages.iter().flatten().flatten().copied().collect();
        assert_eq!(String::from_utf16(&all).unwrap(), line.repeat(100));
    }
}
