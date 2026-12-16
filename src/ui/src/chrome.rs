//! Windows 11 Notepad Fluent chrome: integrated titlebar + TabView, caption buttons,
//! menu bar, settings gear, status bar, and custom thin Fluent scrollbars in pure Direct2D/DirectWrite.
use crate::platform::wide;
use crate::theme::{ThemePalette, d2d_color, d2d_rgba};
use windows::{
    Win32::Graphics::{
        Direct2D::{Common::*, *},
        DirectWrite::*,
    },
    core::{PCWSTR, Result, w},
};
use windows_numerics::Vector2;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
    pub fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.x,
            top: self.y,
            right: self.x + self.w,
            bottom: self.y + self.h,
        }
    }
    pub fn rounded(&self, r: f32) -> D2D1_ROUNDED_RECT {
        D2D1_ROUNDED_RECT {
            rect: self.d2d(),
            radiusX: r,
            radiusY: r,
        }
    }
    pub fn inset(&self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            w: (self.w - 2.0 * dx).max(0.0),
            h: (self.h - 2.0 * dy).max(0.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitTarget {
    None,
    CaptionDrag,
    CaptionMin,
    CaptionMax,
    CaptionClose,
    Tab(usize),
    TabClose(usize),
    TabScrollLeft,
    TabScrollRight,
    NewTab,
    Menu(usize),
    SettingsButton,
    StatusLnCol,
    StatusZoom,
    StatusLineEnding,
    StatusEncoding,
    StatusMode,
    VScrollThumb,
    VScrollTrack,
    HScrollThumb,
    HScrollTrack,
    Editor,
}

#[derive(Clone, Debug)]
pub struct TabVisual {
    pub index: usize,
    pub title: String,
    pub dirty: bool,
    pub active: bool,
}

#[derive(Clone, Debug, Default)]
pub struct StatusData {
    pub line_col: String,
    pub chars: String,
    pub zoom: String,
    pub line_ending: String,
    pub encoding: String,
    pub mode_badge: Option<String>,
    pub notice: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct ScrollState {
    pub total_lines: u32,
    pub visible_lines: u32,
    pub top_line: u32,
    pub force_show_v: bool,
    pub show_h: bool,
    pub h_max: f32,
    pub h_page: f32,
    pub h_pos: f32,
}

#[derive(Clone, Debug, Default)]
pub struct ChromeLayout {
    pub w: f32,
    pub h: f32,
    pub scale: f32,
    pub rtl: bool,
    pub focus_mode: bool,
    pub title_h: f32,
    pub menu_h: f32,
    pub status_h: f32,
    pub editor_top: f32,
    pub editor_bottom: f32,
    pub editor_rect: Rect,
    pub icon_rect: Rect,
    pub tab_scroll_left: Rect,
    pub tab_scroll_right: Rect,
    pub tab_start_idx: usize,
    pub tab_visible_slots: usize,
    pub tab_rects: Vec<(usize, Rect, Rect)>,
    pub new_tab_rect: Rect,
    pub min_rect: Rect,
    pub max_rect: Rect,
    pub close_rect: Rect,
    pub menu_rects: [Rect; 3],
    pub settings_rect: Rect,
    pub status_lncol: Rect,
    pub status_chars: Rect,
    pub status_zoom: Rect,
    pub status_eol: Rect,
    pub status_enc: Rect,
    pub status_mode: Rect,
    pub vscroll_track: Rect,
    pub vscroll_thumb: Rect,
    pub hscroll_track: Rect,
    pub hscroll_thumb: Rect,
}

impl ChromeLayout {
    #[allow(clippy::too_many_arguments)]
    pub fn compute(
        w: i32,
        h: i32,
        dpi: u32,
        rtl: bool,
        focus_mode: bool,
        show_status: bool,
        tab_count: usize,
        active_tab: usize,
        tab_scroll: usize,
        menu_labels: &[String; 3],
        status: &StatusData,
        scroll: &ScrollState,
        settings_open: bool,
    ) -> Self {
        let s = dpi.max(96) as f32 / 96.0;
        let wf = w.max(1) as f32;
        let hf = h.max(1) as f32;
        let title_h = if focus_mode { 0.0 } else { (40.0 * s).round() };
        let menu_h = if focus_mode || settings_open {
            0.0
        } else {
            (32.0 * s).round()
        };
        let status_h = if !show_status || focus_mode || settings_open {
            0.0
        } else {
            (30.0 * s).round()
        };
        let editor_top = title_h + menu_h;
        let editor_bottom = (hf - status_h).max(editor_top);

        let flip = |left: f32, width: f32| -> f32 { if rtl { wf - left - width } else { left } };

        // Caption buttons (Win11 exact 46 x 40 DIP)
        let cap_w = (46.0 * s).round();
        let cap_h = title_h;
        let close_rect = Rect::new(flip(wf - cap_w, cap_w), 0.0, cap_w, cap_h);
        let max_rect = Rect::new(flip(wf - cap_w * 2.0, cap_w), 0.0, cap_w, cap_h);
        let min_rect = Rect::new(flip(wf - cap_w * 3.0, cap_w), 0.0, cap_w, cap_h);

        // App icon (16x16 DIP centered at left)
        let icon_size = (18.0 * s).round();
        let icon_rect = Rect::new(
            flip((12.0 * s).round(), icon_size),
            ((title_h - icon_size) * 0.5).round(),
            icon_size,
            icon_size,
        );

        // Tabs strip between icon and caption buttons (with overflow scroll arrows)
        let tabs_start_base = (40.0 * s).round();
        let new_btn_w = (32.0 * s).round();
        let new_btn_h = (28.0 * s).round();
        let scroll_btn_w = (24.0 * s).round();
        let drag_reserve = if wf < 520.0 * s {
            (8.0 * s).round()
        } else {
            (48.0 * s).round()
        };
        let raw_avail =
            (wf - cap_w * 3.0 - tabs_start_base - new_btn_w - drag_reserve - 6.0 * s).max(52.0 * s);
        let max_tab_w = (224.0 * s).round();
        let min_tab_w = (96.0 * s).round();
        let fit_without_scroll = ((raw_avail / min_tab_w).floor() as usize).max(1);
        let needs_scroll = !focus_mode && tab_count > fit_without_scroll;

        let tabs_start = if needs_scroll {
            tabs_start_base + scroll_btn_w + (2.0 * s).round()
        } else {
            tabs_start_base
        };
        let avail_tabs = if needs_scroll {
            (raw_avail - scroll_btn_w * 2.0 - 6.0 * s).max(52.0 * s)
        } else {
            raw_avail
        };
        let visible_slots = ((avail_tabs / min_tab_w).floor() as usize)
            .max(1)
            .min(tab_count.max(1));
        let max_start = tab_count.saturating_sub(visible_slots);
        let mut start_idx = tab_scroll.min(max_start);
        if active_tab < start_idx {
            start_idx = active_tab;
        } else if active_tab >= start_idx + visible_slots {
            start_idx = (active_tab + 1 - visible_slots).min(max_start);
        }
        let tab_w = (avail_tabs / visible_slots as f32).clamp(min_tab_w.min(avail_tabs), max_tab_w);
        let tab_top = (6.0 * s).round();
        let tab_h = (title_h - tab_top).max(0.0);

        let tab_scroll_left = if needs_scroll {
            Rect::new(
                flip(tabs_start_base, scroll_btn_w),
                (8.0 * s).round(),
                scroll_btn_w,
                new_btn_h,
            )
        } else {
            Rect::default()
        };

        let mut tab_rects = Vec::with_capacity(visible_slots);
        if !focus_mode {
            for slot in 0..visible_slots {
                let idx = start_idx + slot;
                if idx >= tab_count {
                    break;
                }
                let tx = flip(tabs_start + slot as f32 * tab_w, tab_w);
                let tr = Rect::new(tx, tab_top, tab_w, tab_h);
                let close_sz = (22.0 * s).round();
                let cx = if rtl {
                    tx + (6.0 * s).round()
                } else {
                    tx + tab_w - close_sz - (6.0 * s).round()
                };
                let cy = tab_top + ((tab_h - close_sz) * 0.5).round();
                tab_rects.push((idx, tr, Rect::new(cx, cy, close_sz, close_sz)));
            }
        }
        let tabs_end_logical = tabs_start + tab_rects.len() as f32 * tab_w;
        let tab_scroll_right = if needs_scroll {
            Rect::new(
                flip(tabs_end_logical + (2.0 * s).round(), scroll_btn_w),
                (8.0 * s).round(),
                scroll_btn_w,
                new_btn_h,
            )
        } else {
            Rect::default()
        };
        let new_logical_x = if needs_scroll {
            tabs_end_logical + scroll_btn_w + (6.0 * s).round()
        } else {
            tabs_end_logical + (4.0 * s).round()
        };
        let max_new_logical = (wf - cap_w * 3.0 - new_btn_w - (4.0 * s).round()).max(0.0);
        let new_x = flip(new_logical_x.min(max_new_logical), new_btn_w);
        let new_tab_rect = if focus_mode || new_logical_x > wf - cap_w * 3.0 - (12.0 * s) {
            Rect::default()
        } else {
            Rect::new(new_x, (8.0 * s).round(), new_btn_w, new_btn_h)
        };

        // Menu bar items ("File", "Edit", "View") + Settings gear on far right
        let mut menu_rects = [Rect::default(); 3];
        if menu_h > 0.0 {
            let mut cursor = (8.0 * s).round();
            let my = title_h + (3.0 * s).round();
            let mh = (menu_h - 6.0 * s).max(16.0);
            for (i, lbl) in menu_labels.iter().enumerate() {
                let chars = lbl.chars().count().max(3) as f32;
                let mw = ((chars * 7.6 + 20.0) * s).round().max(42.0 * s);
                menu_rects[i] = Rect::new(flip(cursor, mw), my, mw, mh);
                cursor += mw + (2.0 * s).round();
            }
        }
        let gear_w = (32.0 * s).round();
        let gear_h = (26.0 * s).round();
        let settings_rect = if menu_h > 0.0 {
            Rect::new(
                flip(wf - gear_w - (8.0 * s).round(), gear_w),
                title_h + ((menu_h - gear_h) * 0.5).round(),
                gear_w,
                gear_h,
            )
        } else {
            Rect::default()
        };

        // Status bar segments (exact Windows 11 Notepad layout, responsive to narrow widths)
        let mut status_lncol = Rect::default();
        let mut status_chars = Rect::default();
        let mut status_zoom = Rect::default();
        let mut status_eol = Rect::default();
        let mut status_enc = Rect::default();
        let mut status_mode = Rect::default();
        if status_h > 0.0 {
            let sy = editor_bottom;
            let ln_w = ((status.line_col.chars().count().max(10) as f32 * 6.8 + 24.0) * s)
                .round()
                .max(105.0 * s);
            let ch_w = ((status.chars.chars().count().max(10) as f32 * 6.6 + 24.0) * s)
                .round()
                .max(100.0 * s);

            let enc_w = ((status.encoding.chars().count().max(6) as f32 * 6.8 + 24.0) * s)
                .round()
                .max(82.0 * s);
            let eol_w = ((status.line_ending.chars().count().max(10) as f32 * 6.8 + 24.0) * s)
                .round()
                .max(118.0 * s);
            let zoom_w = (58.0 * s).round();

            let mut left_used = (10.0 * s).round();
            if left_used + ln_w <= wf - 10.0 * s {
                status_lncol = Rect::new(flip(left_used, ln_w), sy, ln_w, status_h);
                left_used += ln_w;
            }

            let mut right_cursor = wf - (8.0 * s).round();
            if right_cursor - enc_w >= left_used + 8.0 * s {
                right_cursor -= enc_w;
                status_enc = Rect::new(flip(right_cursor, enc_w), sy, enc_w, status_h);
            }
            if right_cursor - eol_w >= left_used + 8.0 * s {
                right_cursor -= eol_w;
                status_eol = Rect::new(flip(right_cursor, eol_w), sy, eol_w, status_h);
            }
            if right_cursor - zoom_w >= left_used + 8.0 * s {
                right_cursor -= zoom_w;
                status_zoom = Rect::new(flip(right_cursor, zoom_w), sy, zoom_w, status_h);
            }
            if let Some(mode) = &status.mode_badge {
                let mode_w = ((mode.chars().count().max(4) as f32 * 6.8 + 22.0) * s).round();
                if right_cursor - mode_w >= left_used + 8.0 * s {
                    right_cursor -= mode_w;
                    status_mode = Rect::new(flip(right_cursor, mode_w), sy, mode_w, status_h);
                }
            }
            if left_used + ch_w <= right_cursor - 8.0 * s {
                status_chars = Rect::new(flip(left_used, ch_w), sy, ch_w, status_h);
            }
        }

        // Scrollbars inside editor viewport
        let sb_w = (12.0 * s).round();
        let h_bar = if scroll.show_h && !settings_open {
            sb_w
        } else {
            0.0
        };
        let editor_h = (editor_bottom - editor_top - h_bar).max(0.0);
        let show_v = !settings_open
            && (scroll.force_show_v || scroll.total_lines > scroll.visible_lines.max(1));
        let vscroll_track = if show_v {
            let vx = if rtl { 0.0 } else { wf - sb_w };
            Rect::new(vx, editor_top, sb_w, editor_h)
        } else {
            Rect::default()
        };
        let vscroll_thumb = if show_v && editor_h > 24.0 {
            let total = scroll.total_lines.max(1) as f32;
            let vis = scroll.visible_lines.max(1) as f32;
            let thumb_h = ((vis / total) * editor_h).clamp(28.0 * s, editor_h);
            let max_top = (total - vis).max(1.0);
            let frac = (scroll.top_line as f32 / max_top).clamp(0.0, 1.0);
            let ty = editor_top + frac * (editor_h - thumb_h);
            Rect::new(vscroll_track.x, ty, sb_w, thumb_h)
        } else {
            Rect::default()
        };

        let hscroll_track = if h_bar > 0.0 {
            let hx = if rtl && show_v { sb_w } else { 0.0 };
            let hw = (wf - if show_v { sb_w } else { 0.0 }).max(0.0);
            Rect::new(hx, editor_bottom - h_bar, hw, h_bar)
        } else {
            Rect::default()
        };
        let hscroll_thumb = if h_bar > 0.0 && scroll.h_max > scroll.h_page && hscroll_track.w > 24.0
        {
            let ratio = (scroll.h_page / scroll.h_max.max(1.0)).clamp(0.05, 1.0);
            let tw = (ratio * hscroll_track.w).clamp(32.0 * s, hscroll_track.w);
            let max_pos = (scroll.h_max - scroll.h_page).max(1.0);
            let frac = (scroll.h_pos / max_pos).clamp(0.0, 1.0);
            Rect::new(
                hscroll_track.x + frac * (hscroll_track.w - tw),
                hscroll_track.y,
                tw,
                h_bar,
            )
        } else {
            Rect::default()
        };

        // Reserve the scrollbar gutter so finding wrapped overflow during the
        // first paint cannot change the wrap width on the next paint.
        let ed_x = if rtl { sb_w } else { 0.0 };
        let ed_w = (wf - sb_w).max(0.0);
        let editor_rect = Rect::new(ed_x, editor_top, ed_w, editor_h);

        Self {
            w: wf,
            h: hf,
            scale: s,
            rtl,
            focus_mode,
            title_h,
            menu_h,
            status_h,
            editor_top,
            editor_bottom,
            editor_rect,
            icon_rect,
            tab_scroll_left,
            tab_scroll_right,
            tab_start_idx: start_idx,
            tab_visible_slots: visible_slots,
            tab_rects,
            new_tab_rect,
            min_rect,
            max_rect,
            close_rect,
            menu_rects,
            settings_rect,
            status_lncol,
            status_chars,
            status_zoom,
            status_eol,
            status_enc,
            status_mode,
            vscroll_track,
            vscroll_thumb,
            hscroll_track,
            hscroll_thumb,
        }
    }

    pub fn hit_test(&self, px: f32, py: f32) -> HitTarget {
        if !self.focus_mode && py < self.title_h {
            if self.close_rect.contains(px, py) {
                return HitTarget::CaptionClose;
            }
            if self.max_rect.contains(px, py) {
                return HitTarget::CaptionMax;
            }
            if self.min_rect.contains(px, py) {
                return HitTarget::CaptionMin;
            }
            if self.tab_scroll_left.w > 0.0 && self.tab_scroll_left.contains(px, py) {
                return HitTarget::TabScrollLeft;
            }
            if self.tab_scroll_right.w > 0.0 && self.tab_scroll_right.contains(px, py) {
                return HitTarget::TabScrollRight;
            }
            if self.new_tab_rect.w > 0.0 && self.new_tab_rect.contains(px, py) {
                return HitTarget::NewTab;
            }
            for &(idx, tr, cr) in &self.tab_rects {
                if cr.contains(px, py) {
                    return HitTarget::TabClose(idx);
                }
                if tr.contains(px, py) {
                    return HitTarget::Tab(idx);
                }
            }
            return HitTarget::CaptionDrag;
        }
        if self.menu_h > 0.0 && py >= self.title_h && py < self.editor_top {
            for (i, mr) in self.menu_rects.iter().enumerate() {
                if mr.contains(px, py) {
                    return HitTarget::Menu(i);
                }
            }
            if self.settings_rect.contains(px, py) {
                return HitTarget::SettingsButton;
            }
            return HitTarget::None;
        }
        if self.status_h > 0.0 && py >= self.editor_bottom {
            if self.status_lncol.contains(px, py) {
                return HitTarget::StatusLnCol;
            }
            if self.status_zoom.contains(px, py) {
                return HitTarget::StatusZoom;
            }
            if self.status_eol.contains(px, py) {
                return HitTarget::StatusLineEnding;
            }
            if self.status_enc.contains(px, py) {
                return HitTarget::StatusEncoding;
            }
            if self.status_mode.w > 0.0 && self.status_mode.contains(px, py) {
                return HitTarget::StatusMode;
            }
            return HitTarget::None;
        }
        if self.vscroll_thumb.w > 0.0 && self.vscroll_thumb.contains(px, py) {
            return HitTarget::VScrollThumb;
        }
        if self.vscroll_track.w > 0.0 && self.vscroll_track.contains(px, py) {
            return HitTarget::VScrollTrack;
        }
        if self.hscroll_thumb.w > 0.0 && self.hscroll_thumb.contains(px, py) {
            return HitTarget::HScrollThumb;
        }
        if self.hscroll_track.w > 0.0 && self.hscroll_track.contains(px, py) {
            return HitTarget::HScrollTrack;
        }
        if self.editor_rect.contains(px, py) {
            return HitTarget::Editor;
        }
        HitTarget::None
    }
}

/// Cached UI DirectWrite formats at the active DPI.
pub struct UiFonts {
    dpi: u32,
    rtl: bool,
    pub tab: IDWriteTextFormat,
    pub tab_active: IDWriteTextFormat,
    pub menu: IDWriteTextFormat,
    pub status: IDWriteTextFormat,
    pub heading: IDWriteTextFormat,
    pub card_title: IDWriteTextFormat,
    pub body: IDWriteTextFormat,
    pub body_wrap: IDWriteTextFormat,
    pub body_ltr: IDWriteTextFormat,
    pub small: IDWriteTextFormat,
    pub small_ltr: IDWriteTextFormat,
}

impl UiFonts {
    pub fn new(dw: &IDWriteFactory, dpi: u32, rtl: bool) -> Result<Self> {
        let s = dpi.max(96) as f32 / 96.0;
        let make = |size: f32,
                    weight: DWRITE_FONT_WEIGHT,
                    align: DWRITE_TEXT_ALIGNMENT,
                    trim: bool|
         -> Result<IDWriteTextFormat> {
            unsafe {
                let fmt = dw.CreateTextFormat(
                    w!("Segoe UI Variable"),
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size * s,
                    w!("en-US"),
                )?;
                let _ = fmt.SetReadingDirection(if rtl {
                    DWRITE_READING_DIRECTION_RIGHT_TO_LEFT
                } else {
                    DWRITE_READING_DIRECTION_LEFT_TO_RIGHT
                });
                let _ = fmt.SetTextAlignment(align);
                let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                if trim && let Ok(sign) = dw.CreateEllipsisTrimmingSign(&fmt) {
                    let _ = fmt.SetTrimming(
                        &DWRITE_TRIMMING {
                            granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                            delimiter: 0,
                            delimiterCount: 0,
                        },
                        &sign,
                    );
                }
                Ok(fmt)
            }
        };
        Ok(Self {
            dpi,
            rtl,
            tab: make(
                12.5,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                true,
            )?,
            tab_active: make(
                12.5,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                true,
            )?,
            menu: make(
                13.0,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                false,
            )?,
            status: make(
                12.0,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                true,
            )?,
            heading: make(
                24.0,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                false,
            )?,
            card_title: make(
                14.0,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                true,
            )?,
            body: make(
                13.0,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                true,
            )?,
            body_wrap: {
                let fmt = make(
                    13.0,
                    DWRITE_FONT_WEIGHT_NORMAL,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    false,
                )?;
                unsafe {
                    let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
                    let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR);
                }
                fmt
            },
            body_ltr: {
                let fmt = make(
                    13.0,
                    DWRITE_FONT_WEIGHT_NORMAL,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    true,
                )?;
                unsafe {
                    let _ = fmt.SetReadingDirection(DWRITE_READING_DIRECTION_LEFT_TO_RIGHT);
                }
                fmt
            },
            small: make(
                12.0,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                true,
            )?,
            small_ltr: {
                let fmt = make(
                    12.0,
                    DWRITE_FONT_WEIGHT_NORMAL,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    false,
                )?;
                unsafe {
                    let _ = fmt.SetReadingDirection(DWRITE_READING_DIRECTION_LEFT_TO_RIGHT);
                }
                fmt
            },
        })
    }

    pub fn ensure(&mut self, dw: &IDWriteFactory, dpi: u32, rtl: bool) -> Result<()> {
        if self.dpi != dpi || self.rtl != rtl {
            *self = Self::new(dw, dpi, rtl)?;
        }
        Ok(())
    }
}

pub fn draw_text(
    rt: &ID2D1HwndRenderTarget,
    text: &str,
    fmt: &IDWriteTextFormat,
    rect: Rect,
    brush: &ID2D1SolidColorBrush,
) {
    if text.is_empty() || rect.w <= 1.0 || rect.h <= 1.0 {
        return;
    }
    let w: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        rt.DrawText(
            &w,
            fmt,
            &rect.d2d(),
            brush,
            D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            DWRITE_MEASURING_MODE_NATURAL,
        );
    }
}

pub fn draw_text_aligned(
    dw: &IDWriteFactory,
    rt: &ID2D1HwndRenderTarget,
    text: &str,
    fmt: &IDWriteTextFormat,
    rect: Rect,
    brush: &ID2D1SolidColorBrush,
    align: DWRITE_TEXT_ALIGNMENT,
) {
    if text.is_empty() || rect.w <= 1.0 || rect.h <= 1.0 {
        return;
    }
    let w: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        if let Ok(layout) = dw.CreateTextLayout(&w, fmt, rect.w, rect.h) {
            let _ = layout.SetTextAlignment(align);
            let _ = layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            rt.DrawTextLayout(
                Vector2 {
                    X: rect.x,
                    Y: rect.y,
                },
                &layout,
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            );
        }
    }
}

/// Crisp vector Windows 11 Notepad icon drawn directly in the titlebar.
pub fn draw_notepad_icon(rt: &ID2D1HwndRenderTarget, r: Rect) -> Result<()> {
    unsafe {
        let s = r.w / 18.0;
        let cover = rt.CreateSolidColorBrush(&d2d_color(0x0078d4), None)?;
        let body = rt.CreateSolidColorBrush(&d2d_color(0x28a8ea), None)?;
        let spine = rt.CreateSolidColorBrush(&d2d_color(0x004e8c), None)?;
        let line = rt.CreateSolidColorBrush(&d2d_rgba(0xffffff, 0.92), None)?;

        // Back cover / shadow page
        let back = Rect::new(r.x + 2.5 * s, r.y + 3.0 * s, 13.0 * s, 14.0 * s);
        rt.FillRoundedRectangle(&back.rounded(2.4 * s), &cover);

        // Front bright page
        let front = Rect::new(r.x + 2.5 * s, r.y + 2.5 * s, 13.0 * s, 12.2 * s);
        rt.FillRoundedRectangle(&front.rounded(2.2 * s), &body);

        // Top binding rings
        for rx in [5.2, 8.6, 12.0] {
            let ring = Rect::new(r.x + rx * s, r.y + 1.0 * s, 1.5 * s, 3.0 * s);
            rt.FillRoundedRectangle(&ring.rounded(0.75 * s), &spine);
        }

        // Crisp page text lines
        for (ly, lw) in [(6.4, 8.0), (9.0, 8.0), (11.6, 5.4)] {
            let lr = Rect::new(r.x + 5.0 * s, r.y + ly * s, lw * s, 1.25 * s);
            rt.FillRoundedRectangle(&lr.rounded(0.6 * s), &line);
        }
        Ok(())
    }
}

/// Draw crisp Windows 11 top chrome (titlebar, integrated tabs, caption buttons, menu bar, settings gear).
#[allow(clippy::too_many_arguments)]
pub fn paint_top_chrome(
    d2: &ID2D1Factory,
    dw: &IDWriteFactory,
    rt: &ID2D1HwndRenderTarget,
    layout: &ChromeLayout,
    fonts: &UiFonts,
    pal: &ThemePalette,
    tabs: &[TabVisual],
    menu_labels: &[String; 3],
    hover: HitTarget,
    pressed: HitTarget,
    open_menu: Option<usize>,
    maximized: bool,
    window_active: bool,
    settings_open: bool,
) -> Result<()> {
    if layout.focus_mode {
        return Ok(());
    }
    let s = layout.scale;
    unsafe {
        let title_bg = if window_active {
            pal.title_bg
        } else {
            pal.title_bg_inactive
        };
        let br_title = rt.CreateSolidColorBrush(&d2d_color(title_bg), None)?;
        let br_bar = rt.CreateSolidColorBrush(&d2d_color(pal.bar_bg), None)?;
        let br_fg = rt.CreateSolidColorBrush(&d2d_color(pal.fg), None)?;
        let br_muted = rt.CreateSolidColorBrush(&d2d_color(pal.fg_muted), None)?;
        let br_border = rt.CreateSolidColorBrush(&d2d_color(pal.border), None)?;
        let br_hover = rt.CreateSolidColorBrush(&d2d_color(pal.hover), None)?;
        let br_title_hover = rt.CreateSolidColorBrush(&d2d_color(pal.title_hover), None)?;
        let br_pressed = rt.CreateSolidColorBrush(&d2d_color(pal.pressed), None)?;
        let br_close_hover = rt.CreateSolidColorBrush(&d2d_color(pal.close_hover), None)?;
        let br_close_pressed = rt.CreateSolidColorBrush(&d2d_color(pal.close_pressed), None)?;
        let br_white = rt.CreateSolidColorBrush(&d2d_color(0xffffff), None)?;

        // 1. Titlebar background
        rt.FillRectangle(
            &Rect::new(0.0, 0.0, layout.w, layout.title_h).d2d(),
            &br_title,
        );
        if settings_open {
            rt.DrawLine(
                Vector2 {
                    X: 0.0,
                    Y: layout.title_h - 0.5,
                },
                Vector2 {
                    X: layout.w,
                    Y: layout.title_h - 0.5,
                },
                &br_border,
                1.0,
                None,
            );
        }

        // 2. Notepad vector app icon
        draw_notepad_icon(rt, layout.icon_rect)?;

        // 3. Integrated Win11 Tabs
        let rad = 7.0 * s;
        for (slot_idx, &(tab_idx, tr, cr)) in layout.tab_rects.iter().enumerate() {
            let Some(tab) = tabs.iter().find(|t| t.index == tab_idx) else {
                continue;
            };
            let tab_hovered =
                hover == HitTarget::Tab(tab_idx) || hover == HitTarget::TabClose(tab_idx);
            let close_hovered = hover == HitTarget::TabClose(tab_idx);
            let show_active_surface = tab.active && !settings_open;

            if show_active_surface {
                draw_win11_active_tab(d2, rt, tr, rad, &br_bar, &br_border, s)?;
            } else {
                if tab_hovered {
                    let pill = Rect::new(
                        tr.x + 2.0 * s,
                        tr.y + 2.0 * s,
                        tr.w - 4.0 * s,
                        tr.h - 4.0 * s,
                    );
                    rt.FillRoundedRectangle(&pill.rounded(5.0 * s), &br_title_hover);
                }
                // Subtle separator after inactive tab if next tab is not active/hovered
                let next_active = !settings_open
                    && layout
                        .tab_rects
                        .get(slot_idx + 1)
                        .and_then(|(ni, _, _)| tabs.iter().find(|t| t.index == *ni))
                        .is_some_and(|t| t.active);
                let next_hovered = layout
                    .tab_rects
                    .get(slot_idx + 1)
                    .is_some_and(|(ni, _, _)| {
                        hover == HitTarget::Tab(*ni) || hover == HitTarget::TabClose(*ni)
                    });
                if !tab_hovered && !next_active && !next_hovered {
                    let sx = if layout.rtl { tr.x } else { tr.x + tr.w };
                    rt.DrawLine(
                        Vector2 {
                            X: sx,
                            Y: tr.y + 8.0 * s,
                        },
                        Vector2 {
                            X: sx,
                            Y: tr.y + tr.h - 8.0 * s,
                        },
                        &br_border,
                        1.0,
                        None,
                    );
                }
            }

            // Tab title text
            let pad_l = 12.0 * s;
            let pad_r = 32.0 * s;
            let text_rect = if layout.rtl {
                Rect::new(tr.x + pad_r, tr.y, (tr.w - pad_l - pad_r).max(1.0), tr.h)
            } else {
                Rect::new(tr.x + pad_l, tr.y, (tr.w - pad_l - pad_r).max(1.0), tr.h)
            };
            let title_brush = if tab.active { &br_fg } else { &br_muted };
            let title_fmt = if tab.active {
                &fonts.tab_active
            } else {
                &fonts.tab
            };
            draw_text(rt, &tab.title, title_fmt, text_rect, title_brush);

            // Tab close button OR dirty dot (1-by-1 Windows 11 Notepad behavior!)
            if close_hovered {
                rt.FillRoundedRectangle(&cr.rounded(4.0 * s), &br_hover);
            }
            if tab.dirty && !close_hovered {
                // Crisp Win11 unsaved dot centered on the close spot
                let cx = cr.x + cr.w * 0.5;
                let cy = cr.y + cr.h * 0.5;
                let dot_r = 3.2 * s;
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: cx, Y: cy },
                        radiusX: dot_r,
                        radiusY: dot_r,
                    },
                    if tab.active { &br_fg } else { &br_muted },
                );
            } else if tab.active || tab_hovered {
                let cx = cr.x + cr.w * 0.5;
                let cy = cr.y + cr.h * 0.5;
                let d = 3.8 * s;
                let x_brush = if close_hovered || tab.active {
                    &br_fg
                } else {
                    &br_muted
                };
                rt.DrawLine(
                    Vector2 {
                        X: cx - d,
                        Y: cy - d,
                    },
                    Vector2 {
                        X: cx + d,
                        Y: cy + d,
                    },
                    x_brush,
                    1.15 * s,
                    None,
                );
                rt.DrawLine(
                    Vector2 {
                        X: cx + d,
                        Y: cy - d,
                    },
                    Vector2 {
                        X: cx - d,
                        Y: cy + d,
                    },
                    x_brush,
                    1.15 * s,
                    None,
                );
            }
        }

        // 3b. Overflow tab scroll chevrons (< and >) when many tabs are open
        let br_dis = rt.CreateSolidColorBrush(&d2d_color(pal.fg_disabled), None)?;
        let can_scroll_prev = layout.tab_start_idx > 0;
        let can_scroll_next = layout.tab_start_idx + layout.tab_visible_slots < tabs.len();
        for (rect, target, enabled, logical_right) in [
            (
                layout.tab_scroll_left,
                HitTarget::TabScrollLeft,
                can_scroll_prev,
                false,
            ),
            (
                layout.tab_scroll_right,
                HitTarget::TabScrollRight,
                can_scroll_next,
                true,
            ),
        ] {
            if rect.w <= 0.0 {
                continue;
            }
            if enabled {
                if pressed == target {
                    rt.FillRoundedRectangle(&rect.rounded(4.0 * s), &br_pressed);
                } else if hover == target {
                    rt.FillRoundedRectangle(&rect.rounded(4.0 * s), &br_title_hover);
                }
            }
            let cx = rect.x + rect.w * 0.5;
            let cy = rect.y + rect.h * 0.5;
            let dir = if logical_right ^ layout.rtl {
                1.0
            } else {
                -1.0
            };
            let cbr = if !enabled {
                &br_dis
            } else if window_active {
                &br_fg
            } else {
                &br_muted
            };
            rt.DrawLine(
                Vector2 {
                    X: cx - dir * 2.5 * s,
                    Y: cy - 4.0 * s,
                },
                Vector2 {
                    X: cx + dir * 2.0 * s,
                    Y: cy,
                },
                cbr,
                1.25 * s,
                None,
            );
            rt.DrawLine(
                Vector2 {
                    X: cx + dir * 2.0 * s,
                    Y: cy,
                },
                Vector2 {
                    X: cx - dir * 2.5 * s,
                    Y: cy + 4.0 * s,
                },
                cbr,
                1.25 * s,
                None,
            );
        }

        // 4. "+" New Tab button
        if layout.new_tab_rect.w > 0.0 {
            if pressed == HitTarget::NewTab {
                rt.FillRoundedRectangle(&layout.new_tab_rect.rounded(4.0 * s), &br_pressed);
            } else if hover == HitTarget::NewTab {
                rt.FillRoundedRectangle(&layout.new_tab_rect.rounded(4.0 * s), &br_title_hover);
            }
            let cx = layout.new_tab_rect.x + layout.new_tab_rect.w * 0.5;
            let cy = layout.new_tab_rect.y + layout.new_tab_rect.h * 0.5;
            let arm = 5.0 * s;
            let plus_br = if window_active { &br_fg } else { &br_muted };
            rt.DrawLine(
                Vector2 { X: cx - arm, Y: cy },
                Vector2 { X: cx + arm, Y: cy },
                plus_br,
                1.2 * s,
                None,
            );
            rt.DrawLine(
                Vector2 { X: cx, Y: cy - arm },
                Vector2 { X: cx, Y: cy + arm },
                plus_br,
                1.2 * s,
                None,
            );
        }

        // 5. Windows 11 Caption Buttons (Minimize, Maximize/Restore, Close)
        let cap_glyph = if window_active { &br_fg } else { &br_muted };
        // Minimize
        if pressed == HitTarget::CaptionMin {
            rt.FillRectangle(&layout.min_rect.d2d(), &br_pressed);
        } else if hover == HitTarget::CaptionMin {
            rt.FillRectangle(&layout.min_rect.d2d(), &br_title_hover);
        }
        {
            let cx = layout.min_rect.x + layout.min_rect.w * 0.5;
            let cy = layout.min_rect.y + layout.min_rect.h * 0.5;
            rt.DrawLine(
                Vector2 {
                    X: cx - 5.0 * s,
                    Y: cy.round() + 0.5,
                },
                Vector2 {
                    X: cx + 5.0 * s,
                    Y: cy.round() + 0.5,
                },
                cap_glyph,
                1.0 * s,
                None,
            );
        }
        // Maximize / Restore
        if pressed == HitTarget::CaptionMax {
            rt.FillRectangle(&layout.max_rect.d2d(), &br_pressed);
        } else if hover == HitTarget::CaptionMax {
            rt.FillRectangle(&layout.max_rect.d2d(), &br_title_hover);
        }
        {
            let cx = layout.max_rect.x + layout.max_rect.w * 0.5;
            let cy = layout.max_rect.y + layout.max_rect.h * 0.5;
            if maximized {
                let sz = 8.0 * s;
                let front = Rect::new(cx - sz * 0.5 - 1.0 * s, cy - sz * 0.5 + 1.0 * s, sz, sz);
                rt.DrawRoundedRectangle(&front.rounded(1.2 * s), cap_glyph, 1.0 * s, None);
                // Back corner L-shape
                let bx = front.x + 2.0 * s;
                let by = front.y - 2.0 * s;
                rt.DrawLine(
                    Vector2 { X: bx, Y: by },
                    Vector2 { X: bx + sz, Y: by },
                    cap_glyph,
                    1.0 * s,
                    None,
                );
                rt.DrawLine(
                    Vector2 { X: bx + sz, Y: by },
                    Vector2 {
                        X: bx + sz,
                        Y: by + sz,
                    },
                    cap_glyph,
                    1.0 * s,
                    None,
                );
            } else {
                let sz = 9.5 * s;
                let box_r = Rect::new(
                    (cx - sz * 0.5).round() + 0.5,
                    (cy - sz * 0.5).round() + 0.5,
                    sz,
                    sz,
                );
                rt.DrawRoundedRectangle(&box_r.rounded(1.2 * s), cap_glyph, 1.0 * s, None);
            }
        }
        // Close
        let close_hot = hover == HitTarget::CaptionClose || pressed == HitTarget::CaptionClose;
        if pressed == HitTarget::CaptionClose {
            rt.FillRectangle(&layout.close_rect.d2d(), &br_close_pressed);
        } else if hover == HitTarget::CaptionClose {
            rt.FillRectangle(&layout.close_rect.d2d(), &br_close_hover);
        }
        {
            let cx = layout.close_rect.x + layout.close_rect.w * 0.5;
            let cy = layout.close_rect.y + layout.close_rect.h * 0.5;
            let d = 4.6 * s;
            let cbr = if close_hot { &br_white } else { cap_glyph };
            rt.DrawLine(
                Vector2 {
                    X: cx - d,
                    Y: cy - d,
                },
                Vector2 {
                    X: cx + d,
                    Y: cy + d,
                },
                cbr,
                1.1 * s,
                None,
            );
            rt.DrawLine(
                Vector2 {
                    X: cx + d,
                    Y: cy - d,
                },
                Vector2 {
                    X: cx - d,
                    Y: cy + d,
                },
                cbr,
                1.1 * s,
                None,
            );
        }

        // 6. Menu Bar Row (File, Edit, View + Settings Gear)
        if layout.menu_h > 0.0 {
            rt.FillRectangle(
                &Rect::new(0.0, layout.title_h, layout.w, layout.menu_h).d2d(),
                &br_bar,
            );
            // Bottom hairline divider
            rt.DrawLine(
                Vector2 {
                    X: 0.0,
                    Y: layout.editor_top - 0.5,
                },
                Vector2 {
                    X: layout.w,
                    Y: layout.editor_top - 0.5,
                },
                &br_border,
                1.0,
                None,
            );
            for (i, mr) in layout.menu_rects.iter().enumerate() {
                let is_open = open_menu == Some(i);
                let is_hot = hover == HitTarget::Menu(i) || is_open;
                if pressed == HitTarget::Menu(i) || is_hot {
                    rt.FillRoundedRectangle(&mr.rounded(4.0 * s), &br_hover);
                }
                draw_text_aligned(
                    dw,
                    rt,
                    &menu_labels[i],
                    &fonts.menu,
                    *mr,
                    &br_fg,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                );
            }
            // Settings gear button on far right
            if pressed == HitTarget::SettingsButton {
                rt.FillRoundedRectangle(&layout.settings_rect.rounded(4.0 * s), &br_pressed);
            } else if hover == HitTarget::SettingsButton {
                rt.FillRoundedRectangle(&layout.settings_rect.rounded(4.0 * s), &br_hover);
            }
            draw_gear_icon(rt, layout.settings_rect, &br_fg, s);
        }
        Ok(())
    }
}

/// Draw a Windows 11 TabView active tab with rounded top corners and seamless inverted bottom fillets.
fn draw_win11_active_tab(
    d2: &ID2D1Factory,
    rt: &ID2D1HwndRenderTarget,
    tr: Rect,
    rad: f32,
    fill: &ID2D1SolidColorBrush,
    border: &ID2D1SolidColorBrush,
    s: f32,
) -> Result<()> {
    let fillet = (5.0 * s).min(rad);
    unsafe {
        let geo = d2.CreatePathGeometry()?;
        let sink = geo.Open()?;
        let left = tr.x;
        let right = tr.x + tr.w;
        let top = tr.y;
        let bot = tr.y + tr.h + 1.0;

        sink.BeginFigure(
            Vector2 {
                X: left - fillet,
                Y: bot,
            },
            D2D1_FIGURE_BEGIN_FILLED,
        );
        // Bottom-left outward fillet curve
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: Vector2 {
                X: left,
                Y: bot - fillet,
            },
            size: D2D_SIZE_F {
                width: fillet,
                height: fillet,
            },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        });
        // Left edge up to top-left corner
        sink.AddLine(Vector2 {
            X: left,
            Y: top + rad,
        });
        // Top-left rounded corner
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: Vector2 {
                X: left + rad,
                Y: top,
            },
            size: D2D_SIZE_F {
                width: rad,
                height: rad,
            },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        });
        // Top edge
        sink.AddLine(Vector2 {
            X: right - rad,
            Y: top,
        });
        // Top-right rounded corner
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: Vector2 {
                X: right,
                Y: top + rad,
            },
            size: D2D_SIZE_F {
                width: rad,
                height: rad,
            },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        });
        // Right edge down to bottom-right fillet
        sink.AddLine(Vector2 {
            X: right,
            Y: bot - fillet,
        });
        // Bottom-right outward fillet curve
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: Vector2 {
                X: right + fillet,
                Y: bot,
            },
            size: D2D_SIZE_F {
                width: fillet,
                height: fillet,
            },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        });
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close()?;
        rt.FillGeometry(&geo, fill, None);

        // Crisp continuous top + side outline along active tab curve
        let outline = d2.CreatePathGeometry()?;
        let osink = outline.Open()?;
        osink.BeginFigure(
            Vector2 {
                X: left + 0.5,
                Y: bot - fillet,
            },
            D2D1_FIGURE_BEGIN_HOLLOW,
        );
        osink.AddLine(Vector2 {
            X: left + 0.5,
            Y: top + rad,
        });
        osink.AddArc(&D2D1_ARC_SEGMENT {
            point: Vector2 {
                X: left + rad,
                Y: top + 0.5,
            },
            size: D2D_SIZE_F {
                width: rad,
                height: rad,
            },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        });
        osink.AddLine(Vector2 {
            X: right - rad,
            Y: top + 0.5,
        });
        osink.AddArc(&D2D1_ARC_SEGMENT {
            point: Vector2 {
                X: right - 0.5,
                Y: top + rad,
            },
            size: D2D_SIZE_F {
                width: rad,
                height: rad,
            },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        });
        osink.AddLine(Vector2 {
            X: right - 0.5,
            Y: bot - fillet,
        });
        osink.EndFigure(D2D1_FIGURE_END_OPEN);
        osink.Close()?;
        rt.DrawGeometry(&outline, border, 1.0, None);
        Ok(())
    }
}

/// Crisp geometric Settings gear icon (Win11 Fluent 16 DIP).
pub fn draw_gear_icon(rt: &ID2D1HwndRenderTarget, r: Rect, brush: &ID2D1SolidColorBrush, s: f32) {
    let cx = r.x + r.w * 0.5;
    let cy = r.y + r.h * 0.5;
    unsafe {
        // Outer ring
        rt.DrawEllipse(
            &D2D1_ELLIPSE {
                point: Vector2 { X: cx, Y: cy },
                radiusX: 5.0 * s,
                radiusY: 5.0 * s,
            },
            brush,
            1.25 * s,
            None,
        );
        // Inner hole
        rt.DrawEllipse(
            &D2D1_ELLIPSE {
                point: Vector2 { X: cx, Y: cy },
                radiusX: 2.1 * s,
                radiusY: 2.1 * s,
            },
            brush,
            1.15 * s,
            None,
        );
        // 8 crisp gear teeth
        for i in 0..8 {
            let a = (i as f32) * std::f32::consts::FRAC_PI_4;
            let (sin, cos) = a.sin_cos();
            rt.DrawLine(
                Vector2 {
                    X: cx + cos * 5.2 * s,
                    Y: cy + sin * 5.2 * s,
                },
                Vector2 {
                    X: cx + cos * 7.2 * s,
                    Y: cy + sin * 7.2 * s,
                },
                brush,
                1.5 * s,
                None,
            );
        }
    }
}

/// Draw crisp Windows 11 Status Bar.
pub fn paint_status_bar(
    dw: &IDWriteFactory,
    rt: &ID2D1HwndRenderTarget,
    layout: &ChromeLayout,
    fonts: &UiFonts,
    pal: &ThemePalette,
    status: &StatusData,
    hover: HitTarget,
) -> Result<()> {
    if layout.status_h <= 0.0 {
        return Ok(());
    }
    let s = layout.scale;
    unsafe {
        let br_bg = rt.CreateSolidColorBrush(&d2d_color(pal.status_bg), None)?;
        let br_border = rt.CreateSolidColorBrush(&d2d_color(pal.border), None)?;
        let br_fg = rt.CreateSolidColorBrush(&d2d_color(pal.fg_muted), None)?;
        let br_fg_hot = rt.CreateSolidColorBrush(&d2d_color(pal.fg), None)?;
        let br_hover = rt.CreateSolidColorBrush(&d2d_color(pal.hover), None)?;

        let bar = Rect::new(0.0, layout.editor_bottom, layout.w, layout.status_h);
        rt.FillRectangle(&bar.d2d(), &br_bg);
        rt.DrawLine(
            Vector2 {
                X: 0.0,
                Y: layout.editor_bottom + 0.5,
            },
            Vector2 {
                X: layout.w,
                Y: layout.editor_bottom + 0.5,
            },
            &br_border,
            1.0,
            None,
        );

        let draw_seg = |rect: Rect,
                        text: &str,
                        target: Option<HitTarget>,
                        align: DWRITE_TEXT_ALIGNMENT| {
            if rect.w <= 2.0 || text.is_empty() {
                return;
            }
            let hot = target.is_some() && target == Some(hover);
            if hot {
                rt.FillRoundedRectangle(&rect.inset(2.0 * s, 3.0 * s).rounded(4.0 * s), &br_hover);
            }
            let inner = rect.inset(8.0 * s, 0.0);
            draw_text_aligned(
                dw,
                rt,
                text,
                &fonts.status,
                inner,
                if hot { &br_fg_hot } else { &br_fg },
                align,
            );
        };
        let draw_div = |x: f32| {
            rt.DrawLine(
                Vector2 {
                    X: x.round() + 0.5,
                    Y: layout.editor_bottom + 7.0 * s,
                },
                Vector2 {
                    X: x.round() + 0.5,
                    Y: layout.h - 7.0 * s,
                },
                &br_border,
                1.0,
                None,
            );
        };

        draw_seg(
            layout.status_lncol,
            &status.line_col,
            Some(HitTarget::StatusLnCol),
            DWRITE_TEXT_ALIGNMENT_LEADING,
        );
        if layout.status_lncol.w > 0.0 && layout.status_chars.w > 0.0 {
            draw_div(if layout.rtl {
                layout.status_lncol.x
            } else {
                layout.status_lncol.x + layout.status_lncol.w
            });
        }
        draw_seg(
            layout.status_chars,
            &status.chars,
            None,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        );

        if let Some(notice) = &status.notice {
            let (left_end, right_start) = if layout.rtl {
                let l_anchor = if layout.status_mode.w > 0.0 {
                    layout.status_mode.x + layout.status_mode.w
                } else if layout.status_zoom.w > 0.0 {
                    layout.status_zoom.x + layout.status_zoom.w
                } else {
                    layout.status_enc.x + layout.status_enc.w
                };
                let r_anchor = if layout.status_chars.w > 0.0 {
                    layout.status_chars.x
                } else {
                    layout.status_lncol.x
                };
                (l_anchor + 8.0 * s, r_anchor - 8.0 * s)
            } else {
                let l_anchor = if layout.status_chars.w > 0.0 {
                    layout.status_chars.x + layout.status_chars.w
                } else {
                    layout.status_lncol.x + layout.status_lncol.w
                };
                let r_anchor = if layout.status_mode.w > 0.0 {
                    layout.status_mode.x
                } else if layout.status_zoom.w > 0.0 {
                    layout.status_zoom.x
                } else {
                    layout.status_enc.x
                };
                (l_anchor + 8.0 * s, r_anchor - 8.0 * s)
            };
            if right_start > left_end + 48.0 * s {
                draw_text(
                    rt,
                    notice,
                    &fonts.status,
                    Rect::new(
                        left_end,
                        layout.editor_bottom,
                        right_start - left_end,
                        layout.status_h,
                    ),
                    &br_fg,
                );
            }
        }

        if let Some(mode) = &status.mode_badge
            && layout.status_mode.w > 0.0
        {
            draw_seg(
                layout.status_mode,
                mode,
                Some(HitTarget::StatusMode),
                DWRITE_TEXT_ALIGNMENT_CENTER,
            );
            draw_div(if layout.rtl {
                layout.status_mode.x
            } else {
                layout.status_mode.x + layout.status_mode.w
            });
        }

        if layout.status_zoom.w > 0.0 {
            draw_seg(
                layout.status_zoom,
                &status.zoom,
                Some(HitTarget::StatusZoom),
                DWRITE_TEXT_ALIGNMENT_CENTER,
            );
            if layout.status_eol.w > 0.0 || layout.status_enc.w > 0.0 {
                draw_div(if layout.rtl {
                    layout.status_zoom.x
                } else {
                    layout.status_zoom.x + layout.status_zoom.w
                });
            }
        }
        if layout.status_eol.w > 0.0 {
            draw_seg(
                layout.status_eol,
                &status.line_ending,
                Some(HitTarget::StatusLineEnding),
                DWRITE_TEXT_ALIGNMENT_CENTER,
            );
            if layout.status_enc.w > 0.0 {
                draw_div(if layout.rtl {
                    layout.status_eol.x
                } else {
                    layout.status_eol.x + layout.status_eol.w
                });
            }
        }
        if layout.status_enc.w > 0.0 {
            draw_seg(
                layout.status_enc,
                &status.encoding,
                Some(HitTarget::StatusEncoding),
                DWRITE_TEXT_ALIGNMENT_CENTER,
            );
        }
        Ok(())
    }
}

/// Draw sleek Windows 11 Fluent overlay scrollbars (vertical + optional horizontal).
pub fn paint_scrollbars(
    rt: &ID2D1HwndRenderTarget,
    layout: &ChromeLayout,
    pal: &ThemePalette,
    hover: HitTarget,
    dragging_v: bool,
    dragging_h: bool,
) -> Result<()> {
    let s = layout.scale;
    unsafe {
        let br_track = rt.CreateSolidColorBrush(&d2d_color(pal.editor_bg), None)?;
        if layout.vscroll_track.w > 0.0 {
            rt.FillRectangle(&layout.vscroll_track.d2d(), &br_track);
            if layout.vscroll_thumb.h > 0.0 {
                let hot = dragging_v
                    || hover == HitTarget::VScrollThumb
                    || hover == HitTarget::VScrollTrack;
                let w_pill = if hot { 7.0 * s } else { 4.5 * s };
                let x_pill = layout.vscroll_thumb.x + (layout.vscroll_thumb.w - w_pill) * 0.5;
                let pill = Rect::new(
                    x_pill,
                    layout.vscroll_thumb.y + 2.0 * s,
                    w_pill,
                    (layout.vscroll_thumb.h - 4.0 * s).max(12.0 * s),
                );
                let color = if hot {
                    d2d_rgba(pal.scroll_thumb_hover, 0.92)
                } else {
                    d2d_rgba(pal.scroll_thumb, 0.58)
                };
                let br = rt.CreateSolidColorBrush(&color, None)?;
                rt.FillRoundedRectangle(&pill.rounded(w_pill * 0.5), &br);
            }
        }
        if layout.hscroll_track.h > 0.0 {
            rt.FillRectangle(&layout.hscroll_track.d2d(), &br_track);
            if layout.hscroll_thumb.w > 0.0 {
                let hot = dragging_h
                    || hover == HitTarget::HScrollThumb
                    || hover == HitTarget::HScrollTrack;
                let h_pill = if hot { 7.0 * s } else { 4.5 * s };
                let y_pill = layout.hscroll_thumb.y + (layout.hscroll_thumb.h - h_pill) * 0.5;
                let pill = Rect::new(
                    layout.hscroll_thumb.x + 2.0 * s,
                    y_pill,
                    (layout.hscroll_thumb.w - 4.0 * s).max(16.0 * s),
                    h_pill,
                );
                let color = if hot {
                    d2d_rgba(pal.scroll_thumb_hover, 0.92)
                } else {
                    d2d_rgba(pal.scroll_thumb, 0.58)
                };
                let br = rt.CreateSolidColorBrush(&color, None)?;
                rt.FillRoundedRectangle(&pill.rounded(h_pill * 0.5), &br);
            }
        }
        Ok(())
    }
}

/// Helper to create a DirectWrite format for a specific font family/size/weight/style (used in Settings live preview).
pub fn create_preview_format(
    dw: &IDWriteFactory,
    family: &str,
    size_pt: f32,
    weight: u16,
    italic: bool,
    dpi: u32,
) -> Result<IDWriteTextFormat> {
    let wfam = wide(family);
    let px = (size_pt * dpi.max(96) as f32 / 72.0).clamp(8.0, 64.0);
    unsafe {
        let fmt = dw.CreateTextFormat(
            PCWSTR(wfam.as_ptr()),
            None,
            DWRITE_FONT_WEIGHT(weight as i32),
            if italic {
                DWRITE_FONT_STYLE_ITALIC
            } else {
                DWRITE_FONT_STYLE_NORMAL
            },
            DWRITE_FONT_STRETCH_NORMAL,
            px,
            w!("en-US"),
        )?;
        let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
        let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
        Ok(fmt)
    }
}
