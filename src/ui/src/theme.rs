//! Windows 11 Notepad Fluent theme tokens, DWM immersive chrome, and UI text hygiene.
use crate::contracts::ThemeMode;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::Common::D2D1_COLOR_F,
            Dwm::{
                DWM_WINDOW_CORNER_PREFERENCE, DWMWA_BORDER_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
                DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
            },
            Gdi::{COLOR_HIGHLIGHT, COLOR_WINDOW, COLOR_WINDOWTEXT, GetSysColor},
        },
        System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            WindowsAndMessaging::{
                SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
            },
        },
    },
    core::{BOOL, w},
};

/// Complete Windows 11 Notepad Fluent surface & text palette.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemePalette {
    pub dark: bool,
    pub high_contrast: bool,
    /// Titlebar / Mica tab strip backdrop.
    pub title_bg: u32,
    /// Titlebar backdrop when the window is unfocused.
    pub title_bg_inactive: u32,
    /// Active tab fill & menu bar surface (seamlessly joined).
    pub bar_bg: u32,
    /// Main text editor canvas background.
    pub editor_bg: u32,
    /// Bottom status bar surface.
    pub status_bg: u32,
    /// Settings page outer canvas.
    pub settings_bg: u32,
    /// Settings card / dialog / popup surface.
    pub card_bg: u32,
    /// Elevated popup menu & floating find card surface.
    pub popup_bg: u32,
    /// Text input box background.
    pub input_bg: u32,
    /// Primary text & icons.
    pub fg: u32,
    /// Secondary text (inactive tabs, status bar, shortcuts, captions).
    pub fg_muted: u32,
    /// Disabled text.
    pub fg_disabled: u32,
    /// Subtle 1px dividers & control outlines.
    pub border: u32,
    /// Stronger card/popup border.
    pub border_strong: u32,
    /// Hover pill fill on menu/bar/popup surfaces.
    pub hover: u32,
    /// Hover fill on titlebar/inactive tab surfaces.
    pub title_hover: u32,
    /// Pressed fill.
    pub pressed: u32,
    /// Fluent accent (focus bar, toggle ON, primary buttons).
    pub accent: u32,
    /// Accent hover state.
    pub accent_hover: u32,
    /// Text on accent fill.
    pub accent_fg: u32,
    /// Editor selection fill.
    pub selection: u32,
    /// Editor unfocused selection fill.
    pub selection_inactive: u32,
    /// Active find match highlight.
    pub match_active: u32,
    /// Other visible find match highlight.
    pub match_other: u32,
    /// Caret color.
    pub caret: u32,
    /// Scrollbar thumb idle & hover colors.
    pub scroll_thumb: u32,
    pub scroll_thumb_hover: u32,
    /// Close button hover/pressed colors.
    pub close_hover: u32,
    pub close_pressed: u32,
    /// Error/no-results muted red tint.
    pub error_fg: u32,
    /// Line number gutter foreground.
    pub gutter_fg: u32,
}

impl ThemePalette {
    /// Exact Windows 11 Notepad Dark Mode palette.
    pub const fn win11_dark() -> Self {
        Self {
            dark: true,
            high_contrast: false,
            title_bg: 0x202020,
            title_bg_inactive: 0x1c1c1c,
            bar_bg: 0x2c2c2c,
            editor_bg: 0x272727,
            status_bg: 0x202020,
            settings_bg: 0x202020,
            card_bg: 0x2b2b2b,
            popup_bg: 0x2c2c2c,
            input_bg: 0x1f1f1f,
            fg: 0xf3f3f3,
            fg_muted: 0xa6a6a6,
            fg_disabled: 0x6e6e6e,
            border: 0x383838,
            border_strong: 0x454545,
            hover: 0x3a3a3a,
            title_hover: 0x2d2d2d,
            pressed: 0x323232,
            accent: 0x60cdff,
            accent_hover: 0x77d5ff,
            accent_fg: 0x000000,
            selection: 0x264f78,
            selection_inactive: 0x3a3d41,
            match_active: 0x7a5415,
            match_other: 0x4b3a1c,
            caret: 0xffffff,
            scroll_thumb: 0x6c6c6c,
            scroll_thumb_hover: 0x999999,
            close_hover: 0xc42b1c,
            close_pressed: 0xb02518,
            error_fg: 0xff99a4,
            gutter_fg: 0x858585,
        }
    }

    /// Exact Windows 11 Notepad Light Mode palette.
    pub const fn win11_light() -> Self {
        Self {
            dark: false,
            high_contrast: false,
            title_bg: 0xeff4f9,
            title_bg_inactive: 0xf3f3f3,
            bar_bg: 0xf9f9f9,
            editor_bg: 0xffffff,
            status_bg: 0xf3f3f3,
            settings_bg: 0xf3f3f3,
            card_bg: 0xffffff,
            popup_bg: 0xfcfcfc,
            input_bg: 0xffffff,
            fg: 0x1a1a1a,
            fg_muted: 0x5c5c5c,
            fg_disabled: 0x9e9e9e,
            border: 0xe5e5e5,
            border_strong: 0xd0d0d0,
            hover: 0xeaeaea,
            title_hover: 0xe2e8ee,
            pressed: 0xdedede,
            accent: 0x005fb8,
            accent_hover: 0x186fc0,
            accent_fg: 0xffffff,
            selection: 0xadd6ff,
            selection_inactive: 0xe5ebf1,
            match_active: 0xffd866,
            match_other: 0xfff0b3,
            caret: 0x1a1a1a,
            scroll_thumb: 0x9e9e9e,
            scroll_thumb_hover: 0x6e6e6e,
            close_hover: 0xc42b1c,
            close_pressed: 0xb02518,
            error_fg: 0xc42b1c,
            gutter_fg: 0x767676,
        }
    }

    /// Resolve live system / explicit / high-contrast theme.
    pub fn resolve(mode: ThemeMode) -> Self {
        unsafe {
            let mut contrast = HIGHCONTRASTW {
                cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32,
                ..Default::default()
            };
            if SystemParametersInfoW(
                SPI_GETHIGHCONTRAST,
                contrast.cbSize,
                Some((&raw mut contrast).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
            .is_ok()
                && contrast.dwFlags.contains(HCF_HIGHCONTRASTON)
            {
                let fg = colorref_to_rgb(GetSysColor(COLOR_WINDOWTEXT));
                let bg = colorref_to_rgb(GetSysColor(COLOR_WINDOW));
                let hi = colorref_to_rgb(GetSysColor(COLOR_HIGHLIGHT));
                let dark = (bg & 0xff) < 128;
                let mut base = if dark {
                    Self::win11_dark()
                } else {
                    Self::win11_light()
                };
                base.high_contrast = true;
                base.title_bg = bg;
                base.title_bg_inactive = bg;
                base.bar_bg = bg;
                base.editor_bg = bg;
                base.status_bg = bg;
                base.settings_bg = bg;
                base.card_bg = bg;
                base.popup_bg = bg;
                base.input_bg = bg;
                base.fg = fg;
                base.fg_muted = fg;
                base.border = fg;
                base.border_strong = fg;
                base.accent = hi;
                base.selection = hi;
                base.caret = fg;
                return base;
            }
        }
        let dark = match mode {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::System => system_prefers_dark(),
        };
        if dark {
            Self::win11_dark()
        } else {
            Self::win11_light()
        }
    }
}

pub fn system_prefers_dark() -> bool {
    let mut light = 1u32;
    let mut size = 4u32;
    unsafe {
        let _ = RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut light).cast()),
            Some(&mut size),
        );
    }
    light == 0
}

fn colorref_to_rgb(c: u32) -> u32 {
    let r = c & 0xff;
    let g = (c >> 8) & 0xff;
    let b = (c >> 16) & 0xff;
    (r << 16) | (g << 8) | b
}

pub fn rgb_to_colorref(rgb: u32) -> u32 {
    let r = (rgb >> 16) & 0xff;
    let g = (rgb >> 8) & 0xff;
    let b = rgb & 0xff;
    r | (g << 8) | (b << 16)
}

#[inline]
pub fn d2d_color(rgb: u32) -> D2D1_COLOR_F {
    d2d_rgba(rgb, 1.0)
}

#[inline]
pub fn d2d_rgba(rgb: u32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((rgb >> 16) & 0xff) as f32 / 255.0,
        g: ((rgb >> 8) & 0xff) as f32 / 255.0,
        b: (rgb & 0xff) as f32 / 255.0,
        a,
    }
}

/// Apply Windows 11 DWM immersive dark mode, rounded corners, and crisp border tint.
pub fn apply_dwm_chrome(hwnd: HWND, palette: &ThemePalette) {
    unsafe {
        let dark: BOOL = BOOL::from(palette.dark);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const dark).cast(),
            std::mem::size_of::<BOOL>() as u32,
        );
        let corner: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const corner).cast(),
            std::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );
        let border = rgb_to_colorref(palette.border_strong);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            (&raw const border).cast(),
            std::mem::size_of::<u32>() as u32,
        );
    }
}

/// Strip Unicode Bidi Isolate control characters (`U+2068` FSI, `U+2069` PDI) before painting
/// UI labels so Windows fonts never draw `[FSI]` / `[PDI]` dotted tofu boxes.
pub fn clean_ui_text(s: &str) -> String {
    if !s.contains(['\u{2068}', '\u{2069}']) {
        return s.to_owned();
    }
    s.chars()
        .filter(|&c| c != '\u{2068}' && c != '\u{2069}')
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_ui_text_strips_fsi_pdi_only() {
        assert_eq!(
            clean_ui_text("Ln \u{2068}1\u{2069}, Col \u{2068}5\u{2069}"),
            "Ln 1, Col 5"
        );
        assert_eq!(
            clean_ui_text("\u{2068}Untitled\u{2069} — Notepad"),
            "Untitled — Notepad"
        );
        assert_eq!(clean_ui_text("عَمّان 2026"), "عَمّان 2026");
    }

    #[test]
    fn palettes_have_high_contrast_surfaces() {
        let dark = ThemePalette::win11_dark();
        let light = ThemePalette::win11_light();
        assert!(dark.dark);
        assert!(!light.dark);
        assert_ne!(dark.title_bg, dark.bar_bg);
        assert_ne!(dark.bar_bg, dark.editor_bg);
        assert_ne!(light.title_bg, light.editor_bg);
    }
}
