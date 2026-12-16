//! Native borderless Direct2D Windows 11 Fluent popup menus with DWM rounded corners & shadow.
use crate::chrome::{Rect, UiFonts, draw_text_aligned};
use crate::contracts::{CommandId, LineEndingKind, TextEncoding, ThemeMode};
use crate::theme::{ThemePalette, apply_dwm_chrome, d2d_color};
use std::cell::RefCell;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Gdi::*,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{PCWSTR, Result, w},
};
use windows_numerics::Vector2;

pub const WM_POPUP_ACTION: u32 = WM_APP + 40;
const WM_MOUSELEAVE_MSG: u32 = 0x02A3;

#[derive(Clone, Debug)]
pub enum MenuAction {
    Command(CommandId),
    Theme(ThemeMode),
    OpenRecent(usize),
    ConvertEol(LineEndingKind),
    ConvertEncoding(TextEncoding),
    OpenFontSettings,
    CloseOtherTabs(usize),
    CloseTabsToRight(usize),
    CloseTabIndex(usize),
    SetLanguage(Option<String>),
    TextBoxCut,
    TextBoxCopy,
    TextBoxPaste,
    TextBoxDelete,
    TextBoxSelectAll,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopupAlign {
    Left,
    Right,
}

#[derive(Clone, Debug)]
pub enum PopupKeyOutcome {
    Consumed,
    Activated(MenuAction),
    SwitchMenu(isize),
    Close,
}

#[derive(Clone, Debug)]
pub enum MenuEntry {
    Item {
        label: String,
        shortcut: String,
        action: MenuAction,
        enabled: bool,
        checked: bool,
    },
    Submenu {
        label: String,
        items: Vec<MenuEntry>,
        enabled: bool,
    },
    Separator,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopupOrigin {
    MenuBar(usize),
    ContextEditor,
    ContextTab(usize),
    ContextTextBox,
    StatusEol,
    StatusEncoding,
    StatusZoom,
    StatusMode,
}

struct PopupLayer {
    hwnd: HWND,
    target: Option<ID2D1HwndRenderTarget>,
    items: Vec<MenuEntry>,
    rects: Vec<Rect>,
    hover: Option<usize>,
    w: i32,
    h: i32,
    dpi: u32,
    rtl: bool,
    tracking_leave: bool,
}

struct PopupInner {
    owner: HWND,
    d2: ID2D1Factory,
    dw: IDWriteFactory,
    fonts: UiFonts,
    pal: ThemePalette,
    root: PopupLayer,
    sub: Option<(usize, PopupLayer)>,
    pending_actions: Vec<MenuAction>,
}

thread_local! {
    static ACTIVE_POPUP: RefCell<Option<Box<PopupInner>>> = const { RefCell::new(None) };
}

fn measure_text_width(dw: &IDWriteFactory, text: &str, fmt: &IDWriteTextFormat) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let u16s: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        if let Ok(layout) = dw.CreateTextLayout(&u16s, fmt, 1000.0, 40.0) {
            let mut m = DWRITE_TEXT_METRICS::default();
            if layout.GetMetrics(&mut m).is_ok() {
                return m.widthIncludingTrailingWhitespace.ceil();
            }
        }
    }
    text.chars().count() as f32 * 7.5
}

fn measure_layer(
    dw: &IDWriteFactory,
    fonts: &UiFonts,
    items: &[MenuEntry],
    dpi: u32,
) -> (i32, i32, Vec<Rect>) {
    let s = dpi.max(96) as f32 / 96.0;
    let pad_y = (5.0 * s).round();
    let item_h = (30.0 * s).round();
    let sep_h = (9.0 * s).round();
    let mut max_w: f32 = (188.0 * s).round();
    for item in items {
        match item {
            MenuEntry::Item {
                label, shortcut, ..
            } => {
                let lw = measure_text_width(dw, label, &fonts.body);
                let sw = if shortcut.is_empty() {
                    0.0
                } else {
                    measure_text_width(dw, shortcut, &fonts.small_ltr) + 28.0 * s
                };
                max_w = max_w.max((lw + sw + 56.0 * s).round());
            }
            MenuEntry::Submenu { label, .. } => {
                let lw = measure_text_width(dw, label, &fonts.body);
                max_w = max_w.max((lw + 68.0 * s).round());
            }
            MenuEntry::Separator => {}
        }
    }
    let w = max_w.min(420.0 * s).round();
    let mut y = pad_y;
    let mut rects = Vec::with_capacity(items.len());
    for item in items {
        match item {
            MenuEntry::Separator => {
                rects.push(Rect::new(0.0, y, w, sep_h));
                y += sep_h;
            }
            _ => {
                rects.push(Rect::new(0.0, y, w, item_h));
                y += item_h;
            }
        }
    }
    let h = (y + pad_y).round();
    (w as i32, h as i32, rects)
}

fn clamp_to_monitor(x: i32, y: i32, w: i32, h: i32, open_above: bool) -> (i32, i32) {
    unsafe {
        let mon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(mon, &mut info).as_bool() {
            let wr = info.rcWork;
            let cx = x.min(wr.right - w - 4).max(wr.left + 4);
            let cy = if open_above {
                if y - h >= wr.top + 4 {
                    y - h
                } else {
                    y.min(wr.bottom - h - 4).max(wr.top + 4)
                }
            } else if y + h > wr.bottom - 4 && y - h >= wr.top + 4 {
                y - h
            } else {
                y.min(wr.bottom - h - 4).max(wr.top + 4)
            };
            return (cx, cy);
        }
    }
    (x, if open_above { y - h } else { y })
}

fn ensure_popup_class() -> Result<()> {
    unsafe {
        let inst = HINSTANCE(GetModuleHandleW(None)?.0);
        let wc = WNDCLASSW {
            lpfnWndProc: Some(popup_wnd_proc),
            hInstance: inst,
            lpszClassName: w!("RustyNotepad.FluentMenu.v1"),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return Err(windows::core::Error::from_thread());
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn create_layer(
    owner: HWND,
    dw: &IDWriteFactory,
    fonts: &UiFonts,
    items: Vec<MenuEntry>,
    screen_x: i32,
    screen_y: i32,
    align: PopupAlign,
    open_above: bool,
    dpi: u32,
    rtl: bool,
    pal: &ThemePalette,
) -> Result<PopupLayer> {
    ensure_popup_class()?;
    let (w, h, rects) = measure_layer(dw, fonts, &items, dpi);
    let anchor_x = match align {
        PopupAlign::Left => screen_x,
        PopupAlign::Right => screen_x - w,
    };
    let (x, y) = clamp_to_monitor(anchor_x, screen_y, w, h, open_above);
    let hwnd = unsafe {
        let inst = HINSTANCE(GetModuleHandleW(None)?.0);
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("RustyNotepad.FluentMenu.v1"),
            PCWSTR::null(),
            WS_POPUP,
            x,
            y,
            w,
            h,
            Some(owner),
            None,
            Some(inst),
            None,
        )?
    };
    apply_dwm_chrome(hwnd, pal);
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    Ok(PopupLayer {
        hwnd,
        target: None,
        items,
        rects,
        hover: None,
        w,
        h,
        dpi,
        rtl,
        tracking_leave: false,
    })
}

fn paint_layer(
    d2: &ID2D1Factory,
    dw: &IDWriteFactory,
    fonts: &UiFonts,
    pal: &ThemePalette,
    layer: &mut PopupLayer,
) -> Result<()> {
    let size = D2D_SIZE_U {
        width: layer.w.max(1) as u32,
        height: layer.h.max(1) as u32,
    };
    let s = layer.dpi.max(96) as f32 / 96.0;
    unsafe {
        let rt = match &layer.target {
            Some(rt) => {
                if rt.GetPixelSize() != size {
                    rt.Resize(&size)?;
                }
                rt
            }
            None => layer.target.insert(d2.CreateHwndRenderTarget(
                &D2D1_RENDER_TARGET_PROPERTIES {
                    dpiX: 96.0,
                    dpiY: 96.0,
                    ..Default::default()
                },
                &D2D1_HWND_RENDER_TARGET_PROPERTIES {
                    hwnd: layer.hwnd,
                    pixelSize: size,
                    presentOptions: D2D1_PRESENT_OPTIONS_NONE,
                },
            )?),
        };
        let br_bg = rt.CreateSolidColorBrush(&d2d_color(pal.popup_bg), None)?;
        let br_sep = rt.CreateSolidColorBrush(&d2d_color(pal.border), None)?;
        let br_hover = rt.CreateSolidColorBrush(&d2d_color(pal.hover), None)?;
        let br_fg = rt.CreateSolidColorBrush(&d2d_color(pal.fg), None)?;
        let br_muted = rt.CreateSolidColorBrush(&d2d_color(pal.fg_muted), None)?;
        let br_dis = rt.CreateSolidColorBrush(&d2d_color(pal.fg_disabled), None)?;

        rt.BeginDraw();
        rt.Clear(Some(&d2d_color(pal.popup_bg)));
        rt.FillRectangle(
            &Rect::new(0.0, 0.0, layer.w as f32, layer.h as f32).d2d(),
            &br_bg,
        );

        for (i, entry) in layer.items.iter().enumerate() {
            let r = layer.rects[i];
            match entry {
                MenuEntry::Separator => {
                    let cy = (r.y + r.h * 0.5).round() + 0.5;
                    rt.DrawLine(
                        Vector2 { X: 10.0 * s, Y: cy },
                        Vector2 {
                            X: layer.w as f32 - 10.0 * s,
                            Y: cy,
                        },
                        &br_sep,
                        1.0,
                        None,
                    );
                }
                MenuEntry::Item {
                    label,
                    shortcut,
                    enabled,
                    checked,
                    ..
                } => {
                    if *enabled && layer.hover == Some(i) {
                        let pill = r.inset(5.0 * s, 1.5 * s);
                        rt.FillRoundedRectangle(&pill.rounded(4.0 * s), &br_hover);
                    }
                    let fg = if *enabled { &br_fg } else { &br_dis };
                    let sc_br = if *enabled { &br_muted } else { &br_dis };
                    let check_x = if layer.rtl { r.w - 22.0 * s } else { 14.0 * s };
                    if *checked {
                        let cy = r.y + r.h * 0.5;
                        rt.DrawLine(
                            Vector2 {
                                X: check_x,
                                Y: cy + 0.5 * s,
                            },
                            Vector2 {
                                X: check_x + 3.2 * s,
                                Y: cy + 3.8 * s,
                            },
                            fg,
                            1.5 * s,
                            None,
                        );
                        rt.DrawLine(
                            Vector2 {
                                X: check_x + 3.2 * s,
                                Y: cy + 3.8 * s,
                            },
                            Vector2 {
                                X: check_x + 9.2 * s,
                                Y: cy - 3.6 * s,
                            },
                            fg,
                            1.5 * s,
                            None,
                        );
                    }
                    let label_rect = if layer.rtl {
                        Rect::new(14.0 * s, r.y, (r.w - 46.0 * s).max(1.0), r.h)
                    } else {
                        Rect::new(34.0 * s, r.y, (r.w - 48.0 * s).max(1.0), r.h)
                    };
                    draw_text_aligned(
                        dw,
                        rt,
                        label,
                        &fonts.body,
                        label_rect,
                        fg,
                        DWRITE_TEXT_ALIGNMENT_LEADING,
                    );
                    if !shortcut.is_empty() {
                        let sc_rect = if layer.rtl {
                            Rect::new(14.0 * s, r.y, (r.w - 46.0 * s).max(1.0), r.h)
                        } else {
                            Rect::new(34.0 * s, r.y, (r.w - 48.0 * s).max(1.0), r.h)
                        };
                        draw_text_aligned(
                            dw,
                            rt,
                            shortcut,
                            &fonts.small_ltr,
                            sc_rect,
                            sc_br,
                            if layer.rtl {
                                DWRITE_TEXT_ALIGNMENT_LEADING
                            } else {
                                DWRITE_TEXT_ALIGNMENT_TRAILING
                            },
                        );
                    }
                }
                MenuEntry::Submenu { label, enabled, .. } => {
                    if *enabled && layer.hover == Some(i) {
                        let pill = r.inset(5.0 * s, 1.5 * s);
                        rt.FillRoundedRectangle(&pill.rounded(4.0 * s), &br_hover);
                    }
                    let fg = if *enabled { &br_fg } else { &br_dis };
                    let label_rect = if layer.rtl {
                        Rect::new(26.0 * s, r.y, (r.w - 58.0 * s).max(1.0), r.h)
                    } else {
                        Rect::new(34.0 * s, r.y, (r.w - 58.0 * s).max(1.0), r.h)
                    };
                    draw_text_aligned(
                        dw,
                        rt,
                        label,
                        &fonts.body,
                        label_rect,
                        fg,
                        DWRITE_TEXT_ALIGNMENT_LEADING,
                    );
                    // Crisp vector submenu chevron '>'
                    let ax = if layer.rtl { 16.0 * s } else { r.w - 18.0 * s };
                    let cy = r.y + r.h * 0.5;
                    let dir = if layer.rtl { -1.0 } else { 1.0 };
                    rt.DrawLine(
                        Vector2 {
                            X: ax - dir * 2.5 * s,
                            Y: cy - 4.0 * s,
                        },
                        Vector2 {
                            X: ax + dir * 2.0 * s,
                            Y: cy,
                        },
                        fg,
                        1.25 * s,
                        None,
                    );
                    rt.DrawLine(
                        Vector2 {
                            X: ax + dir * 2.0 * s,
                            Y: cy,
                        },
                        Vector2 {
                            X: ax - dir * 2.5 * s,
                            Y: cy + 4.0 * s,
                        },
                        fg,
                        1.25 * s,
                        None,
                    );
                }
            }
        }
        rt.EndDraw(None, None)
    }
}

fn open_submenu_for(inner: &mut PopupInner, idx: usize) {
    if inner.sub.as_ref().is_some_and(|(i, _)| *i == idx) {
        return;
    }
    if let Some((_, old)) = inner.sub.take() {
        unsafe {
            let _ = DestroyWindow(old.hwnd);
        }
    }
    let Some(MenuEntry::Submenu {
        items,
        enabled: true,
        ..
    }) = inner.root.items.get(idx)
    else {
        return;
    };
    if items.is_empty() {
        return;
    }
    let mut wr = RECT::default();
    unsafe {
        let _ = GetWindowRect(inner.root.hwnd, &mut wr);
    }
    let item_y = inner.root.rects[idx].y as i32;
    let (sub_w, _sub_h, _) = measure_layer(&inner.dw, &inner.fonts, items, inner.root.dpi);
    let mut sx = if inner.root.rtl {
        wr.left - sub_w + 4
    } else {
        wr.right - 4
    };
    unsafe {
        let mon = MonitorFromWindow(inner.root.hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(mon, &mut info).as_bool() {
            let work = info.rcWork;
            if inner.root.rtl && sx < work.left + 4 && wr.right - 4 + sub_w <= work.right - 4 {
                sx = wr.right - 4;
            } else if !inner.root.rtl
                && sx + sub_w > work.right - 4
                && wr.left - sub_w + 4 >= work.left + 4
            {
                sx = wr.left - sub_w + 4;
            }
        }
    }
    let sy = wr.top + item_y - 4;
    if let Ok(mut layer) = create_layer(
        inner.owner,
        &inner.dw,
        &inner.fonts,
        items.clone(),
        sx,
        sy,
        PopupAlign::Left,
        false,
        inner.root.dpi,
        inner.root.rtl,
        &inner.pal,
    ) {
        let _ = paint_layer(&inner.d2, &inner.dw, &inner.fonts, &inner.pal, &mut layer);
        inner.sub = Some((idx, layer));
    }
}

unsafe extern "system" fn popup_wnd_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_ERASEBKGND => return LRESULT(1),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_PAINT => {
            unsafe {
                let mut ps = PAINTSTRUCT::default();
                let _ = BeginPaint(h, &mut ps);
                ACTIVE_POPUP.with(|cell| {
                    if let Ok(mut slot) = cell.try_borrow_mut()
                        && let Some(inner) = slot.as_deref_mut()
                    {
                        if inner.root.hwnd == h {
                            let _ = paint_layer(
                                &inner.d2,
                                &inner.dw,
                                &inner.fonts,
                                &inner.pal,
                                &mut inner.root,
                            );
                        } else if let Some((_, sub)) = &mut inner.sub
                            && sub.hwnd == h
                        {
                            let _ =
                                paint_layer(&inner.d2, &inner.dw, &inner.fonts, &inner.pal, sub);
                        }
                    }
                });
                let _ = EndPaint(h, &ps);
            }
            return LRESULT(0);
        }
        WM_MOUSEMOVE => {
            let py = (l.0 >> 16) as i16 as f32;
            let px = (l.0 & 0xffff) as i16 as f32;
            ACTIVE_POPUP.with(|cell| {
                if let Ok(mut slot) = cell.try_borrow_mut()
                    && let Some(inner) = slot.as_deref_mut()
                {
                    let is_root = inner.root.hwnd == h;
                    let is_sub = inner.sub.as_ref().is_some_and(|(_, s)| s.hwnd == h);
                    if is_root {
                        if !inner.root.tracking_leave {
                            let mut tme = TRACKMOUSEEVENT {
                                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                                dwFlags: TME_LEAVE,
                                hwndTrack: h,
                                dwHoverTime: 0,
                            };
                            unsafe {
                                let _ = TrackMouseEvent(&mut tme);
                            }
                            inner.root.tracking_leave = true;
                        }
                        let new_hover = inner
                            .root
                            .rects
                            .iter()
                            .enumerate()
                            .find(|(i, r)| {
                                r.contains(px, py)
                                    && !matches!(inner.root.items[*i], MenuEntry::Separator)
                            })
                            .map(|(i, _)| i);
                        if new_hover != inner.root.hover {
                            inner.root.hover = new_hover;
                            unsafe {
                                let _ = InvalidateRect(Some(h), None, false);
                            }
                            if let Some(i) = new_hover {
                                if matches!(
                                    inner.root.items[i],
                                    MenuEntry::Submenu { enabled: true, .. }
                                ) {
                                    open_submenu_for(inner, i);
                                } else if let Some((_, old)) = inner.sub.take() {
                                    unsafe {
                                        let _ = DestroyWindow(old.hwnd);
                                    }
                                }
                            }
                        }
                    } else if is_sub && let Some((_, sub)) = &mut inner.sub {
                        if !sub.tracking_leave {
                            let mut tme = TRACKMOUSEEVENT {
                                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                                dwFlags: TME_LEAVE,
                                hwndTrack: h,
                                dwHoverTime: 0,
                            };
                            unsafe {
                                let _ = TrackMouseEvent(&mut tme);
                            }
                            sub.tracking_leave = true;
                        }
                        let new_hover = sub
                            .rects
                            .iter()
                            .enumerate()
                            .find(|(i, r)| {
                                r.contains(px, py) && !matches!(sub.items[*i], MenuEntry::Separator)
                            })
                            .map(|(i, _)| i);
                        if new_hover != sub.hover {
                            sub.hover = new_hover;
                            unsafe {
                                let _ = InvalidateRect(Some(h), None, false);
                            }
                        }
                    }
                }
            });
            return LRESULT(0);
        }
        WM_MOUSELEAVE_MSG => {
            ACTIVE_POPUP.with(|cell| {
                if let Ok(mut slot) = cell.try_borrow_mut()
                    && let Some(inner) = slot.as_deref_mut()
                {
                    if inner.root.hwnd == h {
                        inner.root.tracking_leave = false;
                        if inner.sub.is_none() && inner.root.hover.is_some() {
                            inner.root.hover = None;
                            unsafe {
                                let _ = InvalidateRect(Some(h), None, false);
                            }
                        }
                    } else if let Some((_, sub)) = &mut inner.sub
                        && sub.hwnd == h
                    {
                        sub.tracking_leave = false;
                        if sub.hover.is_some() {
                            sub.hover = None;
                            unsafe {
                                let _ = InvalidateRect(Some(h), None, false);
                            }
                        }
                    }
                }
            });
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let py = (l.0 >> 16) as i16 as f32;
            let px = (l.0 & 0xffff) as i16 as f32;
            let mut dispatch: Option<(HWND, usize)> = None;
            ACTIVE_POPUP.with(|cell| {
                if let Ok(mut slot) = cell.try_borrow_mut()
                    && let Some(inner) = slot.as_deref_mut()
                {
                    let pick_from = |layer: &PopupLayer| -> Option<MenuAction> {
                        let i = layer.rects.iter().position(|r| r.contains(px, py))?;
                        match &layer.items[i] {
                            MenuEntry::Item {
                                action,
                                enabled: true,
                                ..
                            } => Some(action.clone()),
                            _ => None,
                        }
                    };
                    let act = if inner.root.hwnd == h {
                        if let Some(i) = inner.root.rects.iter().position(|r| r.contains(px, py))
                            && matches!(inner.root.items[i], MenuEntry::Submenu { .. })
                        {
                            open_submenu_for(inner, i);
                            return;
                        }
                        pick_from(&inner.root)
                    } else if let Some((_, sub)) = &inner.sub
                        && sub.hwnd == h
                    {
                        pick_from(sub)
                    } else {
                        None
                    };
                    if let Some(action) = act {
                        let id = inner.pending_actions.len();
                        inner.pending_actions.push(action);
                        dispatch = Some((inner.owner, id));
                    }
                }
            });
            if let Some((owner, id)) = dispatch {
                unsafe {
                    let _ = PostMessageW(Some(owner), WM_POPUP_ACTION, WPARAM(id), LPARAM(0));
                }
            }
            return LRESULT(0);
        }
        _ => {}
    }
    unsafe { DefWindowProcW(h, m, w, l) }
}

/// Controller held by `Shell` to open, navigate, and close the active Fluent popup menu.
#[derive(Default)]
pub struct PopupController {
    pub origin: Option<PopupOrigin>,
}

impl PopupController {
    pub fn is_open(&self) -> bool {
        self.origin.is_some()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn open(
        &mut self,
        owner: HWND,
        d2: &ID2D1Factory,
        dw: &IDWriteFactory,
        pal: ThemePalette,
        origin: PopupOrigin,
        items: Vec<MenuEntry>,
        screen_x: i32,
        screen_y: i32,
        align: PopupAlign,
        open_above: bool,
        dpi: u32,
        rtl: bool,
    ) -> Result<()> {
        self.close();
        let fonts = UiFonts::new(dw, dpi, rtl)?;
        let mut root = create_layer(
            owner, dw, &fonts, items, screen_x, screen_y, align, open_above, dpi, rtl, &pal,
        )?;
        let _ = paint_layer(d2, dw, &fonts, &pal, &mut root);
        ACTIVE_POPUP.with(|cell| {
            *cell.borrow_mut() = Some(Box::new(PopupInner {
                owner,
                d2: d2.clone(),
                dw: dw.clone(),
                fonts,
                pal,
                root,
                sub: None,
                pending_actions: Vec::new(),
            }));
        });
        self.origin = Some(origin);
        Ok(())
    }

    pub fn close(&mut self) {
        self.origin = None;
        ACTIVE_POPUP.with(|cell| {
            if let Some(inner) = cell.borrow_mut().take() {
                unsafe {
                    if let Some((_, sub)) = inner.sub {
                        let _ = DestroyWindow(sub.hwnd);
                    }
                    let _ = DestroyWindow(inner.root.hwnd);
                }
            }
        });
    }

    pub fn take_action(&mut self, id: usize) -> Option<MenuAction> {
        let act = ACTIVE_POPUP.with(|cell| {
            cell.borrow()
                .as_ref()
                .and_then(|inner| inner.pending_actions.get(id).cloned())
        });
        self.close();
        act
    }

    /// Keyboard navigation while menu is open (handles submenus & RTL direction).
    pub fn handle_key(&mut self, key: VIRTUAL_KEY) -> PopupKeyOutcome {
        if !self.is_open() {
            return PopupKeyOutcome::Consumed;
        }
        let is_menubar = matches!(self.origin, Some(PopupOrigin::MenuBar(_)));
        let mut outcome = PopupKeyOutcome::Consumed;
        ACTIVE_POPUP.with(|cell| {
            let mut slot = cell.borrow_mut();
            let Some(inner) = slot.as_deref_mut() else {
                return;
            };
            let rtl = inner.root.rtl;
            let step = |layer: &mut PopupLayer, dir: isize| {
                let n = layer.items.len();
                if n == 0 {
                    return;
                }
                let start = layer
                    .hover
                    .map(|i| ((i as isize + dir).rem_euclid(n as isize)) as usize)
                    .unwrap_or(if dir > 0 { 0 } else { n - 1 });
                for k in 0..n {
                    let idx = ((start as isize + dir * k as isize).rem_euclid(n as isize)) as usize;
                    let ok = match &layer.items[idx] {
                        MenuEntry::Item { enabled, .. } | MenuEntry::Submenu { enabled, .. } => {
                            *enabled
                        }
                        MenuEntry::Separator => false,
                    };
                    if ok {
                        layer.hover = Some(idx);
                        unsafe {
                            let _ = InvalidateRect(Some(layer.hwnd), None, false);
                        }
                        return;
                    }
                }
            };
            let open_sub_key = if rtl { VK_LEFT } else { VK_RIGHT };
            let close_sub_key = if rtl { VK_RIGHT } else { VK_LEFT };
            match key {
                VK_ESCAPE => {
                    if let Some((_, old)) = inner.sub.take() {
                        unsafe {
                            let _ = DestroyWindow(old.hwnd);
                        }
                    } else {
                        outcome = PopupKeyOutcome::Close;
                    }
                }
                VK_DOWN => {
                    if let Some((_, sub)) = &mut inner.sub {
                        step(sub, 1);
                    } else {
                        step(&mut inner.root, 1);
                    }
                }
                VK_UP => {
                    if let Some((_, sub)) = &mut inner.sub {
                        step(sub, -1);
                    } else {
                        step(&mut inner.root, -1);
                    }
                }
                k if k == open_sub_key => {
                    if inner.sub.is_none()
                        && let Some(i) = inner.root.hover
                        && matches!(
                            inner.root.items[i],
                            MenuEntry::Submenu { enabled: true, .. }
                        )
                    {
                        open_submenu_for(inner, i);
                        if let Some((_, sub)) = &mut inner.sub {
                            step(sub, 1);
                        }
                    } else if is_menubar {
                        outcome = PopupKeyOutcome::SwitchMenu(1);
                    }
                }
                k if k == close_sub_key => {
                    if let Some((_, old)) = inner.sub.take() {
                        unsafe {
                            let _ = DestroyWindow(old.hwnd);
                        }
                    } else if is_menubar {
                        outcome = PopupKeyOutcome::SwitchMenu(-1);
                    }
                }
                VK_RETURN => {
                    if let Some((_, sub)) = &inner.sub {
                        if let Some(i) = sub.hover
                            && let MenuEntry::Item {
                                action,
                                enabled: true,
                                ..
                            } = &sub.items[i]
                        {
                            outcome = PopupKeyOutcome::Activated(action.clone());
                        }
                    } else if let Some(i) = inner.root.hover {
                        match &inner.root.items[i] {
                            MenuEntry::Item {
                                action,
                                enabled: true,
                                ..
                            } => outcome = PopupKeyOutcome::Activated(action.clone()),
                            MenuEntry::Submenu { enabled: true, .. } => {
                                open_submenu_for(inner, i);
                                if let Some((_, sub)) = &mut inner.sub {
                                    step(sub, 1);
                                }
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        });
        if matches!(
            outcome,
            PopupKeyOutcome::Activated(_) | PopupKeyOutcome::Close
        ) {
            self.close();
        }
        outcome
    }
}

impl Drop for PopupController {
    fn drop(&mut self) {
        self.close();
    }
}
