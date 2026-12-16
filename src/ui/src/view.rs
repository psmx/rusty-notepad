//! Virtualized DirectWrite / Direct2D editor canvas renderer.
//! Shares the window's `ID2D1HwndRenderTarget` for single-pass flicker-free Windows 11 rendering
//! while preserving O(visible lines) layout caching and 1-line incremental edits on huge files.
use super::*;
use crate::chrome::{Rect, UiFonts, draw_text, draw_text_aligned};
use crate::theme::{ThemePalette, d2d_color, d2d_rgba};
use std::collections::HashMap;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
        },
    },
    core::{BOOL, PCWSTR, Result, w},
};
use windows_numerics::Vector2;

struct Stop {
    x: f32,
    y: f32,
    col: u32,
}

struct Row {
    stops: Option<Vec<Stop>>,
    selection: Option<(u32, u32, Vec<DWRITE_HIT_TEST_METRICS>)>,
    layout: IDWriteTextLayout,
    valid: Revision,
    slice: LineViewportSlice,
    y: f32,
    x: f32,
    height: f32,
    width: f32,
    rtl: bool,
}

#[derive(PartialEq, Clone)]
struct Style {
    a: AppearanceSettings,
    wrap: bool,
    width: i32,
    dpi: u32,
    dir: ParagraphDirection,
}

pub struct EditorArea<'a> {
    pub marks: &'a tools::Marks,
    pub rect: Rect,
    pub dpi: u32,
    pub focused: bool,
    pub palette: ThemePalette,
    pub show_line_numbers: bool,
    pub find_matches: &'a [(u32, u32, u32, bool)], // (line, utf16_start, utf16_len, is_active)
}

pub struct View {
    pub(crate) dw: IDWriteFactory,
    pub(crate) d2: ID2D1Factory,
    target: Option<ID2D1HwndRenderTarget>,
    style: Option<Style>,
    font: Option<IDWriteTextFormat>,
    gutter_font: Option<IDWriteTextFormat>,
    rows: HashMap<u32, Row>,
    pub caret: Option<(i32, i32, i32)>,
    pub reveal: bool,
    pub blink: bool,
    pub scroll_x: f32,
    pub max_row_width: f32,
    pub scroll_y: f32,
    pub byte_scroll: Option<(u32, u32, u32)>,
    pub content_overflows_v: bool,
    pub page_rows: u32,
    pub horizontal_base: f32,
    pub advance: f32,
    pub md_content_height: f32,
    last_text_left: f32,
    doc: Option<DocumentId>,
    pub visible: u32,
    painted_frame: bool,
    #[cfg(test)]
    pub created: usize,
}

fn rect_f(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}

impl View {
    pub fn new() -> Result<Self> {
        unsafe {
            Ok(Self {
                dw: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
                d2: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                target: None,
                style: None,
                font: None,
                gutter_font: None,
                rows: HashMap::new(),
                caret: None,
                reveal: true,
                blink: true,
                scroll_x: 0.0,
                max_row_width: 0.0,
                scroll_y: 0.0,
                byte_scroll: None,
                content_overflows_v: false,
                page_rows: 1,
                horizontal_base: 0.,
                advance: 8.,
                md_content_height: 0.0,
                last_text_left: 16.0,
                doc: None,
                visible: 1,
                painted_frame: false,
                #[cfg(test)]
                created: 0,
            })
        }
    }

    pub fn invalidate_frame(&mut self) {
        self.painted_frame = false;
    }

    #[cfg(test)]
    pub fn has_frame(&self) -> bool {
        self.painted_frame
    }

    pub fn invalidate_device(&mut self) {
        self.painted_frame = false;
        self.target = None;
    }

    pub fn ensure_target(&mut self, hwnd: HWND, w: i32, h: i32) -> Result<ID2D1HwndRenderTarget> {
        let size = D2D_SIZE_U {
            width: w.max(1) as u32,
            height: h.max(1) as u32,
        };
        unsafe {
            if let Some(rt) = &self.target {
                if rt.GetPixelSize() != size {
                    rt.Resize(&size)?;
                }
                return Ok(rt.clone());
            }
            let rt = self.d2.CreateHwndRenderTarget(
                &D2D1_RENDER_TARGET_PROPERTIES {
                    dpiX: 96.0,
                    dpiY: 96.0,
                    ..Default::default()
                },
                &D2D1_HWND_RENDER_TARGET_PROPERTIES {
                    hwnd,
                    pixelSize: size,
                    presentOptions: D2D1_PRESENT_OPTIONS_NONE,
                },
            )?;
            self.target = Some(rt.clone());
            Ok(rt)
        }
    }

    pub fn hit(&self, s: &impl DocumentSnapshotReader, x: i32, y: i32) -> Option<ByteOffset> {
        let row = self.rows.values().min_by_key(|r| {
            ((r.y - y as f32).max(0.) + (y as f32 - r.y - r.height).max(0.)) as i32
        })?;
        if row.slice.doc_id != s.id() || row.valid != s.revision() {
            return None;
        }
        let (mut trail, mut inside, mut hit) = (
            BOOL::default(),
            BOOL::default(),
            DWRITE_HIT_TEST_METRICS::default(),
        );
        unsafe {
            row.layout
                .HitTestPoint(
                    x as f32 - row.x,
                    y as f32 - row.y,
                    &mut trail,
                    &mut inside,
                    &mut hit,
                )
                .ok()?;
        }
        let col = row.slice.slice_utf16_start
            + hit.textPosition
            + if trail.as_bool() { hit.length } else { 0 };
        let bias = if trail.as_bool() {
            MoveBias::Forward
        } else {
            MoveBias::Backward
        };
        let b = s.line_utf16_to_byte_biased(
            LineUtf16Pos {
                line: row.slice.line,
                col: LineUtf16Col(col),
            },
            bias,
        )?;
        Some(s.clamp_to_valid_caret(b, bias))
    }

    pub fn caret_content_x(&self) -> Option<f32> {
        self.caret
            .map(|(cx, _, _)| (cx as f32 - self.last_text_left + self.scroll_x).max(0.0))
    }

    pub fn pos_content_x(
        &mut self,
        s: &impl DocumentSnapshotReader,
        p: LineUtf16Pos,
    ) -> Option<f32> {
        if let Some(cx) = self.caret_content_x() {
            return Some(cx);
        }
        let style = self.style.clone()?;
        let row_ref = if let Some(r) = self.rows.get(&p.line.0)
            && r.valid == s.revision()
            && r.slice.doc_id == s.id()
        {
            None
        } else {
            let slice = s.line_viewport_slice(p.line, 0, MAX_LAYOUT_SLICE_BYTES)?;
            Some(self.create_row(slice, &style).ok()?)
        };
        let row = row_ref.as_ref().or_else(|| self.rows.get(&p.line.0))?;
        let base = row.slice.slice_utf16_start;
        let len = row.slice.utf16_text.len() as u32;
        let c = p.col.0.saturating_sub(base).min(len);
        let (mut x, mut y, mut hit) = (0.0f32, 0.0f32, DWRITE_HIT_TEST_METRICS::default());
        unsafe {
            row.layout
                .HitTestTextPosition(c, false, &mut x, &mut y, &mut hit)
                .ok()?;
        }
        Some(x.max(0.0))
    }

    pub fn hit_line_at_x(
        &mut self,
        s: &impl DocumentSnapshotReader,
        line: u32,
        content_x: f32,
        from_bottom: bool,
    ) -> Option<ByteOffset> {
        let style = self.style.clone()?;
        let row_ref = if let Some(r) = self.rows.get(&line)
            && r.valid == s.revision()
            && r.slice.doc_id == s.id()
        {
            None
        } else {
            let slice = s.line_viewport_slice(LineIndex(line), 0, MAX_LAYOUT_SLICE_BYTES)?;
            Some(self.create_row(slice, &style).ok()?)
        };
        let row = row_ref.as_ref().or_else(|| self.rows.get(&line))?;
        let y = if from_bottom {
            (row.height - 2.0).max(0.0)
        } else {
            1.0
        };
        let (mut trail, mut inside, mut hit) = (
            BOOL::default(),
            BOOL::default(),
            DWRITE_HIT_TEST_METRICS::default(),
        );
        unsafe {
            row.layout
                .HitTestPoint(content_x, y, &mut trail, &mut inside, &mut hit)
                .ok()?;
        }
        let col = row.slice.slice_utf16_start
            + hit.textPosition
            + if trail.as_bool() { hit.length } else { 0 };
        let bias = if trail.as_bool() {
            MoveBias::Forward
        } else {
            MoveBias::Backward
        };
        let b = s.line_utf16_to_byte_biased(
            LineUtf16Pos {
                line: row.slice.line,
                col: LineUtf16Col(col),
            },
            bias,
        )?;
        Some(s.clamp_to_valid_caret(b, bias))
    }

    pub fn adjacent(
        &mut self,
        s: &impl DocumentSnapshotReader,
        p: LineUtf16Pos,
        dx: i32,
        dy: i32,
        preferred_x: Option<f32>,
    ) -> Option<ByteOffset> {
        let r = self.rows.get_mut(&p.line.0)?;
        if r.valid != s.revision() || r.slice.doc_id != s.id() {
            return None;
        }
        let start = r.slice.slice_utf16_start;
        let local = p.col.0.checked_sub(start)?;
        if r.stops.is_none() {
            let mut clusters = vec![DWRITE_CLUSTER_METRICS::default(); r.slice.utf16_text.len()];
            if clusters.is_empty() {
                return None;
            }
            let mut n = 0;
            unsafe {
                r.layout
                    .GetClusterMetrics(Some(&mut clusters), &mut n)
                    .ok()?
            }
            let mut stops = Vec::with_capacity(n as usize + 1);
            let mut col = 0;
            for step in
                std::iter::once(0).chain(clusters[..n as usize].iter().map(|c| c.length as u32))
            {
                col += step;
                let (mut x, mut y, mut hit) = (0., 0., DWRITE_HIT_TEST_METRICS::default());
                unsafe {
                    r.layout
                        .HitTestTextPosition(col, false, &mut x, &mut y, &mut hit)
                        .ok()?
                }
                stops.push(Stop { col, x, y });
            }
            stops.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
            r.stops = Some(stops);
        }
        let stops = r.stops.as_ref()?;
        let i = stops.iter().position(|x| x.col == local)?;
        let here = &stops[i];
        let dest = if dy == 0 {
            let next = stops.get(i.checked_add_signed(dx as isize)?)?;
            if next.y != here.y {
                return None;
            }
            next
        } else {
            let aim_x = preferred_x.unwrap_or(here.x);
            let line = stops
                .iter()
                .filter(|v| (v.y - here.y) * dy as f32 > 0.)
                .min_by(|a, b| (a.y - here.y).abs().total_cmp(&(b.y - here.y).abs()))?
                .y;
            stops
                .iter()
                .filter(|v| v.y == line)
                .min_by(|a, b| (a.x - aim_x).abs().total_cmp(&(b.x - aim_x).abs()))?
        };
        let bias = if dest.col > local {
            MoveBias::Forward
        } else {
            MoveBias::Backward
        };
        let b = s.line_utf16_to_byte_biased(
            LineUtf16Pos {
                line: p.line,
                col: LineUtf16Col(start + dest.col),
            },
            bias,
        )?;
        Some(s.clamp_to_valid_caret(b, bias))
    }

    pub fn is_rtl(&self, line: u32) -> bool {
        self.rows.get(&line).is_some_and(|r| r.rtl)
    }

    fn create_row(&mut self, slice: LineViewportSlice, style: &Style) -> Result<Row> {
        let rtl = platform::rtl(style.dir, &slice.utf16_text);
        unsafe {
            let font = self.font.as_ref().expect("initialized format");
            font.SetReadingDirection(if rtl {
                DWRITE_READING_DIRECTION_RIGHT_TO_LEFT
            } else {
                DWRITE_READING_DIRECTION_LEFT_TO_RIGHT
            })?;
            let layout = self.dw.CreateTextLayout(
                &slice.utf16_text,
                font,
                style.width as f32,
                1_000_000.,
            )?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            #[cfg(test)]
            {
                self.created += 1;
            }
            Ok(Row {
                stops: None,
                selection: None,
                layout,
                valid: slice.revision,
                slice,
                y: 0.,
                x: 0.,
                height: metrics.height.ceil().max(1.),
                width: metrics.widthIncludingTrailingWhitespace.ceil(),
                rtl,
            })
        }
    }

    // Move by DirectWrite display rows, keeping only a bounded window of the
    // logical line. Looking behind the anchor also works across slice boundaries.
    pub fn step_rows(
        &mut self,
        s: &impl DocumentSnapshotReader,
        mut line: u32,
        mut col: u32,
        delta: i32,
    ) -> Option<(u32, u32)> {
        let style = self.style.clone()?;
        let back = delta < 0;
        let mut left = delta.unsigned_abs();
        while left > 0 {
            if back && col == 0 {
                if line == 0 {
                    break;
                }
                line -= 1;
                col = s
                    .byte_to_line_utf16(s.line_byte_range(LineIndex(line))?.end)?
                    .col
                    .0;
                if col == 0 {
                    left -= 1;
                    continue;
                }
            }
            let from = if back { col.saturating_sub(4096) } else { col };
            let slice = s.line_viewport_slice(LineIndex(line), from, MAX_LAYOUT_SLICE_BYTES)?;
            let start = slice.slice_utf16_start;
            let more = slice.slice_byte_end < s.line_byte_range(LineIndex(line))?.end;
            let row = self.create_row(slice, &style).ok()?;
            let mut count = 0;
            let mut metrics = vec![DWRITE_LINE_METRICS::default(); row.slice.utf16_text.len() + 1];
            unsafe {
                row.layout
                    .GetLineMetrics(Some(&mut metrics), &mut count)
                    .ok()?;
            }
            let mut at = start;
            let mut starts = Vec::new();
            for m in &metrics[..count as usize] {
                starts.push(at);
                at += m.length;
            }
            if back {
                starts.retain(|&v| v < col);
                let n = starts.len().min(left as usize);
                if n == 0 {
                    break;
                }
                col = starts[starts.len() - n];
                left -= n as u32;
            } else if let Some(&v) = starts.get(left as usize) {
                col = v;
                break;
            } else if more && at > col {
                // Re-layout the last partial row with the next slice.
                let last = *starts.last()?;
                if last > col {
                    col = last;
                    left -= count - 1;
                } else {
                    col = at;
                    left -= 1;
                }
            } else if line + 1 < s.line_count() {
                line += 1;
                col = 0;
                left -= count.max(1);
            } else {
                col = *starts.last()?;
                break;
            }
        }
        Some((line, col))
    }

    fn configure(&mut self, style: Style) -> Result<()> {
        if self.style.as_ref() == Some(&style) {
            return Ok(());
        }
        let a = &style.a;
        let size = (a.font_size_pt * style.dpi as f32 / 72. * a.zoom_percent as f32 / 100.).max(4.);
        let family = platform::wide(&a.font_family);
        unsafe {
            let f = self.dw.CreateTextFormat(
                PCWSTR(family.as_ptr()),
                None,
                DWRITE_FONT_WEIGHT(a.font_weight as i32),
                match a.font_style {
                    FontStyle::Normal => DWRITE_FONT_STYLE_NORMAL,
                    FontStyle::Italic => DWRITE_FONT_STYLE_ITALIC,
                    FontStyle::Oblique => DWRITE_FONT_STYLE_OBLIQUE,
                },
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("en-US"),
            )?;
            f.SetWordWrapping(if style.wrap {
                DWRITE_WORD_WRAPPING_WRAP
            } else {
                DWRITE_WORD_WRAPPING_NO_WRAP
            })?;
            self.font = Some(f);

            let gf = self.dw.CreateTextFormat(
                w!("Consolas"),
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                (size * 0.88).clamp(8.0, 24.0),
                w!("en-US"),
            )?;
            let _ = gf.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING);
            let _ = gf.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            self.gutter_font = Some(gf);
        }
        self.painted_frame = false;
        let wrap_turned_on = style.wrap && !self.style.as_ref().is_some_and(|s| s.wrap);
        self.style = Some(style);
        self.rows.clear();
        if wrap_turned_on {
            self.scroll_x = 0.;
        }
        Ok(())
    }

    /// Paint the text editor inside an already-started `ID2D1HwndRenderTarget` frame.
    pub fn paint_editor(
        &mut self,
        rt: &ID2D1HwndRenderTarget,
        area: &EditorArea<'_>,
        s: &impl DocumentSnapshotReader,
        tab: &mut Tab,
        cfg: &AppSettings,
    ) -> Result<()> {
        self.paint_editor_pass(rt, area, s, tab, cfg, 0)
    }

    fn paint_editor_pass(
        &mut self,
        rt: &ID2D1HwndRenderTarget,
        area: &EditorArea<'_>,
        s: &impl DocumentSnapshotReader,
        tab: &mut Tab,
        cfg: &AppSettings,
        pass: u8,
    ) -> Result<()> {
        if area.rect.w <= 1.0 || area.rect.h <= 1.0 {
            return Ok(());
        }
        let scale = area.dpi.max(96) as f32 / 96.0;
        let pad_x = (16.0 * scale).round();
        let pad_y = (12.0 * scale).round();
        let gutter_w = if area.show_line_numbers {
            let digits = s.line_count().max(1).to_string().len().max(3) as f32;
            ((digits * 8.5 + 22.0) * scale).round()
        } else {
            0.0
        };
        let text_left = area.rect.x + gutter_w + pad_x;
        self.last_text_left = text_left;
        let width = ((area.rect.w - gutter_w - pad_x * 2.0) as i32).max(1);
        let style = Style {
            a: cfg.appearance.clone(),
            wrap: cfg.editor.word_wrap,
            width,
            dpi: area.dpi,
            dir: tab.direction,
        };
        self.configure(style.clone())?;
        if self.doc != Some(s.id()) {
            self.doc = Some(s.id());
            self.rows.clear();
            self.scroll_x = if style.wrap { 0.0 } else { tab.scroll_x };
            self.scroll_y = if style.wrap { tab.scroll_y } else { 0.0 };
        }
        let pos = s.byte_to_line_utf16(tab.sel.active).unwrap_or_default();
        let anchor = s.byte_to_line_utf16(tab.sel.anchor).unwrap_or(pos);
        let active = pos.line.0;
        if !self.painted_frame && self.visible <= 1 {
            let approx_line_h =
                (cfg.appearance.font_size_pt * area.dpi.max(96) as f32 / 72.0 * 1.35).max(14.0);
            self.visible = ((area.rect.h - pad_y * 2.0) / approx_line_h)
                .floor()
                .max(1.0) as u32;
        }
        const SLICE_STEP: u32 = 4096;
        if self.reveal {
            if active < tab.top {
                tab.top = active;
                if style.wrap {
                    tab.offset = 0;
                    self.scroll_y = 0.;
                }
            } else if active >= tab.top + self.visible.max(1) {
                if style.wrap {
                    tab.offset = 0;
                    self.scroll_y = 0.;
                }
                if active == tab.top + self.visible.max(1) {
                    tab.top = tab.top.saturating_add(1);
                } else {
                    tab.top = active.saturating_sub(self.visible.saturating_sub(1) / 2);
                    if tab.top > active {
                        tab.top = active;
                    }
                }
            }
            if style.wrap && active != tab.top && pos.col.0 >= SLICE_STEP {
                tab.top = active;
                tab.offset = 0;
                self.scroll_y = 0.;
            }
            if (!style.wrap || active == tab.top)
                && (pos.col.0 < tab.offset
                    || pos.col.0.saturating_sub(tab.offset) >= SLICE_STEP
                    || pos.col.0 == 0 && tab.offset != 0)
            {
                tab.offset = if pos.col.0 < SLICE_STEP {
                    0
                } else {
                    pos.col.0.saturating_sub(256)
                };
                self.scroll_x = 0.;
                self.scroll_y = 0.;
            }
        }
        tab.top = tab.top.min(s.line_count().saturating_sub(1));
        if !style.wrap {
            self.scroll_y = 0.;
        }
        if tab.offset == 0 && pos.col.0 == 0 && self.reveal {
            self.scroll_y = 0.;
            self.scroll_x = 0.;
        }
        if style.wrap
            && self.reveal
            && active == tab.top
            && self.scroll_y > 0.
            && pos.col.0 == tab.offset
        {
            self.scroll_y = 0.;
        }
        let mut previous = std::mem::take(&mut self.rows);
        let top_y = area.rect.y + pad_y;
        let bot_y = area.rect.y + area.rect.h;
        let viewport = (bot_y - top_y).max(1.0);
        let mut y = top_y - self.scroll_y;
        let mut line = tab.top;
        let mut caret_local: Option<(f32, f32, f32)> = None;
        self.caret = None;
        self.max_row_width = width as f32;
        // Highlights and find boxes store row-local X so final scroll_x keeps them pixel-locked!
        let mut highlights: Vec<(f32, f32, f32, f32)> = Vec::new();
        let mut find_boxes: Vec<((f32, f32, f32, f32), bool)> = Vec::new();
        let mut laid_heights: Vec<(u32, f32)> = Vec::new();
        let (lo, hi) = if tab.sel.active < tab.sel.anchor {
            (pos, anchor)
        } else {
            (anchor, pos)
        };

        while y < bot_y && line < s.line_count() {
            let offset = if !style.wrap || line == tab.top {
                tab.offset
            } else {
                0
            };
            let mut old = previous
                .remove(&line)
                .filter(|r| r.slice.slice_utf16_start == offset);
            if let (Some(r), Some((before, after, changed))) = (&mut old, tab.local_edit)
                && r.valid == before
                && s.revision() == after
                && line != changed
            {
                r.valid = after;
            }
            let mut row = if old.as_ref().is_some_and(|r| r.valid == s.revision()) {
                old.take().unwrap()
            } else {
                let Some(slice) =
                    s.line_viewport_slice(LineIndex(line), offset, MAX_LAYOUT_SLICE_BYTES)
                else {
                    return Err(windows::core::Error::from_hresult(E_FAIL));
                };
                if let Some(mut r) = old.filter(|r| r.slice.utf16_text == slice.utf16_text) {
                    r.valid = slice.revision;
                    r.slice = slice;
                    r
                } else {
                    self.create_row(slice, &style)?
                }
            };
            self.max_row_width = self
                .max_row_width
                .max(row.width + gutter_w + 2. * pad_x + 4.);
            let base = row.slice.slice_utf16_start;
            let length = row.slice.utf16_text.len() as u32;

            if !style.wrap
                && row.slice.is_truncated_line
                && length > 0
                && let Some(end) = s
                    .line_byte_range(LineIndex(line))
                    .and_then(|r| s.byte_to_line_utf16(r.end))
            {
                if offset == 0 {
                    self.advance = (row.width / length as f32).max(1.);
                }
                self.max_row_width = self
                    .max_row_width
                    .max(end.col.0 as f32 * self.advance + gutter_w + 2. * pad_x + 16.);
            }
            if line == tab.top && style.wrap {
                // Clamp sub-line vertical offset to the actual height of the top line.
                let max_sy = (row.height - viewport).max(0.0);
                if self.scroll_y > max_sy {
                    self.scroll_y = max_sy;
                    y = top_y - self.scroll_y;
                }
            }
            if line == active && (base..=base + length).contains(&pos.col.0) {
                let c = pos.col.0.saturating_sub(base).min(length);
                let (mut x, mut cy, mut hit) = (0., 0., DWRITE_HIT_TEST_METRICS::default());
                unsafe {
                    row.layout
                        .HitTestTextPosition(c, false, &mut x, &mut cy, &mut hit)?;
                }
                let h = hit.height.max(1.);
                if self.reveal {
                    let span = (width as f32 - 4.0).max(0.0);
                    self.scroll_x = if style.wrap {
                        0.0
                    } else if x > self.scroll_x + span {
                        x - span * 0.75
                    } else if x < self.scroll_x {
                        (x - span * 0.25).max(0.0).min(x)
                    } else {
                        self.scroll_x
                    };
                    if line == tab.top {
                        let min_sy = (cy + h - viewport).max(0.0);
                        let new_sy = self.scroll_y.clamp(min_sy, cy);
                        if (new_sy - self.scroll_y).abs() > 0.5 {
                            self.scroll_y = new_sy;
                            y = top_y - self.scroll_y;
                        }
                    } else if y + cy + h > bot_y && pass < 2 {
                        // Smoothly scroll top_line just enough to reveal the active caret without jumping to top!
                        let need = (y + cy + h) - bot_y;
                        let mut freed = 0.0f32;
                        let mut new_top = tab.top;
                        for &(prev_line, prev_h) in &laid_heights {
                            new_top = prev_line + 1;
                            freed += prev_h;
                            if freed >= need {
                                break;
                            }
                        }
                        tab.top = new_top.min(active);
                        if style.wrap {
                            tab.offset = if tab.top == active { base } else { 0 };
                            self.scroll_y = 0.0;
                        }
                        self.rows.clear();
                        self.rows.insert(line, row);
                        return self.paint_editor_pass(rt, area, s, tab, cfg, pass + 1);
                    }
                }
                caret_local = Some((x, y + cy, h));
            }
            if line == tab.top {
                let mut metrics = DWRITE_TEXT_METRICS::default();
                unsafe {
                    row.layout.GetMetrics(&mut metrics)?;
                }
                let height = row.height / metrics.lineCount.max(1) as f32;
                self.page_rows = (((bot_y - top_y) / height) as u32).saturating_sub(1).max(1);
            }
            row.y = y;
            row.x = text_left - self.scroll_x;
            laid_heights.push((line, row.height));

            // Find match highlights on this visible line (binary-searched by line, row-local X)
            let mut mi = area.find_matches.partition_point(|m| m.0 < line);
            while let Some(&(mline, mstart, mlen, is_act)) = area.find_matches.get(mi) {
                if mline != line {
                    break;
                }
                mi += 1;
                if mlen == 0 {
                    continue;
                }
                let a = mstart.saturating_sub(base).min(length);
                let b = mstart.saturating_add(mlen).saturating_sub(base).min(length);
                if a < b {
                    let mut boxes = vec![DWRITE_HIT_TEST_METRICS::default(); (b - a) as usize + 2];
                    let mut n = 0;
                    if unsafe {
                        row.layout
                            .HitTestTextRange(a, b - a, 0.0, 0.0, Some(&mut boxes), &mut n)
                    }
                    .is_ok()
                    {
                        for bx in &boxes[..n as usize] {
                            find_boxes
                                .push(((bx.left, bx.top + row.y, bx.width, bx.height), is_act));
                        }
                    }
                }
            }

            // Selection highlights (consistent glyph-accurate rects + newline pill on blank/wrapped lines!)
            if !tab.sel.is_empty() && line >= lo.line.0 && line <= hi.line.0 {
                let a = if line == lo.line.0 {
                    lo.col.0.saturating_sub(base).min(length)
                } else {
                    0
                };
                let b = if line == hi.line.0 {
                    hi.col.0.saturating_sub(base).min(length)
                } else {
                    length
                };
                let mut last_end: Option<(f32, f32, f32)> = None;
                if a < b {
                    if row
                        .selection
                        .as_ref()
                        .is_none_or(|(from, to, _)| (*from, *to) != (a, b))
                    {
                        let mut boxes =
                            vec![DWRITE_HIT_TEST_METRICS::default(); (b - a) as usize + 2];
                        let mut n = 0;
                        unsafe {
                            row.layout.HitTestTextRange(
                                a,
                                b - a,
                                0.,
                                0.,
                                Some(&mut boxes),
                                &mut n,
                            )?
                        }
                        boxes.truncate(n as usize);
                        row.selection = Some((a, b, boxes));
                    }
                    if let Some((_, _, boxes)) = &row.selection {
                        for bx in boxes {
                            highlights.push((bx.left, bx.top + row.y, bx.width, bx.height));
                            last_end = Some((bx.left + bx.width, bx.top + row.y, bx.height));
                        }
                    }
                }
                // Highlight the selected line-break at the end of non-final lines (makes blank lines visible!)
                if line < hi.line.0 {
                    let nl_w = (8.0 * scale).round();
                    if let Some((ex, ey, eh)) = last_end {
                        highlights.push((ex, ey, nl_w, eh));
                    } else {
                        let ex = if row.rtl {
                            (width as f32 - nl_w).max(0.0)
                        } else {
                            0.0
                        };
                        highlights.push((ex, row.y, nl_w, row.height));
                    }
                }
            }
            y += row.height;
            self.rows.insert(line, row);
            line += 1;
        }

        let remaining = (bot_y - y).max(0.0);
        let last = self
            .rows
            .get(&line.saturating_sub(1))
            .map_or(20.0, |r| r.height);
        self.visible = (line - tab.top)
            .saturating_add((remaining / last) as u32)
            .max(1);
        if self.reveal && caret_local.is_none() && active != tab.top && pass < 2 {
            tab.top = active;
            if style.wrap {
                tab.offset = 0;
                self.scroll_y = 0.;
            }
            return self.paint_editor_pass(rt, area, s, tab, cfg, pass + 1);
        }
        self.horizontal_base = if style.wrap {
            0.
        } else {
            tab.offset as f32 * self.advance
        };
        // A physical-line scrollbar has no travel on a one-line document.
        // Use byte positions when the visible lines span more than a page.
        self.byte_scroll = None;
        if style.wrap
            && let Some(first) = self.rows.get(&tab.top)
            && (tab.offset > 0
                || self
                    .rows
                    .values()
                    .any(|r| r.height > bot_y - top_y || r.slice.is_truncated_line))
        {
            let total = s.byte_len().min(u32::MAX as u64) as u32;
            let top = first.slice.slice_byte_start.0 as u32;
            let page = ((first.slice.slice_byte_end.0 - first.slice.slice_byte_start.0) as f32
                * ((bot_y - top_y) / first.height).min(1.)) as u32;
            self.byte_scroll = Some((total, page.max(1).min(total.saturating_sub(1)), top));
        }
        self.content_overflows_v = y > bot_y + 1.0
            || line < s.line_count()
            || tab.top > 0
            || tab.offset > 0
            || self.scroll_y > 0.5;
        self.reveal = false;
        let row_origin_x = text_left - self.scroll_x;
        for row in self.rows.values_mut() {
            row.x = row_origin_x;
        }
        self.caret = caret_local
            .map(|(lx, cy, ch)| ((row_origin_x + lx) as i32, cy as i32, ch.ceil() as i32));
        tab.scroll_x = self.scroll_x;
        tab.scroll_y = self.scroll_y;

        let pal = area.palette;
        unsafe {
            let br_bg = rt.CreateSolidColorBrush(&d2d_color(pal.editor_bg), None)?;
            let br_fg = rt.CreateSolidColorBrush(&d2d_color(pal.fg), None)?;
            let br_sel = rt.CreateSolidColorBrush(
                &d2d_color(if area.focused {
                    pal.selection
                } else {
                    pal.selection_inactive
                }),
                None,
            )?;
            let br_match_act = rt.CreateSolidColorBrush(&d2d_color(pal.match_active), None)?;
            let br_match_oth = rt.CreateSolidColorBrush(&d2d_color(pal.match_other), None)?;
            let br_caret = rt.CreateSolidColorBrush(&d2d_color(pal.caret), None)?;
            let br_gutter = rt.CreateSolidColorBrush(&d2d_color(pal.gutter_fg), None)?;
            let br_border = rt.CreateSolidColorBrush(&d2d_color(pal.border), None)?;

            rt.PushAxisAlignedClip(&area.rect.d2d(), D2D1_ANTIALIAS_MODE_ALIASED);
            rt.FillRectangle(&area.rect.d2d(), &br_bg);

            // Optional line-number gutter
            if gutter_w > 0.0 {
                let g_right = area.rect.x + gutter_w;
                rt.DrawLine(
                    Vector2 {
                        X: g_right - 0.5,
                        Y: area.rect.y,
                    },
                    Vector2 {
                        X: g_right - 0.5,
                        Y: bot_y,
                    },
                    &br_border,
                    1.0,
                    None,
                );
                if let Some(gfmt) = &self.gutter_font {
                    for (&ln, row) in &self.rows {
                        let num = (ln + 1).to_string();
                        let nr = Rect::new(
                            area.rect.x + 4.0 * scale,
                            row.y,
                            gutter_w - 14.0 * scale,
                            row.height,
                        );
                        let br = if ln == active { &br_fg } else { &br_gutter };
                        draw_text(rt, &num, gfmt, nr, br);
                    }
                }
            }

            // Clip text region separately from gutter
            let text_clip = Rect::new(
                area.rect.x + gutter_w,
                area.rect.y,
                (area.rect.w - gutter_w).max(0.0),
                area.rect.h,
            );
            rt.PushAxisAlignedClip(&text_clip.d2d(), D2D1_ANTIALIAS_MODE_ALIASED);

            for &((bx, by, bw, bh), is_act) in &find_boxes {
                if !is_act {
                    rt.FillRectangle(&rect_f(row_origin_x + bx, by, bw, bh), &br_match_oth);
                }
            }
            for &(bx, by, bw, bh) in &highlights {
                rt.FillRectangle(&rect_f(row_origin_x + bx, by, bw, bh), &br_sel);
            }
            for &((bx, by, bw, bh), is_act) in &find_boxes {
                if is_act {
                    rt.FillRectangle(&rect_f(row_origin_x + bx, by, bw, bh), &br_match_act);
                }
            }

            for row in self.rows.values() {
                let start = row.slice.slice_utf16_start;
                let end = row.slice.utf16_text.len() as u32;
                let syntax = area.marks.syntax.iter().find(|m| m.line == row.slice.line);
                let clip = |from: u32, len: u32| {
                    let a = from.saturating_sub(start).min(end);
                    let b = from.saturating_add(len).saturating_sub(start).min(end);
                    DWRITE_TEXT_RANGE {
                        startPosition: a,
                        length: b - a,
                    }
                };
                if let Some(line_hl) = syntax {
                    for span in &line_hl.spans {
                        let rgb = match span.kind {
                            TokenKind::Keyword | TokenKind::Heading => {
                                if pal.dark {
                                    0xc586c0
                                } else {
                                    0x0000ff
                                }
                            }
                            TokenKind::String | TokenKind::Attribute => {
                                if pal.dark {
                                    0xce9178
                                } else {
                                    0xa31515
                                }
                            }
                            TokenKind::Comment => {
                                if pal.dark {
                                    0x6a9955
                                } else {
                                    0x008000
                                }
                            }
                            TokenKind::Number
                            | TokenKind::Function
                            | TokenKind::Type
                            | TokenKind::Tag => {
                                if pal.dark {
                                    0x4ec9b0
                                } else {
                                    0x267f99
                                }
                            }
                            _ => continue,
                        };
                        let range = clip(span.utf16_start, span.utf16_len);
                        if range.length != 0
                            && let Ok(brush) = rt.CreateSolidColorBrush(&d2d_color(rgb), None)
                        {
                            let _ = row.layout.SetDrawingEffect(&brush, range);
                        }
                    }
                }
                for d in area
                    .marks
                    .spelling
                    .iter()
                    .filter(|m| m.line == row.slice.line)
                {
                    let _ = row
                        .layout
                        .SetUnderline(true, clip(d.utf16_start, d.utf16_len));
                }
                rt.DrawTextLayout(
                    Vector2 { X: row.x, Y: row.y },
                    &row.layout,
                    &br_fg,
                    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                );
                if !area.marks.spelling.is_empty() {
                    let _ = row.layout.SetUnderline(
                        false,
                        DWRITE_TEXT_RANGE {
                            startPosition: 0,
                            length: end,
                        },
                    );
                }
                if syntax.is_some() {
                    let _ = row.layout.SetDrawingEffect(
                        None,
                        DWRITE_TEXT_RANGE {
                            startPosition: 0,
                            length: end,
                        },
                    );
                }
            }

            if area.focused
                && self.blink
                && let Some((x, y, h)) = self.caret
            {
                rt.FillRectangle(
                    &rect_f(x as f32, y as f32, (1.5 * scale).max(1.0), h as f32),
                    &br_caret,
                );
            }

            rt.PopAxisAlignedClip();
            rt.PopAxisAlignedClip();
        }
        self.painted_frame = true;
        Ok(())
    }

    /// Clean Direct2D Markdown preview matching Dark/Light theme.
    #[allow(clippy::too_many_arguments)]
    pub fn paint_markdown_preview(
        &mut self,
        rt: &ID2D1HwndRenderTarget,
        area: Rect,
        blocks: &[MarkdownPreviewBlock],
        fonts: &UiFonts,
        pal: &ThemePalette,
        scroll_y: f32,
        s: f32,
    ) -> Result<()> {
        unsafe {
            let br_bg = rt.CreateSolidColorBrush(&d2d_color(pal.editor_bg), None)?;
            let br_fg = rt.CreateSolidColorBrush(&d2d_color(pal.fg), None)?;
            let br_muted = rt.CreateSolidColorBrush(&d2d_color(pal.fg_muted), None)?;
            let br_accent = rt.CreateSolidColorBrush(&d2d_color(pal.accent), None)?;
            let br_code = rt.CreateSolidColorBrush(&d2d_color(pal.card_bg), None)?;
            let br_border = rt.CreateSolidColorBrush(&d2d_color(pal.border), None)?;

            rt.PushAxisAlignedClip(&area.d2d(), D2D1_ANTIALIAS_MODE_ALIASED);
            rt.FillRectangle(&area.d2d(), &br_bg);
            let pad_x = (36.0 * s).min(area.w * 0.08);
            let max_w = (780.0 * s).min((area.w - pad_x * 2.0).max(120.0));
            let x = area.x + ((area.w - max_w) * 0.5).max(pad_x);
            let mut y = area.y + 18.0 * s - scroll_y;

            // Subtle banner
            let banner = Rect::new(x, y, max_w, 26.0 * s);
            draw_text(
                rt,
                "Markdown Preview (Esc to return to editor)",
                &fonts.small,
                banner,
                &br_muted,
            );
            y += 32.0 * s;

            for block in blocks {
                let text = &block.plain_text;
                let kind_l = block.kind.to_ascii_lowercase();
                let (fmt, brush, pad_b, is_code) = if kind_l.contains("heading") {
                    (&fonts.heading, &br_accent, 14.0 * s, false)
                } else if kind_l.contains("code") {
                    (&fonts.body, &br_fg, 12.0 * s, true)
                } else if kind_l.contains("quote") {
                    (&fonts.body, &br_muted, 10.0 * s, false)
                } else {
                    (&fonts.body, &br_fg, 10.0 * s, false)
                };
                let utf16: Vec<u16> = text.encode_utf16().collect();
                if let Ok(layout) =
                    self.dw
                        .CreateTextLayout(&utf16, fmt, max_w - 20.0 * s, 10_000.0)
                {
                    let _ = layout.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
                    let mut m = DWRITE_TEXT_METRICS::default();
                    let _ = layout.GetMetrics(&mut m);
                    let bh = m.height.ceil().max(20.0 * s);
                    if y + bh >= area.y && y <= area.y + area.h {
                        if is_code {
                            let cr = Rect::new(x, y - 4.0 * s, max_w, bh + 12.0 * s);
                            rt.FillRoundedRectangle(&cr.rounded(6.0 * s), &br_code);
                            rt.DrawRoundedRectangle(&cr.rounded(6.0 * s), &br_border, 1.0, None);
                        }
                        rt.DrawTextLayout(
                            Vector2 {
                                X: x + if is_code { 10.0 * s } else { 0.0 },
                                Y: y,
                            },
                            &layout,
                            brush,
                            D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                        );
                    }
                    y += bh + pad_b;
                }
            }
            self.md_content_height = (y + scroll_y - area.y + 24.0 * s).max(0.0);
            if self.md_content_height > area.h + 4.0 {
                let sb_w = 5.0 * s;
                let sb_x = area.x + area.w - sb_w - 4.0 * s;
                let thumb_h = ((area.h / self.md_content_height) * area.h).clamp(28.0 * s, area.h);
                let max_scroll = (self.md_content_height - area.h).max(1.0);
                let frac = (scroll_y / max_scroll).clamp(0.0, 1.0);
                let ty = area.y + 4.0 * s + frac * (area.h - thumb_h - 8.0 * s);
                let br_sb = rt.CreateSolidColorBrush(&d2d_rgba(pal.scroll_thumb, 0.58), None)?;
                rt.FillRoundedRectangle(
                    &Rect::new(sb_x, ty, sb_w, thumb_h).rounded(sb_w * 0.5),
                    &br_sb,
                );
            }
            rt.PopAxisAlignedClip();
        }
        Ok(())
    }

    /// Clean Direct2D Print Preview (white paper page with soft drop shadow on workspace backdrop).
    pub fn paint_print_preview(
        &self,
        rt: &ID2D1HwndRenderTarget,
        area: Rect,
        book: &printing::Book,
        fonts: &UiFonts,
        pal: &ThemePalette,
        s: f32,
    ) -> Result<()> {
        unsafe {
            let br_bg = rt.CreateSolidColorBrush(&d2d_color(pal.settings_bg), None)?;
            let br_paper = rt.CreateSolidColorBrush(&d2d_color(0xffffff), None)?;
            let br_ink = rt.CreateSolidColorBrush(&d2d_color(0x111111), None)?;
            let br_ink_muted = rt.CreateSolidColorBrush(&d2d_color(0x555555), None)?;
            let br_shadow = rt.CreateSolidColorBrush(&d2d_rgba(0x000000, 0.25), None)?;
            let br_fg = rt.CreateSolidColorBrush(&d2d_color(pal.fg), None)?;

            rt.PushAxisAlignedClip(&area.d2d(), D2D1_ANTIALIAS_MODE_ALIASED);
            rt.FillRectangle(&area.d2d(), &br_bg);

            let top_lbl = format!(
                "Print Preview — Page {} of {}   (Left/Right or Wheel to turn pages, Esc to close)",
                book.page + 1,
                book.pages.len().max(1)
            );
            draw_text_aligned(
                &self.dw,
                rt,
                &top_lbl,
                &fonts.small,
                Rect::new(area.x, area.y + 8.0 * s, area.w, 24.0 * s),
                &br_fg,
                DWRITE_TEXT_ALIGNMENT_CENTER,
            );

            let avail_h = (area.h - 56.0 * s).max(100.0);
            let avail_w = (area.w - 64.0 * s).max(100.0);
            let aspect = book.aspect_ratio().clamp(0.4, 2.5);
            let (pw, ph) = if avail_w / avail_h > aspect {
                (avail_h * aspect, avail_h)
            } else {
                (avail_w, avail_w / aspect)
            };
            let px = area.x + (area.w - pw) * 0.5;
            let py = area.y + 38.0 * s + (avail_h - ph) * 0.5;
            let page_r = Rect::new(px, py, pw, ph);
            rt.FillRectangle(
                &Rect::new(px + 4.0 * s, py + 6.0 * s, pw, ph).d2d(),
                &br_shadow,
            );
            rt.FillRectangle(&page_r.d2d(), &br_paper);

            let wfam = platform::wide(book.font_family());
            if let Some(rows) = book.pages.get(book.page)
                && let Ok(pfmt) = self.dw.CreateTextFormat(
                    PCWSTR(wfam.as_ptr()),
                    None,
                    DWRITE_FONT_WEIGHT_NORMAL,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    (10.5 * (pw / 595.0)).clamp(5.0, 18.0),
                    w!("en-US"),
                )
            {
                let margin_x = pw * 0.08;
                let margin_y = ph * 0.08;
                let hf_r_w = pw - margin_x * 2.0;
                // Header & Footer
                let aligns = [
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_TEXT_ALIGNMENT_TRAILING,
                ];
                for (part, align) in book.header_parts(book.page).iter().zip(aligns) {
                    if !part.is_empty() {
                        draw_text_aligned(
                            &self.dw,
                            rt,
                            part,
                            &pfmt,
                            Rect::new(px + margin_x, py + margin_y * 0.35, hf_r_w, margin_y * 0.5),
                            &br_ink_muted,
                            align,
                        );
                    }
                }
                for (part, align) in book.footer_parts(book.page).iter().zip(aligns) {
                    if !part.is_empty() {
                        draw_text_aligned(
                            &self.dw,
                            rt,
                            part,
                            &pfmt,
                            Rect::new(
                                px + margin_x,
                                py + ph - margin_y * 0.85,
                                hf_r_w,
                                margin_y * 0.5,
                            ),
                            &br_ink_muted,
                            align,
                        );
                    }
                }
                let line_h = ((ph - margin_y * 2.0) / rows.len().max(40) as f32).max(8.0);
                for (i, u16_line) in rows.iter().enumerate() {
                    let ly = py + margin_y + i as f32 * line_h;
                    if ly > py + ph - margin_y {
                        break;
                    }
                    let lr = Rect::new(px + margin_x, ly, pw - margin_x * 2.0, line_h + 4.0);
                    rt.DrawText(
                        u16_line,
                        &pfmt,
                        &lr.d2d(),
                        &br_ink,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }
            }
            rt.PopAxisAlignedClip();
        }
        Ok(())
    }
}
