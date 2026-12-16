//! Pure-Rust Direct2D Fluent interactive overlays:
//! - Single-line Fluent TextBox (with mouse caret/selection, double-click word select, undo/redo, RTL)
//! - Floating Windows 11 Find & Replace Card (full RTL mirroring, BiDi-safe `.*`, regex error badge)
//! - Localized Modal Fluent Dialogs (Go to line, Save confirmation, Alert, About, Update available)
//! - Full In-Window Windows 11 Notepad Settings Page (drag-scrollable, RTL-mirrored, Language switcher,
//!   Theme, Font + Live Preview, Word wrap, Status bar, Session/Clear, Proofing, Developer, Updates, Reset)
use crate::chrome::{Rect, UiFonts, create_preview_format, draw_text, draw_text_aligned};
use crate::contracts::*;
use crate::platform;
use crate::theme::{ThemePalette, d2d_color, d2d_rgba};
use windows::{
    Win32::Graphics::{Direct2D::*, DirectWrite::*},
    core::{BOOL, Result},
};
use windows_numerics::Vector2;

/// Self-contained Fluent single-line text input (pure Rust, zero Win32 child EDIT).
#[derive(Clone, Debug, Default)]
pub struct TextBox {
    pub text: String,
    pub caret: usize,  // UTF-8 byte offset
    pub anchor: usize, // UTF-8 byte offset
    undo_stack: Vec<(String, usize, usize)>,
    redo_stack: Vec<(String, usize, usize)>,
}

impl TextBox {
    fn snapshot(&mut self) {
        let state = (self.text.clone(), self.caret, self.anchor);
        if self.undo_stack.last() != Some(&state) {
            self.undo_stack.push(state);
            if self.undo_stack.len() > 48 {
                self.undo_stack.remove(0);
            }
        }
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) -> bool {
        let Some((t, c, a)) = self.undo_stack.pop() else {
            return false;
        };
        self.redo_stack
            .push((self.text.clone(), self.caret, self.anchor));
        self.text = t;
        self.caret = c.min(self.text.len());
        self.anchor = a.min(self.text.len());
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some((t, c, a)) = self.redo_stack.pop() else {
            return false;
        };
        self.undo_stack
            .push((self.text.clone(), self.caret, self.anchor));
        self.text = t;
        self.caret = c.min(self.text.len());
        self.anchor = a.min(self.text.len());
        true
    }

    pub fn set(&mut self, value: &str) {
        if self.text != value {
            self.snapshot();
        }
        self.text.clear();
        self.text.push_str(value);
        self.caret = self.text.len();
        self.anchor = self.caret;
    }

    pub fn clear(&mut self) {
        if !self.text.is_empty() {
            self.snapshot();
            self.text.clear();
            self.caret = 0;
            self.anchor = 0;
        }
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.text.len();
    }

    pub fn selection_range(&self) -> std::ops::Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }

    pub fn selected_str(&self) -> &str {
        &self.text[self.selection_range()]
    }

    pub fn insert(&mut self, s: &str) {
        let r = self.selection_range();
        let clean: String = s.chars().filter(|c| *c != '\r' && *c != '\n').collect();
        if r.is_empty() && clean.is_empty() {
            return;
        }
        self.snapshot();
        self.text.replace_range(r.clone(), &clean);
        self.caret = r.start + clean.len();
        self.anchor = self.caret;
    }

    pub fn backspace(&mut self, ctrl: bool) {
        let r = self.selection_range();
        if !r.is_empty() {
            self.snapshot();
            self.text.replace_range(r.clone(), "");
            self.caret = r.start;
            self.anchor = r.start;
            return;
        }
        if self.caret == 0 {
            return;
        }
        self.snapshot();
        let target = if ctrl {
            prev_word_byte(&self.text, self.caret)
        } else {
            prev_char_byte(&self.text, self.caret)
        };
        self.text.replace_range(target..self.caret, "");
        self.caret = target;
        self.anchor = target;
    }

    pub fn delete(&mut self, ctrl: bool) {
        let r = self.selection_range();
        if !r.is_empty() {
            self.snapshot();
            self.text.replace_range(r.clone(), "");
            self.caret = r.start;
            self.anchor = r.start;
            return;
        }
        if self.caret >= self.text.len() {
            return;
        }
        self.snapshot();
        let target = if ctrl {
            next_word_byte(&self.text, self.caret)
        } else {
            next_char_byte(&self.text, self.caret)
        };
        self.text.replace_range(self.caret..target, "");
    }

    pub fn move_left(&mut self, shift: bool, ctrl: bool) {
        if !shift && self.caret != self.anchor {
            self.caret = self.selection_range().start;
            self.anchor = self.caret;
            return;
        }
        self.caret = if ctrl {
            prev_word_byte(&self.text, self.caret)
        } else {
            prev_char_byte(&self.text, self.caret)
        };
        if !shift {
            self.anchor = self.caret;
        }
    }

    pub fn move_right(&mut self, shift: bool, ctrl: bool) {
        if !shift && self.caret != self.anchor {
            self.caret = self.selection_range().end;
            self.anchor = self.caret;
            return;
        }
        self.caret = if ctrl {
            next_word_byte(&self.text, self.caret)
        } else {
            next_char_byte(&self.text, self.caret)
        };
        if !shift {
            self.anchor = self.caret;
        }
    }

    pub fn move_home(&mut self, shift: bool) {
        self.caret = 0;
        if !shift {
            self.anchor = 0;
        }
    }

    pub fn move_end(&mut self, shift: bool) {
        self.caret = self.text.len();
        if !shift {
            self.anchor = self.caret;
        }
    }

    pub fn select_word_at(&mut self, byte_idx: usize) {
        if self.text.is_empty() {
            self.caret = 0;
            self.anchor = 0;
            return;
        }
        let classify = |c: char| -> u8 {
            if c.is_whitespace() {
                0
            } else if c.is_alphanumeric() || c == '_' {
                1
            } else {
                2
            }
        };
        let mut idx = byte_idx.min(self.text.len());
        while idx > 0 && !self.text.is_char_boundary(idx) {
            idx -= 1;
        }
        if idx == self.text.len() {
            idx = prev_char_byte(&self.text, idx);
        }
        let Some(ch) = self.text[idx..].chars().next() else {
            return;
        };
        let kind = classify(ch);
        let mut start = idx;
        for (i, c) in self.text[..idx].char_indices().rev() {
            if classify(c) != kind {
                break;
            }
            start = i;
        }
        let mut end = idx + ch.len_utf8();
        for (i, c) in self.text[end..].char_indices() {
            if classify(c) != kind {
                break;
            }
            end = idx + ch.len_utf8() + i + c.len_utf8();
        }
        self.anchor = start;
        self.caret = end;
    }

    fn inner_rect(rect: Rect, s: f32, left_pad: f32, right_pad: f32) -> Rect {
        Rect::new(
            rect.x + 8.0 * s + left_pad,
            rect.y + 2.0 * s,
            (rect.w - 16.0 * s - left_pad - right_pad).max(1.0),
            (rect.h - 4.0 * s).max(1.0),
        )
    }

    /// Build a consistent DirectWrite layout and horizontal origin shared by painting and hit-testing.
    fn build_layout(
        &self,
        dw: &IDWriteFactory,
        inner: Rect,
        fonts: &UiFonts,
        s: f32,
        rtl_ui: bool,
    ) -> Option<(IDWriteTextLayout, f32, f32)> {
        let utf16: Vec<u16> = self.text.encode_utf16().collect();
        let text_is_rtl = platform::rtl(ParagraphDirection::Auto, &utf16);
        let layout_w = 10_000.0f32;
        unsafe {
            // Always use LTR base format with explicit reading direction on layout so
            // DWRITE_TEXT_ALIGNMENT_LEADING maps to x=0..text_w cleanly without a 10,000px jump!
            let layout = dw
                .CreateTextLayout(&utf16, &fonts.body_ltr, layout_w, inner.h)
                .ok()?;
            let _ = layout.SetReadingDirection(if text_is_rtl {
                DWRITE_READING_DIRECTION_RIGHT_TO_LEFT
            } else {
                DWRITE_READING_DIRECTION_LEFT_TO_RIGHT
            });
            let _ = layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
            let _ = layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            let mut m = DWRITE_TEXT_METRICS::default();
            let _ = layout.GetMetrics(&mut m);
            let text_w = m.widthIncludingTrailingWhitespace;
            let caret_u16 = self.text[..self.caret.min(self.text.len())]
                .encode_utf16()
                .count() as u32;
            let (mut cx, mut cy, mut hm) = (0.0f32, 0.0f32, DWRITE_HIT_TEST_METRICS::default());
            let _ = layout.HitTestTextPosition(caret_u16, false, &mut cx, &mut cy, &mut hm);

            // DirectWrite places RTL leading text at the right edge of layout_w (m.left..layout_w).
            // Normalize into natural 0..text_w coordinates so scroll and alignment are exact!
            let norm_origin = if text_is_rtl { layout_w - text_w } else { 0.0 };
            let local_cx = cx - norm_origin;
            let base_x = if text_w <= inner.w - 4.0 * s {
                if text_is_rtl || (rtl_ui && self.text.is_empty()) {
                    inner.x + inner.w - text_w - 2.0 * s
                } else {
                    inner.x
                }
            } else if local_cx > inner.w - 8.0 * s {
                inner.x - (local_cx - (inner.w - 12.0 * s))
            } else if local_cx < 0.0 {
                inner.x - local_cx
            } else {
                inner.x
            };
            let draw_x = base_x - norm_origin;
            Some((layout, draw_x, cx))
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn hit_test_x(
        &self,
        dw: &IDWriteFactory,
        rect: Rect,
        fonts: &UiFonts,
        s: f32,
        left_pad: f32,
        right_pad: f32,
        rtl_ui: bool,
        px: f32,
    ) -> usize {
        if self.text.is_empty() {
            return 0;
        }
        let inner = Self::inner_rect(rect, s, left_pad, right_pad);
        let Some((layout, draw_x, _)) = self.build_layout(dw, inner, fonts, s, rtl_ui) else {
            return self.text.len();
        };
        let (mut trail, mut inside, mut hm) = (
            BOOL::default(),
            BOOL::default(),
            DWRITE_HIT_TEST_METRICS::default(),
        );
        unsafe {
            if layout
                .HitTestPoint(px - draw_x, inner.h * 0.5, &mut trail, &mut inside, &mut hm)
                .is_err()
            {
                return self.text.len();
            }
        }
        let target_u16 = hm.textPosition + if trail.as_bool() { hm.length } else { 0 };
        utf16_offset_to_utf8(&self.text, target_u16 as usize)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &self,
        dw: &IDWriteFactory,
        rt: &ID2D1HwndRenderTarget,
        rect: Rect,
        placeholder: &str,
        fonts: &UiFonts,
        pal: &ThemePalette,
        focused: bool,
        blink: bool,
        s: f32,
        rtl_ui: bool,
    ) -> Result<()> {
        self.paint_ex(
            dw,
            rt,
            rect,
            placeholder,
            fonts,
            pal,
            focused,
            blink,
            s,
            0.0,
            0.0,
            rtl_ui,
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paint_ex(
        &self,
        dw: &IDWriteFactory,
        rt: &ID2D1HwndRenderTarget,
        rect: Rect,
        placeholder: &str,
        fonts: &UiFonts,
        pal: &ThemePalette,
        focused: bool,
        blink: bool,
        s: f32,
        left_pad: f32,
        right_pad: f32,
        rtl_ui: bool,
        error_outline: bool,
    ) -> Result<()> {
        unsafe {
            let br_bg = rt.CreateSolidColorBrush(&d2d_color(pal.input_bg), None)?;
            let br_border = rt.CreateSolidColorBrush(
                &d2d_color(if error_outline {
                    pal.error_fg
                } else {
                    pal.border_strong
                }),
                None,
            )?;
            let br_accent = rt.CreateSolidColorBrush(
                &d2d_color(if error_outline {
                    pal.error_fg
                } else {
                    pal.accent
                }),
                None,
            )?;
            let br_fg = rt.CreateSolidColorBrush(&d2d_color(pal.fg), None)?;
            let br_muted = rt.CreateSolidColorBrush(&d2d_color(pal.fg_muted), None)?;
            let br_sel = rt.CreateSolidColorBrush(&d2d_color(pal.selection), None)?;
            let br_caret = rt.CreateSolidColorBrush(&d2d_color(pal.caret), None)?;

            rt.FillRoundedRectangle(&rect.rounded(4.0 * s), &br_bg);
            rt.DrawRoundedRectangle(&rect.rounded(4.0 * s), &br_border, 1.0, None);

            if focused {
                rt.FillRectangle(
                    &Rect::new(
                        rect.x + 2.0 * s,
                        rect.y + rect.h - 2.0 * s,
                        (rect.w - 4.0 * s).max(0.0),
                        2.0 * s,
                    )
                    .d2d(),
                    &br_accent,
                );
            }

            let inner = Self::inner_rect(rect, s, left_pad, right_pad);
            rt.PushAxisAlignedClip(&inner.d2d(), D2D1_ANTIALIAS_MODE_ALIASED);
            if self.text.is_empty() {
                draw_text(rt, placeholder, &fonts.body, inner, &br_muted);
                if focused && blink {
                    let cy = inner.y + 3.0 * s;
                    let cx = if rtl_ui {
                        inner.x + inner.w - (2.0 * s).max(1.5)
                    } else {
                        inner.x
                    };
                    rt.FillRectangle(
                        &Rect::new(cx, cy, (1.5 * s).max(1.0), (inner.h - 6.0 * s).max(8.0)).d2d(),
                        &br_caret,
                    );
                }
            } else if let Some((layout, draw_x, cx)) =
                self.build_layout(dw, inner, fonts, s, rtl_ui)
            {
                let sel = self.selection_range();
                if !sel.is_empty() {
                    let a = self.text[..sel.start].encode_utf16().count() as u32;
                    let b = self.text[..sel.end].encode_utf16().count() as u32;
                    let mut boxes = vec![DWRITE_HIT_TEST_METRICS::default(); (b - a) as usize + 2];
                    let mut n = 0;
                    if layout
                        .HitTestTextRange(a, b - a, 0.0, 0.0, Some(&mut boxes), &mut n)
                        .is_ok()
                    {
                        for bx in &boxes[..n as usize] {
                            rt.FillRectangle(
                                &Rect::new(
                                    draw_x + bx.left,
                                    inner.y + 3.0 * s,
                                    bx.width.max(1.0),
                                    (inner.h - 6.0 * s).max(8.0),
                                )
                                .d2d(),
                                &br_sel,
                            );
                        }
                    }
                }
                rt.DrawTextLayout(
                    Vector2 {
                        X: draw_x,
                        Y: inner.y,
                    },
                    &layout,
                    &br_fg,
                    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                );
                if focused && blink {
                    rt.FillRectangle(
                        &Rect::new(
                            draw_x + cx,
                            inner.y + 3.0 * s,
                            (1.5 * s).max(1.0),
                            (inner.h - 6.0 * s).max(8.0),
                        )
                        .d2d(),
                        &br_caret,
                    );
                }
            }
            rt.PopAxisAlignedClip();
        }
        Ok(())
    }
}

fn utf16_offset_to_utf8(s: &str, target_u16: usize) -> usize {
    let mut u16_acc = 0usize;
    for (byte_idx, ch) in s.char_indices() {
        if u16_acc >= target_u16 {
            return byte_idx;
        }
        u16_acc += ch.len_utf16();
    }
    s.len()
}

fn prev_char_byte(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    if idx == 0 {
        return 0;
    }
    idx -= 1;
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn next_char_byte(s: &str, mut idx: usize) -> usize {
    if idx >= s.len() {
        return s.len();
    }
    idx += 1;
    while idx < s.len() && !s.is_char_boundary(idx) {
        idx += 1;
    }
    idx
}

fn prev_word_byte(s: &str, idx: usize) -> usize {
    let prefix = &s[..idx.min(s.len())];
    let mut it = prefix.char_indices().rev().peekable();
    while it.peek().is_some_and(|(_, c)| c.is_whitespace()) {
        it.next();
    }
    let Some((_, first)) = it.peek().copied() else {
        return 0;
    };
    let word = first.is_alphanumeric() || first == '_';
    let mut last = 0;
    for (i, c) in it {
        let same = (c.is_alphanumeric() || c == '_') == word && !c.is_whitespace();
        if !same {
            return last;
        }
        last = i;
    }
    0
}

fn next_word_byte(s: &str, idx: usize) -> usize {
    let start = idx.min(s.len());
    let suffix = &s[start..];
    let mut it = suffix.char_indices().peekable();
    let Some((_, first)) = it.peek().copied() else {
        return s.len();
    };
    let word = first.is_alphanumeric() || first == '_';
    while let Some((_, c)) = it.peek().copied() {
        if c.is_whitespace() || (c.is_alphanumeric() || c == '_') != word {
            break;
        }
        it.next();
    }
    while let Some((_, c)) = it.peek().copied() {
        if !c.is_whitespace() {
            break;
        }
        it.next();
    }
    it.peek().map_or(s.len(), |(i, _)| start + *i)
}

// ============================================================================
// Floating Windows 11 Find & Replace Bar
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FindFocus {
    FindInput,
    ReplaceInput,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FindHit {
    None,
    Card,
    ToggleReplace,
    FindInput,
    ClearFind,
    ReplaceInput,
    FindNext,
    FindPrev,
    ToggleCase,
    ToggleWholeWord,
    ToggleRegex,
    ToggleWrap,
    ReplaceOne,
    ReplaceAll,
    Close,
}

#[derive(Clone, Debug)]
pub struct FindBarState {
    pub open: bool,
    pub show_replace: bool,
    pub focus: FindFocus,
    pub find_box: TextBox,
    pub replace_box: TextBox,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub wrap_around: bool,
    pub match_index: Option<usize>,
    pub match_total: usize,
    pub match_truncated: bool,
    pub not_found: bool,
    pub regex_error: bool,
    pub hover: FindHit,
    pub pressed: FindHit,
}

impl Default for FindBarState {
    fn default() -> Self {
        Self {
            open: false,
            show_replace: false,
            focus: FindFocus::FindInput,
            find_box: TextBox::default(),
            replace_box: TextBox::default(),
            case_sensitive: false,
            whole_word: false,
            regex: false,
            wrap_around: true,
            match_index: None,
            match_total: 0,
            match_truncated: false,
            not_found: false,
            regex_error: false,
            hover: FindHit::None,
            pressed: FindHit::None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FindBarLayout {
    pub card: Rect,
    pub toggle_replace: Rect,
    pub find_input: Rect,
    pub clear_find: Rect,
    pub count_rect: Rect,
    pub btn_next: Rect,
    pub btn_prev: Rect,
    pub btn_close: Rect,
    pub opt_case: Rect,
    pub opt_word: Rect,
    pub opt_regex: Rect,
    pub opt_wrap: Rect,
    pub replace_input: Rect,
    pub btn_replace: Rect,
    pub btn_replace_all: Rect,
}

impl FindBarState {
    pub fn build_query(&self, backwards: bool) -> SearchQuery {
        SearchQuery {
            pattern: self.find_box.text.clone(),
            mode: if self.regex {
                SearchMode::Regex { timeout_ms: 750 }
            } else {
                SearchMode::PlainText
            },
            case_sensitive: self.case_sensitive,
            whole_word: self.whole_word,
            wrap_around: self.wrap_around,
            direction: if backwards {
                SearchDirection::Backward
            } else {
                SearchDirection::Forward
            },
        }
    }

    pub fn active_box_mut(&mut self) -> &mut TextBox {
        match self.focus {
            FindFocus::FindInput => &mut self.find_box,
            FindFocus::ReplaceInput => &mut self.replace_box,
        }
    }

    pub fn layout(&self, editor_rect: Rect, s: f32, rtl: bool) -> FindBarLayout {
        if !self.open {
            return FindBarLayout::default();
        }
        let card_w = (476.0 * s).min((editor_rect.w - 20.0 * s).max(260.0 * s));
        let row_h = (32.0 * s).round();
        let opt_h = (24.0 * s).round();
        let pad = (10.0 * s).round();
        let gap = (6.0 * s).round();
        let card_h = if self.show_replace {
            pad * 2.0 + row_h * 2.0 + opt_h + gap * 2.0
        } else {
            pad * 2.0 + row_h + opt_h + gap
        };
        let cx = if rtl {
            editor_rect.x + 16.0 * s
        } else {
            (editor_rect.x + editor_rect.w - card_w - 16.0 * s).max(editor_rect.x + 8.0 * s)
        };
        let cy = editor_rect.y + 10.0 * s;
        let card = Rect::new(cx, cy, card_w, card_h);

        // Mirror internal card positions cleanly in RTL mode
        let mirror = |local_x: f32, w: f32| -> f32 {
            if rtl {
                cx + card_w - local_x - w
            } else {
                cx + local_x
            }
        };

        let y1 = cy + pad;
        let chev_w = (26.0 * s).round();
        let icon_w = (28.0 * s).round();
        let toggle_replace = Rect::new(mirror(pad, chev_w), y1, chev_w, row_h);
        let close_lx = card_w - pad - icon_w;
        let prev_lx = close_lx - gap * 0.5 - icon_w;
        let next_lx = prev_lx - gap * 0.5 - icon_w;
        let btn_close = Rect::new(mirror(close_lx, icon_w), y1, icon_w, row_h);
        let btn_prev = Rect::new(mirror(prev_lx, icon_w), y1, icon_w, row_h);
        let btn_next = Rect::new(mirror(next_lx, icon_w), y1, icon_w, row_h);

        let input_lx = pad + chev_w + gap;
        let input_w = (next_lx - gap - input_lx).max(80.0 * s);
        let find_input = Rect::new(mirror(input_lx, input_w), y1, input_w, row_h);

        let clear_w = if self.find_box.text.is_empty() {
            0.0
        } else {
            (22.0 * s).round()
        };
        let count_w = (82.0 * s).min(input_w * 0.44);
        let (clear_find, count_rect) = if rtl {
            let clr = Rect::new(
                find_input.x + 4.0 * s,
                y1 + 4.0 * s,
                clear_w,
                row_h - 8.0 * s,
            );
            let cnt = Rect::new(find_input.x + 4.0 * s + clear_w, y1, count_w, row_h);
            (clr, cnt)
        } else {
            let clr = Rect::new(
                find_input.x + find_input.w - clear_w - 4.0 * s,
                y1 + 4.0 * s,
                clear_w,
                row_h - 8.0 * s,
            );
            let cnt = Rect::new(
                find_input.x + find_input.w - clear_w - count_w - 4.0 * s,
                y1,
                count_w,
                row_h,
            );
            (clr, cnt)
        };

        let mut next_y = y1 + row_h + gap;
        let mut replace_input = Rect::default();
        let mut btn_replace = Rect::default();
        let mut btn_replace_all = Rect::default();
        if self.show_replace {
            let bw_all = (84.0 * s).round();
            let bw_one = (68.0 * s).round();
            let all_lx = card_w - pad - bw_all;
            let one_lx = all_lx - gap - bw_one;
            btn_replace_all = Rect::new(mirror(all_lx, bw_all), next_y, bw_all, row_h);
            btn_replace = Rect::new(mirror(one_lx, bw_one), next_y, bw_one, row_h);
            let rw = (one_lx - gap - input_lx).max(80.0 * s);
            replace_input = Rect::new(mirror(input_lx, rw), next_y, rw, row_h);
            next_y += row_h + gap;
        }

        let pw = (34.0 * s).round();
        let wrap_w = (58.0 * s).round();
        let opt_case = Rect::new(mirror(input_lx, pw), next_y, pw, opt_h);
        let opt_word = Rect::new(mirror(input_lx + pw + gap, pw), next_y, pw, opt_h);
        let opt_regex = Rect::new(mirror(input_lx + (pw + gap) * 2.0, pw), next_y, pw, opt_h);
        let opt_wrap = Rect::new(
            mirror(input_lx + (pw + gap) * 3.0, wrap_w),
            next_y,
            wrap_w,
            opt_h,
        );

        FindBarLayout {
            card,
            toggle_replace,
            find_input,
            clear_find,
            count_rect,
            btn_next,
            btn_prev,
            btn_close,
            opt_case,
            opt_word,
            opt_regex,
            opt_wrap,
            replace_input,
            btn_replace,
            btn_replace_all,
        }
    }

    pub fn find_box_pads(&self, layout: &FindBarLayout, s: f32, rtl: bool) -> (f32, f32) {
        if self.find_box.text.is_empty() {
            (0.0, 0.0)
        } else {
            let reserve = layout.count_rect.w + layout.clear_find.w + 8.0 * s;
            if rtl { (reserve, 0.0) } else { (0.0, reserve) }
        }
    }

    pub fn hit_test(&self, editor_rect: Rect, s: f32, rtl: bool, px: f32, py: f32) -> FindHit {
        if !self.open {
            return FindHit::None;
        }
        let l = self.layout(editor_rect, s, rtl);
        if !l.card.contains(px, py) {
            return FindHit::None;
        }
        if l.toggle_replace.contains(px, py) {
            return FindHit::ToggleReplace;
        }
        if l.btn_close.contains(px, py) {
            return FindHit::Close;
        }
        if l.btn_next.contains(px, py) {
            return FindHit::FindNext;
        }
        if l.btn_prev.contains(px, py) {
            return FindHit::FindPrev;
        }
        if l.clear_find.w > 0.0 && l.clear_find.contains(px, py) {
            return FindHit::ClearFind;
        }
        if l.find_input.contains(px, py) {
            return FindHit::FindInput;
        }
        if l.opt_case.contains(px, py) {
            return FindHit::ToggleCase;
        }
        if l.opt_word.contains(px, py) {
            return FindHit::ToggleWholeWord;
        }
        if l.opt_regex.contains(px, py) {
            return FindHit::ToggleRegex;
        }
        if l.opt_wrap.contains(px, py) {
            return FindHit::ToggleWrap;
        }
        if self.show_replace {
            if l.replace_input.contains(px, py) {
                return FindHit::ReplaceInput;
            }
            if l.btn_replace.contains(px, py) {
                return FindHit::ReplaceOne;
            }
            if l.btn_replace_all.contains(px, py) {
                return FindHit::ReplaceAll;
            }
        }
        FindHit::Card
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &self,
        dw: &IDWriteFactory,
        rt: &ID2D1HwndRenderTarget,
        editor_rect: Rect,
        fonts: &UiFonts,
        pal: &ThemePalette,
        s: f32,
        rtl: bool,
        ar: bool,
        focused: bool,
        blink: bool,
        find_hint: &str,
        replace_hint: &str,
        replace_lbl: &str,
        replace_all_lbl: &str,
    ) -> Result<()> {
        if !self.open {
            return Ok(());
        }
        let l = self.layout(editor_rect, s, rtl);
        unsafe {
            // Soft Win11 elevated shadow
            for i in (1..=4).rev() {
                let d = i as f32 * 2.0 * s;
                let sh = Rect::new(
                    l.card.x - d * 0.4,
                    l.card.y + d * 0.5,
                    l.card.w + d * 0.8,
                    l.card.h + d * 0.6,
                );
                let br_sh = rt.CreateSolidColorBrush(&d2d_rgba(0x000000, 0.07), None)?;
                rt.FillRoundedRectangle(&sh.rounded(10.0 * s), &br_sh);
            }
            let br_bg = rt.CreateSolidColorBrush(&d2d_color(pal.popup_bg), None)?;
            let br_border = rt.CreateSolidColorBrush(&d2d_color(pal.border_strong), None)?;
            let br_hover = rt.CreateSolidColorBrush(&d2d_color(pal.hover), None)?;
            let br_pressed = rt.CreateSolidColorBrush(&d2d_color(pal.pressed), None)?;
            let br_fg = rt.CreateSolidColorBrush(&d2d_color(pal.fg), None)?;
            let br_muted = rt.CreateSolidColorBrush(&d2d_color(pal.fg_muted), None)?;
            let br_accent = rt.CreateSolidColorBrush(&d2d_color(pal.accent), None)?;
            let br_accent_bg = rt.CreateSolidColorBrush(&d2d_rgba(pal.accent, 0.18), None)?;
            let br_err = rt.CreateSolidColorBrush(&d2d_color(pal.error_fg), None)?;
            let br_btn = rt.CreateSolidColorBrush(&d2d_color(pal.card_bg), None)?;

            rt.FillRoundedRectangle(&l.card.rounded(8.0 * s), &br_bg);
            rt.DrawRoundedRectangle(&l.card.rounded(8.0 * s), &br_border, 1.0, None);

            // Chevron toggle replace button
            if self.pressed == FindHit::ToggleReplace {
                rt.FillRoundedRectangle(&l.toggle_replace.rounded(4.0 * s), &br_pressed);
            } else if self.hover == FindHit::ToggleReplace {
                rt.FillRoundedRectangle(&l.toggle_replace.rounded(4.0 * s), &br_hover);
            }
            {
                let cx = l.toggle_replace.x + l.toggle_replace.w * 0.5;
                let cy = l.toggle_replace.y + l.toggle_replace.h * 0.5;
                let dir = if self.show_replace { -1.0 } else { 1.0 };
                rt.DrawLine(
                    Vector2 {
                        X: cx - 4.0 * s,
                        Y: cy - dir * 2.0 * s,
                    },
                    Vector2 {
                        X: cx,
                        Y: cy + dir * 2.5 * s,
                    },
                    &br_fg,
                    1.3 * s,
                    None,
                );
                rt.DrawLine(
                    Vector2 {
                        X: cx,
                        Y: cy + dir * 2.5 * s,
                    },
                    Vector2 {
                        X: cx + 4.0 * s,
                        Y: cy - dir * 2.0 * s,
                    },
                    &br_fg,
                    1.3 * s,
                    None,
                );
            }

            // Find input box
            let (lpad, rpad) = self.find_box_pads(&l, s, rtl);
            self.find_box.paint_ex(
                dw,
                rt,
                l.find_input,
                find_hint,
                fonts,
                pal,
                focused && self.focus == FindFocus::FindInput,
                blink,
                s,
                lpad,
                rpad,
                rtl,
                self.regex_error,
            )?;

            // Match counter & Clear (x) inside find box
            if !self.find_box.text.is_empty() {
                let status = if self.regex_error {
                    if ar {
                        "تعبير غير صالح".to_owned()
                    } else {
                        "Invalid regex".to_owned()
                    }
                } else if self.not_found || self.match_total == 0 {
                    if ar {
                        "لا نتائج".to_owned()
                    } else {
                        "No results".to_owned()
                    }
                } else {
                    let suffix = if self.match_truncated { "+" } else { "" };
                    if let Some(idx) = self.match_index {
                        format!("{}/{}{suffix}", idx + 1, self.match_total)
                    } else {
                        format!("{}{suffix}", self.match_total)
                    }
                };
                draw_text_aligned(
                    dw,
                    rt,
                    &status,
                    &fonts.small,
                    l.count_rect,
                    if self.regex_error || self.not_found {
                        &br_err
                    } else {
                        &br_muted
                    },
                    if rtl {
                        DWRITE_TEXT_ALIGNMENT_LEADING
                    } else {
                        DWRITE_TEXT_ALIGNMENT_TRAILING
                    },
                );
                if l.clear_find.w > 0.0 {
                    if self.hover == FindHit::ClearFind {
                        rt.FillRoundedRectangle(&l.clear_find.rounded(3.0 * s), &br_hover);
                    }
                    let cx = l.clear_find.x + l.clear_find.w * 0.5;
                    let cy = l.clear_find.y + l.clear_find.h * 0.5;
                    let d = 3.2 * s;
                    rt.DrawLine(
                        Vector2 {
                            X: cx - d,
                            Y: cy - d,
                        },
                        Vector2 {
                            X: cx + d,
                            Y: cy + d,
                        },
                        &br_muted,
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
                        &br_muted,
                        1.15 * s,
                        None,
                    );
                }
            }

            // Down arrow (Find Next), Up arrow (Find Prev), Close (X)
            for (hit, rect, kind) in [
                (FindHit::FindNext, l.btn_next, 0),
                (FindHit::FindPrev, l.btn_prev, 1),
                (FindHit::Close, l.btn_close, 2),
            ] {
                if self.pressed == hit {
                    rt.FillRoundedRectangle(&rect.rounded(4.0 * s), &br_pressed);
                } else if self.hover == hit {
                    rt.FillRoundedRectangle(&rect.rounded(4.0 * s), &br_hover);
                }
                let cx = rect.x + rect.w * 0.5;
                let cy = rect.y + rect.h * 0.5;
                match kind {
                    0 => {
                        rt.DrawLine(
                            Vector2 {
                                X: cx,
                                Y: cy - 4.5 * s,
                            },
                            Vector2 {
                                X: cx,
                                Y: cy + 4.5 * s,
                            },
                            &br_fg,
                            1.2 * s,
                            None,
                        );
                        rt.DrawLine(
                            Vector2 {
                                X: cx - 3.5 * s,
                                Y: cy + 1.0 * s,
                            },
                            Vector2 {
                                X: cx,
                                Y: cy + 4.5 * s,
                            },
                            &br_fg,
                            1.2 * s,
                            None,
                        );
                        rt.DrawLine(
                            Vector2 {
                                X: cx + 3.5 * s,
                                Y: cy + 1.0 * s,
                            },
                            Vector2 {
                                X: cx,
                                Y: cy + 4.5 * s,
                            },
                            &br_fg,
                            1.2 * s,
                            None,
                        );
                    }
                    1 => {
                        rt.DrawLine(
                            Vector2 {
                                X: cx,
                                Y: cy - 4.5 * s,
                            },
                            Vector2 {
                                X: cx,
                                Y: cy + 4.5 * s,
                            },
                            &br_fg,
                            1.2 * s,
                            None,
                        );
                        rt.DrawLine(
                            Vector2 {
                                X: cx - 3.5 * s,
                                Y: cy - 1.0 * s,
                            },
                            Vector2 {
                                X: cx,
                                Y: cy - 4.5 * s,
                            },
                            &br_fg,
                            1.2 * s,
                            None,
                        );
                        rt.DrawLine(
                            Vector2 {
                                X: cx + 3.5 * s,
                                Y: cy - 1.0 * s,
                            },
                            Vector2 {
                                X: cx,
                                Y: cy - 4.5 * s,
                            },
                            &br_fg,
                            1.2 * s,
                            None,
                        );
                    }
                    _ => {
                        let d = 4.0 * s;
                        rt.DrawLine(
                            Vector2 {
                                X: cx - d,
                                Y: cy - d,
                            },
                            Vector2 {
                                X: cx + d,
                                Y: cy + d,
                            },
                            &br_fg,
                            1.2 * s,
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
                            &br_fg,
                            1.2 * s,
                            None,
                        );
                    }
                }
            }

            // Replace row
            if self.show_replace {
                self.replace_box.paint(
                    dw,
                    rt,
                    l.replace_input,
                    replace_hint,
                    fonts,
                    pal,
                    focused && self.focus == FindFocus::ReplaceInput,
                    blink,
                    s,
                    rtl,
                )?;
                for (hit, rect, label) in [
                    (FindHit::ReplaceOne, l.btn_replace, replace_lbl),
                    (FindHit::ReplaceAll, l.btn_replace_all, replace_all_lbl),
                ] {
                    let bg = if self.pressed == hit {
                        &br_pressed
                    } else if self.hover == hit {
                        &br_hover
                    } else {
                        &br_btn
                    };
                    rt.FillRoundedRectangle(&rect.rounded(4.0 * s), bg);
                    rt.DrawRoundedRectangle(&rect.rounded(4.0 * s), &br_border, 1.0, None);
                    draw_text_aligned(
                        dw,
                        rt,
                        label,
                        &fonts.small,
                        rect,
                        &br_fg,
                        DWRITE_TEXT_ALIGNMENT_CENTER,
                    );
                }
            }

            // Search option pills (use small_ltr for technical tokens so `.*` never flips to `*.` in RTL!)
            let wrap_lbl = if ar { "التفاف" } else { "Wrap" };
            for (hit, rect, active, text, force_ltr) in [
                (
                    FindHit::ToggleCase,
                    l.opt_case,
                    self.case_sensitive,
                    "Aa",
                    true,
                ),
                (
                    FindHit::ToggleWholeWord,
                    l.opt_word,
                    self.whole_word,
                    "ab",
                    true,
                ),
                (FindHit::ToggleRegex, l.opt_regex, self.regex, ".*", true),
                (
                    FindHit::ToggleWrap,
                    l.opt_wrap,
                    self.wrap_around,
                    wrap_lbl,
                    false,
                ),
            ] {
                if active {
                    rt.FillRoundedRectangle(&rect.rounded(4.0 * s), &br_accent_bg);
                    rt.DrawRoundedRectangle(&rect.rounded(4.0 * s), &br_accent, 1.0, None);
                } else if self.pressed == hit {
                    rt.FillRoundedRectangle(&rect.rounded(4.0 * s), &br_pressed);
                    rt.DrawRoundedRectangle(&rect.rounded(4.0 * s), &br_border, 1.0, None);
                } else if self.hover == hit {
                    rt.FillRoundedRectangle(&rect.rounded(4.0 * s), &br_hover);
                    rt.DrawRoundedRectangle(&rect.rounded(4.0 * s), &br_border, 1.0, None);
                } else {
                    rt.DrawRoundedRectangle(&rect.rounded(4.0 * s), &br_border, 1.0, None);
                }
                draw_text_aligned(
                    dw,
                    rt,
                    text,
                    if force_ltr {
                        &fonts.small_ltr
                    } else {
                        &fonts.small
                    },
                    rect,
                    if active { &br_accent } else { &br_muted },
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                );
            }
        }
        Ok(())
    }
}

// ============================================================================
// Modal Fluent Dialogs (Go To Line, Confirm Save, Alert, About, Update Available)
// ============================================================================

#[derive(Clone, Debug)]
pub enum ConfirmPurpose {
    CloseTab,
    CloseWindow,
}

#[derive(Clone, Debug)]
pub enum ModalDialog {
    GotoLine {
        input: TextBox,
        max_line: u32,
        error: Option<String>,
    },
    ConfirmSave {
        filename: String,
        purpose: ConfirmPurpose,
    },
    Alert {
        title: String,
        body: String,
    },
    About {
        version: String,
    },
    UpdateAvailable {
        tag: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModalHit {
    None,
    Backdrop,
    Card,
    Input,
    Primary,
    Secondary,
    Cancel,
}

impl ModalDialog {
    pub fn has_text_input(&self) -> bool {
        matches!(self, ModalDialog::GotoLine { .. })
    }

    pub fn layout(&self, w: f32, h: f32, s: f32, rtl: bool) -> (Rect, Rect, [Rect; 3]) {
        let cw = (396.0 * s).min((w - 28.0 * s).max(240.0 * s));
        let ch = match self {
            ModalDialog::GotoLine { .. } => (188.0 * s).round(),
            ModalDialog::ConfirmSave { .. } => (176.0 * s).round(),
            ModalDialog::Alert { .. } => (172.0 * s).round(),
            ModalDialog::About { .. } => (216.0 * s).round(),
            ModalDialog::UpdateAvailable { .. } => (184.0 * s).round(),
        };
        let card = Rect::new(((w - cw) * 0.5).round(), ((h - ch) * 0.45).round(), cw, ch);
        let pad = (20.0 * s).round();
        let input = Rect::new(card.x + pad, card.y + 78.0 * s, cw - pad * 2.0, 32.0 * s);
        let btn_h = (32.0 * s).round();
        let by = card.y + card.h - pad - btn_h;
        let gap = (8.0 * s).round();
        let place = |local_x: f32, bw: f32| -> Rect {
            let x = if rtl {
                card.x + cw - local_x - bw
            } else {
                card.x + local_x
            };
            Rect::new(x, by, bw, btn_h)
        };
        let buttons = match self {
            ModalDialog::ConfirmSave { .. } => {
                let bw = ((cw - pad * 2.0 - gap * 2.0) / 3.0).floor();
                [
                    place(pad, bw),
                    place(pad + bw + gap, bw),
                    place(pad + (bw + gap) * 2.0, bw),
                ]
            }
            ModalDialog::GotoLine { .. } | ModalDialog::UpdateAvailable { .. } => {
                let bw = ((cw - pad * 2.0 - gap) * 0.5).floor();
                [place(pad, bw), Rect::default(), place(pad + bw + gap, bw)]
            }
            ModalDialog::Alert { .. } | ModalDialog::About { .. } => {
                let bw = (104.0 * s).round();
                [place(cw - pad - bw, bw), Rect::default(), Rect::default()]
            }
        };
        (card, input, buttons)
    }

    pub fn hit_test(&self, w: f32, h: f32, s: f32, rtl: bool, px: f32, py: f32) -> ModalHit {
        let (card, input, btns) = self.layout(w, h, s, rtl);
        if !card.contains(px, py) {
            return ModalHit::Backdrop;
        }
        if btns[0].w > 0.0 && btns[0].contains(px, py) {
            return ModalHit::Primary;
        }
        if btns[1].w > 0.0 && btns[1].contains(px, py) {
            return ModalHit::Secondary;
        }
        if btns[2].w > 0.0 && btns[2].contains(px, py) {
            return ModalHit::Cancel;
        }
        if matches!(self, ModalDialog::GotoLine { .. }) && input.contains(px, py) {
            return ModalHit::Input;
        }
        ModalHit::Card
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &self,
        dw: &IDWriteFactory,
        rt: &ID2D1HwndRenderTarget,
        w: f32,
        h: f32,
        fonts: &UiFonts,
        pal: &ThemePalette,
        hover: ModalHit,
        pressed: ModalHit,
        blink: bool,
        s: f32,
        rtl: bool,
        ar: bool,
    ) -> Result<()> {
        let (card, input, btns) = self.layout(w, h, s, rtl);
        let pad = (20.0 * s).round();
        unsafe {
            let br_dim = rt.CreateSolidColorBrush(&d2d_rgba(0x000000, 0.44), None)?;
            rt.FillRectangle(&Rect::new(0.0, 0.0, w, h).d2d(), &br_dim);

            let br_bg = rt.CreateSolidColorBrush(&d2d_color(pal.popup_bg), None)?;
            let br_border = rt.CreateSolidColorBrush(&d2d_color(pal.border_strong), None)?;
            let br_fg = rt.CreateSolidColorBrush(&d2d_color(pal.fg), None)?;
            let br_muted = rt.CreateSolidColorBrush(&d2d_color(pal.fg_muted), None)?;
            let br_err = rt.CreateSolidColorBrush(&d2d_color(pal.error_fg), None)?;
            let br_accent = rt.CreateSolidColorBrush(&d2d_color(pal.accent), None)?;
            let br_accent_hot = rt.CreateSolidColorBrush(&d2d_color(pal.accent_hover), None)?;
            let br_accent_fg = rt.CreateSolidColorBrush(&d2d_color(pal.accent_fg), None)?;
            let br_btn = rt.CreateSolidColorBrush(&d2d_color(pal.card_bg), None)?;
            let br_hover = rt.CreateSolidColorBrush(&d2d_color(pal.hover), None)?;
            let br_pressed = rt.CreateSolidColorBrush(&d2d_color(pal.pressed), None)?;

            rt.FillRoundedRectangle(&card.rounded(8.0 * s), &br_bg);
            rt.DrawRoundedRectangle(&card.rounded(8.0 * s), &br_border, 1.0, None);

            let title_r = Rect::new(
                card.x + pad,
                card.y + 16.0 * s,
                card.w - pad * 2.0,
                28.0 * s,
            );
            let body_r = Rect::new(
                card.x + pad,
                card.y + 52.0 * s,
                card.w - pad * 2.0,
                64.0 * s,
            );

            let draw_btn = |rect: Rect, text: &str, primary: bool, target: ModalHit| {
                if rect.w <= 0.0 {
                    return;
                }
                let hot = hover == target;
                let down = pressed == target;
                if primary {
                    rt.FillRoundedRectangle(
                        &rect.rounded(4.0 * s),
                        if down || hot {
                            &br_accent_hot
                        } else {
                            &br_accent
                        },
                    );
                    draw_text_aligned(
                        dw,
                        rt,
                        text,
                        &fonts.body,
                        rect,
                        &br_accent_fg,
                        DWRITE_TEXT_ALIGNMENT_CENTER,
                    );
                } else {
                    rt.FillRoundedRectangle(
                        &rect.rounded(4.0 * s),
                        if down {
                            &br_pressed
                        } else if hot {
                            &br_hover
                        } else {
                            &br_btn
                        },
                    );
                    rt.DrawRoundedRectangle(&rect.rounded(4.0 * s), &br_border, 1.0, None);
                    draw_text_aligned(
                        dw,
                        rt,
                        text,
                        &fonts.body,
                        rect,
                        &br_fg,
                        DWRITE_TEXT_ALIGNMENT_CENTER,
                    );
                }
            };

            match self {
                ModalDialog::GotoLine {
                    input: tb,
                    max_line,
                    error,
                } => {
                    let title = if ar {
                        "الانتقال إلى سطر"
                    } else {
                        "Go to line"
                    };
                    let sub = if ar {
                        format!("رقم السطر (1 - {max_line})")
                    } else {
                        format!("Line number (1 - {max_line})")
                    };
                    let ph = if ar {
                        "رقم السطر"
                    } else {
                        "Line number"
                    };
                    let go_lbl = if ar { "انتقال" } else { "Go to" };
                    let cancel_lbl = if ar { "إلغاء" } else { "Cancel" };
                    draw_text(rt, title, &fonts.card_title, title_r, &br_fg);
                    draw_text(
                        rt,
                        &sub,
                        &fonts.small,
                        Rect::new(
                            card.x + pad,
                            card.y + 48.0 * s,
                            card.w - pad * 2.0,
                            22.0 * s,
                        ),
                        &br_muted,
                    );
                    tb.paint_ex(
                        dw,
                        rt,
                        input,
                        ph,
                        fonts,
                        pal,
                        true,
                        blink,
                        s,
                        0.0,
                        0.0,
                        false,
                        error.is_some(),
                    )?;
                    if let Some(err) = error {
                        draw_text(
                            rt,
                            err,
                            &fonts.small,
                            Rect::new(
                                card.x + pad,
                                input.y + input.h + 4.0 * s,
                                card.w - pad * 2.0,
                                18.0 * s,
                            ),
                            &br_err,
                        );
                    }
                    draw_btn(btns[0], go_lbl, true, ModalHit::Primary);
                    draw_btn(btns[2], cancel_lbl, false, ModalHit::Cancel);
                }
                ModalDialog::ConfirmSave { filename, .. } => {
                    let title = if ar {
                        "حفظ التغييرات؟"
                    } else {
                        "Rusty Notepad"
                    };
                    let msg = if ar {
                        format!("هل تريد حفظ التغييرات في {filename} قبل الإغلاق؟")
                    } else {
                        format!("Do you want to save changes to {filename}?")
                    };
                    draw_text(rt, title, &fonts.card_title, title_r, &br_fg);
                    draw_text(rt, &msg, &fonts.body_wrap, body_r, &br_muted);
                    draw_btn(
                        btns[0],
                        if ar { "حفظ" } else { "Save" },
                        true,
                        ModalHit::Primary,
                    );
                    draw_btn(
                        btns[1],
                        if ar {
                            "عدم الحفظ"
                        } else {
                            "Don't save"
                        },
                        false,
                        ModalHit::Secondary,
                    );
                    draw_btn(
                        btns[2],
                        if ar { "إلغاء" } else { "Cancel" },
                        false,
                        ModalHit::Cancel,
                    );
                }
                ModalDialog::Alert { title, body } => {
                    draw_text(rt, title, &fonts.card_title, title_r, &br_fg);
                    draw_text(rt, body, &fonts.body_wrap, body_r, &br_muted);
                    draw_btn(
                        btns[0],
                        if ar { "موافق" } else { "OK" },
                        true,
                        ModalHit::Primary,
                    );
                }
                ModalDialog::About { version } => {
                    draw_text(rt, "Rusty Notepad", &fonts.card_title, title_r, &br_fg);
                    let lines = if ar {
                        [
                            format!("Rusty Notepad {version}"),
                            "مبني بالكامل بلغة Rust • Direct2D / DirectWrite / Win32".to_owned(),
                            "محرك نصوص Rope سريع • 86 لغة • حفظ ذري آمن".to_owned(),
                        ]
                    } else {
                        [
                            format!("Rusty Notepad {version}"),
                            "100% Pure Rust • Direct2D / DirectWrite / Win32".to_owned(),
                            "Persistent AVL Rope Engine • 86 Locales • Atomic Save".to_owned(),
                        ]
                    };
                    for (i, line) in lines.iter().enumerate() {
                        draw_text(
                            rt,
                            line,
                            &fonts.body,
                            Rect::new(
                                card.x + pad,
                                card.y + (54.0 + i as f32 * 24.0) * s,
                                card.w - pad * 2.0,
                                22.0 * s,
                            ),
                            if i == 0 { &br_fg } else { &br_muted },
                        );
                    }
                    draw_btn(
                        btns[0],
                        if ar { "إغلاق" } else { "Close" },
                        true,
                        ModalHit::Primary,
                    );
                }
                ModalDialog::UpdateAvailable { tag } => {
                    let title = if ar {
                        "يتوفر إصدار جديد"
                    } else {
                        "Update available"
                    };
                    let msg = if ar {
                        format!(
                            "الإصدار {tag} من Rusty Notepad متاح الآن على GitHub.\nهل تريد فتح صفحة الإصدار للتنزيل؟"
                        )
                    } else {
                        format!(
                            "Rusty Notepad {tag} is now available on GitHub.\nOpen the release page to download it?"
                        )
                    };
                    draw_text(rt, title, &fonts.card_title, title_r, &br_fg);
                    draw_text(rt, &msg, &fonts.body_wrap, body_r, &br_muted);
                    draw_btn(
                        btns[0],
                        if ar { "فتح GitHub" } else { "Open GitHub" },
                        true,
                        ModalHit::Primary,
                    );
                    draw_btn(
                        btns[2],
                        if ar { "لاحقًا" } else { "Later" },
                        false,
                        ModalHit::Cancel,
                    );
                }
            }
        }
        Ok(())
    }
}

// ============================================================================
// In-Window Windows 11 Notepad Settings Page
// ============================================================================

pub const FONT_FAMILIES: &[&str] = &[
    "Consolas",
    "Cascadia Mono",
    "Cascadia Code",
    "Courier New",
    "Segoe UI",
    "Lucida Console",
    "Arial",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsHit {
    #[default]
    None,
    Back,
    ScrollThumb,
    ScrollTrack,
    ThemeLight,
    ThemeDark,
    ThemeSystem,
    LangSystem,
    LangEnglish,
    LangArabic,
    FontPrev,
    FontNext,
    FontDialog,
    FontStyleRegular,
    FontStyleItalic,
    FontStyleBold,
    FontSizeMinus,
    FontSizePlus,
    ToggleWordWrap,
    ToggleStatusBar,
    StartupRestore,
    StartupNewWindow,
    ClearSession,
    OpenNewTab,
    OpenNewWindow,
    ToggleSpellCheck,
    ToggleLineNumbers,
    ToggleSyntax,
    ToggleMarkdown,
    CheckUpdates,
    ResetDefaults,
}

#[derive(Clone, Debug, Default)]
pub struct SettingsState {
    pub open: bool,
    pub scroll_y: f32,
    pub hover: SettingsHit,
    pub pressed: SettingsHit,
    pub update_status: Option<String>,
}

pub struct SettingsGeometry {
    pub back: Rect,
    pub items: Vec<(SettingsHit, Rect)>,
    pub max_scroll: f32,
    pub vscroll_track: Rect,
    pub vscroll_thumb: Rect,
}

impl SettingsState {
    pub fn build_geometry(&self, area: Rect, s: f32, rtl: bool) -> SettingsGeometry {
        let mut items = Vec::new();
        let sb_w = (12.0 * s).round();
        let pad_x = (36.0 * s).min(area.w * 0.05);
        let max_w = (760.0 * s).min((area.w - pad_x * 2.0 - sb_w).max(260.0 * s));
        let left = area.x + ((area.w - max_w) * 0.5).max(pad_x);
        let top_bar_h = (56.0 * s).round();
        let back = Rect::new(
            if rtl {
                area.x + area.w - 14.0 * s - 36.0 * s
            } else {
                area.x + 14.0 * s
            },
            area.y + 10.0 * s,
            36.0 * s,
            34.0 * s,
        );
        items.push((SettingsHit::Back, back));

        let card_x = |local_x: f32, w: f32| -> f32 {
            if rtl {
                left + max_w - local_x - w
            } else {
                left + local_x
            }
        };

        let mut y = area.y + top_bar_h + 10.0 * s - self.scroll_y;
        let gap = (10.0 * s).round();
        let btn_h = (30.0 * s).round();
        let pill_gap = (8.0 * s).round();

        // Card 1: App theme (h = 92)
        {
            let h = (92.0 * s).round();
            let py = y + 48.0 * s;
            let bw = ((max_w - 32.0 * s - pill_gap * 2.0) / 3.0).min(176.0 * s);
            items.push((
                SettingsHit::ThemeLight,
                Rect::new(card_x(16.0 * s, bw), py, bw, btn_h),
            ));
            items.push((
                SettingsHit::ThemeDark,
                Rect::new(card_x(16.0 * s + bw + pill_gap, bw), py, bw, btn_h),
            ));
            items.push((
                SettingsHit::ThemeSystem,
                Rect::new(card_x(16.0 * s + (bw + pill_gap) * 2.0, bw), py, bw, btn_h),
            ));
            y += h + gap;
        }

        // Card 2: Language (h = 92)
        {
            let h = (92.0 * s).round();
            let py = y + 48.0 * s;
            let bw = ((max_w - 32.0 * s - pill_gap * 2.0) / 3.0).min(176.0 * s);
            items.push((
                SettingsHit::LangSystem,
                Rect::new(card_x(16.0 * s, bw), py, bw, btn_h),
            ));
            items.push((
                SettingsHit::LangEnglish,
                Rect::new(card_x(16.0 * s + bw + pill_gap, bw), py, bw, btn_h),
            ));
            items.push((
                SettingsHit::LangArabic,
                Rect::new(card_x(16.0 * s + (bw + pill_gap) * 2.0, bw), py, bw, btn_h),
            ));
            y += h + gap;
        }

        // Card 3: Font + live preview (h = 196) — responsive so controls never collide on narrow widths!
        {
            let h = (196.0 * s).round();
            let row1 = y + 48.0 * s;
            let nav_w = (30.0 * s).round();
            let more_w = (134.0 * s).min((max_w - 32.0 * s) * 0.36);
            let fam_box_w =
                (max_w - 32.0 * s - nav_w * 2.0 - more_w - 22.0 * s).clamp(80.0 * s, 180.0 * s);
            items.push((
                SettingsHit::FontPrev,
                Rect::new(card_x(16.0 * s, nav_w), row1, nav_w, btn_h),
            ));
            items.push((
                SettingsHit::FontNext,
                Rect::new(
                    card_x(16.0 * s + nav_w + 4.0 * s + fam_box_w + 4.0 * s, nav_w),
                    row1,
                    nav_w,
                    btn_h,
                ),
            ));
            items.push((
                SettingsHit::FontDialog,
                Rect::new(
                    card_x(max_w - 16.0 * s - more_w, more_w),
                    row1,
                    more_w,
                    btn_h,
                ),
            ));

            let row2 = y + 88.0 * s;
            let sz_grp_w = nav_w * 2.0 + 52.0 * s;
            let style_avail = (max_w - 32.0 * s - sz_grp_w - 12.0 * s).max(120.0 * s);
            let sw = ((style_avail - pill_gap * 2.0) / 3.0).clamp(44.0 * s, 76.0 * s);
            items.push((
                SettingsHit::FontStyleRegular,
                Rect::new(card_x(16.0 * s, sw), row2, sw, btn_h),
            ));
            items.push((
                SettingsHit::FontStyleItalic,
                Rect::new(card_x(16.0 * s + sw + pill_gap, sw), row2, sw, btn_h),
            ));
            items.push((
                SettingsHit::FontStyleBold,
                Rect::new(
                    card_x(16.0 * s + (sw + pill_gap) * 2.0, sw),
                    row2,
                    sw,
                    btn_h,
                ),
            ));

            let sz_left_local = max_w - 16.0 * s - sz_grp_w;
            items.push((
                SettingsHit::FontSizeMinus,
                Rect::new(card_x(sz_left_local, nav_w), row2, nav_w, btn_h),
            ));
            items.push((
                SettingsHit::FontSizePlus,
                Rect::new(card_x(max_w - 16.0 * s - nav_w, nav_w), row2, nav_w, btn_h),
            ));
            y += h + gap;
        }

        let toggle_rect = |row_y: f32, row_h: f32| {
            let tw = (44.0 * s).round();
            let th = (22.0 * s).round();
            Rect::new(
                card_x(max_w - 16.0 * s - tw, tw),
                row_y + (row_h - th) * 0.5,
                tw,
                th,
            )
        };
        // Card 4: Word wrap
        {
            let h = (58.0 * s).round();
            items.push((SettingsHit::ToggleWordWrap, toggle_rect(y, h)));
            y += h + gap;
        }
        // Card 5: Status bar
        {
            let h = (58.0 * s).round();
            items.push((SettingsHit::ToggleStatusBar, toggle_rect(y, h)));
            y += h + gap;
        }
        // Card 6: When Rusty Notepad starts + Clear recovery session
        {
            let h = (92.0 * s).round();
            let py = y + 48.0 * s;
            let clear_w = (128.0 * s).min((max_w - 32.0 * s) * 0.28);
            let avail_start = (max_w - 32.0 * s - clear_w - pill_gap * 2.0).max(160.0 * s);
            let bw = (avail_start * 0.5).min(240.0 * s);
            items.push((
                SettingsHit::StartupRestore,
                Rect::new(card_x(16.0 * s, bw), py, bw, btn_h),
            ));
            items.push((
                SettingsHit::StartupNewWindow,
                Rect::new(card_x(16.0 * s + bw + pill_gap, bw), py, bw, btn_h),
            ));
            items.push((
                SettingsHit::ClearSession,
                Rect::new(
                    card_x(max_w - 16.0 * s - clear_w, clear_w),
                    py,
                    clear_w,
                    btn_h,
                ),
            ));
            y += h + gap;
        }
        // Card 7: Opening files
        {
            let h = (92.0 * s).round();
            let py = y + 48.0 * s;
            let bw = ((max_w - 32.0 * s - pill_gap) * 0.5).min(220.0 * s);
            items.push((
                SettingsHit::OpenNewTab,
                Rect::new(card_x(16.0 * s, bw), py, bw, btn_h),
            ));
            items.push((
                SettingsHit::OpenNewWindow,
                Rect::new(card_x(16.0 * s + bw + pill_gap, bw), py, bw, btn_h),
            ));
            y += h + gap;
        }
        // Card 8..11: Proofing & Developer toggles
        for hit in [
            SettingsHit::ToggleSpellCheck,
            SettingsHit::ToggleLineNumbers,
            SettingsHit::ToggleSyntax,
            SettingsHit::ToggleMarkdown,
        ] {
            let h = (56.0 * s).round();
            items.push((hit, toggle_rect(y, h)));
            y += h + gap;
        }
        // Card 12: About, Updates & Reset
        {
            let h = (96.0 * s).round();
            let py = y + 54.0 * s;
            let bw = ((max_w - 32.0 * s - pill_gap) * 0.5).min(170.0 * s);
            items.push((
                SettingsHit::CheckUpdates,
                Rect::new(card_x(16.0 * s, bw), py, bw, btn_h),
            ));
            items.push((
                SettingsHit::ResetDefaults,
                Rect::new(card_x(max_w - 16.0 * s - bw, bw), py, bw, btn_h),
            ));
            y += h + 24.0 * s;
        }

        let content_height = (y + self.scroll_y) - (area.y + top_bar_h);
        let view_h = (area.h - top_bar_h).max(1.0);
        let max_scroll = (content_height - view_h).max(0.0);
        let (vscroll_track, vscroll_thumb) = if max_scroll > 2.0 {
            let sx = if rtl { area.x } else { area.x + area.w - sb_w };
            let track = Rect::new(sx, area.y + top_bar_h, sb_w, view_h);
            let thumb_h = ((view_h / content_height.max(1.0)) * view_h).clamp(32.0 * s, view_h);
            let frac = (self.scroll_y / max_scroll).clamp(0.0, 1.0);
            let ty = track.y + frac * (view_h - thumb_h);
            (track, Rect::new(sx, ty, sb_w, thumb_h))
        } else {
            (Rect::default(), Rect::default())
        };

        SettingsGeometry {
            back,
            items,
            max_scroll,
            vscroll_track,
            vscroll_thumb,
        }
    }

    pub fn clamp_scroll(&mut self, area: Rect, s: f32, rtl: bool) {
        let geom = self.build_geometry(area, s, rtl);
        self.scroll_y = self.scroll_y.clamp(0.0, geom.max_scroll);
    }

    pub fn hit_test(&self, area: Rect, s: f32, rtl: bool, px: f32, py: f32) -> SettingsHit {
        if !self.open || !area.contains(px, py) {
            return SettingsHit::None;
        }
        let geom = self.build_geometry(area, s, rtl);
        if geom.back.contains(px, py) {
            return SettingsHit::Back;
        }
        let top_bar_h = (56.0 * s).round();
        if py < area.y + top_bar_h {
            return SettingsHit::None;
        }
        if geom.vscroll_thumb.w > 0.0 && geom.vscroll_thumb.contains(px, py) {
            return SettingsHit::ScrollThumb;
        }
        if geom.vscroll_track.w > 0.0 && geom.vscroll_track.contains(px, py) {
            return SettingsHit::ScrollTrack;
        }
        for (hit, r) in geom.items {
            if hit != SettingsHit::Back && r.contains(px, py) {
                return hit;
            }
        }
        SettingsHit::None
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &mut self,
        dw: &IDWriteFactory,
        rt: &ID2D1HwndRenderTarget,
        area: Rect,
        fonts: &UiFonts,
        pal: &ThemePalette,
        cfg: &AppSettings,
        dpi: u32,
        s: f32,
        rtl: bool,
        ar: bool,
        dragging_scroll: bool,
    ) -> Result<()> {
        if !self.open {
            return Ok(());
        }
        self.clamp_scroll(area, s, rtl);
        let geom = self.build_geometry(area, s, rtl);
        let sb_w = (12.0 * s).round();
        let pad_x = (36.0 * s).min(area.w * 0.05);
        let max_w = (760.0 * s).min((area.w - pad_x * 2.0 - sb_w).max(260.0 * s));
        let left = area.x + ((area.w - max_w) * 0.5).max(pad_x);
        let top_bar_h = (56.0 * s).round();
        let gap = (10.0 * s).round();

        let text_x = |local_x: f32, w: f32| -> f32 {
            if rtl {
                left + max_w - local_x - w
            } else {
                left + local_x
            }
        };

        unsafe {
            let br_bg = rt.CreateSolidColorBrush(&d2d_color(pal.settings_bg), None)?;
            let br_card = rt.CreateSolidColorBrush(&d2d_color(pal.card_bg), None)?;
            let br_border = rt.CreateSolidColorBrush(&d2d_color(pal.border), None)?;
            let br_border_s = rt.CreateSolidColorBrush(&d2d_color(pal.border_strong), None)?;
            let br_fg = rt.CreateSolidColorBrush(&d2d_color(pal.fg), None)?;
            let br_muted = rt.CreateSolidColorBrush(&d2d_color(pal.fg_muted), None)?;
            let br_hover = rt.CreateSolidColorBrush(&d2d_color(pal.hover), None)?;
            let br_pressed = rt.CreateSolidColorBrush(&d2d_color(pal.pressed), None)?;
            let br_accent = rt.CreateSolidColorBrush(&d2d_color(pal.accent), None)?;
            let br_accent_fg = rt.CreateSolidColorBrush(&d2d_color(pal.accent_fg), None)?;
            let br_input = rt.CreateSolidColorBrush(&d2d_color(pal.input_bg), None)?;

            rt.FillRectangle(&area.d2d(), &br_bg);

            let scroll_clip = Rect::new(
                area.x,
                area.y + top_bar_h,
                area.w,
                (area.h - top_bar_h).max(0.0),
            );
            rt.PushAxisAlignedClip(&scroll_clip.d2d(), D2D1_ANTIALIAS_MODE_ALIASED);

            let find_rect = |target: SettingsHit| -> Rect {
                geom.items
                    .iter()
                    .find(|(h, _)| *h == target)
                    .map_or(Rect::default(), |(_, r)| *r)
            };
            let draw_pill = |target: SettingsHit, label: &str, selected: bool| {
                let r = find_rect(target);
                if selected {
                    rt.FillRoundedRectangle(&r.rounded(4.0 * s), &br_accent);
                    draw_text_aligned(
                        dw,
                        rt,
                        label,
                        &fonts.small,
                        r,
                        &br_accent_fg,
                        DWRITE_TEXT_ALIGNMENT_CENTER,
                    );
                } else {
                    let bg = if self.pressed == target {
                        &br_pressed
                    } else if self.hover == target {
                        &br_hover
                    } else {
                        &br_input
                    };
                    rt.FillRoundedRectangle(&r.rounded(4.0 * s), bg);
                    rt.DrawRoundedRectangle(&r.rounded(4.0 * s), &br_border_s, 1.0, None);
                    draw_text_aligned(
                        dw,
                        rt,
                        label,
                        &fonts.small,
                        r,
                        &br_fg,
                        DWRITE_TEXT_ALIGNMENT_CENTER,
                    );
                }
            };
            let draw_toggle = |target: SettingsHit, on: bool| {
                let r = find_rect(target);
                let rad = r.h * 0.5;
                if on {
                    rt.FillRoundedRectangle(&r.rounded(rad), &br_accent);
                    let knob_r = (r.h - 8.0 * s) * 0.5;
                    rt.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: Vector2 {
                                X: if rtl { r.x + rad } else { r.x + r.w - rad },
                                Y: r.y + rad,
                            },
                            radiusX: knob_r,
                            radiusY: knob_r,
                        },
                        &br_accent_fg,
                    );
                } else {
                    rt.FillRoundedRectangle(&r.rounded(rad), &br_input);
                    rt.DrawRoundedRectangle(&r.rounded(rad), &br_muted, 1.2 * s, None);
                    let knob_r = (r.h - 10.0 * s) * 0.5;
                    rt.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: Vector2 {
                                X: if rtl { r.x + r.w - rad } else { r.x + rad },
                                Y: r.y + rad,
                            },
                            radiusX: knob_r,
                            radiusY: knob_r,
                        },
                        &br_muted,
                    );
                }
            };

            let mut y = area.y + top_bar_h + 10.0 * s - self.scroll_y;

            // Card 1: App theme
            {
                let card = Rect::new(left, y, max_w, (92.0 * s).round());
                rt.FillRoundedRectangle(&card.rounded(6.0 * s), &br_card);
                rt.DrawRoundedRectangle(&card.rounded(6.0 * s), &br_border, 1.0, None);
                draw_text(
                    rt,
                    if ar {
                        "مظهر التطبيق"
                    } else {
                        "App theme"
                    },
                    &fonts.card_title,
                    Rect::new(left + 16.0 * s, y + 10.0 * s, max_w - 32.0 * s, 26.0 * s),
                    &br_fg,
                );
                draw_pill(
                    SettingsHit::ThemeLight,
                    if ar { "فاتح" } else { "Light" },
                    cfg.appearance.theme == ThemeMode::Light,
                );
                draw_pill(
                    SettingsHit::ThemeDark,
                    if ar { "داكن" } else { "Dark" },
                    cfg.appearance.theme == ThemeMode::Dark,
                );
                draw_pill(
                    SettingsHit::ThemeSystem,
                    if ar {
                        "إعداد النظام"
                    } else {
                        "Use system setting"
                    },
                    cfg.appearance.theme == ThemeMode::System,
                );
                y += card.h + gap;
            }

            // Card 2: Language
            {
                let card = Rect::new(left, y, max_w, (92.0 * s).round());
                rt.FillRoundedRectangle(&card.rounded(6.0 * s), &br_card);
                rt.DrawRoundedRectangle(&card.rounded(6.0 * s), &br_border, 1.0, None);
                draw_text(
                    rt,
                    if ar {
                        "لغة الواجهة"
                    } else {
                        "Language"
                    },
                    &fonts.card_title,
                    Rect::new(left + 16.0 * s, y + 10.0 * s, max_w - 32.0 * s, 26.0 * s),
                    &br_fg,
                );
                let lang = cfg.localization.ui_language.trim();
                let is_sys = lang.is_empty() || lang.eq_ignore_ascii_case("system");
                let is_en = lang.to_ascii_lowercase().starts_with("en");
                let is_ar_cfg = lang.to_ascii_lowercase().starts_with("ar");
                draw_pill(
                    SettingsHit::LangSystem,
                    if ar { "لغة Windows" } else { "System" },
                    is_sys,
                );
                draw_pill(SettingsHit::LangEnglish, "English (US)", is_en);
                draw_pill(SettingsHit::LangArabic, "العربية", is_ar_cfg);
                y += card.h + gap;
            }

            // Card 3: Font + live preview
            {
                let card = Rect::new(left, y, max_w, (196.0 * s).round());
                rt.FillRoundedRectangle(&card.rounded(6.0 * s), &br_card);
                rt.DrawRoundedRectangle(&card.rounded(6.0 * s), &br_border, 1.0, None);
                draw_text(
                    rt,
                    if ar { "الخط" } else { "Font" },
                    &fonts.card_title,
                    Rect::new(left + 16.0 * s, y + 10.0 * s, max_w - 32.0 * s, 26.0 * s),
                    &br_fg,
                );

                draw_pill(SettingsHit::FontPrev, "<", false);
                draw_pill(SettingsHit::FontNext, ">", false);
                let prev_r = find_rect(SettingsHit::FontPrev);
                let next_r = find_rect(SettingsHit::FontNext);
                let fam_l = prev_r.x.min(next_r.x) + prev_r.w + 4.0 * s;
                let fam_r_edge = prev_r.x.max(next_r.x) - 4.0 * s;
                let fam_r = Rect::new(
                    fam_l,
                    prev_r.y,
                    (fam_r_edge - fam_l).max(40.0 * s),
                    prev_r.h,
                );
                rt.FillRoundedRectangle(&fam_r.rounded(4.0 * s), &br_input);
                rt.DrawRoundedRectangle(&fam_r.rounded(4.0 * s), &br_border, 1.0, None);
                draw_text_aligned(
                    dw,
                    rt,
                    &cfg.appearance.font_family,
                    &fonts.body_ltr,
                    fam_r.inset(6.0 * s, 0.0),
                    &br_fg,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                );
                draw_pill(
                    SettingsHit::FontDialog,
                    if ar {
                        "المزيد من الخطوط..."
                    } else {
                        "More fonts..."
                    },
                    false,
                );

                let is_italic = cfg.appearance.font_style != FontStyle::Normal;
                let is_bold = cfg.appearance.font_weight >= 600;
                draw_pill(
                    SettingsHit::FontStyleRegular,
                    if ar { "عادي" } else { "Regular" },
                    !is_italic && !is_bold,
                );
                draw_pill(
                    SettingsHit::FontStyleItalic,
                    if ar { "مائل" } else { "Italic" },
                    is_italic,
                );
                draw_pill(
                    SettingsHit::FontStyleBold,
                    if ar { "عريض" } else { "Bold" },
                    is_bold,
                );

                draw_pill(SettingsHit::FontSizeMinus, "-", false);
                draw_pill(SettingsHit::FontSizePlus, "+", false);
                let minus_r = find_rect(SettingsHit::FontSizeMinus);
                let plus_r = find_rect(SettingsHit::FontSizePlus);
                let sz_l = minus_r.x.min(plus_r.x) + minus_r.w + 2.0 * s;
                let sz_r_edge = minus_r.x.max(plus_r.x) - 2.0 * s;
                let size_r =
                    Rect::new(sz_l, minus_r.y, (sz_r_edge - sz_l).max(32.0 * s), minus_r.h);
                draw_text_aligned(
                    dw,
                    rt,
                    &format!("{} pt", cfg.appearance.font_size_pt.round() as i32),
                    &fonts.small_ltr,
                    size_r,
                    &br_fg,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                );

                let prev_box =
                    Rect::new(left + 16.0 * s, y + 128.0 * s, max_w - 32.0 * s, 54.0 * s);
                rt.FillRoundedRectangle(&prev_box.rounded(4.0 * s), &br_input);
                rt.DrawRoundedRectangle(&prev_box.rounded(4.0 * s), &br_border, 1.0, None);
                if let Ok(pfmt) = create_preview_format(
                    dw,
                    &cfg.appearance.font_family,
                    cfg.appearance.font_size_pt.clamp(8.0, 24.0),
                    cfg.appearance.font_weight,
                    is_italic,
                    dpi,
                ) {
                    draw_text(
                        rt,
                        "The quick brown fox jumps over the lazy dog  0123456789  عَمّان",
                        &pfmt,
                        prev_box.inset(12.0 * s, 6.0 * s),
                        &br_fg,
                    );
                }
                y += card.h + gap;
            }

            // Card 4 & 5: Word wrap & Status bar
            let toggle_cards_1 = if ar {
                [
                    (
                        "التفاف النص",
                        "ملاءمة النص داخل عرض النافذة افتراضيًا",
                        SettingsHit::ToggleWordWrap,
                        cfg.editor.word_wrap,
                    ),
                    (
                        "شريط الحالة",
                        "عرض السطر والعمود والتكبير ونهايات الأسطر والترميز",
                        SettingsHit::ToggleStatusBar,
                        cfg.appearance.show_status_bar,
                    ),
                ]
            } else {
                [
                    (
                        "Word wrap",
                        "Fit text within the window by default",
                        SettingsHit::ToggleWordWrap,
                        cfg.editor.word_wrap,
                    ),
                    (
                        "Status bar",
                        "Show line, column, zoom, line endings, and encoding",
                        SettingsHit::ToggleStatusBar,
                        cfg.appearance.show_status_bar,
                    ),
                ]
            };
            for (title, desc, hit, on) in toggle_cards_1 {
                let card = Rect::new(left, y, max_w, (58.0 * s).round());
                rt.FillRoundedRectangle(&card.rounded(6.0 * s), &br_card);
                rt.DrawRoundedRectangle(&card.rounded(6.0 * s), &br_border, 1.0, None);
                let tw = (max_w - 86.0 * s).max(80.0 * s);
                draw_text(
                    rt,
                    title,
                    &fonts.card_title,
                    Rect::new(text_x(16.0 * s, tw), y + 8.0 * s, tw, 22.0 * s),
                    &br_fg,
                );
                draw_text(
                    rt,
                    desc,
                    &fonts.small,
                    Rect::new(text_x(16.0 * s, tw), y + 30.0 * s, tw, 20.0 * s),
                    &br_muted,
                );
                draw_toggle(hit, on);
                y += card.h + gap;
            }

            // Card 6: When Rusty Notepad starts + Clear session
            {
                let card = Rect::new(left, y, max_w, (92.0 * s).round());
                rt.FillRoundedRectangle(&card.rounded(6.0 * s), &br_card);
                rt.DrawRoundedRectangle(&card.rounded(6.0 * s), &br_border, 1.0, None);
                draw_text(
                    rt,
                    if ar {
                        "عند بدء تشغيل Rusty Notepad"
                    } else {
                        "When Rusty Notepad starts"
                    },
                    &fonts.card_title,
                    Rect::new(left + 16.0 * s, y + 10.0 * s, max_w - 32.0 * s, 26.0 * s),
                    &br_fg,
                );
                draw_pill(
                    SettingsHit::StartupRestore,
                    if ar {
                        "استعادة الجلسة السابقة"
                    } else {
                        "Continue previous session"
                    },
                    cfg.tabs_and_session.startup_behavior
                        == StartupBehavior::RestorePreviousSession,
                );
                draw_pill(
                    SettingsHit::StartupNewWindow,
                    if ar {
                        "فتح نافذة جديدة"
                    } else {
                        "Open a new window"
                    },
                    cfg.tabs_and_session.startup_behavior == StartupBehavior::NewWindow,
                );
                draw_pill(
                    SettingsHit::ClearSession,
                    if ar {
                        "مسح الاستعادة"
                    } else {
                        "Clear session"
                    },
                    false,
                );
                y += card.h + gap;
            }

            // Card 7: Opening files
            {
                let card = Rect::new(left, y, max_w, (92.0 * s).round());
                rt.FillRoundedRectangle(&card.rounded(6.0 * s), &br_card);
                rt.DrawRoundedRectangle(&card.rounded(6.0 * s), &br_border, 1.0, None);
                draw_text(
                    rt,
                    if ar {
                        "فتح الملفات"
                    } else {
                        "Opening files"
                    },
                    &fonts.card_title,
                    Rect::new(left + 16.0 * s, y + 10.0 * s, max_w - 32.0 * s, 26.0 * s),
                    &br_fg,
                );
                draw_pill(
                    SettingsHit::OpenNewTab,
                    if ar {
                        "فتح في علامة تبويب جديدة"
                    } else {
                        "Open in a new tab"
                    },
                    cfg.tabs_and_session.open_files_in == OpenFileBehavior::NewTab,
                );
                draw_pill(
                    SettingsHit::OpenNewWindow,
                    if ar {
                        "فتح في نافذة جديدة"
                    } else {
                        "Open in a new window"
                    },
                    cfg.tabs_and_session.open_files_in == OpenFileBehavior::NewWindow,
                );
                y += card.h + gap;
            }

            // Card 8..11: Proofing & Developer
            let toggle_cards_2 = if ar {
                [
                    (
                        "التدقيق الإملائي",
                        "تمييز الكلمات التي بها أخطاء إملائية في النص العادي",
                        SettingsHit::ToggleSpellCheck,
                        cfg.proofing.spell_check_enabled,
                    ),
                    (
                        "أرقام الأسطر",
                        "عرض هامش أرقام الأسطر في وضع البرمجة",
                        SettingsHit::ToggleLineNumbers,
                        cfg.developer.show_line_numbers_in_code_mode,
                    ),
                    (
                        "تلوين الصياغة",
                        "تلوين ملفات الشيفرة البرمجية تلقائيًا",
                        SettingsHit::ToggleSyntax,
                        cfg.developer.code_mode_default != CodeModeDefault::Off,
                    ),
                    (
                        "تنسيق Markdown",
                        "تفعيل اختصارات ومعاينة Markdown لملفات .md",
                        SettingsHit::ToggleMarkdown,
                        cfg.formatting.markdown_formatting_enabled,
                    ),
                ]
            } else {
                [
                    (
                        "Spell check",
                        "Highlight misspelled words in plain text",
                        SettingsHit::ToggleSpellCheck,
                        cfg.proofing.spell_check_enabled,
                    ),
                    (
                        "Line numbers",
                        "Show line number gutter in code mode",
                        SettingsHit::ToggleLineNumbers,
                        cfg.developer.show_line_numbers_in_code_mode,
                    ),
                    (
                        "Syntax highlighting",
                        "Automatically highlight source code files",
                        SettingsHit::ToggleSyntax,
                        cfg.developer.code_mode_default != CodeModeDefault::Off,
                    ),
                    (
                        "Markdown formatting",
                        "Enable Markdown shortcuts and preview on .md files",
                        SettingsHit::ToggleMarkdown,
                        cfg.formatting.markdown_formatting_enabled,
                    ),
                ]
            };
            for (title, desc, hit, on) in toggle_cards_2 {
                let card = Rect::new(left, y, max_w, (56.0 * s).round());
                rt.FillRoundedRectangle(&card.rounded(6.0 * s), &br_card);
                rt.DrawRoundedRectangle(&card.rounded(6.0 * s), &br_border, 1.0, None);
                let tw = (max_w - 86.0 * s).max(80.0 * s);
                draw_text(
                    rt,
                    title,
                    &fonts.card_title,
                    Rect::new(text_x(16.0 * s, tw), y + 7.0 * s, tw, 22.0 * s),
                    &br_fg,
                );
                draw_text(
                    rt,
                    desc,
                    &fonts.small,
                    Rect::new(text_x(16.0 * s, tw), y + 29.0 * s, tw, 18.0 * s),
                    &br_muted,
                );
                draw_toggle(hit, on);
                y += card.h + gap;
            }

            // Card 12: About, Updates & Reset
            {
                let card = Rect::new(left, y, max_w, (96.0 * s).round());
                rt.FillRoundedRectangle(&card.rounded(6.0 * s), &br_card);
                rt.DrawRoundedRectangle(&card.rounded(6.0 * s), &br_border, 1.0, None);
                draw_text(
                    rt,
                    if ar {
                        "حول Rusty Notepad"
                    } else {
                        "About Rusty Notepad"
                    },
                    &fonts.card_title,
                    Rect::new(left + 16.0 * s, y + 8.0 * s, max_w - 32.0 * s, 22.0 * s),
                    &br_fg,
                );
                let subtitle = self.update_status.as_deref().unwrap_or(concat!(
                    "Rusty Notepad v",
                    env!("CARGO_PKG_VERSION"),
                    " • Pure Rust • Direct2D / DirectWrite"
                ));
                draw_text(
                    rt,
                    subtitle,
                    &fonts.small,
                    Rect::new(left + 16.0 * s, y + 30.0 * s, max_w - 32.0 * s, 20.0 * s),
                    &br_muted,
                );
                draw_pill(
                    SettingsHit::CheckUpdates,
                    if ar {
                        "التحقق من التحديثات"
                    } else {
                        "Check for updates"
                    },
                    false,
                );
                draw_pill(
                    SettingsHit::ResetDefaults,
                    if ar {
                        "استعادة الافتراضي"
                    } else {
                        "Restore defaults"
                    },
                    false,
                );
            }

            rt.PopAxisAlignedClip();

            // Interactive Fluent vertical scrollbar on Settings page
            if geom.vscroll_thumb.h > 0.0 {
                let hot = dragging_scroll
                    || self.hover == SettingsHit::ScrollThumb
                    || self.hover == SettingsHit::ScrollTrack;
                let w_pill = if hot { 7.0 * s } else { 4.5 * s };
                let x_pill = geom.vscroll_thumb.x + (geom.vscroll_thumb.w - w_pill) * 0.5;
                let pill = Rect::new(
                    x_pill,
                    geom.vscroll_thumb.y + 3.0 * s,
                    w_pill,
                    (geom.vscroll_thumb.h - 6.0 * s).max(16.0 * s),
                );
                let color = if hot {
                    d2d_rgba(pal.scroll_thumb_hover, 0.92)
                } else {
                    d2d_rgba(pal.scroll_thumb, 0.58)
                };
                let br_sb = rt.CreateSolidColorBrush(&color, None)?;
                rt.FillRoundedRectangle(&pill.rounded(w_pill * 0.5), &br_sb);
            }

            // Sticky top bar with mirrored Back button + "Settings" heading
            let header = Rect::new(area.x, area.y, area.w, top_bar_h);
            rt.FillRectangle(&header.d2d(), &br_bg);
            rt.DrawLine(
                Vector2 {
                    X: area.x,
                    Y: area.y + top_bar_h - 0.5,
                },
                Vector2 {
                    X: area.x + area.w,
                    Y: area.y + top_bar_h - 0.5,
                },
                &br_border,
                1.0,
                None,
            );
            if self.pressed == SettingsHit::Back {
                rt.FillRoundedRectangle(&geom.back.rounded(4.0 * s), &br_pressed);
            } else if self.hover == SettingsHit::Back {
                rt.FillRoundedRectangle(&geom.back.rounded(4.0 * s), &br_hover);
            }
            {
                let cx = geom.back.x + geom.back.w * 0.5;
                let cy = geom.back.y + geom.back.h * 0.5;
                let dir = if rtl { 1.0 } else { -1.0 };
                rt.DrawLine(
                    Vector2 {
                        X: cx - 6.0 * s,
                        Y: cy,
                    },
                    Vector2 {
                        X: cx + 6.0 * s,
                        Y: cy,
                    },
                    &br_fg,
                    1.4 * s,
                    None,
                );
                rt.DrawLine(
                    Vector2 {
                        X: cx + dir * 6.0 * s,
                        Y: cy,
                    },
                    Vector2 {
                        X: cx + dir * 1.0 * s,
                        Y: cy - 5.0 * s,
                    },
                    &br_fg,
                    1.4 * s,
                    None,
                );
                rt.DrawLine(
                    Vector2 {
                        X: cx + dir * 6.0 * s,
                        Y: cy,
                    },
                    Vector2 {
                        X: cx + dir * 1.0 * s,
                        Y: cy + 5.0 * s,
                    },
                    &br_fg,
                    1.4 * s,
                    None,
                );
            }
            let head_r = if rtl {
                Rect::new(
                    area.x + 16.0 * s,
                    area.y + 8.0 * s,
                    (geom.back.x - area.x - 28.0 * s).max(60.0 * s),
                    40.0 * s,
                )
            } else {
                Rect::new(
                    geom.back.x + geom.back.w + 12.0 * s,
                    area.y + 8.0 * s,
                    260.0 * s,
                    40.0 * s,
                )
            };
            draw_text(
                rt,
                if ar { "الإعدادات" } else { "Settings" },
                &fonts.heading,
                head_r,
                &br_fg,
            );
        }
        Ok(())
    }
}
