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
    scroll_y: f32,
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

    pub fn adjacent(
        &mut self,
        s: &impl DocumentSnapshotReader,
        p: LineUtf16Pos,
        dx: i32,
        dy: i32,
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
            let line = stops
                .iter()
                .filter(|v| (v.y - here.y) * dy as f32 > 0.)
                .min_by(|a, b| (a.y - here.y).abs().total_cmp(&(b.y - here.y).abs()))?
                .y;
            stops
                .iter()
                .filter(|v| v.y == line)
                .min_by(|a, b| (a.x - here.x).abs().total_cmp(&(b.x - here.x).abs()))?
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
        self.style = Some(style);
        self.rows.clear();
        self.scroll_x = 0.;
        self.scroll_y = 0.;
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
            self.scroll_x = 0.;
            self.scroll_y = 0.;
        }
        let pos = s.byte_to_line_utf16(tab.sel.active).unwrap_or_default();
        let anchor = s.byte_to_line_utf16(tab.sel.anchor).unwrap_or(pos);
        let active = pos.line.0;
        if self.reveal {
            if active < tab.top || active >= tab.top + self.visible.max(1) {
                tab.top = active.saturating_sub(self.visible.saturating_sub(1) / 2);
                if tab.top > active {
                    tab.top = active;
                }
            }
            if pos.col.0 < tab.offset
                || pos.col.0.saturating_sub(tab.offset) >= 768
                || pos.col.0 < 768 && tab.offset != 0
            {
                tab.offset = if pos.col.0 < 768 {
                    0
                } else {
                    pos.col.0.saturating_sub(128)
                };
                self.scroll_x = 0.;
                self.scroll_y = 0.;
            }
        }
        tab.top = tab.top.min(s.line_count().saturating_sub(1));
        if tab.offset == 0 && pos.col.0 == 0 && self.reveal {
            self.scroll_y = 0.;
            self.scroll_x = 0.;
        }
        let mut previous = std::mem::take(&mut self.rows);
        let top_y = area.rect.y + pad_y;
        let bot_y = area.rect.y + area.rect.h;
        let mut y = top_y;
        let mut line = tab.top;
        self.caret = None;
        self.max_row_width = width as f32;
        let mut highlights = Vec::new();
        let mut find_boxes = Vec::new();
        let (lo, hi) = if tab.sel.active < tab.sel.anchor {
            (pos, anchor)
        } else {
            (anchor, pos)
        };

        while y < bot_y && line < s.line_count() {
            let offset = if line == active { tab.offset } else { 0 };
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
                let Some(slice) = s.line_viewport_slice(
                    LineIndex(line),
                    offset,
                    if width <= 2200 {
                        4096
                    } else {
                        MAX_LAYOUT_SLICE_BYTES
                    },
                ) else {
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
            self.max_row_width = self.max_row_width.max(row.width + 48.0 * scale);
            let base = row.slice.slice_utf16_start;
            let length = row.slice.utf16_text.len() as u32;

            if line == active {
                let c = pos.col.0.saturating_sub(base).min(length);
                let (mut x, mut cy, mut hit) = (0., 0., DWRITE_HIT_TEST_METRICS::default());
                unsafe {
                    row.layout
                        .HitTestTextPosition(c, false, &mut x, &mut cy, &mut hit)?;
                }
                let h = hit.height.max(1.);
                if self.reveal {
                    let viewport = (area.rect.h - pad_y * 2.0).max(1.0);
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
                    self.scroll_y = self.scroll_y.clamp(cy - (viewport - h).max(0.0), cy);
                    if y + cy - self.scroll_y + h > bot_y && line != tab.top {
                        tab.top = line;
                        self.rows.clear();
                        self.rows.insert(line, row);
                        return self.paint_editor(rt, area, s, tab, cfg);
                    }
                }
                y -= self.scroll_y;
                self.caret = Some((
                    (text_left + x - self.scroll_x) as i32,
                    (y + cy) as i32,
                    h.ceil() as i32,
                ));
            }
            row.y = y;
            row.x = text_left - self.scroll_x;

            // Find match highlights on this visible line
            for &(mline, mstart, mlen, is_act) in area.find_matches {
                if mline != line || mlen == 0 {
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
                            find_boxes.push((
                                rect_f(bx.left + row.x, bx.top + row.y, bx.width, bx.height),
                                is_act,
                            ));
                        }
                    }
                }
            }

            // Selection highlights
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
                if a == 0 && b == length && line != active {
                    highlights.push(rect_f(text_left, y, width as f32, row.height));
                } else if a < b {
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
                            highlights.push(rect_f(
                                bx.left + row.x,
                                bx.top + row.y,
                                bx.width,
                                bx.height,
                            ));
                        }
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
        if self.reveal && self.caret.is_none() && active != tab.top {
            tab.top = active;
            return self.paint_editor(rt, area, s, tab, cfg);
        }
        self.reveal = false;
        for row in self.rows.values_mut() {
            row.x = text_left - self.scroll_x;
        }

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

            for &(b, is_act) in &find_boxes {
                if !is_act {
                    rt.FillRectangle(&b, &br_match_oth);
                }
            }
            for b in highlights {
                rt.FillRectangle(&b, &br_sel);
            }
            for &(b, is_act) in &find_boxes {
                if is_act {
                    rt.FillRectangle(&b, &br_match_act);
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
        &self,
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
                "Markdown Preview (Press Esc to return to editor)",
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
            let aspect = 210.0 / 297.0;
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

            if let Some(rows) = book.pages.get(book.page)
                && let Ok(pfmt) = self.dw.CreateTextFormat(
                    w!("Consolas"),
                    None,
                    DWRITE_FONT_WEIGHT_NORMAL,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    (10.5 * (pw / 595.0)).clamp(5.0, 18.0),
                    w!("en-US"),
                )
            {
                let margin_x = pw * 0.08;
                let margin_y = ph * 0.07;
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
