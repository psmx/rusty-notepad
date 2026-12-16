//! Pure-Rust Direct2D Fluent interactive overlays:
//! - Single-line Fluent TextBox (with selection, cursor, clipboard, 2px bottom accent bar)
//! - Floating Windows 11 Find & Replace Card (anchored top-right in editor canvas)
//! - Modal Fluent Dialogs (Go to line, Save confirmation, Alert, About)
//! - Full In-Window Windows 11 Notepad Settings Page (Theme, Font + Live Preview, Word wrap,
//!   Startup, Opening files, Proofing, Developer, Language, Reset)
use crate::chrome::{Rect, UiFonts, create_preview_format, draw_text, draw_text_aligned};
use crate::contracts::*;
use crate::theme::{ThemePalette, d2d_color, d2d_rgba};
use windows::{
    Win32::Graphics::{Direct2D::*, DirectWrite::*},
    core::Result,
};
use windows_numerics::Vector2;

/// Self-contained Fluent single-line text input (pure Rust, zero Win32 child EDIT).
#[derive(Clone, Debug, Default)]
pub struct TextBox {
    pub text: String,
    pub caret: usize,  // UTF-8 byte offset
    pub anchor: usize, // UTF-8 byte offset
}

impl TextBox {
    pub fn set(&mut self, value: &str) {
        self.text.clear();
        self.text.push_str(value);
        self.caret = self.text.len();
        self.anchor = self.caret;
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
        self.text.replace_range(r.clone(), &clean);
        self.caret = r.start + clean.len();
        self.anchor = self.caret;
    }

    pub fn backspace(&mut self, ctrl: bool) {
        let r = self.selection_range();
        if !r.is_empty() {
            self.text.replace_range(r.clone(), "");
            self.caret = r.start;
            self.anchor = r.start;
            return;
        }
        if self.caret == 0 {
            return;
        }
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
            self.text.replace_range(r.clone(), "");
            self.caret = r.start;
            self.anchor = r.start;
            return;
        }
        if self.caret >= self.text.len() {
            return;
        }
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
    ) -> Result<()> {
        self.paint_with_right_pad(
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
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paint_with_right_pad(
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
        right_pad: f32,
    ) -> Result<()> {
        unsafe {
            let br_bg = rt.CreateSolidColorBrush(&d2d_color(pal.input_bg), None)?;
            let br_border = rt.CreateSolidColorBrush(&d2d_color(pal.border_strong), None)?;
            let br_accent = rt.CreateSolidColorBrush(&d2d_color(pal.accent), None)?;
            let br_fg = rt.CreateSolidColorBrush(&d2d_color(pal.fg), None)?;
            let br_muted = rt.CreateSolidColorBrush(&d2d_color(pal.fg_muted), None)?;
            let br_sel = rt.CreateSolidColorBrush(&d2d_color(pal.selection), None)?;
            let br_caret = rt.CreateSolidColorBrush(&d2d_color(pal.caret), None)?;

            rt.FillRoundedRectangle(&rect.rounded(4.0 * s), &br_bg);
            rt.DrawRoundedRectangle(&rect.rounded(4.0 * s), &br_border, 1.0, None);

            // Fluent bottom accent line when focused, subtle stronger bottom edge when unfocused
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

            let inner = Rect::new(
                rect.x + 8.0 * s,
                rect.y + 2.0 * s,
                (rect.w - 16.0 * s - right_pad).max(1.0),
                (rect.h - 4.0 * s).max(1.0),
            );
            rt.PushAxisAlignedClip(&inner.d2d(), D2D1_ANTIALIAS_MODE_ALIASED);
            if self.text.is_empty() {
                draw_text(rt, placeholder, &fonts.body, inner, &br_muted);
                if focused && blink {
                    let cy = inner.y + 3.0 * s;
                    rt.FillRectangle(
                        &Rect::new(
                            inner.x,
                            cy,
                            (1.5 * s).max(1.0),
                            (inner.h - 6.0 * s).max(8.0),
                        )
                        .d2d(),
                        &br_caret,
                    );
                }
            } else {
                let utf16: Vec<u16> = self.text.encode_utf16().collect();
                if let Ok(layout) = dw.CreateTextLayout(&utf16, &fonts.body, 10_000.0, inner.h) {
                    let _ = layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    let caret_u16 = self.text[..self.caret.min(self.text.len())]
                        .encode_utf16()
                        .count() as u32;
                    let (mut cx, mut cy, mut hm) =
                        (0.0f32, 0.0f32, DWRITE_HIT_TEST_METRICS::default());
                    let _ = layout.HitTestTextPosition(caret_u16, false, &mut cx, &mut cy, &mut hm);
                    let scroll_x = if cx > inner.w - 6.0 * s {
                        cx - (inner.w - 12.0 * s)
                    } else {
                        0.0
                    };
                    let sel = self.selection_range();
                    if !sel.is_empty() {
                        let a = self.text[..sel.start].encode_utf16().count() as u32;
                        let b = self.text[..sel.end].encode_utf16().count() as u32;
                        let (mut sx1, mut sy1, mut m1) =
                            (0.0f32, 0.0f32, DWRITE_HIT_TEST_METRICS::default());
                        let (mut sx2, mut sy2, mut m2) =
                            (0.0f32, 0.0f32, DWRITE_HIT_TEST_METRICS::default());
                        let _ = layout.HitTestTextPosition(a, false, &mut sx1, &mut sy1, &mut m1);
                        let _ = layout.HitTestTextPosition(b, false, &mut sx2, &mut sy2, &mut m2);
                        let (lx, rx) = (sx1.min(sx2), sx1.max(sx2));
                        rt.FillRectangle(
                            &Rect::new(
                                inner.x + lx - scroll_x,
                                inner.y + 3.0 * s,
                                (rx - lx).max(1.0),
                                (inner.h - 6.0 * s).max(8.0),
                            )
                            .d2d(),
                            &br_sel,
                        );
                    }
                    rt.DrawTextLayout(
                        Vector2 {
                            X: inner.x - scroll_x,
                            Y: inner.y,
                        },
                        &layout,
                        &br_fg,
                        D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                    );
                    if focused && blink {
                        rt.FillRectangle(
                            &Rect::new(
                                inner.x + cx - scroll_x,
                                inner.y + 3.0 * s,
                                (1.5 * s).max(1.0),
                                (inner.h - 6.0 * s).max(8.0),
                            )
                            .d2d(),
                            &br_caret,
                        );
                    }
                }
            }
            rt.PopAxisAlignedClip();
        }
        Ok(())
    }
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
    pub not_found: bool,
    pub hover: FindHit,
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
            not_found: false,
            hover: FindHit::None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FindBarLayout {
    pub card: Rect,
    pub toggle_replace: Rect,
    pub find_input: Rect,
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
        let card_w = (460.0 * s).min((editor_rect.w - 24.0 * s).max(260.0 * s));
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
            (editor_rect.x + editor_rect.w - card_w - 18.0 * s).max(editor_rect.x + 8.0 * s)
        };
        let cy = editor_rect.y + 10.0 * s;
        let card = Rect::new(cx, cy, card_w, card_h);

        let y1 = cy + pad;
        let chev_w = (26.0 * s).round();
        let icon_w = (28.0 * s).round();
        let toggle_replace = Rect::new(cx + pad, y1, chev_w, row_h);
        let btn_close = Rect::new(cx + card_w - pad - icon_w, y1, icon_w, row_h);
        let btn_prev = Rect::new(btn_close.x - gap * 0.5 - icon_w, y1, icon_w, row_h);
        let btn_next = Rect::new(btn_prev.x - gap * 0.5 - icon_w, y1, icon_w, row_h);
        let input_x = toggle_replace.x + chev_w + gap;
        let input_w = (btn_next.x - gap - input_x).max(80.0 * s);
        let find_input = Rect::new(input_x, y1, input_w, row_h);
        let count_w = (68.0 * s).min(input_w * 0.45);
        let count_rect = Rect::new(
            find_input.x + find_input.w - count_w - 4.0 * s,
            y1,
            count_w,
            row_h,
        );

        let mut next_y = y1 + row_h + gap;
        let mut replace_input = Rect::default();
        let mut btn_replace = Rect::default();
        let mut btn_replace_all = Rect::default();
        if self.show_replace {
            let bw_all = (78.0 * s).round();
            let bw_one = (66.0 * s).round();
            btn_replace_all = Rect::new(cx + card_w - pad - bw_all, next_y, bw_all, row_h);
            btn_replace = Rect::new(btn_replace_all.x - gap - bw_one, next_y, bw_one, row_h);
            let rw = (btn_replace.x - gap - input_x).max(80.0 * s);
            replace_input = Rect::new(input_x, next_y, rw, row_h);
            next_y += row_h + gap;
        }

        // Compact Fluent option pills row
        let pw = (34.0 * s).round();
        let opt_case = Rect::new(input_x, next_y, pw, opt_h);
        let opt_word = Rect::new(opt_case.x + pw + gap, next_y, pw, opt_h);
        let opt_regex = Rect::new(opt_word.x + pw + gap, next_y, pw, opt_h);
        let opt_wrap = Rect::new(opt_regex.x + pw + gap, next_y, (56.0 * s).round(), opt_h);

        FindBarLayout {
            card,
            toggle_replace,
            find_input,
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
            let br_fg = rt.CreateSolidColorBrush(&d2d_color(pal.fg), None)?;
            let br_muted = rt.CreateSolidColorBrush(&d2d_color(pal.fg_muted), None)?;
            let br_accent = rt.CreateSolidColorBrush(&d2d_color(pal.accent), None)?;
            let br_accent_bg = rt.CreateSolidColorBrush(&d2d_rgba(pal.accent, 0.18), None)?;
            let br_err = rt.CreateSolidColorBrush(&d2d_color(pal.error_fg), None)?;
            let br_btn = rt.CreateSolidColorBrush(&d2d_color(pal.card_bg), None)?;

            rt.FillRoundedRectangle(&l.card.rounded(8.0 * s), &br_bg);
            rt.DrawRoundedRectangle(&l.card.rounded(8.0 * s), &br_border, 1.0, None);

            // Chevron toggle replace button
            if self.hover == FindHit::ToggleReplace {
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

            // Find input box (reserve right padding for match counter when text is non-empty)
            let find_box_clip_pad = if self.find_box.text.is_empty() {
                0.0
            } else {
                l.count_rect.w + 6.0 * s
            };
            self.find_box.paint_with_right_pad(
                dw,
                rt,
                l.find_input,
                find_hint,
                fonts,
                pal,
                self.focus == FindFocus::FindInput,
                blink,
                s,
                find_box_clip_pad,
            )?;

            // Match counter inside right edge of find box
            if !self.find_box.text.is_empty() {
                let status = if self.not_found || self.match_total == 0 {
                    "No results".to_owned()
                } else if let Some(idx) = self.match_index {
                    format!("{} of {}", idx + 1, self.match_total)
                } else {
                    format!("{}", self.match_total)
                };
                draw_text_aligned(
                    dw,
                    rt,
                    &status,
                    &fonts.small,
                    l.count_rect,
                    if self.not_found { &br_err } else { &br_muted },
                    DWRITE_TEXT_ALIGNMENT_TRAILING,
                );
            }

            // Down arrow (Find Next), Up arrow (Find Prev), Close (X)
            for (hit, rect, kind) in [
                (FindHit::FindNext, l.btn_next, 0),
                (FindHit::FindPrev, l.btn_prev, 1),
                (FindHit::Close, l.btn_close, 2),
            ] {
                if self.hover == hit {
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
                    self.focus == FindFocus::ReplaceInput,
                    blink,
                    s,
                )?;
                for (hit, rect, label) in [
                    (FindHit::ReplaceOne, l.btn_replace, replace_lbl),
                    (FindHit::ReplaceAll, l.btn_replace_all, replace_all_lbl),
                ] {
                    let bg = if self.hover == hit {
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

            // Search option pills
            for (hit, rect, active, text) in [
                (FindHit::ToggleCase, l.opt_case, self.case_sensitive, "Aa"),
                (FindHit::ToggleWholeWord, l.opt_word, self.whole_word, "ab"),
                (FindHit::ToggleRegex, l.opt_regex, self.regex, ".*"),
                (FindHit::ToggleWrap, l.opt_wrap, self.wrap_around, "Wrap"),
            ] {
                if active {
                    rt.FillRoundedRectangle(&rect.rounded(4.0 * s), &br_accent_bg);
                    rt.DrawRoundedRectangle(&rect.rounded(4.0 * s), &br_accent, 1.0, None);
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
                    &fonts.small,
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
// Modal Fluent Dialogs (Go To Line, Confirm Save, Alert, About)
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
    pub fn layout(&self, w: f32, h: f32, s: f32) -> (Rect, Rect, [Rect; 3]) {
        let cw = (380.0 * s).min((w - 32.0 * s).max(240.0 * s));
        let ch = match self {
            ModalDialog::GotoLine { .. } => (182.0 * s).round(),
            ModalDialog::ConfirmSave { .. } => (166.0 * s).round(),
            ModalDialog::Alert { .. } => (156.0 * s).round(),
            ModalDialog::About { .. } => (210.0 * s).round(),
        };
        let card = Rect::new(((w - cw) * 0.5).round(), ((h - ch) * 0.45).round(), cw, ch);
        let pad = (20.0 * s).round();
        let input = Rect::new(card.x + pad, card.y + 76.0 * s, cw - pad * 2.0, 32.0 * s);
        let btn_h = (32.0 * s).round();
        let by = card.y + card.h - pad - btn_h;
        let gap = (8.0 * s).round();
        let buttons = match self {
            ModalDialog::ConfirmSave { .. } => {
                let bw = ((cw - pad * 2.0 - gap * 2.0) / 3.0).floor();
                [
                    Rect::new(card.x + pad, by, bw, btn_h),
                    Rect::new(card.x + pad + bw + gap, by, bw, btn_h),
                    Rect::new(card.x + pad + (bw + gap) * 2.0, by, bw, btn_h),
                ]
            }
            ModalDialog::GotoLine { .. } => {
                let bw = ((cw - pad * 2.0 - gap) * 0.5).floor();
                [
                    Rect::new(card.x + pad, by, bw, btn_h),
                    Rect::default(),
                    Rect::new(card.x + pad + bw + gap, by, bw, btn_h),
                ]
            }
            ModalDialog::Alert { .. } | ModalDialog::About { .. } => {
                let bw = (104.0 * s).round();
                [
                    Rect::new(card.x + card.w - pad - bw, by, bw, btn_h),
                    Rect::default(),
                    Rect::default(),
                ]
            }
        };
        (card, input, buttons)
    }

    pub fn hit_test(&self, w: f32, h: f32, s: f32, px: f32, py: f32) -> ModalHit {
        let (card, input, btns) = self.layout(w, h, s);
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
        blink: bool,
        s: f32,
    ) -> Result<()> {
        let (card, input, btns) = self.layout(w, h, s);
        let pad = (20.0 * s).round();
        unsafe {
            let br_dim = rt.CreateSolidColorBrush(&d2d_rgba(0x000000, 0.42), None)?;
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
                card.y + 46.0 * s,
                card.w - pad * 2.0,
                56.0 * s,
            );

            let draw_btn = |rect: Rect, text: &str, primary: bool, hot: bool| {
                if rect.w <= 0.0 {
                    return;
                }
                if primary {
                    rt.FillRoundedRectangle(
                        &rect.rounded(4.0 * s),
                        if hot { &br_accent_hot } else { &br_accent },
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
                        if hot { &br_hover } else { &br_btn },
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
                    draw_text(rt, "Go to line", &fonts.card_title, title_r, &br_fg);
                    let sub = format!("Line number (1 - {max_line})");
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
                    tb.paint(dw, rt, input, "Line number", fonts, pal, true, blink, s)?;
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
                    draw_btn(btns[0], "Go to", true, hover == ModalHit::Primary);
                    draw_btn(btns[2], "Cancel", false, hover == ModalHit::Cancel);
                }
                ModalDialog::ConfirmSave { filename, .. } => {
                    draw_text(rt, "Notepad", &fonts.card_title, title_r, &br_fg);
                    let msg = format!("Do you want to save changes to {filename}?");
                    draw_text(rt, &msg, &fonts.body, body_r, &br_muted);
                    draw_btn(btns[0], "Save", true, hover == ModalHit::Primary);
                    draw_btn(btns[1], "Don't save", false, hover == ModalHit::Secondary);
                    draw_btn(btns[2], "Cancel", false, hover == ModalHit::Cancel);
                }
                ModalDialog::Alert { title, body } => {
                    draw_text(rt, title, &fonts.card_title, title_r, &br_fg);
                    draw_text(rt, body, &fonts.body, body_r, &br_muted);
                    draw_btn(btns[0], "OK", true, hover == ModalHit::Primary);
                }
                ModalDialog::About { version } => {
                    draw_text(rt, "Rusty Notepad", &fonts.card_title, title_r, &br_fg);
                    let lines = [
                        format!("Rusty Notepad {version}"),
                        "100% Pure Rust • Direct2D / DirectWrite / Win32".to_owned(),
                        "Persistent AVL Rope Engine • 86 Locales • Atomic Save".to_owned(),
                    ];
                    for (i, line) in lines.iter().enumerate() {
                        draw_text(
                            rt,
                            line,
                            &fonts.body,
                            Rect::new(
                                card.x + pad,
                                card.y + (52.0 + i as f32 * 24.0) * s,
                                card.w - pad * 2.0,
                                22.0 * s,
                            ),
                            if i == 0 { &br_fg } else { &br_muted },
                        );
                    }
                    draw_btn(btns[0], "Close", true, hover == ModalHit::Primary);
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
    ThemeLight,
    ThemeDark,
    ThemeSystem,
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
    OpenNewTab,
    OpenNewWindow,
    ToggleSpellCheck,
    ToggleLineNumbers,
    ToggleSyntax,
    ToggleMarkdown,
    ResetDefaults,
}

#[derive(Clone, Debug, Default)]
pub struct SettingsState {
    pub open: bool,
    pub scroll_y: f32,
    pub hover: SettingsHit,
}

pub struct SettingsGeometry {
    pub back: Rect,
    pub items: Vec<(SettingsHit, Rect)>,
    pub content_height: f32,
}

impl SettingsState {
    pub fn build_geometry(&self, area: Rect, s: f32) -> SettingsGeometry {
        let mut items = Vec::new();
        let pad_x = (36.0 * s).min(area.w * 0.06);
        let max_w = (760.0 * s).min((area.w - pad_x * 2.0).max(260.0 * s));
        let left = area.x + ((area.w - max_w) * 0.5).max(pad_x);
        let top_bar_h = (56.0 * s).round();
        let back = Rect::new(area.x + 14.0 * s, area.y + 10.0 * s, 36.0 * s, 34.0 * s);
        items.push((SettingsHit::Back, back));

        let mut y = area.y + top_bar_h + 8.0 * s - self.scroll_y;
        let gap = (10.0 * s).round();
        let btn_h = (30.0 * s).round();
        let pill_gap = (8.0 * s).round();

        // Card 1: App theme (h = 92)
        {
            let h = (92.0 * s).round();
            let py = y + 48.0 * s;
            let bw = ((max_w - 32.0 * s - pill_gap * 2.0) / 3.0).min(168.0 * s);
            items.push((
                SettingsHit::ThemeLight,
                Rect::new(left + 16.0 * s, py, bw, btn_h),
            ));
            items.push((
                SettingsHit::ThemeDark,
                Rect::new(left + 16.0 * s + bw + pill_gap, py, bw, btn_h),
            ));
            items.push((
                SettingsHit::ThemeSystem,
                Rect::new(left + 16.0 * s + (bw + pill_gap) * 2.0, py, bw, btn_h),
            ));
            y += h + gap;
        }

        // Card 2: Font + live preview (h = 196)
        {
            let h = (196.0 * s).round();
            let row1 = y + 48.0 * s;
            let nav_w = (30.0 * s).round();
            items.push((
                SettingsHit::FontPrev,
                Rect::new(left + 16.0 * s, row1, nav_w, btn_h),
            ));
            items.push((
                SettingsHit::FontNext,
                Rect::new(left + 16.0 * s + 190.0 * s, row1, nav_w, btn_h),
            ));
            items.push((
                SettingsHit::FontDialog,
                Rect::new(left + max_w - 16.0 * s - 116.0 * s, row1, 116.0 * s, btn_h),
            ));

            let row2 = y + 88.0 * s;
            let sw = (72.0 * s).round();
            items.push((
                SettingsHit::FontStyleRegular,
                Rect::new(left + 16.0 * s, row2, sw, btn_h),
            ));
            items.push((
                SettingsHit::FontStyleItalic,
                Rect::new(left + 16.0 * s + sw + pill_gap, row2, sw, btn_h),
            ));
            items.push((
                SettingsHit::FontStyleBold,
                Rect::new(left + 16.0 * s + (sw + pill_gap) * 2.0, row2, sw, btn_h),
            ));

            let sz_right = left + max_w - 16.0 * s;
            items.push((
                SettingsHit::FontSizePlus,
                Rect::new(sz_right - nav_w, row2, nav_w, btn_h),
            ));
            items.push((
                SettingsHit::FontSizeMinus,
                Rect::new(sz_right - nav_w * 2.0 - 54.0 * s, row2, nav_w, btn_h),
            ));
            y += h + gap;
        }

        // Card 3: Word wrap toggle (h = 58)
        let toggle_rect = |row_y: f32, row_h: f32| {
            let tw = (44.0 * s).round();
            let th = (22.0 * s).round();
            Rect::new(
                left + max_w - 16.0 * s - tw,
                row_y + (row_h - th) * 0.5,
                tw,
                th,
            )
        };
        {
            let h = (58.0 * s).round();
            items.push((SettingsHit::ToggleWordWrap, toggle_rect(y, h)));
            y += h + gap;
        }
        // Card 4: Status bar toggle (h = 58)
        {
            let h = (58.0 * s).round();
            items.push((SettingsHit::ToggleStatusBar, toggle_rect(y, h)));
            y += h + gap;
        }
        // Card 5: Opening Notepad (h = 92)
        {
            let h = (92.0 * s).round();
            let py = y + 48.0 * s;
            let bw = ((max_w - 32.0 * s - pill_gap) * 0.5).min(260.0 * s);
            items.push((
                SettingsHit::StartupRestore,
                Rect::new(left + 16.0 * s, py, bw, btn_h),
            ));
            items.push((
                SettingsHit::StartupNewWindow,
                Rect::new(left + 16.0 * s + bw + pill_gap, py, bw, btn_h),
            ));
            y += h + gap;
        }
        // Card 6: Opening files (h = 92)
        {
            let h = (92.0 * s).round();
            let py = y + 48.0 * s;
            let bw = ((max_w - 32.0 * s - pill_gap) * 0.5).min(220.0 * s);
            items.push((
                SettingsHit::OpenNewTab,
                Rect::new(left + 16.0 * s, py, bw, btn_h),
            ));
            items.push((
                SettingsHit::OpenNewWindow,
                Rect::new(left + 16.0 * s + bw + pill_gap, py, bw, btn_h),
            ));
            y += h + gap;
        }
        // Card 7..10: Proofing & Developer toggles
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
        // Card 11: Reset & About (h = 66)
        {
            let h = (66.0 * s).round();
            let rw = (132.0 * s).round();
            items.push((
                SettingsHit::ResetDefaults,
                Rect::new(
                    left + max_w - 16.0 * s - rw,
                    y + (h - btn_h) * 0.5,
                    rw,
                    btn_h,
                ),
            ));
            y += h + 28.0 * s;
        }

        let content_height = (y + self.scroll_y) - (area.y + top_bar_h);
        SettingsGeometry {
            back,
            items,
            content_height,
        }
    }

    pub fn hit_test(&self, area: Rect, s: f32, px: f32, py: f32) -> SettingsHit {
        if !self.open || !area.contains(px, py) {
            return SettingsHit::None;
        }
        let geom = self.build_geometry(area, s);
        if geom.back.contains(px, py) {
            return SettingsHit::Back;
        }
        let top_bar_h = (56.0 * s).round();
        if py < area.y + top_bar_h {
            return SettingsHit::None;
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
        &self,
        dw: &IDWriteFactory,
        rt: &ID2D1HwndRenderTarget,
        area: Rect,
        fonts: &UiFonts,
        pal: &ThemePalette,
        cfg: &AppSettings,
        dpi: u32,
        s: f32,
    ) -> Result<()> {
        if !self.open {
            return Ok(());
        }
        let geom = self.build_geometry(area, s);
        let pad_x = (36.0 * s).min(area.w * 0.06);
        let max_w = (760.0 * s).min((area.w - pad_x * 2.0).max(260.0 * s));
        let left = area.x + ((area.w - max_w) * 0.5).max(pad_x);
        let top_bar_h = (56.0 * s).round();
        let gap = (10.0 * s).round();

        unsafe {
            let br_bg = rt.CreateSolidColorBrush(&d2d_color(pal.settings_bg), None)?;
            let br_card = rt.CreateSolidColorBrush(&d2d_color(pal.card_bg), None)?;
            let br_border = rt.CreateSolidColorBrush(&d2d_color(pal.border), None)?;
            let br_border_s = rt.CreateSolidColorBrush(&d2d_color(pal.border_strong), None)?;
            let br_fg = rt.CreateSolidColorBrush(&d2d_color(pal.fg), None)?;
            let br_muted = rt.CreateSolidColorBrush(&d2d_color(pal.fg_muted), None)?;
            let br_hover = rt.CreateSolidColorBrush(&d2d_color(pal.hover), None)?;
            let br_accent = rt.CreateSolidColorBrush(&d2d_color(pal.accent), None)?;
            let br_accent_fg = rt.CreateSolidColorBrush(&d2d_color(pal.accent_fg), None)?;
            let br_input = rt.CreateSolidColorBrush(&d2d_color(pal.input_bg), None)?;

            rt.FillRectangle(&area.d2d(), &br_bg);

            // Scrollable cards clipped below header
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
                    let bg = if self.hover == target {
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
                                X: r.x + r.w - rad,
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
                                X: r.x + rad,
                                Y: r.y + rad,
                            },
                            radiusX: knob_r,
                            radiusY: knob_r,
                        },
                        &br_muted,
                    );
                }
            };

            let mut y = area.y + top_bar_h + 8.0 * s - self.scroll_y;

            // Card 1: App theme
            {
                let card = Rect::new(left, y, max_w, (92.0 * s).round());
                rt.FillRoundedRectangle(&card.rounded(6.0 * s), &br_card);
                rt.DrawRoundedRectangle(&card.rounded(6.0 * s), &br_border, 1.0, None);
                draw_text(
                    rt,
                    "App theme",
                    &fonts.card_title,
                    Rect::new(left + 16.0 * s, y + 10.0 * s, max_w - 32.0 * s, 26.0 * s),
                    &br_fg,
                );
                draw_pill(
                    SettingsHit::ThemeLight,
                    "Light",
                    cfg.appearance.theme == ThemeMode::Light,
                );
                draw_pill(
                    SettingsHit::ThemeDark,
                    "Dark",
                    cfg.appearance.theme == ThemeMode::Dark,
                );
                draw_pill(
                    SettingsHit::ThemeSystem,
                    "Use system setting",
                    cfg.appearance.theme == ThemeMode::System,
                );
                y += card.h + gap;
            }

            // Card 2: Font + live preview
            {
                let card = Rect::new(left, y, max_w, (196.0 * s).round());
                rt.FillRoundedRectangle(&card.rounded(6.0 * s), &br_card);
                rt.DrawRoundedRectangle(&card.rounded(6.0 * s), &br_border, 1.0, None);
                draw_text(
                    rt,
                    "Font",
                    &fonts.card_title,
                    Rect::new(left + 16.0 * s, y + 10.0 * s, max_w - 32.0 * s, 26.0 * s),
                    &br_fg,
                );

                draw_pill(SettingsHit::FontPrev, "<", false);
                draw_pill(SettingsHit::FontNext, ">", false);
                let fam_r = Rect::new(left + 50.0 * s, y + 48.0 * s, 152.0 * s, 30.0 * s);
                rt.FillRoundedRectangle(&fam_r.rounded(4.0 * s), &br_input);
                rt.DrawRoundedRectangle(&fam_r.rounded(4.0 * s), &br_border, 1.0, None);
                draw_text_aligned(
                    dw,
                    rt,
                    &cfg.appearance.font_family,
                    &fonts.body,
                    fam_r.inset(8.0 * s, 0.0),
                    &br_fg,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                );
                draw_pill(SettingsHit::FontDialog, "More fonts...", false);

                let is_italic = cfg.appearance.font_style != FontStyle::Normal;
                let is_bold = cfg.appearance.font_weight >= 600;
                draw_pill(
                    SettingsHit::FontStyleRegular,
                    "Regular",
                    !is_italic && !is_bold,
                );
                draw_pill(SettingsHit::FontStyleItalic, "Italic", is_italic);
                draw_pill(SettingsHit::FontStyleBold, "Bold", is_bold);

                draw_pill(SettingsHit::FontSizeMinus, "-", false);
                draw_pill(SettingsHit::FontSizePlus, "+", false);
                let minus_r = find_rect(SettingsHit::FontSizeMinus);
                let size_r = Rect::new(
                    minus_r.x + minus_r.w + 4.0 * s,
                    minus_r.y,
                    46.0 * s,
                    minus_r.h,
                );
                draw_text_aligned(
                    dw,
                    rt,
                    &format!("{} pt", cfg.appearance.font_size_pt.round() as i32),
                    &fonts.body,
                    size_r,
                    &br_fg,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                );

                // Live font preview box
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

            // Card 3: Word wrap
            for (title, desc, hit, on) in [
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
            ] {
                let card = Rect::new(left, y, max_w, (58.0 * s).round());
                rt.FillRoundedRectangle(&card.rounded(6.0 * s), &br_card);
                rt.DrawRoundedRectangle(&card.rounded(6.0 * s), &br_border, 1.0, None);
                draw_text(
                    rt,
                    title,
                    &fonts.card_title,
                    Rect::new(left + 16.0 * s, y + 8.0 * s, max_w - 90.0 * s, 22.0 * s),
                    &br_fg,
                );
                draw_text(
                    rt,
                    desc,
                    &fonts.small,
                    Rect::new(left + 16.0 * s, y + 30.0 * s, max_w - 90.0 * s, 20.0 * s),
                    &br_muted,
                );
                draw_toggle(hit, on);
                y += card.h + gap;
            }

            // Card 5: Opening Notepad
            {
                let card = Rect::new(left, y, max_w, (92.0 * s).round());
                rt.FillRoundedRectangle(&card.rounded(6.0 * s), &br_card);
                rt.DrawRoundedRectangle(&card.rounded(6.0 * s), &br_border, 1.0, None);
                draw_text(
                    rt,
                    "When Notepad starts",
                    &fonts.card_title,
                    Rect::new(left + 16.0 * s, y + 10.0 * s, max_w - 32.0 * s, 26.0 * s),
                    &br_fg,
                );
                draw_pill(
                    SettingsHit::StartupRestore,
                    "Open content from previous session",
                    cfg.tabs_and_session.startup_behavior
                        == StartupBehavior::RestorePreviousSession,
                );
                draw_pill(
                    SettingsHit::StartupNewWindow,
                    "Open a new window",
                    cfg.tabs_and_session.startup_behavior == StartupBehavior::NewWindow,
                );
                y += card.h + gap;
            }

            // Card 6: Opening files
            {
                let card = Rect::new(left, y, max_w, (92.0 * s).round());
                rt.FillRoundedRectangle(&card.rounded(6.0 * s), &br_card);
                rt.DrawRoundedRectangle(&card.rounded(6.0 * s), &br_border, 1.0, None);
                draw_text(
                    rt,
                    "Opening files",
                    &fonts.card_title,
                    Rect::new(left + 16.0 * s, y + 10.0 * s, max_w - 32.0 * s, 26.0 * s),
                    &br_fg,
                );
                draw_pill(
                    SettingsHit::OpenNewTab,
                    "Open in a new tab",
                    cfg.tabs_and_session.open_files_in == OpenFileBehavior::NewTab,
                );
                draw_pill(
                    SettingsHit::OpenNewWindow,
                    "Open in a new window",
                    cfg.tabs_and_session.open_files_in == OpenFileBehavior::NewWindow,
                );
                y += card.h + gap;
            }

            // Card 7..10: Proofing & Developer
            for (title, desc, hit, on) in [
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
            ] {
                let card = Rect::new(left, y, max_w, (56.0 * s).round());
                rt.FillRoundedRectangle(&card.rounded(6.0 * s), &br_card);
                rt.DrawRoundedRectangle(&card.rounded(6.0 * s), &br_border, 1.0, None);
                draw_text(
                    rt,
                    title,
                    &fonts.card_title,
                    Rect::new(left + 16.0 * s, y + 7.0 * s, max_w - 90.0 * s, 22.0 * s),
                    &br_fg,
                );
                draw_text(
                    rt,
                    desc,
                    &fonts.small,
                    Rect::new(left + 16.0 * s, y + 29.0 * s, max_w - 90.0 * s, 18.0 * s),
                    &br_muted,
                );
                draw_toggle(hit, on);
                y += card.h + gap;
            }

            // Card 11: About & Reset
            {
                let card = Rect::new(left, y, max_w, (66.0 * s).round());
                rt.FillRoundedRectangle(&card.rounded(6.0 * s), &br_card);
                rt.DrawRoundedRectangle(&card.rounded(6.0 * s), &br_border, 1.0, None);
                draw_text(
                    rt,
                    "About Rusty Notepad",
                    &fonts.card_title,
                    Rect::new(left + 16.0 * s, y + 10.0 * s, max_w - 170.0 * s, 22.0 * s),
                    &br_fg,
                );
                draw_text(
                    rt,
                    "Rusty Notepad v1.0.1 • Pure Rust • Direct2D / DirectWrite",
                    &fonts.small,
                    Rect::new(left + 16.0 * s, y + 34.0 * s, max_w - 170.0 * s, 20.0 * s),
                    &br_muted,
                );
                draw_pill(SettingsHit::ResetDefaults, "Restore defaults", false);
            }

            rt.PopAxisAlignedClip();

            // Subtle Fluent scrollbar indicator on Settings page when scrollable
            let view_h = (area.h - top_bar_h).max(1.0);
            if geom.content_height > view_h + 4.0 {
                let sb_w = 5.0 * s;
                let sb_x = area.x + area.w - sb_w - 4.0 * s;
                let thumb_h = ((view_h / geom.content_height) * view_h).clamp(28.0 * s, view_h);
                let max_scroll = (geom.content_height - view_h).max(1.0);
                let frac = (self.scroll_y / max_scroll).clamp(0.0, 1.0);
                let ty = area.y + top_bar_h + 4.0 * s + frac * (view_h - thumb_h - 8.0 * s);
                let br_sb = rt.CreateSolidColorBrush(&d2d_rgba(pal.scroll_thumb, 0.55), None)?;
                rt.FillRoundedRectangle(
                    &Rect::new(sb_x, ty, sb_w, thumb_h).rounded(sb_w * 0.5),
                    &br_sb,
                );
            }

            // Sticky top bar with Back button + "Settings" heading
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
            if self.hover == SettingsHit::Back {
                rt.FillRoundedRectangle(&geom.back.rounded(4.0 * s), &br_hover);
            }
            // Crisp back arrow '<-'
            {
                let cx = geom.back.x + geom.back.w * 0.5;
                let cy = geom.back.y + geom.back.h * 0.5;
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
                        X: cx - 6.0 * s,
                        Y: cy,
                    },
                    Vector2 {
                        X: cx - 1.0 * s,
                        Y: cy - 5.0 * s,
                    },
                    &br_fg,
                    1.4 * s,
                    None,
                );
                rt.DrawLine(
                    Vector2 {
                        X: cx - 6.0 * s,
                        Y: cy,
                    },
                    Vector2 {
                        X: cx - 1.0 * s,
                        Y: cy + 5.0 * s,
                    },
                    &br_fg,
                    1.4 * s,
                    None,
                );
            }
            draw_text(
                rt,
                "Settings",
                &fonts.heading,
                Rect::new(
                    geom.back.x + geom.back.w + 12.0 * s,
                    area.y + 8.0 * s,
                    260.0 * s,
                    40.0 * s,
                ),
                &br_fg,
            );
        }
        Ok(())
    }
}
