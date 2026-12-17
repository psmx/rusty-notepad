//! Pure-Rust Windows 11 Notepad native window shell (Direct2D + DirectWrite + DWM + Win32).
//! Zero classic Win32 child chrome controls — unified Fluent titlebar, tabs, menu bar,
//! popup menus, floating Find/Replace, modal dialogs, Settings view, scrollbars, and status bar.
use super::{
    chrome::{
        ChromeLayout, HitTarget, Rect, ScrollState, TabVisual, UiFonts, paint_scrollbars,
        paint_status_bar, paint_top_chrome,
    },
    overlays::{
        ConfirmPurpose, FONT_FAMILIES, FindBarState, FindFocus, FindHit, ModalDialog, ModalHit,
        SettingsHit, SettingsState, TextBox,
    },
    platform::*,
    popup::{
        MenuAction, MenuEntry, PopupAlign, PopupController, PopupKeyOutcome, PopupOrigin,
        WM_POPUP_ACTION,
    },
    theme::{ThemePalette, apply_dwm_chrome, clean_ui_text, d2d_color},
    view::{EditorArea, View},
    *,
};
use contracts::CommandId::*;
use std::cell::RefCell;
use std::time::Instant;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::*,
            Input::{Ime::*, KeyboardAndMouse::*},
            Shell::{DragAcceptFiles, HDROP},
            WindowsAndMessaging::*,
        },
    },
    core::{Error, PCWSTR, Result as WinResult, w},
};

const WM_MOUSELEAVE_MSG: u32 = 0x02A3;
const TIMER_OPEN: usize = 63;
const TIMER_BLINK: usize = 1;
const TIMER_AUTOSCROLL: usize = 2;

fn word_range_at(
    s: &impl DocumentSnapshotReader,
    lp: LineUtf16Pos,
) -> Option<(ByteOffset, ByteOffset)> {
    let slice = s.line_viewport_slice(
        lp.line,
        lp.col.0.saturating_sub(512),
        MAX_LAYOUT_SLICE_BYTES,
    )?;
    let offset = lp.col.0.checked_sub(slice.slice_utf16_start)? as usize;
    let full = String::from_utf16(&slice.utf16_text).ok()?;
    if full.is_empty() {
        let r = s.line_byte_range(lp.line)?;
        return Some((r.start, r.end));
    }
    // Map UTF-16 offset into UTF-8 byte index within `full`
    let mut byte_pos = 0usize;
    let mut u16_acc = 0usize;
    for (i, ch) in full.char_indices() {
        if u16_acc >= offset {
            byte_pos = i;
            break;
        }
        u16_acc += ch.len_utf16();
        byte_pos = i + ch.len_utf8();
    }
    if byte_pos >= full.len() {
        byte_pos = full.char_indices().next_back().map_or(0, |(i, _)| i);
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
    let clicked = full[byte_pos..].chars().next()?;
    let kind = classify(clicked);
    let mut start_b = byte_pos;
    for (i, c) in full[..byte_pos].char_indices().rev() {
        if classify(c) != kind {
            break;
        }
        start_b = i;
    }
    let mut end_b = byte_pos + clicked.len_utf8();
    for (i, c) in full[end_b..].char_indices() {
        if classify(c) != kind {
            break;
        }
        end_b = byte_pos + clicked.len_utf8() + i + c.len_utf8();
    }
    let start_u16 = slice.slice_utf16_start + full[..start_b].encode_utf16().count() as u32;
    let end_u16 = slice.slice_utf16_start + full[..end_b].encode_utf16().count() as u32;
    let start = s.line_utf16_to_byte(LineUtf16Pos {
        line: lp.line,
        col: LineUtf16Col(start_u16),
    })?;
    let end = s.line_utf16_to_byte(LineUtf16Pos {
        line: lp.line,
        col: LineUtf16Col(end_u16),
    })?;
    Some((
        s.clamp_to_valid_caret(start, MoveBias::Backward),
        s.clamp_to_valid_caret(end, MoveBias::Forward),
    ))
}

fn os(e: Error) -> EditorError {
    error(ErrorKind::IoFailure).with_os_error(e.code().0 as u32)
}

fn down(v: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(v.0 as i32) < 0 }
}

fn word_boundary(
    s: &impl DocumentSnapshotReader,
    p: LineUtf16Pos,
    back: bool,
) -> Option<ByteOffset> {
    let slice = s.line_viewport_slice(
        p.line,
        if back {
            p.col.0.saturating_sub(1024)
        } else {
            p.col.0
        },
        MAX_LAYOUT_SLICE_BYTES,
    )?;
    let offset = p.col.0.checked_sub(slice.slice_utf16_start)? as usize;
    let text = if back {
        String::from_utf16(slice.utf16_text.get(..offset)?).ok()?
    } else {
        String::from_utf16(slice.utf16_text.get(offset..)?).ok()?
    };
    let classify = |c: char| {
        if c.is_whitespace() {
            0
        } else if c.is_alphanumeric() || c == '_' {
            1
        } else {
            2
        }
    };
    let mut units = 0;
    if back {
        let mut chars = text.chars().rev().peekable();
        while chars.peek().is_some_and(|c| c.is_whitespace()) {
            units += chars.next()?.len_utf16() as u32
        }
        if let Some(&ch) = chars.peek() {
            let kind = classify(ch);
            for c in chars.take_while(|c| classify(*c) == kind) {
                units += c.len_utf16() as u32
            }
        }
    } else {
        let mut chars = text.chars().peekable();
        let first = classify(*chars.peek()?);
        while chars.peek().is_some_and(|c| classify(*c) == first) {
            units += chars.next()?.len_utf16() as u32
        }
        for c in chars.take_while(|c| c.is_whitespace()) {
            units += c.len_utf16() as u32
        }
    }
    if units == 0 {
        return None;
    }
    let col = if back {
        p.col.0 - units
    } else {
        p.col.0 + units
    };
    let b = s.line_utf16_to_byte(LineUtf16Pos {
        line: p.line,
        col: LineUtf16Col(col),
    })?;
    Some(s.clamp_to_valid_caret(
        b,
        if back {
            MoveBias::Backward
        } else {
            MoveBias::Forward
        },
    ))
}

fn shortcut(v: VIRTUAL_KEY, ctrl: bool, shift: bool, alt: bool) -> Option<CommandId> {
    if ctrl && alt {
        return (v == VK_S).then_some(FileSaveAll);
    }
    if alt {
        return (v == VK_Z).then_some(ViewToggleWordWrap);
    }
    Some(if ctrl {
        match v {
            VK_N if shift => FileNewWindow,
            VK_N | VK_T if !shift => FileNewTab,
            VK_T => TabReopenClosed,
            VK_P => FilePrint,
            VK_O => FileOpen,
            VK_S if shift => FileSaveAs,
            VK_S => FileSave,
            VK_W if shift => WindowClose,
            VK_W => TabClose,
            VK_TAB if shift => TabPrev,
            VK_TAB => TabNext,
            VK_Z if shift => EditRedo,
            VK_Y => EditRedo,
            VK_Z => EditUndo,
            VK_B => MarkdownToggleBold,
            VK_I => MarkdownToggleItalic,
            VK_X if shift => MarkdownToggleStrikethrough,
            VK_X => EditCut,
            VK_C => EditCopy,
            VK_H => SearchOpenReplace,
            VK_V if shift => EditPastePlain,
            VK_V => EditPaste,
            VK_A => EditSelectAll,
            VK_F => SearchOpenFind,
            VK_G => EditGotoLine,
            VK_OEM_PLUS | VK_ADD => ViewZoomIn,
            VK_OEM_MINUS | VK_SUBTRACT => ViewZoomOut,
            VK_0 | VK_NUMPAD0 => ViewZoomReset,
            _ if (VK_1.0..=VK_9.0).contains(&v.0) => TabSelectIndex((v.0 - VK_1.0) as u8),
            _ => return None,
        }
    } else {
        match v {
            VK_F3 if shift => SearchFindPrev,
            VK_F3 => SearchFindNext,
            VK_F5 => EditInsertDateTime,
            VK_F11 => ViewToggleFocusMode,
            VK_DELETE => EditDelete,
            VK_ESCAPE => SearchCloseBar,
            _ => return None,
        }
    })
}

trait Events {
    fn message(&mut self, m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT>;
}
type Dispatch<'a> = RefCell<&'a mut dyn Events>;

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *const Dispatch<'_>;
        if !ptr.is_null() {
            if let Ok(mut handler) = (&*ptr).try_borrow_mut() {
                if let Some(v) = handler.message(m, w, l) {
                    return v;
                }
            } else if m == WM_CLOSE || m == WM_QUERYENDSESSION {
                return LRESULT(0);
            }
        }
        DefWindowProcW(h, m, w, l)
    }
}

struct Owned(HWND);
impl Drop for Owned {
    fn drop(&mut self) {
        unsafe {
            SetWindowLongPtrW(self.0, GWLP_USERDATA, 0);
            let _ = DestroyWindow(self.0);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TextBoxTarget {
    Find,
    Replace,
    GotoLine,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DragMode {
    None,
    SelectText,
    SelectTextBox { target: TextBoxTarget },
    VScroll { grab_offset: i32 },
    HScroll { grab_offset: i32 },
    SettingsScroll { grab_offset: i32 },
    ReorderTab { index: usize, start_x: i32 },
    PressChrome(HitTarget),
    PressFind(FindHit),
    PressSettings(SettingsHit),
    PressModal(ModalHit),
}

#[derive(Clone, PartialEq, Eq)]
struct StatusCacheKey {
    doc: DocumentId,
    rev: Revision,
    sel: Selection,
    zoom: u16,
    pending_eol: Option<LineEndingKind>,
    pending_enc: Option<TextEncoding>,
    language: Option<String>,
    markdown: bool,
    locale: String,
}

#[derive(Clone, PartialEq, Eq)]
struct FindCacheKey {
    doc: DocumentId,
    rev: Revision,
    pattern: String,
    case_sensitive: bool,
    whole_word: bool,
    regex: bool,
}

struct Shell<'a, E: DocumentEngine, L: LocalizationService, S: SearchService> {
    app: &'a mut UiApp<E, L, S>,
    hwnd: HWND,
    view: View,
    fonts: UiFonts,
    palette: ThemePalette,
    layout: ChromeLayout,
    popup: PopupController,
    context_textbox: Option<TextBoxTarget>,
    find: FindBarState,
    find_focused: bool,
    find_matches: Vec<(u32, u32, u32, bool)>,
    find_all_ranges: Vec<std::ops::Range<ByteOffset>>,
    find_cache_key: Option<FindCacheKey>,
    status_cache: Option<(StatusCacheKey, chrome::StatusData)>,
    skip_reveal: bool,
    modal: Option<ModalDialog>,
    modal_hover: ModalHit,
    modal_pressed: ModalHit,
    settings: SettingsState,
    tab_scroll: usize,
    preferred_x: Option<f32>,
    drag_mouse_pos: (i32, i32),
    autoscroll_active: bool,
    update_rx: Option<std::sync::mpsc::Receiver<String>>,
    manual_update_rx: Option<std::sync::mpsc::Receiver<updates::ManualCheckResult>>,
    access: Option<access::Access>,
    worker: tools::Worker,
    md_blocks: Option<Vec<MarkdownPreviewBlock>>,
    md_scroll: f32,
    printer: printing::Printer,
    preview: Option<printing::Book>,
    pending: Option<ParagraphDirection>,
    input: Input,
    hover: HitTarget,
    pressed: HitTarget,
    drag: DragMode,
    tracking_leave: bool,
    window_active: bool,
    last_click_time: Option<Instant>,
    last_click_pos: (i32, i32),
    click_streak: u8,
    w: i32,
    h: i32,
    dpi: u32,
}

impl<E: DocumentEngine, L: LocalizationService, S: SearchService> UiApp<E, L, S> {
    pub fn run(&mut self) -> EditorResult<()> {
        self.pump(false, |_| {}).map_err(os)
    }

    /// Exercise native initialization, drawing and dispatch without blocking on user input.
    pub fn smoke_window(&mut self) -> EditorResult<()> {
        self.pump(true, |_| {}).map_err(os)
    }

    fn pump(
        &mut self,
        smoke: bool,
        inspect: impl FnOnce(&mut Shell<'_, E, L, S>),
    ) -> WinResult<()> {
        self.settings.sanitize();
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let instance = HINSTANCE(GetModuleHandleW(None)?.0);
            let class = w!("RustyNotepad.Win11.v1");
            let big_icon = LoadImageW(
                Some(instance),
                PCWSTR(std::ptr::without_provenance::<u16>(1)),
                IMAGE_ICON,
                0,
                0,
                LR_DEFAULTSIZE | LR_SHARED,
            )
            .ok()
            .map(|h| HICON(h.0))
            .unwrap_or_default();
            let wc = WNDCLASSW {
                style: CS_DBLCLKS,
                lpfnWndProc: Some(proc),
                hInstance: instance,
                hIcon: big_icon,
                lpszClassName: class,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                ..Default::default()
            };
            if RegisterClassW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                return Err(Error::from_thread());
            }
            let rtl = self.locale.ui_direction() == UiDirection::Rtl;
            let (init_x, init_y, init_w, init_h, init_max) =
                if let Some((sx, sy, sw, sh, smax)) = self.saved_window_placement() {
                    let mon = MonitorFromPoint(
                        POINT {
                            x: sx + 40,
                            y: sy + 40,
                        },
                        MONITOR_DEFAULTTONEAREST,
                    );
                    let mut mi = MONITORINFO {
                        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                        ..Default::default()
                    };
                    if GetMonitorInfoW(mon, &mut mi).as_bool() {
                        let wr = mi.rcWork;
                        let cw = (sw as i32).clamp(460, (wr.right - wr.left).max(460));
                        let ch = (sh as i32).clamp(300, (wr.bottom - wr.top).max(300));
                        let cx = sx.clamp(wr.left, (wr.right - cw).max(wr.left));
                        let cy = sy.clamp(wr.top, (wr.bottom - ch).max(wr.top));
                        (cx, cy, cw, ch, smax)
                    } else {
                        (CW_USEDEFAULT, CW_USEDEFAULT, 1120, 740, false)
                    }
                } else {
                    (CW_USEDEFAULT, CW_USEDEFAULT, 1120, 740, false)
                };
            let h = CreateWindowExW(
                if rtl {
                    WS_EX_RTLREADING
                } else {
                    WINDOW_EX_STYLE(0)
                },
                class,
                w!("Untitled — Rusty Notepad"),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                init_x,
                init_y,
                init_w,
                init_h,
                None,
                None,
                Some(instance),
                None,
            )?;
            let _owner = Owned(h);
            if !big_icon.is_invalid() {
                SendMessageW(
                    h,
                    WM_SETICON,
                    Some(WPARAM(ICON_BIG as usize)),
                    Some(LPARAM(big_icon.0 as isize)),
                );
                SendMessageW(
                    h,
                    WM_SETICON,
                    Some(WPARAM(ICON_SMALL as usize)),
                    Some(LPARAM(big_icon.0 as isize)),
                );
            }
            DragAcceptFiles(h, true);

            let palette = ThemePalette::resolve(self.settings.appearance.theme);
            apply_dwm_chrome(h, &palette);
            let dpi = GetDpiForWindow(h).max(96);
            let view = View::new()?;
            let fonts = UiFonts::new(&view.dw, dpi, rtl)?;

            let mut shell = Shell {
                hwnd: h,
                view,
                fonts,
                palette,
                layout: ChromeLayout::default(),
                popup: PopupController::default(),
                context_textbox: None,
                find: FindBarState::default(),
                find_focused: false,
                find_matches: Vec::new(),
                find_all_ranges: Vec::new(),
                find_cache_key: None,
                status_cache: None,
                skip_reveal: false,
                modal: None,
                modal_hover: ModalHit::None,
                modal_pressed: ModalHit::None,
                settings: SettingsState::default(),
                tab_scroll: 0,
                preferred_x: None,
                drag_mouse_pos: (0, 0),
                autoscroll_active: false,
                update_rx: None,
                manual_update_rx: None,
                access: None,
                worker: Default::default(),
                md_blocks: None,
                md_scroll: 0.0,
                printer: Default::default(),
                preview: None,
                pending: None,
                input: Input::default(),
                hover: HitTarget::None,
                pressed: HitTarget::None,
                drag: DragMode::None,
                tracking_leave: false,
                window_active: true,
                last_click_time: None,
                last_click_pos: (0, 0),
                click_streak: 0,
                w: init_w,
                h: init_h,
                dpi,
                app: self,
            };

            let slot = RefCell::new(&mut shell as &mut dyn Events);
            SetWindowLongPtrW(h, GWLP_USERDATA, (&raw const slot) as isize);
            // Trigger initial WM_NCCALCSIZE so client rect fills the full custom titlebar.
            let _ = SetWindowPos(
                h,
                None,
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
            SetWindowLongPtrW(h, GWLP_USERDATA, 0);

            shell.sync()?;
            if smoke {
                shell.paint()?;
                #[cfg(test)]
                let made = shell.view.created;
                shell.paint()?;
                #[cfg(test)]
                assert_eq!(made, shell.view.created);
                inspect(&mut shell);
                return Ok(());
            }

            shell.update_rx = Some(updates::start());
            let slot = RefCell::new(&mut shell as &mut dyn Events);
            SetWindowLongPtrW(h, GWLP_USERDATA, (&raw const slot) as isize);
            let _ = ShowWindow(h, if init_max { SW_MAXIMIZE } else { SW_SHOW });
            let _ = SetFocus(Some(h));
            SetTimer(
                Some(h),
                TIMER_BLINK,
                GetCaretBlinkTime().clamp(250, 900),
                None,
            );
            if !self.pending.is_empty() {
                SetTimer(Some(h), TIMER_OPEN, 50, None);
            }
            let mut msg = MSG::default();
            loop {
                let result = GetMessageW(&mut msg, None, 0, 0).0;
                if result <= 0 {
                    SetWindowLongPtrW(h, GWLP_USERDATA, 0);
                    return if result < 0 {
                        Err(Error::from_thread())
                    } else {
                        Ok(())
                    };
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

impl<E: DocumentEngine, L: LocalizationService, S: SearchService> Shell<'_, E, L, S> {
    fn is_ar(&self) -> bool {
        self.app.locale.active_locale().starts_with("ar")
    }

    fn record_window_placement(&self) {
        let mut wp = WINDOWPLACEMENT {
            length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        if unsafe { GetWindowPlacement(self.hwnd, &mut wp) }.is_ok() {
            let nr = wp.rcNormalPosition;
            let w = (nr.right - nr.left).max(0) as u32;
            let h = (nr.bottom - nr.top).max(0) as u32;
            let maximized = unsafe { IsZoomed(self.hwnd).as_bool() };
            self.app
                .set_window_placement(nr.left, nr.top, w, h, maximized);
        }
    }

    fn cached_status(&mut self) -> chrome::StatusData {
        let Ok(m) = self.app.metadata() else {
            return chrome::StatusData::default();
        };
        let tab = self.app.tab();
        let key = StatusCacheKey {
            doc: m.id,
            rev: m.revision,
            sel: tab.sel,
            zoom: self.app.settings.appearance.zoom_percent,
            pending_eol: tab.pending_eol,
            pending_enc: tab.pending_encoding,
            language: tab.language.clone(),
            markdown: tab.markdown,
            locale: self.app.locale.active_locale().to_owned(),
        };
        if let Some((prev_key, prev_val)) = &self.status_cache
            && *prev_key == key
        {
            return prev_val.clone();
        }
        let data = self.app.status_data().unwrap_or_default();
        self.status_cache = Some((key, data.clone()));
        data
    }

    fn menu_labels(&self) -> [String; 3] {
        [
            clean_ui_text(&self.app.locale.text("menu.file")),
            clean_ui_text(&self.app.locale.text("menu.edit")),
            clean_ui_text(&self.app.locale.text("menu.view")),
        ]
    }

    fn tab_visuals(&self) -> Vec<TabVisual> {
        let mut out = Vec::with_capacity(self.app.tab_count());
        for (i, t) in self.app.tabs.iter().enumerate() {
            let (title, dirty) = match self.app.engine.metadata(t.id) {
                Ok(m) => {
                    let name = if m.path.is_none() {
                        clean_ui_text(&self.app.locale.text("tab.untitled"))
                    } else {
                        clean_ui_text(&m.display_name)
                    };
                    (name, m.is_dirty())
                }
                Err(_) => ("Untitled".to_owned(), false),
            };
            out.push(TabVisual {
                index: i,
                title,
                dirty,
                active: i == self.app.active,
            });
        }
        out
    }

    fn refresh(&mut self) {
        self.view.reveal = !std::mem::take(&mut self.skip_reveal);
        self.view.blink = true;
        if let Err(e) = self.sync() {
            self.alert(os(e));
        }
    }

    fn redraw(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    fn apply_theme(&mut self) {
        self.palette = ThemePalette::resolve(self.app.settings.appearance.theme);
        apply_dwm_chrome(self.hwnd, &self.palette);
        self.view.invalidate_frame();
    }

    fn sync(&mut self) -> WinResult<()> {
        let mut r = RECT::default();
        unsafe {
            GetClientRect(self.hwnd, &mut r)?;
            self.dpi = GetDpiForWindow(self.hwnd).max(96);
        }
        self.w = r.right.max(1);
        self.h = r.bottom.max(1);
        let rtl = self.app.locale.ui_direction() == UiDirection::Rtl;
        self.fonts.ensure(&self.view.dw, self.dpi, rtl)?;

        // Update native OS window title (for taskbar / Alt+Tab) without FSI/PDI tofu boxes
        if let Ok(m) = self.app.metadata() {
            let name = if m.path.is_none() {
                clean_ui_text(&self.app.locale.text("tab.untitled"))
            } else {
                clean_ui_text(&m.display_name)
            };
            let title = format!(
                "{}{} — {}",
                if m.is_dirty() { "*" } else { "" },
                name,
                clean_ui_text(&self.app.locale.text("app.name"))
            );
            if value(self.hwnd) != title {
                set(self.hwnd, &title);
            }
        }

        if let Some(access) = &self.access
            && let Ok(s) = self.app.snapshot()
        {
            access.update(s, self.app.selection(), true, self.layout.rtl);
        }

        self.recompute_layout();
        self.refresh_find_matches();
        self.redraw();
        Ok(())
    }

    fn recompute_layout(&mut self) {
        let rtl = self.app.locale.ui_direction() == UiDirection::Rtl;
        let status = self.cached_status();
        let a = &self.app.settings.appearance;
        let total_lines = self.app.metadata().map_or(1, |m| m.line_count.max(1));
        let show_h = !self.app.settings.editor.word_wrap
            && self.view.max_row_width > self.layout.editor_rect.w.max(200.0);
        let (total_lines, visible_lines, top_line) = self.view.byte_scroll.unwrap_or((
            total_lines,
            self.view.visible.max(1),
            self.app.tab().top,
        ));
        let scroll = ScrollState {
            total_lines,
            visible_lines,
            top_line,
            force_show_v: self.view.content_overflows_v,
            show_h,
            h_max: self.view.max_row_width,
            h_page: self.layout.editor_rect.w.max(1.0),
            h_pos: self.view.horizontal_base + self.view.scroll_x,
        };
        let labels = self.menu_labels();
        self.layout = ChromeLayout::compute(
            self.w,
            self.h,
            self.dpi,
            rtl,
            a.focus_mode,
            a.show_status_bar,
            self.app.tab_count(),
            self.app.active_index(),
            self.tab_scroll,
            &labels,
            &status,
            &scroll,
            self.settings.open,
        );
        self.tab_scroll = self.layout.tab_start_idx;
    }

    fn refresh_find_matches(&mut self) {
        if !self.find.open || self.find.find_box.text.is_empty() {
            self.find_matches.clear();
            self.find_all_ranges.clear();
            self.find_cache_key = None;
            self.find.match_total = 0;
            self.find.match_index = None;
            self.find.match_truncated = false;
            self.find.not_found = false;
            self.find.regex_error = false;
            return;
        }
        let Ok(snap) = self.app.snapshot() else {
            return;
        };
        let sel = self.app.selection().ordered_range();
        let key = FindCacheKey {
            doc: snap.id(),
            rev: snap.revision(),
            pattern: self.find.find_box.text.clone(),
            case_sensitive: self.find.case_sensitive,
            whole_word: self.find.whole_word,
            regex: self.find.regex,
        };
        if self.find_cache_key.as_ref() != Some(&key) {
            self.find_matches.clear();
            self.find_all_ranges.clear();
            let mut q = self.find.build_query(false);
            q.wrap_around = false;
            let limit = if snap.byte_len() > 2 * 1024 * 1024 {
                500
            } else {
                2000
            };
            let cancel = CancellationToken::none();
            match self.app.search.find_bounded(&snap, &q, limit, &cancel) {
                Ok((hits, truncated)) => {
                    self.find.regex_error = false;
                    self.find.match_total = hits.len();
                    self.find.match_truncated = truncated;
                    self.find.not_found = hits.is_empty();
                    for hit in hits {
                        let ln = hit.line_pos.line.0;
                        let is_active = hit.byte_range == sel;
                        let start_col = hit.line_pos.col.0;
                        let end_col = snap
                            .byte_to_line_utf16(hit.byte_range.end)
                            .filter(|p| p.line == hit.line_pos.line)
                            .map(|p| p.col.0)
                            .or_else(|| {
                                snap.line_byte_range(hit.line_pos.line)
                                    .and_then(|r| snap.byte_to_line_utf16(r.end))
                                    .map(|p| p.col.0)
                            })
                            .unwrap_or(start_col);
                        let mlen = end_col.saturating_sub(start_col);
                        if mlen > 0 {
                            self.find_matches.push((ln, start_col, mlen, is_active));
                        }
                        self.find_all_ranges.push(hit.byte_range);
                    }
                    self.find_cache_key = Some(key);
                }
                Err(e) if e.kind == ErrorKind::RegexSyntaxError => {
                    self.find.regex_error = true;
                    self.find.match_total = 0;
                    self.find.match_index = None;
                    self.find.match_truncated = false;
                    self.find.not_found = false;
                    self.find_cache_key = Some(key);
                    return;
                }
                Err(_) => {
                    self.find.regex_error = false;
                    self.find.match_total = 0;
                    self.find.match_index = None;
                    self.find.match_truncated = false;
                    self.find.not_found = true;
                    self.find_cache_key = Some(key);
                    return;
                }
            }
        }
        // Always keep active match index & active highlight synced with current selection in O(N_matches)
        let active_idx = self.find_all_ranges.iter().position(|r| *r == sel);
        self.find.match_index = active_idx;
        if let Some(sel_start_pos) = snap.byte_to_line_utf16(sel.start) {
            let sel_end_col = snap
                .byte_to_line_utf16(sel.end)
                .filter(|p| p.line == sel_start_pos.line)
                .map(|p| p.col.0);
            for (ln, sc, len, is_act) in &mut self.find_matches {
                *is_act = !sel.is_empty()
                    && *ln == sel_start_pos.line.0
                    && *sc == sel_start_pos.col.0
                    && sel_end_col.is_some_and(|ec| ec.saturating_sub(*sc) == *len);
            }
        }
    }

    fn paint(&mut self) -> WinResult<()> {
        let focused =
            unsafe { GetFocus() } == self.hwnd && !self.find_focused && self.modal.is_none();
        let snapshot = self
            .app
            .snapshot()
            .map_err(|_| Error::from_hresult(E_FAIL))?;
        self.worker.update(self.app, &snapshot, self.view.visible);
        self.recompute_layout();

        let rt = self.view.ensure_target(self.hwnd, self.w, self.h)?;
        let maximized = unsafe { IsZoomed(self.hwnd).as_bool() };
        let tabs = self.tab_visuals();
        let labels = self.menu_labels();
        let status = self.cached_status();
        let open_menu = match self.popup.origin {
            Some(PopupOrigin::MenuBar(i)) => Some(i),
            _ => None,
        };
        let s = self.layout.scale;
        let rtl = self.layout.rtl;
        let ar = self.is_ar();

        unsafe {
            rt.BeginDraw();
            rt.Clear(Some(&d2d_color(self.palette.editor_bg)));
        }

        // 1. Main content area (Settings OR Print Preview OR Markdown Preview OR Editor)
        if self.settings.open {
            let area = Rect::new(
                0.0,
                self.layout.title_h,
                self.layout.w,
                (self.layout.h - self.layout.title_h).max(0.0),
            );
            self.settings.paint(
                &self.view.dw,
                &rt,
                area,
                &self.fonts,
                &self.palette,
                &self.app.settings,
                self.dpi,
                s,
                rtl,
                ar,
                matches!(self.drag, DragMode::SettingsScroll { .. }),
            )?;
        } else if let Some(book) = &self.preview {
            let area = Rect::new(
                0.0,
                self.layout.editor_top,
                self.layout.w,
                (self.layout.editor_bottom - self.layout.editor_top).max(0.0),
            );
            self.view
                .paint_print_preview(&rt, area, book, &self.fonts, &self.palette, s)?;
        } else if let Some(blocks) = &self.md_blocks {
            let area = Rect::new(
                0.0,
                self.layout.editor_top,
                self.layout.w,
                (self.layout.editor_bottom - self.layout.editor_top).max(0.0),
            );
            self.view.paint_markdown_preview(
                &rt,
                area,
                blocks,
                &self.fonts,
                &self.palette,
                self.md_scroll,
                s,
            )?;
        } else {
            let tab_show_lines = self.app.tab().show_line_numbers;
            let area = EditorArea {
                marks: &self.worker.marks,
                rect: self.layout.editor_rect,
                dpi: self.dpi,
                focused,
                palette: self.palette,
                show_line_numbers: tab_show_lines,
                find_matches: &self.find_matches,
            };
            self.view.paint_editor(
                &rt,
                &area,
                &snapshot,
                &mut self.app.tabs[self.app.active],
                &self.app.settings,
            )?;
            // Refresh scrollbar thumb after view updates visible lines / max_row_width
            self.recompute_layout();
            paint_scrollbars(
                &rt,
                &self.layout,
                &self.palette,
                self.hover,
                matches!(self.drag, DragMode::VScroll { .. }),
                matches!(self.drag, DragMode::HScroll { .. }),
            )?;

            // Floating Find & Replace card
            if self.find.open {
                let find_hint = clean_ui_text(&self.app.locale.text("search.field.find"));
                let rep_hint = clean_ui_text(&self.app.locale.text("search.field.replace"));
                let rep_lbl = clean_ui_text(&self.app.locale.text("search.action.replace"));
                let all_lbl = clean_ui_text(&self.app.locale.text("search.action.replace_all"));
                let find_has_focus =
                    unsafe { GetFocus() } == self.hwnd && self.find_focused && self.modal.is_none();
                self.find.paint(
                    &self.view.dw,
                    &rt,
                    self.layout.editor_rect,
                    &self.fonts,
                    &self.palette,
                    s,
                    rtl,
                    ar,
                    find_has_focus,
                    self.view.blink,
                    &find_hint,
                    &rep_hint,
                    &rep_lbl,
                    &all_lbl,
                )?;
            }
        }

        // 2. Top chrome (Titlebar + Tabs + Caption Buttons + Menu Bar + Settings Gear)
        paint_top_chrome(
            &self.view.d2,
            &self.view.dw,
            &rt,
            &self.layout,
            &self.fonts,
            &self.palette,
            &tabs,
            &labels,
            self.hover,
            self.pressed,
            open_menu,
            maximized,
            self.window_active,
            self.settings.open,
        )?;

        // 3. Bottom status bar
        paint_status_bar(
            &self.view.dw,
            &rt,
            &self.layout,
            &self.fonts,
            &self.palette,
            &status,
            self.hover,
        )?;

        // 4. Modal Fluent Dialog on top of everything
        if let Some(modal) = &self.modal {
            modal.paint(
                &self.view.dw,
                &rt,
                self.layout.w,
                self.layout.h,
                &self.fonts,
                &self.palette,
                self.modal_hover,
                self.modal_pressed,
                self.view.blink,
                s,
                rtl,
                ar,
            )?;
        }

        unsafe {
            rt.EndDraw(None, None)?;
        }

        // Keep OS caret & IME composition window aligned with editor caret
        if focused && let Some((x, y, h)) = self.view.caret {
            unsafe {
                let _ = SetCaretPos(x, y);
                let im = ImmGetContext(self.hwnd);
                if !im.is_invalid() {
                    let form = COMPOSITIONFORM {
                        dwStyle: CFS_POINT,
                        ptCurrentPos: POINT { x, y: y + h },
                        ..Default::default()
                    };
                    let _ = ImmSetCompositionWindow(im, &form);
                    let _ = ImmReleaseContext(self.hwnd, im);
                }
            }
        }
        Ok(())
    }

    fn alert(&mut self, e: EditorError) {
        let name = self
            .app
            .metadata()
            .map(|m| clean_ui_text(&m.display_name))
            .unwrap_or_default();
        let body = clean_ui_text(
            &self
                .app
                .locale
                .format(&e.i18n_key, &[("file", &name), ("path", &name)]),
        );
        self.modal = Some(ModalDialog::Alert {
            title: clean_ui_text(&self.app.locale.text("app.name")),
            body,
        });
        self.redraw();
    }

    fn save(&mut self, as_copy: bool) -> EditorResult<bool> {
        let meta = self.app.metadata()?;
        let outcome = if as_copy || meta.path.is_none() || meta.is_read_only {
            let Some(path) = pick(self.hwnd, true).pop() else {
                return Ok(false);
            };
            self.app.save_as(&path)?
        } else {
            self.app.save()?
        };
        match outcome {
            SaveOutcome::LossyBlocked(_) => Err(error(ErrorKind::LossyEncodingBlocked)),
            SaveOutcome::Saved { saved_state, .. } => {
                Ok(saved_state == meta.content_state && !self.app.metadata()?.is_dirty())
            }
        }
    }

    fn prompt_close_tab(&mut self, idx: usize) -> EditorResult<()> {
        if idx >= self.app.tab_count() {
            return Ok(());
        }
        self.app.activate(idx);
        let m = self.app.metadata()?;
        if !m.is_dirty() {
            self.app.close_tab(CloseChoice::Discard)?;
            return Ok(());
        }
        let filename = if m.path.is_none() {
            clean_ui_text(&self.app.locale.text("tab.untitled"))
        } else {
            clean_ui_text(&m.display_name)
        };
        self.modal = Some(ModalDialog::ConfirmSave {
            filename,
            purpose: ConfirmPurpose::CloseTab,
        });
        Ok(())
    }

    fn request_window_close(&mut self) -> EditorResult<()> {
        self.record_window_placement();
        if self.app.checkpoint().unwrap_or(false) {
            unsafe { PostQuitMessage(0) };
            return Ok(());
        }
        for i in 0..self.app.tab_count() {
            if self.app.engine.metadata(self.app.tabs[i].id)?.is_dirty() {
                self.app.activate(i);
                let m = self.app.metadata()?;
                let filename = if m.path.is_none() {
                    clean_ui_text(&self.app.locale.text("tab.untitled"))
                } else {
                    clean_ui_text(&m.display_name)
                };
                self.modal = Some(ModalDialog::ConfirmSave {
                    filename,
                    purpose: ConfirmPurpose::CloseWindow,
                });
                return Ok(());
            }
        }
        unsafe { PostQuitMessage(0) };
        Ok(())
    }

    fn paste_text(&mut self, text: &str) -> EditorResult<()> {
        if text.is_empty() {
            return Ok(());
        }
        self.app.insert_text(text)
    }

    fn hide_preview(&mut self) {
        self.md_blocks = None;
        self.preview = None;
        self.view.invalidate_frame();
    }

    fn open_menu_bar(&mut self, idx: usize) {
        if self.popup.origin == Some(PopupOrigin::MenuBar(idx)) {
            self.popup.close();
            self.redraw();
            return;
        }
        let items = self.build_top_menu(idx);
        let mr = self.layout.menu_rects[idx];
        let mut pt = POINT {
            x: if self.layout.rtl {
                (mr.x + mr.w) as i32
            } else {
                mr.x as i32
            },
            y: self.layout.editor_top as i32,
        };
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut pt);
        }
        let align = if self.layout.rtl {
            PopupAlign::Right
        } else {
            PopupAlign::Left
        };
        let _ = self.popup.open(
            self.hwnd,
            &self.view.d2,
            &self.view.dw,
            self.palette,
            PopupOrigin::MenuBar(idx),
            items,
            pt.x,
            pt.y,
            align,
            false,
            self.dpi,
            self.layout.rtl,
        );
        self.redraw();
    }

    fn open_context_menu(
        &mut self,
        origin: PopupOrigin,
        client_x: i32,
        client_y: i32,
        open_above: bool,
    ) {
        let items = match origin {
            PopupOrigin::ContextEditor => self.build_editor_context_menu(),
            PopupOrigin::ContextTab(idx) => self.build_tab_context_menu(idx),
            PopupOrigin::ContextTextBox => self.build_textbox_context_menu(),
            PopupOrigin::StatusEol => self.build_eol_menu(),
            PopupOrigin::StatusEncoding => self.build_encoding_menu(),
            PopupOrigin::StatusZoom => self.build_zoom_menu(),
            PopupOrigin::StatusMode => self.build_mode_menu(),
            PopupOrigin::MenuBar(i) => self.build_top_menu(i),
        };
        let mut pt = POINT {
            x: client_x,
            y: client_y,
        };
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut pt);
        }
        let align = if self.layout.rtl && matches!(origin, PopupOrigin::MenuBar(_)) {
            PopupAlign::Right
        } else {
            PopupAlign::Left
        };
        let _ = self.popup.open(
            self.hwnd,
            &self.view.d2,
            &self.view.dw,
            self.palette,
            origin,
            items,
            pt.x,
            pt.y,
            align,
            open_above,
            self.dpi,
            self.layout.rtl,
        );
        self.redraw();
    }

    fn t(&self, key: &str) -> String {
        clean_ui_text(&self.app.locale.text(key))
    }

    fn build_top_menu(&self, idx: usize) -> Vec<MenuEntry> {
        let item =
            |label: String, shortcut: &str, action: MenuAction, enabled: bool, checked: bool| {
                MenuEntry::Item {
                    label,
                    shortcut: shortcut.to_owned(),
                    action,
                    enabled,
                    checked,
                }
            };
        let has_sel = !self.app.selection().is_empty();
        let tab = self.app.tab();
        match idx {
            // File menu (1-by-1 Windows 11 Notepad order)
            0 => {
                let mut recent_items: Vec<MenuEntry> = self
                    .app
                    .recent()
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        let name = p
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| p.to_string_lossy().into_owned());
                        item(name, "", MenuAction::OpenRecent(i), true, false)
                    })
                    .collect();
                if !recent_items.is_empty() {
                    recent_items.push(MenuEntry::Separator);
                    recent_items.push(item(
                        self.t("menu.file.clear_recent"),
                        "",
                        MenuAction::Command(FileClearRecent),
                        true,
                        false,
                    ));
                }
                vec![
                    item(
                        self.t("menu.file.new_tab"),
                        "Ctrl+N",
                        MenuAction::Command(FileNewTab),
                        true,
                        false,
                    ),
                    item(
                        self.t("menu.file.new_window"),
                        "Ctrl+Shift+N",
                        MenuAction::Command(FileNewWindow),
                        true,
                        false,
                    ),
                    item(
                        self.t("menu.file.open"),
                        "Ctrl+O",
                        MenuAction::Command(FileOpen),
                        true,
                        false,
                    ),
                    MenuEntry::Submenu {
                        label: self.t("menu.file.recent"),
                        enabled: !recent_items.is_empty(),
                        items: recent_items,
                    },
                    item(
                        self.t("menu.file.save"),
                        "Ctrl+S",
                        MenuAction::Command(FileSave),
                        true,
                        false,
                    ),
                    item(
                        self.t("menu.file.save_as"),
                        "Ctrl+Shift+S",
                        MenuAction::Command(FileSaveAs),
                        true,
                        false,
                    ),
                    item(
                        self.t("menu.file.save_all"),
                        "Ctrl+Alt+S",
                        MenuAction::Command(FileSaveAll),
                        true,
                        false,
                    ),
                    MenuEntry::Separator,
                    item(
                        self.t("menu.file.page_setup"),
                        "",
                        MenuAction::Command(FilePageSetup),
                        true,
                        false,
                    ),
                    item(
                        self.t("menu.file.print"),
                        "Ctrl+P",
                        MenuAction::Command(FilePrint),
                        true,
                        false,
                    ),
                    item(
                        self.t("menu.file.print_preview"),
                        "",
                        MenuAction::Command(FilePrintPreview),
                        true,
                        false,
                    ),
                    MenuEntry::Separator,
                    item(
                        self.t("menu.file.close_tab"),
                        "Ctrl+W",
                        MenuAction::Command(TabClose),
                        true,
                        false,
                    ),
                    item(
                        self.t("menu.file.close_window"),
                        "Ctrl+Shift+W",
                        MenuAction::Command(WindowClose),
                        true,
                        false,
                    ),
                    item(
                        self.t("menu.file.exit"),
                        "Alt+F4",
                        MenuAction::Command(WindowClose),
                        true,
                        false,
                    ),
                ]
            }
            // Edit menu (1-by-1 Windows 11 Notepad order with live enabled states)
            1 => {
                let can_undo = self.app.can_undo();
                let can_redo = self.app.can_redo();
                let can_paste = clipboard_has_text();
                let can_del = has_sel || self.app.metadata().is_ok_and(|m| m.byte_len > 0);
                let ar = self.is_ar();
                vec![
                    item(
                        self.t("menu.edit.undo"),
                        "Ctrl+Z",
                        MenuAction::Command(EditUndo),
                        can_undo,
                        false,
                    ),
                    item(
                        self.t("menu.edit.redo"),
                        "Ctrl+Y",
                        MenuAction::Command(EditRedo),
                        can_redo,
                        false,
                    ),
                    MenuEntry::Separator,
                    item(
                        self.t("menu.edit.cut"),
                        "Ctrl+X",
                        MenuAction::Command(EditCut),
                        has_sel,
                        false,
                    ),
                    item(
                        self.t("menu.edit.copy"),
                        "Ctrl+C",
                        MenuAction::Command(EditCopy),
                        has_sel,
                        false,
                    ),
                    item(
                        self.t("menu.edit.paste"),
                        "Ctrl+V",
                        MenuAction::Command(EditPaste),
                        can_paste,
                        false,
                    ),
                    item(
                        self.t("menu.edit.delete"),
                        "Del",
                        MenuAction::Command(EditDelete),
                        can_del,
                        false,
                    ),
                    MenuEntry::Separator,
                    item(
                        self.t("menu.edit.find"),
                        "Ctrl+F",
                        MenuAction::Command(SearchOpenFind),
                        true,
                        false,
                    ),
                    item(
                        self.t("menu.edit.next"),
                        "F3",
                        MenuAction::Command(SearchFindNext),
                        true,
                        false,
                    ),
                    item(
                        self.t("menu.edit.previous"),
                        "Shift+F3",
                        MenuAction::Command(SearchFindPrev),
                        true,
                        false,
                    ),
                    item(
                        self.t("menu.edit.replace"),
                        "Ctrl+H",
                        MenuAction::Command(SearchOpenReplace),
                        true,
                        false,
                    ),
                    item(
                        self.t("menu.edit.goto_line"),
                        "Ctrl+G",
                        MenuAction::Command(EditGotoLine),
                        true,
                        false,
                    ),
                    MenuEntry::Separator,
                    item(
                        self.t("menu.edit.select_all"),
                        "Ctrl+A",
                        MenuAction::Command(EditSelectAll),
                        true,
                        false,
                    ),
                    item(
                        self.t("menu.edit.time_date"),
                        "F5",
                        MenuAction::Command(EditInsertDateTime),
                        true,
                        false,
                    ),
                    MenuEntry::Separator,
                    item(
                        if ar { "الخط" } else { "Font" }.into(),
                        "",
                        MenuAction::OpenFontSettings,
                        true,
                        false,
                    ),
                    item(
                        if ar {
                            "اتجاه القراءة من اليمين إلى اليسار"
                        } else {
                            "Right-to-left reading order"
                        }
                        .into(),
                        "",
                        MenuAction::Command(EditToggleParagraphDirection(
                            if tab.direction == ParagraphDirection::Rtl {
                                ParagraphDirection::Auto
                            } else {
                                ParagraphDirection::Rtl
                            },
                        )),
                        true,
                        tab.direction == ParagraphDirection::Rtl,
                    ),
                ]
            }
            // View menu (1-by-1 Windows 11 Notepad order + optional dev/markdown tools)
            _ => {
                let ar = self.is_ar();
                vec![
                    MenuEntry::Submenu {
                        label: if ar {
                            "التكبير/التصغير"
                        } else {
                            "Zoom"
                        }
                        .into(),
                        enabled: true,
                        items: self.build_zoom_menu(),
                    },
                    item(
                        self.t("menu.view.status_bar"),
                        "",
                        MenuAction::Command(ViewToggleStatusBar),
                        true,
                        self.app.settings.appearance.show_status_bar,
                    ),
                    item(
                        self.t("menu.view.word_wrap"),
                        "Alt+Z",
                        MenuAction::Command(ViewToggleWordWrap),
                        true,
                        self.app.settings.editor.word_wrap,
                    ),
                    MenuEntry::Separator,
                    item(
                        self.t("command.dev.toggle_line_numbers"),
                        "",
                        MenuAction::Command(DevToggleLineNumbers),
                        true,
                        tab.show_line_numbers,
                    ),
                    MenuEntry::Submenu {
                        label: self.t("command.dev.set_language"),
                        enabled: true,
                        items: self.build_mode_menu(),
                    },
                    item(
                        self.t("markdown.mode.preview"),
                        "",
                        MenuAction::Command(MarkdownSetViewMode(MarkdownViewMode::Preview)),
                        true,
                        self.md_blocks.is_some(),
                    ),
                    item(
                        self.t("menu.view.focus"),
                        "F11",
                        MenuAction::Command(ViewToggleFocusMode),
                        true,
                        self.app.settings.appearance.focus_mode,
                    ),
                    MenuEntry::Separator,
                    MenuEntry::Submenu {
                        label: if ar { "المظهر" } else { "Theme" }.into(),
                        enabled: true,
                        items: vec![
                            item(
                                if ar {
                                    "إعداد النظام"
                                } else {
                                    "Use system setting"
                                }
                                .into(),
                                "",
                                MenuAction::Theme(ThemeMode::System),
                                true,
                                self.app.settings.appearance.theme == ThemeMode::System,
                            ),
                            item(
                                if ar { "فاتح" } else { "Light" }.into(),
                                "",
                                MenuAction::Theme(ThemeMode::Light),
                                true,
                                self.app.settings.appearance.theme == ThemeMode::Light,
                            ),
                            item(
                                if ar { "داكن" } else { "Dark" }.into(),
                                "",
                                MenuAction::Theme(ThemeMode::Dark),
                                true,
                                self.app.settings.appearance.theme == ThemeMode::Dark,
                            ),
                        ],
                    },
                    item(
                        self.t("menu.view.settings"),
                        "",
                        MenuAction::Command(ViewOpenSettings),
                        true,
                        false,
                    ),
                    item(
                        self.t("command.help.open_about"),
                        "",
                        MenuAction::Command(HelpOpenAbout),
                        true,
                        false,
                    ),
                ]
            }
        }
    }

    fn build_zoom_menu(&self) -> Vec<MenuEntry> {
        let item = |label: String, shortcut: &str, cmd: CommandId| MenuEntry::Item {
            label,
            shortcut: shortcut.to_owned(),
            action: MenuAction::Command(cmd),
            enabled: true,
            checked: false,
        };
        vec![
            item(self.t("menu.view.zoom_in"), "Ctrl++", ViewZoomIn),
            item(self.t("menu.view.zoom_out"), "Ctrl+-", ViewZoomOut),
            item(self.t("menu.view.zoom_reset"), "Ctrl+0", ViewZoomReset),
        ]
    }

    fn build_eol_menu(&self) -> Vec<MenuEntry> {
        let cur = self.app.tab().pending_eol.unwrap_or_else(|| {
            self.app
                .metadata()
                .map_or(LineEndingKind::Crlf, |m| eol(m.line_ending))
        });
        [
            ("Windows (CRLF)", LineEndingKind::Crlf),
            ("Unix (LF)", LineEndingKind::Lf),
            ("Macintosh (CR)", LineEndingKind::Cr),
        ]
        .into_iter()
        .map(|(lbl, k)| MenuEntry::Item {
            label: lbl.to_owned(),
            shortcut: String::new(),
            action: MenuAction::ConvertEol(k),
            enabled: true,
            checked: cur == k,
        })
        .collect()
    }

    fn build_encoding_menu(&self) -> Vec<MenuEntry> {
        let cur = self.app.tab().pending_encoding.unwrap_or_else(|| {
            self.app
                .metadata()
                .map_or(TextEncoding::Utf8, |m| m.encoding)
        });
        [
            ("UTF-8", TextEncoding::Utf8),
            ("UTF-8 with BOM", TextEncoding::Utf8Bom),
            ("UTF-16 LE", TextEncoding::Utf16Le),
            ("UTF-16 BE", TextEncoding::Utf16Be),
            ("Windows-1256 (Arabic)", TextEncoding::CodePage(1256)),
            ("Windows-1252 (Western)", TextEncoding::CodePage(1252)),
        ]
        .into_iter()
        .map(|(lbl, enc)| MenuEntry::Item {
            label: lbl.to_owned(),
            shortcut: String::new(),
            action: MenuAction::ConvertEncoding(enc),
            enabled: true,
            checked: cur == enc,
        })
        .collect()
    }

    fn build_mode_menu(&self) -> Vec<MenuEntry> {
        let cur = self.app.tab().language.as_deref();
        let mut out = vec![MenuEntry::Item {
            label: self.t("syntax.language.plain"),
            shortcut: String::new(),
            action: MenuAction::SetLanguage(None),
            enabled: true,
            checked: cur.is_none(),
        }];
        out.push(MenuEntry::Separator);
        for (lbl, id) in [
            ("Rust", "rust"),
            ("Python", "python"),
            ("JavaScript", "javascript"),
            ("TypeScript", "typescript"),
            ("C / C++", "cpp"),
            ("C#", "csharp"),
            ("JSON", "json"),
            ("HTML", "html"),
            ("CSS", "css"),
            ("SQL", "sql"),
            ("PowerShell", "powershell"),
            ("YAML", "yaml"),
        ] {
            out.push(MenuEntry::Item {
                label: lbl.to_owned(),
                shortcut: String::new(),
                action: MenuAction::SetLanguage(Some(id.to_owned())),
                enabled: true,
                checked: cur == Some(id),
            });
        }
        out
    }

    fn build_editor_context_menu(&self) -> Vec<MenuEntry> {
        let has_sel = !self.app.selection().is_empty();
        let tab = self.app.tab();
        let item = |label: String, shortcut: &str, cmd: CommandId, enabled: bool, checked: bool| {
            MenuEntry::Item {
                label,
                shortcut: shortcut.to_owned(),
                action: MenuAction::Command(cmd),
                enabled,
                checked,
            }
        };
        let ucc = [
            ("LRM  Left-to-right mark", UnicodeControlChar::Lrm),
            ("RLM  Right-to-left mark", UnicodeControlChar::Rlm),
            ("ZWJ  Zero width joiner", UnicodeControlChar::Zwj),
            ("ZWNJ Zero width non-joiner", UnicodeControlChar::Zwnj),
            (
                "LRE  Start of left-to-right embedding",
                UnicodeControlChar::Lre,
            ),
            (
                "RLE  Start of right-to-left embedding",
                UnicodeControlChar::Rle,
            ),
            (
                "LRO  Start of left-to-right override",
                UnicodeControlChar::Lro,
            ),
            (
                "RLO  Start of right-to-left override",
                UnicodeControlChar::Rlo,
            ),
            ("PDF  Pop directional formatting", UnicodeControlChar::Pdf),
            ("ISS  Inhibit symmetric swapping", UnicodeControlChar::Iss),
            ("ASS  Activate symmetric swapping", UnicodeControlChar::Ass),
            ("IAFS Inhibit Arabic form shaping", UnicodeControlChar::Iafs),
            (
                "AAFS Activate Arabic form shaping",
                UnicodeControlChar::Aafs,
            ),
            ("NADS National digit shapes", UnicodeControlChar::Nads),
            ("NODS Nominal digit shapes", UnicodeControlChar::Nods),
            ("RS   Record separator", UnicodeControlChar::Rs),
            ("US   Unit separator", UnicodeControlChar::Us),
        ]
        .into_iter()
        .map(|(lbl, c)| {
            item(
                lbl.to_owned(),
                "",
                EditInsertUnicodeControlChar(c),
                true,
                false,
            )
        })
        .collect();
        let can_undo = self.app.can_undo();
        let can_paste = clipboard_has_text();
        let can_del = has_sel || self.app.metadata().is_ok_and(|m| m.byte_len > 0);
        let ar = self.is_ar();
        vec![
            item(
                self.t("menu.edit.undo"),
                "Ctrl+Z",
                EditUndo,
                can_undo,
                false,
            ),
            MenuEntry::Separator,
            item(self.t("menu.edit.cut"), "Ctrl+X", EditCut, has_sel, false),
            item(self.t("menu.edit.copy"), "Ctrl+C", EditCopy, has_sel, false),
            item(
                self.t("menu.edit.paste"),
                "Ctrl+V",
                EditPaste,
                can_paste,
                false,
            ),
            item(
                self.t("menu.edit.delete"),
                "Del",
                EditDelete,
                can_del,
                false,
            ),
            MenuEntry::Separator,
            item(
                self.t("menu.edit.select_all"),
                "Ctrl+A",
                EditSelectAll,
                true,
                false,
            ),
            MenuEntry::Separator,
            item(
                if ar {
                    "اتجاه القراءة من اليمين إلى اليسار"
                } else {
                    "Right-to-left reading order"
                }
                .into(),
                "",
                EditToggleParagraphDirection(if tab.direction == ParagraphDirection::Rtl {
                    ParagraphDirection::Auto
                } else {
                    ParagraphDirection::Rtl
                }),
                true,
                tab.direction == ParagraphDirection::Rtl,
            ),
            MenuEntry::Submenu {
                label: self.t("command.edit.insert_unicode_control_char"),
                enabled: true,
                items: ucc,
            },
        ]
    }

    fn build_textbox_context_menu(&self) -> Vec<MenuEntry> {
        let tb = self.textbox_ref(self.context_textbox);
        let has_sel = tb.is_some_and(|t| !t.selection_range().is_empty());
        let has_text = tb.is_some_and(|t| !t.text.is_empty());
        let can_paste = clipboard_has_text();
        let mk =
            |label: String, shortcut: &str, action: MenuAction, enabled: bool| MenuEntry::Item {
                label,
                shortcut: shortcut.to_owned(),
                action,
                enabled,
                checked: false,
            };
        vec![
            mk(
                self.t("menu.edit.cut"),
                "Ctrl+X",
                MenuAction::TextBoxCut,
                has_sel,
            ),
            mk(
                self.t("menu.edit.copy"),
                "Ctrl+C",
                MenuAction::TextBoxCopy,
                has_sel,
            ),
            mk(
                self.t("menu.edit.paste"),
                "Ctrl+V",
                MenuAction::TextBoxPaste,
                can_paste,
            ),
            mk(
                self.t("menu.edit.delete"),
                "Del",
                MenuAction::TextBoxDelete,
                has_sel,
            ),
            MenuEntry::Separator,
            mk(
                self.t("menu.edit.select_all"),
                "Ctrl+A",
                MenuAction::TextBoxSelectAll,
                has_text,
            ),
        ]
    }

    fn textbox_ref(&self, target: Option<TextBoxTarget>) -> Option<&TextBox> {
        match target? {
            TextBoxTarget::Find => Some(&self.find.find_box),
            TextBoxTarget::Replace => Some(&self.find.replace_box),
            TextBoxTarget::GotoLine => match &self.modal {
                Some(ModalDialog::GotoLine { input, .. }) => Some(input),
                _ => None,
            },
        }
    }

    fn textbox_mut(&mut self, target: TextBoxTarget) -> Option<&mut TextBox> {
        match target {
            TextBoxTarget::Find => Some(&mut self.find.find_box),
            TextBoxTarget::Replace => Some(&mut self.find.replace_box),
            TextBoxTarget::GotoLine => match &mut self.modal {
                Some(ModalDialog::GotoLine { input, .. }) => Some(input),
                _ => None,
            },
        }
    }

    fn build_tab_context_menu(&self, idx: usize) -> Vec<MenuEntry> {
        let count = self.app.tab_count();
        vec![
            MenuEntry::Item {
                label: self.t("menu.file.close_tab"),
                shortcut: "Ctrl+W".into(),
                action: MenuAction::CloseTabIndex(idx),
                enabled: true,
                checked: false,
            },
            MenuEntry::Item {
                label: self.t("command.tab.close_others"),
                shortcut: String::new(),
                action: MenuAction::CloseOtherTabs(idx),
                enabled: count > 1,
                checked: false,
            },
            MenuEntry::Item {
                label: self.t("command.tab.close_to_right"),
                shortcut: String::new(),
                action: MenuAction::CloseTabsToRight(idx),
                enabled: idx + 1 < count,
                checked: false,
            },
            MenuEntry::Separator,
            MenuEntry::Item {
                label: self.t("command.tab.reopen_closed"),
                shortcut: "Ctrl+Shift+T".into(),
                action: MenuAction::Command(TabReopenClosed),
                enabled: !self.app.closed.is_empty(),
                checked: false,
            },
        ]
    }

    fn execute_menu_action(&mut self, action: MenuAction) -> EditorResult<()> {
        match action {
            MenuAction::Command(cmd) => self.command(cmd),
            MenuAction::Theme(mode) => {
                self.app.settings.appearance.theme = mode;
                self.apply_theme();
                Ok(())
            }
            MenuAction::OpenRecent(i) => {
                if let Some(p) = self.app.recent().get(i).cloned() {
                    self.app.open(&p)?;
                }
                Ok(())
            }
            MenuAction::ConvertEol(kind) => self.app.set_line_ending(kind),
            MenuAction::ConvertEncoding(enc) => {
                self.app.set_encoding(enc);
                Ok(())
            }
            MenuAction::OpenFontSettings => {
                self.settings.open = true;
                self.settings.scroll_y = 0.0;
                Ok(())
            }
            MenuAction::CloseTabIndex(idx) => self.prompt_close_tab(idx),
            MenuAction::CloseOtherTabs(keep) => {
                let keep_id = self.app.tabs.get(keep).map(|t| t.id);
                let mut i = 0;
                while i < self.app.tab_count() {
                    if Some(self.app.tabs[i].id) == keep_id {
                        i += 1;
                        continue;
                    }
                    if self.app.engine.metadata(self.app.tabs[i].id)?.is_dirty() {
                        i += 1;
                        continue;
                    }
                    self.app.activate(i);
                    self.app.close_tab(CloseChoice::Discard)?;
                }
                if let Some(id) = keep_id
                    && let Some(pos) = self.app.tabs.iter().position(|t| t.id == id)
                {
                    self.app.activate(pos);
                }
                Ok(())
            }
            MenuAction::CloseTabsToRight(from) => {
                let mut i = from + 1;
                while i < self.app.tab_count() {
                    if self.app.engine.metadata(self.app.tabs[i].id)?.is_dirty() {
                        i += 1;
                        continue;
                    }
                    self.app.activate(i);
                    self.app.close_tab(CloseChoice::Discard)?;
                }
                self.app.activate(from.min(self.app.tab_count() - 1));
                Ok(())
            }
            MenuAction::SetLanguage(lang) => {
                let show_ln =
                    lang.is_some() && self.app.settings.developer.show_line_numbers_in_code_mode;
                let t = self.app.tab_mut();
                t.language = lang;
                t.markdown = false;
                t.show_line_numbers = show_ln;
                Ok(())
            }
            MenuAction::TextBoxCut
            | MenuAction::TextBoxCopy
            | MenuAction::TextBoxPaste
            | MenuAction::TextBoxDelete
            | MenuAction::TextBoxSelectAll => {
                if let Some(target) = self.context_textbox {
                    let hwnd = self.hwnd;
                    if let Some(tb) = self.textbox_mut(target) {
                        match action {
                            MenuAction::TextBoxCut => {
                                let s = tb.selected_str().to_owned();
                                if !s.is_empty() {
                                    let _ = copy(hwnd, &s);
                                    tb.insert("");
                                }
                            }
                            MenuAction::TextBoxCopy => {
                                let s = tb.selected_str().to_owned();
                                if !s.is_empty() {
                                    let _ = copy(hwnd, &s);
                                }
                            }
                            MenuAction::TextBoxPaste => {
                                if let Ok(text) = paste(hwnd) {
                                    tb.insert(&text);
                                }
                            }
                            MenuAction::TextBoxDelete => tb.delete(false),
                            MenuAction::TextBoxSelectAll => tb.select_all(),
                            _ => {}
                        }
                    }
                    if target == TextBoxTarget::Find {
                        self.refresh_find_matches();
                    }
                }
                Ok(())
            }
        }
    }

    fn handle_settings_click(&mut self, hit: SettingsHit) {
        let ar = self.is_ar();
        match hit {
            SettingsHit::None | SettingsHit::ScrollThumb | SettingsHit::ScrollTrack => return,
            SettingsHit::Back => self.settings.open = false,
            SettingsHit::ThemeLight => {
                self.app.settings.appearance.theme = ThemeMode::Light;
                self.apply_theme();
            }
            SettingsHit::ThemeDark => {
                self.app.settings.appearance.theme = ThemeMode::Dark;
                self.apply_theme();
            }
            SettingsHit::ThemeSystem => {
                self.app.settings.appearance.theme = ThemeMode::System;
                self.apply_theme();
            }
            SettingsHit::LangSystem | SettingsHit::LangEnglish | SettingsHit::LangArabic => {
                let tag = match hit {
                    SettingsHit::LangEnglish => "en-US",
                    SettingsHit::LangArabic => "ar-SA",
                    _ => "System",
                };
                self.app.set_ui_language(tag);
                self.status_cache = None;
                self.view.invalidate_frame();
            }
            SettingsHit::FontPrev | SettingsHit::FontNext => {
                let a = &mut self.app.settings.appearance;
                let cur = FONT_FAMILIES
                    .iter()
                    .position(|f| f.eq_ignore_ascii_case(&a.font_family))
                    .unwrap_or(0);
                let next = if hit == SettingsHit::FontNext {
                    (cur + 1) % FONT_FAMILIES.len()
                } else {
                    (cur + FONT_FAMILIES.len() - 1) % FONT_FAMILIES.len()
                };
                a.font_family = FONT_FAMILIES[next].to_owned();
            }
            SettingsHit::FontDialog => {
                choose_font(self.hwnd, &mut self.app.settings.appearance, self.dpi);
            }
            SettingsHit::FontStyleRegular => {
                self.app.settings.appearance.font_style = FontStyle::Normal;
                self.app.settings.appearance.font_weight = 400;
            }
            SettingsHit::FontStyleItalic => {
                let a = &mut self.app.settings.appearance;
                a.font_style = if a.font_style == FontStyle::Italic {
                    FontStyle::Normal
                } else {
                    FontStyle::Italic
                };
            }
            SettingsHit::FontStyleBold => {
                let a = &mut self.app.settings.appearance;
                a.font_weight = if a.font_weight >= 600 { 400 } else { 700 };
            }
            SettingsHit::FontSizeMinus => {
                let a = &mut self.app.settings.appearance;
                a.font_size_pt = (a.font_size_pt - 1.0).clamp(8.0, 72.0);
            }
            SettingsHit::FontSizePlus => {
                let a = &mut self.app.settings.appearance;
                a.font_size_pt = (a.font_size_pt + 1.0).clamp(8.0, 72.0);
            }
            SettingsHit::ToggleWordWrap => self.app.settings.editor.word_wrap ^= true,
            SettingsHit::ToggleStatusBar => self.app.settings.appearance.show_status_bar ^= true,
            SettingsHit::StartupRestore => {
                self.app.settings.tabs_and_session.startup_behavior =
                    StartupBehavior::RestorePreviousSession;
            }
            SettingsHit::StartupNewWindow => {
                self.app.settings.tabs_and_session.startup_behavior = StartupBehavior::NewWindow;
            }
            SettingsHit::ClearSession => {
                let _ = self.app.clear_session();
                self.settings.update_status = Some(
                    if ar {
                        "تم مسح نسخ الاستعادة المحلية."
                    } else {
                        "Local session recovery copies cleared."
                    }
                    .to_owned(),
                );
            }
            SettingsHit::OpenNewTab => {
                self.app.settings.tabs_and_session.open_files_in = OpenFileBehavior::NewTab;
            }
            SettingsHit::OpenNewWindow => {
                self.app.settings.tabs_and_session.open_files_in = OpenFileBehavior::NewWindow;
            }
            SettingsHit::ToggleSpellCheck => {
                self.app.settings.proofing.spell_check_enabled ^= true;
            }
            SettingsHit::ToggleLineNumbers => {
                self.app.settings.developer.show_line_numbers_in_code_mode ^= true;
                let en = self.app.settings.developer.show_line_numbers_in_code_mode;
                if self.app.tab().language.is_some() {
                    self.app.tab_mut().show_line_numbers = en;
                }
            }
            SettingsHit::ToggleSyntax => {
                self.app.settings.developer.code_mode_default =
                    if self.app.settings.developer.code_mode_default == CodeModeDefault::Off {
                        CodeModeDefault::AutoByExtension
                    } else {
                        CodeModeDefault::Off
                    };
            }
            SettingsHit::ToggleMarkdown => {
                self.app.settings.formatting.markdown_formatting_enabled ^= true;
            }
            SettingsHit::CheckUpdates => {
                self.settings.update_status = Some(
                    if ar {
                        "جارٍ التحقق من GitHub…"
                    } else {
                        "Checking GitHub for updates…"
                    }
                    .to_owned(),
                );
                self.manual_update_rx = Some(updates::check_once_async());
            }
            SettingsHit::ResetDefaults => {
                self.app.settings = AppSettings::default();
                self.app.set_ui_language("System");
                self.settings.update_status = None;
                self.status_cache = None;
                self.apply_theme();
            }
        }
        self.app.settings.sanitize();
        self.refresh();
    }

    fn command(&mut self, cmd: CommandId) -> EditorResult<()> {
        self.popup.close();
        if self.settings.open && cmd != ViewOpenSettings {
            self.settings.open = false;
            if cmd == SearchCloseBar {
                return Ok(());
            }
        }
        if self.md_blocks.is_some() {
            self.hide_preview();
            if matches!(
                cmd,
                SearchCloseBar | MarkdownSetViewMode(MarkdownViewMode::Preview)
            ) {
                return Ok(());
            }
        }
        if self.preview.is_some() && !matches!(cmd, FilePrint | FilePrintPreview) {
            self.hide_preview();
            if cmd == SearchCloseBar {
                return Ok(());
            }
        }

        match cmd {
            FileNewTab => {
                self.app.new_tab();
                self.find_focused = false;
            }
            FileNewWindow => self.app.launch_window(None)?,
            FileOpen => {
                for p in pick(self.hwnd, false) {
                    if self.app.settings.tabs_and_session.open_files_in
                        == OpenFileBehavior::NewWindow
                    {
                        self.app.launch_window(Some(&p))?;
                    } else {
                        self.app.open(&p)?;
                    }
                }
            }
            FileSave | FileSaveAs => {
                self.save(cmd == FileSaveAs)?;
            }
            FileSaveAll => {
                let current = self.app.active;
                for i in 0..self.app.tab_count() {
                    self.app.active = i;
                    if self.app.metadata()?.is_dirty() && !self.save(false)? {
                        break;
                    }
                }
                self.app.active = current;
            }
            WindowClose | AppExit => self.request_window_close()?,
            FormatTogglePlainTextMode => {
                let t = self.app.tab_mut();
                t.markdown = false;
                t.language = None;
                t.spell = false;
                t.show_line_numbers = false;
            }
            DevToggleCodeMode => {
                let name = self.app.metadata()?.display_name;
                let lang = if self.app.tab().language.is_some() {
                    None
                } else {
                    Some(
                        self.app
                            .detected(&name)
                            .unwrap_or_else(|| "json".to_owned()),
                    )
                };
                let show_ln =
                    lang.is_some() && self.app.settings.developer.show_line_numbers_in_code_mode;
                let t = self.app.tab_mut();
                t.language = lang;
                t.markdown = false;
                t.show_line_numbers = show_ln;
            }
            DevToggleLineNumbers => {
                self.app.tab_mut().show_line_numbers ^= true;
            }
            ProofingToggleSpellCheckDoc => self.app.tab_mut().spell ^= true,
            MarkdownSetViewMode(MarkdownViewMode::Source) => {
                self.app.tab_mut().markdown = true;
                self.app.tab_mut().language = None;
            }
            MarkdownSetViewMode(MarkdownViewMode::Preview) => {
                let blocks = self.app.markdown_preview(&CancellationToken::none())?;
                self.view.invalidate_frame();
                self.md_blocks = Some(blocks);
                self.md_scroll = 0.0;
            }
            MarkdownToggleBold | MarkdownToggleItalic | MarkdownToggleStrikethrough => {
                self.app.format_markdown(cmd)?;
            }
            FilePageSetup => self
                .printer
                .setup(self.hwnd, &mut self.app.settings.page_setup)?,
            FilePrintPreview | FilePrint => {
                if cmd == FilePrintPreview && self.preview.is_some() {
                    self.hide_preview();
                    return Ok(());
                }
                let book = printing::Book::new(
                    &self.app.snapshot()?,
                    &self.app.settings,
                    self.app.metadata()?.display_name,
                    self.app.tab().direction,
                )?;
                if cmd == FilePrint {
                    self.printer.print(self.hwnd, &book)?;
                } else {
                    self.view.invalidate_frame();
                    self.preview = Some(book);
                    self.find.open = false;
                    self.find_focused = false;
                }
            }
            FileClearRecent => self.app.recent.clear(),
            TabReopenClosed => {
                if let Some(p) = self.app.closed.last().cloned() {
                    self.app.open(&p)?;
                    self.app.closed.pop();
                }
            }
            TabNext => self.app.active = (self.app.active + 1) % self.app.tab_count(),
            TabPrev => {
                self.app.active =
                    (self.app.active + self.app.tab_count() - 1) % self.app.tab_count()
            }
            TabSelectIndex(i) => {
                self.app.activate(i as usize);
                self.find_focused = false;
            }
            TabClose => {
                self.prompt_close_tab(self.app.active)?;
            }
            EditUndo => {
                self.app.undo()?;
            }
            EditRedo => {
                self.app.redo()?;
            }
            EditCut | EditCopy => {
                if !self.app.selection().is_empty() {
                    copy(self.hwnd, &self.app.selected_text()?).map_err(os)?;
                    if cmd == EditCut {
                        self.app.insert_text("")?;
                    }
                }
            }
            EditPaste | EditPastePlain => {
                let text = paste(self.hwnd).map_err(os)?;
                self.paste_text(&text)?;
            }
            EditSelectAll => {
                let end = self.app.snapshot()?.byte_len();
                self.app.tab_mut().sel = Selection {
                    anchor: ByteOffset(0),
                    active: ByteOffset(end),
                };
                self.preferred_x = None;
                // Do not jump the viewport to the bottom on Ctrl+A or Edit -> Select all
                self.skip_reveal = true;
                self.view.reveal = false;
            }
            EditDelete => self.delete(false, false)?,
            EditInsertDateTime => self.app.insert_text(&timestamp())?,
            EditToggleParagraphDirection(d) => self.app.tab_mut().direction = d,
            EditInsertUnicodeControlChar(c) => {
                let mut buf = [0u8; 4];
                self.app.insert_text(c.as_char().encode_utf8(&mut buf))?;
            }
            EditGotoLine => {
                let snap = self.app.snapshot()?;
                let cur = snap
                    .byte_to_line_utf16(self.app.selection().active)
                    .map_or(1, |p| p.line.0 + 1);
                let mut tb = TextBox::default();
                tb.set(&cur.to_string());
                tb.select_all();
                self.modal = Some(ModalDialog::GotoLine {
                    input: tb,
                    max_line: snap.line_count().max(1),
                    error: None,
                });
            }
            SearchOpenFind | SearchOpenReplace => {
                self.find.open = true;
                self.find.show_replace = cmd == SearchOpenReplace;
                self.find.focus = FindFocus::FindInput;
                self.find_focused = true;
                if let Ok(sel) = self.app.selected_text()
                    && !sel.is_empty()
                    && !sel.contains(['\r', '\n'])
                    && sel.len() <= 256
                {
                    self.find.find_box.set(&sel);
                }
                self.find.find_box.select_all();
            }
            SearchReplaceAll | SearchReplaceCurrent => {
                let query = self.find.find_box.text.clone();
                if !query.is_empty() {
                    let replace = self.find.replace_box.text.clone();
                    let q = self.find.build_query(false);
                    if cmd == SearchReplaceAll {
                        let count =
                            self.app
                                .replace_all(&q, &replace, &CancellationToken::none())?;
                        self.find.not_found = count == 0;
                    } else {
                        let selected = self.app.selection().ordered_range();
                        let found = self.app.search.find_next(
                            &self.app.snapshot()?,
                            &q,
                            selected.start,
                            &CancellationToken::none(),
                        )?;
                        if found.is_some_and(|x| x.byte_range == selected) {
                            self.app.insert_text(&replace)?;
                        }
                        let next = self.app.find_query(&q, &CancellationToken::none())?;
                        self.find.not_found = next.is_none();
                    }
                    self.find_cache_key = None;
                }
            }
            SearchCloseBar => {
                self.modal = None;
                self.find.open = false;
                self.find_focused = false;
                self.find_matches.clear();
                self.find_all_ranges.clear();
                self.find_cache_key = None;
            }
            SearchFindNext | SearchFindPrev => {
                if self.find.find_box.text.is_empty() {
                    self.find.open = true;
                    self.find.focus = FindFocus::FindInput;
                    self.find_focused = true;
                } else {
                    let q = self.find.build_query(cmd == SearchFindPrev);
                    match self.app.find_query(&q, &CancellationToken::none()) {
                        Ok(res) => {
                            self.find.regex_error = false;
                            self.find.not_found = res.is_none();
                        }
                        Err(e) if e.kind == ErrorKind::RegexSyntaxError => {
                            self.find.regex_error = true;
                            self.find.not_found = false;
                        }
                        Err(e) => return Err(e),
                    }
                }
            }
            ViewOpenSettings => {
                self.settings.open ^= true;
                self.settings.scroll_y = 0.0;
                self.find_focused = false;
            }
            HelpOpenAbout => {
                self.modal = Some(ModalDialog::About {
                    version: concat!("v", env!("CARGO_PKG_VERSION")).to_owned(),
                });
            }
            ViewToggleWordWrap => self.app.settings.editor.word_wrap ^= true,
            ViewToggleStatusBar => self.app.settings.appearance.show_status_bar ^= true,
            ViewToggleFocusMode => self.app.settings.appearance.focus_mode ^= true,
            ViewZoomIn | ViewZoomOut | ViewZoomReset => {
                let z = &mut self.app.settings.appearance.zoom_percent;
                *z = match cmd {
                    ViewZoomIn => (*z + 10).min(500),
                    ViewZoomOut => z.saturating_sub(10).max(10),
                    _ => 100,
                };
            }
            _ => return Err(error(ErrorKind::UnsupportedFeature)),
        }
        Ok(())
    }

    fn delete(&mut self, back: bool, ctrl: bool) -> EditorResult<()> {
        let sel = self.app.selection();
        let mut r = sel.ordered_range();
        if sel.is_empty() {
            let s = self.app.snapshot()?;
            if ctrl {
                let p = s.byte_to_line_utf16(sel.active).ok_or_else(invalid)?;
                if let Some(wb) = word_boundary(&s, p, back) {
                    if back {
                        r.start = wb;
                    } else {
                        r.end = wb;
                    }
                } else if back {
                    r.start = s.clamp_to_valid_caret(
                        ByteOffset(r.start.0.saturating_sub(1)),
                        MoveBias::Backward,
                    );
                } else {
                    r.end = s.clamp_to_valid_caret(
                        ByteOffset((r.end.0 + 1).min(s.byte_len())),
                        MoveBias::Forward,
                    );
                }
            } else if back {
                r.start = s.clamp_to_valid_caret(
                    ByteOffset(r.start.0.saturating_sub(1)),
                    MoveBias::Backward,
                );
            } else {
                r.end = s.clamp_to_valid_caret(
                    ByteOffset((r.end.0 + 1).min(s.byte_len())),
                    MoveBias::Forward,
                );
            }
        }
        self.app.replace(r, "", UndoGroupingPolicy::NewGroup)
    }

    fn navigate(&mut self, key: VIRTUAL_KEY, shift: bool, ctrl: bool) -> EditorResult<()> {
        let s = self.app.snapshot()?;
        let sel = self.app.selection();
        let mut p = s.byte_to_line_utf16(sel.active).ok_or_else(invalid)?;
        let range = s.line_byte_range(p.line).ok_or_else(invalid)?;
        let is_vertical = matches!(key, VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT);
        if is_vertical {
            if self.preferred_x.is_none() {
                self.preferred_x = self.view.pos_content_x(&s, p);
            }
        } else {
            self.preferred_x = None;
        }
        let pref_x = self.preferred_x;
        let visual = if !ctrl && (sel.is_empty() || shift) {
            match key {
                VK_NEXT | VK_PRIOR
                    if self.app.settings.editor.word_wrap && self.view.byte_scroll.is_some() =>
                {
                    let step = self.view.page_rows as i32 * if key == VK_NEXT { 1 } else { -1 };
                    self.view
                        .step_rows(&s, p.line.0, p.col.0, step)
                        .and_then(|(line, col)| {
                            s.line_utf16_to_byte(LineUtf16Pos {
                                line: LineIndex(line),
                                col: LineUtf16Col(col),
                            })
                        })
                }
                VK_UP => self.view.adjacent(&s, p, 0, -1, pref_x),
                VK_DOWN => self.view.adjacent(&s, p, 0, 1, pref_x),
                VK_LEFT => self.view.adjacent(&s, p, -1, 0, None),
                VK_RIGHT => self.view.adjacent(&s, p, 1, 0, None),
                _ => None,
            }
        } else {
            None
        };
        let to = if let Some(next) = visual {
            next
        } else {
            match key {
                VK_HOME if ctrl => ByteOffset(0),
                VK_END if ctrl => ByteOffset(s.byte_len()),
                VK_HOME => range.start,
                VK_END => range.end,
                VK_LEFT | VK_RIGHT => {
                    let back = (key == VK_LEFT) ^ self.view.is_rtl(p.line.0);
                    if ctrl && let Some(word) = word_boundary(&s, p, back) {
                        word
                    } else if !shift && !sel.is_empty() {
                        if back {
                            sel.ordered_range().start
                        } else {
                            sel.ordered_range().end
                        }
                    } else if back {
                        s.clamp_to_valid_caret(
                            ByteOffset(sel.active.0.saturating_sub(1)),
                            MoveBias::Backward,
                        )
                    } else {
                        s.clamp_to_valid_caret(
                            ByteOffset((sel.active.0 + 1).min(s.byte_len())),
                            MoveBias::Forward,
                        )
                    }
                }
                _ => {
                    let step = if matches!(key, VK_PRIOR | VK_NEXT) {
                        self.view.visible.max(1)
                    } else {
                        1
                    };
                    let moving_up = matches!(key, VK_UP | VK_PRIOR);
                    p.line.0 = if moving_up {
                        p.line.0.saturating_sub(step)
                    } else {
                        (p.line.0 + step).min(s.line_count() - 1)
                    };
                    if let Some(tx) = pref_x
                        && let Some(hit) = self.view.hit_line_at_x(&s, p.line.0, tx, moving_up)
                    {
                        hit
                    } else {
                        let offset = s
                            .line_utf16_to_byte(p)
                            .or_else(|| s.line_byte_range(p.line).map(|r| r.end))
                            .ok_or_else(invalid)?;
                        s.clamp_to_valid_caret(offset, MoveBias::Backward)
                    }
                }
            }
        };
        self.app.tab_mut().sel = Selection {
            anchor: if shift { sel.anchor } else { to },
            active: to,
        };
        Ok(())
    }

    fn scroll(&mut self, delta: i32) {
        if let Ok(s) = self.app.snapshot() {
            let wrap = self.app.settings.editor.word_wrap;
            let tab = self.app.tab_mut();
            if wrap {
                if delta > 0 && s.line_count() > 1 && self.view.byte_scroll.is_none() {
                    let max_top = s.line_count().saturating_sub(self.view.visible.max(1));
                    if tab.top >= max_top && !self.view.content_overflows_v {
                        return;
                    }
                }
                if let Some((line, col)) = self.view.step_rows(&s, tab.top, tab.offset, delta) {
                    if delta > 0 && s.line_count() > 1 && self.view.byte_scroll.is_none() {
                        let max_top = s.line_count().saturating_sub(1);
                        tab.top = line.min(max_top);
                        tab.offset = col;
                    } else {
                        tab.top = line;
                        tab.offset = col;
                    }
                }
            } else {
                tab.top = tab
                    .top
                    .saturating_add_signed(delta)
                    .min(s.line_count().saturating_sub(self.view.visible.max(1)));
            }
            self.view.scroll_y = 0.;
            self.view.reveal = false;
            self.redraw();
        }
    }

    fn drag_vertical(&mut self, frac: f32) {
        if let Ok(s) = self.app.snapshot() {
            let wrap = self.app.settings.editor.word_wrap;
            let tab = self.app.tab_mut();
            if self.view.byte_scroll.is_some() && wrap {
                let byte = ByteOffset((frac as f64 * s.byte_len() as f64) as u64);
                if let Some(pos) =
                    s.byte_to_line_utf16(s.clamp_to_valid_caret(byte, MoveBias::Backward))
                {
                    tab.top = pos.line.0;
                    tab.offset = pos.col.0;
                    if frac >= 1.
                        && let Some((line, col)) = self.view.step_rows(
                            &s,
                            tab.top,
                            tab.offset,
                            -(self.view.page_rows as i32),
                        )
                    {
                        tab.top = line;
                        tab.offset = col;
                    }
                }
            } else {
                let max_top = s.line_count().saturating_sub(self.view.visible.max(1));
                tab.top = (frac * max_top as f32).round() as u32;
                if wrap {
                    tab.offset = 0;
                }
            }
            self.view.scroll_y = 0.;
            self.view.reveal = false;
            self.redraw();
        }
    }

    fn scroll_h(&mut self, x: f32) {
        let max_x = (self.view.max_row_width - self.layout.editor_rect.w).max(0.0);
        let x = x.clamp(0.0, max_x);
        let col = (x / self.view.advance) as u32;
        let base = col.saturating_sub(128);
        self.app.tab_mut().offset = base;
        self.view.horizontal_base = base as f32 * self.view.advance;
        self.view.scroll_x = x - self.view.horizontal_base;
        self.view.reveal = false;
        self.redraw();
    }

    fn ime_result(&self) -> Option<String> {
        unsafe {
            let ctx = ImmGetContext(self.hwnd);
            if ctx.is_invalid() {
                return None;
            }
            let size = ImmGetCompositionStringW(ctx, GCS_RESULTSTR, None, 0);
            let result = if size > 0 && size % 2 == 0 {
                let mut buf = vec![0u16; size as usize / 2];
                let copied = ImmGetCompositionStringW(
                    ctx,
                    GCS_RESULTSTR,
                    Some(buf.as_mut_ptr().cast()),
                    size as u32,
                );
                if copied == size {
                    String::from_utf16(&buf).ok()
                } else {
                    None
                }
            } else {
                None
            };
            let _ = ImmReleaseContext(self.hwnd, ctx);
            result
        }
    }

    fn click_editor(&mut self, x: i32, y: i32, extend: bool) -> EditorResult<()> {
        let s = self.app.snapshot()?;
        if let Some(p) = self.view.hit(&s, x, y) {
            let sel = &mut self.app.tab_mut().sel;
            sel.active = p;
            if !extend {
                sel.anchor = p;
            }
        }
        Ok(())
    }

    fn select_word_at(&mut self, x: i32, y: i32) -> EditorResult<()> {
        let s = self.app.snapshot()?;
        let Some(pos) = self.view.hit(&s, x, y) else {
            return Ok(());
        };
        let Some(lp) = s.byte_to_line_utf16(pos) else {
            return Ok(());
        };
        if let Some((start, end)) = word_range_at(&s, lp) {
            self.app.tab_mut().sel = Selection {
                anchor: start,
                active: end,
            };
        }
        self.preferred_x = None;
        Ok(())
    }

    fn select_line_at(&mut self, x: i32, y: i32) -> EditorResult<()> {
        let s = self.app.snapshot()?;
        let Some(pos) = self.view.hit(&s, x, y) else {
            return Ok(());
        };
        let Some(lp) = s.byte_to_line_utf16(pos) else {
            return Ok(());
        };
        let Some(lr) = s.line_byte_range(lp.line) else {
            return Ok(());
        };
        self.app.tab_mut().sel = Selection {
            anchor: lr.start,
            active: lr.end,
        };
        Ok(())
    }

    fn handle_textbox_key(&mut self, tb: &mut TextBox, key: VIRTUAL_KEY) -> bool {
        let (ctrl, shift) = (down(VK_CONTROL), down(VK_SHIFT));
        match key {
            VK_LEFT => tb.move_left(shift, ctrl),
            VK_RIGHT => tb.move_right(shift, ctrl),
            VK_HOME => tb.move_home(shift),
            VK_END => tb.move_end(shift),
            VK_BACK => tb.backspace(ctrl),
            VK_DELETE => tb.delete(ctrl),
            VK_Z if ctrl && shift => {
                tb.redo();
            }
            VK_Y if ctrl => {
                tb.redo();
            }
            VK_Z if ctrl => {
                tb.undo();
            }
            VK_A if ctrl => tb.select_all(),
            VK_C if ctrl => {
                let s = tb.selected_str().to_owned();
                if !s.is_empty() {
                    let _ = copy(self.hwnd, &s);
                }
            }
            VK_X if ctrl => {
                let s = tb.selected_str().to_owned();
                if !s.is_empty() {
                    let _ = copy(self.hwnd, &s);
                    tb.insert("");
                }
            }
            VK_V if ctrl => {
                if let Ok(text) = paste(self.hwnd) {
                    tb.insert(&text);
                }
            }
            _ => return false,
        }
        true
    }

    fn click_textbox(&mut self, target: TextBoxTarget, px: f32, extend: bool, dbl: bool) {
        let s = self.layout.scale;
        let rtl = self.layout.rtl;
        let (rect, lpad, rpad, rtl_ui) = match target {
            TextBoxTarget::Find => {
                let fl = self.find.layout(self.layout.editor_rect, s, rtl);
                let (lp, rp) = self.find.find_box_pads(&fl, s, rtl);
                (fl.find_input, lp, rp, rtl)
            }
            TextBoxTarget::Replace => {
                let fl = self.find.layout(self.layout.editor_rect, s, rtl);
                (fl.replace_input, 0.0, 0.0, rtl)
            }
            TextBoxTarget::GotoLine => {
                let Some(modal) = &self.modal else {
                    return;
                };
                let (_, input_rect, _) = modal.layout(self.layout.w, self.layout.h, s, rtl);
                (input_rect, 0.0, 0.0, false)
            }
        };
        let dw = self.view.dw.clone();
        let idx = match target {
            TextBoxTarget::Find => {
                self.find
                    .find_box
                    .hit_test_x(&dw, rect, &self.fonts, s, lpad, rpad, rtl_ui, px)
            }
            TextBoxTarget::Replace => {
                self.find
                    .replace_box
                    .hit_test_x(&dw, rect, &self.fonts, s, lpad, rpad, rtl_ui, px)
            }
            TextBoxTarget::GotoLine => {
                if let Some(ModalDialog::GotoLine { input, .. }) = &self.modal {
                    input.hit_test_x(&dw, rect, &self.fonts, s, lpad, rpad, rtl_ui, px)
                } else {
                    return;
                }
            }
        };
        if let Some(tb) = self.textbox_mut(target) {
            if dbl {
                tb.select_word_at(idx);
            } else {
                tb.caret = idx;
                if !extend {
                    tb.anchor = idx;
                }
            }
        }
        self.view.blink = true;
        self.redraw();
    }

    fn confirm_modal_action(&mut self, hit: ModalHit) -> EditorResult<()> {
        let Some(modal) = self.modal.take() else {
            return Ok(());
        };
        let ar = self.is_ar();
        match modal {
            ModalDialog::GotoLine {
                mut input,
                max_line,
                ..
            } => match hit {
                ModalHit::Primary => match input.text.trim().parse::<u32>() {
                    Ok(line) if line >= 1 && line <= max_line => {
                        self.app.goto_line(line)?;
                    }
                    _ => {
                        input.select_all();
                        let msg = if ar {
                            format!("أدخل رقمًا بين 1 و {max_line}")
                        } else {
                            format!("Enter a number between 1 and {max_line}")
                        };
                        self.modal = Some(ModalDialog::GotoLine {
                            input,
                            max_line,
                            error: Some(msg),
                        });
                    }
                },
                ModalHit::Cancel | ModalHit::Backdrop => {}
                _ => {
                    self.modal = Some(ModalDialog::GotoLine {
                        input,
                        max_line,
                        error: None,
                    });
                }
            },
            ModalDialog::ConfirmSave { purpose, .. } => match hit {
                ModalHit::Primary => {
                    if self.save(false)? {
                        match purpose {
                            ConfirmPurpose::CloseTab => {
                                self.app.close_tab(CloseChoice::Discard)?;
                            }
                            ConfirmPurpose::CloseWindow => {
                                self.request_window_close()?;
                            }
                        }
                    }
                }
                ModalHit::Secondary => match purpose {
                    ConfirmPurpose::CloseTab => {
                        self.app.close_tab(CloseChoice::Discard)?;
                    }
                    ConfirmPurpose::CloseWindow => {
                        if self.app.tab_count() == 1 {
                            unsafe { PostQuitMessage(0) };
                        } else {
                            self.app.close_tab(CloseChoice::Discard)?;
                            self.request_window_close()?;
                        }
                    }
                },
                ModalHit::Cancel | ModalHit::Backdrop => {}
                _ => {}
            },
            ModalDialog::UpdateAvailable { .. } => {
                if hit == ModalHit::Primary {
                    updates::open_release_page(self.hwnd);
                }
            }
            ModalDialog::Alert { .. } | ModalDialog::About { .. } => {}
        }
        Ok(())
    }

    fn handle_find_click(&mut self, hit: FindHit) -> EditorResult<()> {
        match hit {
            FindHit::ToggleReplace => {
                self.find.show_replace ^= true;
                self.find_focused = true;
            }
            FindHit::ClearFind => {
                self.find.find_box.clear();
                self.find.focus = FindFocus::FindInput;
                self.find_focused = true;
                self.find_cache_key = None;
            }
            FindHit::FindInput => {
                self.find.focus = FindFocus::FindInput;
                self.find_focused = true;
            }
            FindHit::ReplaceInput => {
                self.find.focus = FindFocus::ReplaceInput;
                self.find_focused = true;
            }
            FindHit::FindNext => self.command(SearchFindNext)?,
            FindHit::FindPrev => self.command(SearchFindPrev)?,
            FindHit::ReplaceOne => self.command(SearchReplaceCurrent)?,
            FindHit::ReplaceAll => self.command(SearchReplaceAll)?,
            FindHit::ToggleCase => {
                self.find.case_sensitive ^= true;
                self.find_cache_key = None;
            }
            FindHit::ToggleWholeWord => {
                self.find.whole_word ^= true;
                self.find_cache_key = None;
            }
            FindHit::ToggleRegex => {
                self.find.regex ^= true;
                self.find_cache_key = None;
            }
            FindHit::ToggleWrap => self.find.wrap_around ^= true,
            FindHit::Close => self.command(SearchCloseBar)?,
            FindHit::Card | FindHit::None => {}
        }
        Ok(())
    }

    fn stop_autoscroll(&mut self) {
        if self.autoscroll_active {
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_AUTOSCROLL);
            }
            self.autoscroll_active = false;
        }
    }

    fn start_autoscroll(&mut self) {
        if !self.autoscroll_active {
            unsafe {
                SetTimer(Some(self.hwnd), TIMER_AUTOSCROLL, 40, None);
            }
            self.autoscroll_active = true;
        }
    }

    fn scroll_settings_by(&mut self, delta_px: f32) {
        let area = Rect::new(
            0.0,
            self.layout.title_h,
            self.layout.w,
            (self.layout.h - self.layout.title_h).max(1.0),
        );
        let geom = self
            .settings
            .build_geometry(area, self.layout.scale, self.layout.rtl);
        self.settings.scroll_y = (self.settings.scroll_y + delta_px).clamp(0.0, geom.max_scroll);
        self.redraw();
    }

    fn scroll_markdown_by(&mut self, delta_px: f32) {
        let view_h = (self.layout.editor_bottom - self.layout.editor_top).max(1.0);
        let max_scroll = (self.view.md_content_height - view_h).max(0.0);
        self.md_scroll = (self.md_scroll + delta_px).clamp(0.0, max_scroll);
        self.redraw();
    }

    fn handle_left_button_down(&mut self, px: f32, py: f32) -> Option<EditorResult<()>> {
        let h = self.hwnd;
        unsafe {
            let _ = SetFocus(Some(h));
        }

        // 1. Modal captures click first
        if let Some(modal) = &self.modal {
            let mh = modal.hit_test(
                self.layout.w,
                self.layout.h,
                self.layout.scale,
                self.layout.rtl,
                px,
                py,
            );
            match mh {
                ModalHit::Primary | ModalHit::Secondary | ModalHit::Cancel => {
                    self.modal_pressed = mh;
                    self.drag = DragMode::PressModal(mh);
                    unsafe {
                        SetCapture(h);
                    }
                    self.redraw();
                }
                ModalHit::Backdrop => {
                    let res = self.confirm_modal_action(ModalHit::Backdrop);
                    if let Err(e) = res {
                        self.alert(e);
                    }
                    self.refresh();
                }
                ModalHit::Input => {
                    self.click_textbox(TextBoxTarget::GotoLine, px, down(VK_SHIFT), false);
                    self.drag = DragMode::SelectTextBox {
                        target: TextBoxTarget::GotoLine,
                    };
                    unsafe {
                        SetCapture(h);
                    }
                }
                ModalHit::Card | ModalHit::None => {}
            }
            return None;
        }

        // 2. Dismiss popup unless clicking the menu bar item that toggles it
        let hit = self.layout.hit_test(px, py);
        if self.popup.is_open() {
            if let HitTarget::Menu(i) = hit {
                self.open_menu_bar(i);
                return None;
            }
            self.popup.close();
            self.redraw();
            return None;
        }

        // 3. Top chrome & status bar buttons
        match hit {
            HitTarget::CaptionMin
            | HitTarget::CaptionMax
            | HitTarget::CaptionClose
            | HitTarget::NewTab
            | HitTarget::TabClose(_)
            | HitTarget::TabScrollLeft
            | HitTarget::TabScrollRight
            | HitTarget::SettingsButton
            | HitTarget::StatusLnCol => {
                self.pressed = hit;
                self.drag = DragMode::PressChrome(hit);
                unsafe {
                    SetCapture(h);
                }
                self.redraw();
                return None;
            }
            HitTarget::Tab(idx) => {
                self.settings.open = false;
                self.hide_preview();
                self.app.activate(idx);
                self.find_focused = false;
                self.preferred_x = None;
                self.drag = DragMode::ReorderTab {
                    index: idx,
                    start_x: px as i32,
                };
                unsafe {
                    SetCapture(h);
                }
                return Some(Ok(()));
            }
            HitTarget::Menu(i) => {
                self.open_menu_bar(i);
                return None;
            }
            HitTarget::StatusZoom => {
                self.open_context_menu(
                    PopupOrigin::StatusZoom,
                    self.layout.status_zoom.x as i32,
                    self.layout.editor_bottom as i32 - 2,
                    true,
                );
                return None;
            }
            HitTarget::StatusLineEnding => {
                self.open_context_menu(
                    PopupOrigin::StatusEol,
                    self.layout.status_eol.x as i32,
                    self.layout.editor_bottom as i32 - 2,
                    true,
                );
                return None;
            }
            HitTarget::StatusEncoding => {
                self.open_context_menu(
                    PopupOrigin::StatusEncoding,
                    self.layout.status_enc.x as i32,
                    self.layout.editor_bottom as i32 - 2,
                    true,
                );
                return None;
            }
            HitTarget::StatusMode => {
                self.open_context_menu(
                    PopupOrigin::StatusMode,
                    self.layout.status_mode.x as i32,
                    self.layout.editor_bottom as i32 - 2,
                    true,
                );
                return None;
            }
            _ => {}
        }

        // 4. Settings view click & drag scrollbar
        if self.settings.open {
            let area = Rect::new(
                0.0,
                self.layout.title_h,
                self.layout.w,
                (self.layout.h - self.layout.title_h).max(0.0),
            );
            let geom = self
                .settings
                .build_geometry(area, self.layout.scale, self.layout.rtl);
            let sh = self
                .settings
                .hit_test(area, self.layout.scale, self.layout.rtl, px, py);
            match sh {
                SettingsHit::ScrollThumb => {
                    self.drag = DragMode::SettingsScroll {
                        grab_offset: (py - geom.vscroll_thumb.y) as i32,
                    };
                    unsafe {
                        SetCapture(h);
                    }
                    self.redraw();
                }
                SettingsHit::ScrollTrack => {
                    let page = (area.h - 56.0 * self.layout.scale).max(80.0) * 0.85;
                    let dir = if py < geom.vscroll_thumb.y {
                        -page
                    } else {
                        page
                    };
                    self.scroll_settings_by(dir);
                }
                SettingsHit::None => {}
                other => {
                    self.settings.pressed = other;
                    self.drag = DragMode::PressSettings(other);
                    unsafe {
                        SetCapture(h);
                    }
                    self.redraw();
                }
            }
            return None;
        }

        // 5. Floating Find/Replace bar click & TextBox selection
        if self.find.open {
            let fh = self.find.hit_test(
                self.layout.editor_rect,
                self.layout.scale,
                self.layout.rtl,
                px,
                py,
            );
            if fh != FindHit::None {
                match fh {
                    FindHit::FindInput => {
                        self.find.focus = FindFocus::FindInput;
                        self.find_focused = true;
                        self.click_textbox(TextBoxTarget::Find, px, down(VK_SHIFT), false);
                        self.drag = DragMode::SelectTextBox {
                            target: TextBoxTarget::Find,
                        };
                        unsafe {
                            SetCapture(h);
                        }
                    }
                    FindHit::ReplaceInput => {
                        self.find.focus = FindFocus::ReplaceInput;
                        self.find_focused = true;
                        self.click_textbox(TextBoxTarget::Replace, px, down(VK_SHIFT), false);
                        self.drag = DragMode::SelectTextBox {
                            target: TextBoxTarget::Replace,
                        };
                        unsafe {
                            SetCapture(h);
                        }
                    }
                    FindHit::Card => {}
                    btn => {
                        self.find.pressed = btn;
                        self.drag = DragMode::PressFind(btn);
                        unsafe {
                            SetCapture(h);
                        }
                        self.redraw();
                    }
                }
                return None;
            }
        }

        // 6. Scrollbars & Editor canvas
        match hit {
            HitTarget::VScrollThumb => {
                self.drag = DragMode::VScroll {
                    grab_offset: (py - self.layout.vscroll_thumb.y) as i32,
                };
                unsafe {
                    SetCapture(h);
                }
                None
            }
            HitTarget::VScrollTrack => {
                let page = self.view.page_rows as i32;
                let dir = if py < self.layout.vscroll_thumb.y {
                    -page
                } else {
                    page
                };
                self.scroll(dir);
                None
            }
            HitTarget::HScrollThumb => {
                self.drag = DragMode::HScroll {
                    grab_offset: (px - self.layout.hscroll_thumb.x) as i32,
                };
                unsafe {
                    SetCapture(h);
                }
                None
            }
            HitTarget::HScrollTrack => {
                let page = (self.layout.editor_rect.w * 0.8).max(40.0);
                let dir = if px < self.layout.hscroll_thumb.x {
                    -page
                } else {
                    page
                };
                self.scroll_h(self.view.horizontal_base + self.view.scroll_x + dir);
                None
            }
            HitTarget::Editor if self.preview.is_none() && self.md_blocks.is_none() => {
                self.find_focused = false;
                self.preferred_x = None;
                let is_triple = self.click_streak == 2
                    && self
                        .last_click_time
                        .is_some_and(|t| t.elapsed().as_millis() <= 500)
                    && (px as i32 - self.last_click_pos.0).abs() <= 6
                    && (py as i32 - self.last_click_pos.1).abs() <= 6;
                if is_triple {
                    self.click_streak = 0;
                    Some(self.select_line_at(px as i32, py as i32))
                } else {
                    self.click_streak = 1;
                    self.last_click_time = Some(Instant::now());
                    self.last_click_pos = (px as i32, py as i32);
                    self.drag = DragMode::SelectText;
                    self.drag_mouse_pos = (px as i32, py as i32);
                    unsafe {
                        SetCapture(h);
                    }
                    Some(self.click_editor(px as i32, py as i32, down(VK_SHIFT)))
                }
            }
            _ => None,
        }
    }
}

impl<E: DocumentEngine, L: LocalizationService, S: SearchService> Events for Shell<'_, E, L, S> {
    fn message(&mut self, m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        let h = self.hwnd;
        let handled = Some(LRESULT(0));

        if m == WM_CHAR
            || m == WM_KILLFOCUS
            || m == WM_SYSKEYDOWN
            || (m == WM_KEYDOWN && w.0 != VK_SHIFT.0 as usize)
        {
            self.pending = None;
        }

        // Custom frameless Windows 11 titlebar geometry & popup dismissal
        match m {
            WM_GETMINMAXINFO => {
                unsafe {
                    let info = &mut *(l.0 as *mut MINMAXINFO);
                    let dpi = GetDpiForWindow(h).max(96) as i32;
                    info.ptMinTrackSize.x = (440 * dpi) / 96;
                    info.ptMinTrackSize.y = (280 * dpi) / 96;
                    let mon = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
                    let mut mi = MONITORINFO {
                        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                        ..Default::default()
                    };
                    if GetMonitorInfoW(mon, &mut mi).as_bool() {
                        let work = mi.rcWork;
                        let full = mi.rcMonitor;
                        info.ptMaxPosition.x = work.left - full.left;
                        info.ptMaxPosition.y = work.top - full.top;
                        info.ptMaxSize.x = work.right - work.left;
                        info.ptMaxSize.y = work.bottom - work.top;
                    }
                }
                return handled;
            }
            WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN | WM_ENTERSIZEMOVE | WM_MOVE => {
                if self.popup.is_open() {
                    self.popup.close();
                    self.redraw();
                }
                return None;
            }
            WM_ACTIVATEAPP if w.0 == 0 => {
                if self.popup.is_open() {
                    self.popup.close();
                    self.redraw();
                }
                return None;
            }
            WM_NCCALCSIZE if w.0 != 0 => {
                unsafe {
                    let params = &mut *(l.0 as *mut NCCALCSIZE_PARAMS);
                    let dpi = GetDpiForWindow(h).max(96);
                    let fx = GetSystemMetricsForDpi(SM_CXFRAME, dpi)
                        + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
                    let fy = GetSystemMetricsForDpi(SM_CYFRAME, dpi)
                        + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
                    if IsZoomed(h).as_bool() {
                        params.rgrc[0].left += fx;
                        params.rgrc[0].right -= fx;
                        params.rgrc[0].top += fy;
                        params.rgrc[0].bottom -= fy;
                    } else {
                        params.rgrc[0].left += fx;
                        params.rgrc[0].right -= fx;
                        params.rgrc[0].bottom -= fy;
                    }
                }
                return handled;
            }
            WM_NCACTIVATE => {
                self.window_active = w.0 != 0;
                if !self.window_active {
                    self.popup.close();
                }
                self.redraw();
                return Some(LRESULT(1));
            }
            WM_NCMOUSEMOVE if w.0 == HTMAXBUTTON as usize => {
                if self.hover != HitTarget::CaptionMax {
                    let mut track=TRACKMOUSEEVENT{cbSize:std::mem::size_of::<TRACKMOUSEEVENT>() as u32,dwFlags:TME_NONCLIENT|TME_LEAVE,hwndTrack:h,dwHoverTime:0};
                    unsafe{let _=TrackMouseEvent(&mut track);}
                    self.hover = HitTarget::CaptionMax;
                    self.redraw();
                }
                // DefWindowProc owns the Windows 11 Snap flyout and maximize click.
                return None;
            }
            0x02A2 /* WM_NCMOUSELEAVE */ if self.hover == HitTarget::CaptionMax => {
                self.hover = HitTarget::None;
                self.redraw();
                return None;
            }
            WM_NCHITTEST => {
                let mut pt = POINT {
                    x: (l.0 & 0xffff) as i16 as i32,
                    y: (l.0 >> 16) as i16 as i32,
                };
                unsafe {
                    let _ = ScreenToClient(h, &mut pt);
                }
                let maximized = unsafe { IsZoomed(h).as_bool() };
                if !maximized {
                    let b = ((6 * self.dpi as i32) / 96).max(5);
                    let on_l = pt.x < b;
                    let on_r = pt.x >= self.w - b;
                    let on_t = pt.y < b;
                    let on_b = pt.y >= self.h - b;
                    let edge = match (on_l, on_r, on_t, on_b) {
                        (true, _, true, _) => Some(HTTOPLEFT),
                        (_, true, true, _) => Some(HTTOPRIGHT),
                        (true, _, _, true) => Some(HTBOTTOMLEFT),
                        (_, true, _, true) => Some(HTBOTTOMRIGHT),
                        (_, _, true, _) => Some(HTTOP),
                        (true, _, _, _) => Some(HTLEFT),
                        (_, true, _, _) => Some(HTRIGHT),
                        (_, _, _, true) => Some(HTBOTTOM),
                        _ => None,
                    };
                    if let Some(e) = edge {
                        return Some(LRESULT(e as isize));
                    }
                }
                if self.modal.is_none()
                    && self.layout.hit_test(pt.x as f32, pt.y as f32) == HitTarget::CaptionMax
                {
                    return Some(LRESULT(HTMAXBUTTON as isize));
                }
                if self.modal.is_none()
                    && self.layout.hit_test(pt.x as f32, pt.y as f32) == HitTarget::CaptionDrag
                {
                    return Some(LRESULT(HTCAPTION as isize));
                }
                return Some(LRESULT(HTCLIENT as isize));
            }
            WM_SETCURSOR if (l.0 & 0xffff) as u32 == HTCLIENT => {
                let mut pt = POINT::default();
                unsafe {
                    let _ = GetCursorPos(&mut pt);
                    let _ = ScreenToClient(h, &mut pt);
                }
                let ibeam = if let Some(modal) = &self.modal {
                    modal.hit_test(
                        self.layout.w,
                        self.layout.h,
                        self.layout.scale,
                        self.layout.rtl,
                        pt.x as f32,
                        pt.y as f32,
                    ) == ModalHit::Input
                } else if self.find.open
                    && matches!(
                        self.find.hit_test(
                            self.layout.editor_rect,
                            self.layout.scale,
                            self.layout.rtl,
                            pt.x as f32,
                            pt.y as f32
                        ),
                        FindHit::FindInput | FindHit::ReplaceInput
                    )
                {
                    true
                } else if self.settings.open || self.preview.is_some() || self.md_blocks.is_some() {
                    false
                } else {
                    self.layout.hit_test(pt.x as f32, pt.y as f32) == HitTarget::Editor
                        && (!self.find.open
                            || self.find.hit_test(
                                self.layout.editor_rect,
                                self.layout.scale,
                                self.layout.rtl,
                                pt.x as f32,
                                pt.y as f32,
                            ) == FindHit::None)
                };
                unsafe {
                    if let Ok(cur) = LoadCursorW(None, if ibeam { IDC_IBEAM } else { IDC_ARROW }) {
                        SetCursor(Some(cur));
                    }
                }
                return Some(LRESULT(1));
            }
            WM_POPUP_ACTION => {
                if let Some(act) = self.popup.take_action(w.0) {
                    if let Err(e) = self.execute_menu_action(act) {
                        self.alert(e);
                    }
                    self.refresh();
                }
                return handled;
            }
            _ => {}
        }

        // Print preview navigation shortcut
        if let Some(book) = &mut self.preview {
            let k = VIRTUAL_KEY(w.0 as u16);
            if m == WM_MOUSEWHEEL
                || (m == WM_KEYDOWN && matches!(k, VK_PRIOR | VK_NEXT | VK_LEFT | VK_RIGHT))
            {
                let prev = if m == WM_MOUSEWHEEL {
                    (w.0 >> 16) as i16 > 0
                } else {
                    matches!(k, VK_PRIOR | VK_LEFT)
                };
                book.page = if prev {
                    book.page.saturating_sub(1)
                } else {
                    (book.page + 1).min(book.pages.len().saturating_sub(1))
                };
                self.redraw();
                return handled;
            }
        }

        let result: EditorResult<()> = match m {
            WM_GETOBJECT if l.0 as i32 == windows::Win32::UI::Accessibility::UiaRootObjectId => {
                let a = self.access.get_or_insert_with(|| {
                    access::Access::new(
                        h,
                        clean_ui_text(&self.app.locale.text("a11y.editor.main_region")),
                    )
                });
                if let Ok(s) = self.app.snapshot() {
                    a.update(s, self.app.selection(), false, self.layout.rtl);
                }
                return Some(a.object(h, w, l));
            }
            WM_ERASEBKGND => return Some(LRESULT(1)),
            WM_QUERYENDSESSION => {
                self.record_window_placement();
                return Some(LRESULT(
                    (self.app.checkpoint().unwrap_or(false)
                        || self
                            .app
                            .tabs
                            .iter()
                            .all(|t| self.app.engine.metadata(t.id).is_ok_and(|m| !m.is_dirty())))
                        as isize,
                ));
            }
            WM_PAINT => {
                unsafe {
                    let mut ps = PAINTSTRUCT::default();
                    let _ = BeginPaint(h, &mut ps);
                    if let Err(e) = self.paint() {
                        self.view.invalidate_device();
                        if self.paint().is_err() {
                            let _ = EndPaint(h, &ps);
                            self.alert(os(e));
                            return handled;
                        }
                    }
                    let _ = EndPaint(h, &ps);
                }
                return handled;
            }
            WM_DPICHANGED => {
                unsafe {
                    let r = *(l.0 as *const RECT);
                    let _ = SetWindowPos(
                        h,
                        None,
                        r.left,
                        r.top,
                        r.right - r.left,
                        r.bottom - r.top,
                        SWP_NOACTIVATE | SWP_NOZORDER,
                    );
                }
                Ok(())
            }
            WM_SIZE => {
                if self.popup.is_open() {
                    self.popup.close();
                }
                if self.settings.open {
                    let area = Rect::new(
                        0.0,
                        self.layout.title_h,
                        self.w as f32,
                        (self.h as f32 - self.layout.title_h).max(1.0),
                    );
                    self.settings
                        .clamp_scroll(area, self.layout.scale, self.layout.rtl);
                }
                Ok(())
            }
            WM_TIMER if w.0 == TIMER_AUTOSCROLL => {
                if self.drag == DragMode::SelectText {
                    let (mx, my) = self.drag_mouse_pos;
                    let er = self.layout.editor_rect;
                    let mut scrolled = false;
                    if (my as f32) < er.y {
                        let lines = (((er.y - my as f32) / 24.0).ceil() as i32).clamp(1, 6);
                        self.scroll(-lines);
                        scrolled = true;
                    } else if (my as f32) > er.y + er.h {
                        let lines =
                            (((my as f32 - (er.y + er.h)) / 24.0).ceil() as i32).clamp(1, 6);
                        self.scroll(lines);
                        scrolled = true;
                    }
                    if !self.app.settings.editor.word_wrap {
                        if (mx as f32) < er.x + 8.0 {
                            self.scroll_h(self.view.horizontal_base + self.view.scroll_x - 36.0);
                            scrolled = true;
                        } else if (mx as f32) > er.x + er.w - 8.0 {
                            self.scroll_h(self.view.horizontal_base + self.view.scroll_x + 36.0);
                            scrolled = true;
                        }
                    }
                    if scrolled {
                        let cx = mx.clamp(er.x as i32, (er.x + er.w) as i32);
                        let cy = my.clamp(er.y as i32, (er.y + er.h - 2.0) as i32);
                        let _ = self.click_editor(cx, cy, true);
                        self.redraw();
                    }
                } else {
                    self.stop_autoscroll();
                }
                return handled;
            }
            WM_TIMER if w.0 == TIMER_OPEN => {
                if self.modal.is_none() {
                    if let Some(result) = self.app.poll_open() {
                        match result {
                            Ok(_) => self.refresh(),
                            Err(e) => self.alert(e),
                        }
                    }
                    if self.app.pending.is_empty() {
                        unsafe {
                            let _ = KillTimer(Some(h), TIMER_OPEN);
                        }
                    }
                }
                return Some(LRESULT(0));
            }
            WM_TIMER => {
                match self.worker.poll() {
                    Ok(true) => self.redraw(),
                    Err(_) => {
                        self.app.tab_mut().spell = false;
                    }
                    _ => {}
                }
                // Check background update notifications (show clean Fluent modal, never blocking MessageBox)
                if self.modal.is_none()
                    && unsafe { GetForegroundWindow() } == h
                    && let Some(rx) = &self.update_rx
                    && let Ok(tag) = rx.try_recv()
                {
                    self.modal = Some(ModalDialog::UpdateAvailable { tag });
                    self.redraw();
                }
                if let Some(rx) = &self.manual_update_rx
                    && let Ok(res) = rx.try_recv()
                {
                    self.manual_update_rx = None;
                    let ar = self.is_ar();
                    match res {
                        updates::ManualCheckResult::UpdateAvailable(tag) => {
                            self.settings.update_status = Some(if ar {
                                format!("يتوفر الإصدار {tag} على GitHub.")
                            } else {
                                format!("Update {tag} is available on GitHub.")
                            });
                            self.modal = Some(ModalDialog::UpdateAvailable { tag });
                        }
                        updates::ManualCheckResult::UpToDate => {
                            self.settings.update_status = Some(
                                if ar {
                                    concat!(
                                        "أنت تستخدم أحدث إصدار (v",
                                        env!("CARGO_PKG_VERSION"),
                                        ")."
                                    )
                                } else {
                                    concat!(
                                        "You are up to date (v",
                                        env!("CARGO_PKG_VERSION"),
                                        ")."
                                    )
                                }
                                .to_owned(),
                            );
                        }
                        updates::ManualCheckResult::OfflineOrFailed => {
                            self.settings.update_status = Some(
                                if ar {
                                    "تعذّر التحقق من التحديثات (غير متصل)."
                                } else {
                                    "Could not check for updates (offline)."
                                }
                                .to_owned(),
                            );
                        }
                    }
                    self.redraw();
                }
                let has_blinking_caret = unsafe { GetFocus() } == h
                    && !self.settings.open
                    && self.preview.is_none()
                    && self.md_blocks.is_none()
                    && self.modal.as_ref().is_none_or(|m| m.has_text_input());
                if has_blinking_caret {
                    self.view.blink ^= true;
                    self.redraw();
                }
                return handled;
            }
            WM_SETFOCUS => {
                unsafe {
                    let _ = CreateCaret(h, None, 1, 16);
                }
                self.view.blink = true;
                self.redraw();
                return handled;
            }
            WM_KILLFOCUS => {
                unsafe {
                    let _ = DestroyCaret();
                }
                self.input = Input::default();
                self.redraw();
                return handled;
            }
            WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
                self.apply_theme();
                Ok(())
            }
            WM_CLOSE => self.command(WindowClose),
            WM_DROPFILES => dropped(HDROP(w.0 as *mut _))
                .iter()
                .try_for_each(|p| self.app.open(p).map(|_| ())),
            WM_KEYUP if w.0 == VK_SHIFT.0 as usize => {
                let d = self.pending.take()?;
                self.command(EditToggleParagraphDirection(d))
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                let key = VIRTUAL_KEY(w.0 as u16);
                let (ctrl, shift, alt) = (down(VK_CONTROL), down(VK_SHIFT), down(VK_MENU));

                // 1. Open popup menu handles keyboard first (with working submenus & RTL!)
                if self.popup.is_open() {
                    match self.popup.handle_key(key) {
                        PopupKeyOutcome::Activated(act) => {
                            if let Err(e) = self.execute_menu_action(act) {
                                self.alert(e);
                            }
                            self.refresh();
                        }
                        PopupKeyOutcome::SwitchMenu(dir) => {
                            if let Some(PopupOrigin::MenuBar(i)) = self.popup.origin {
                                let next = ((i as isize + dir).rem_euclid(3)) as usize;
                                self.open_menu_bar(next);
                            }
                        }
                        PopupKeyOutcome::Close | PopupKeyOutcome::Consumed => {
                            self.redraw();
                        }
                    }
                    return handled;
                }

                // 2. Modal dialog handles keyboard
                if self.modal.is_some() {
                    if key == VK_ESCAPE {
                        let _ = self.confirm_modal_action(ModalHit::Cancel);
                        self.refresh();
                        return handled;
                    }
                    if key == VK_RETURN {
                        let res = self.confirm_modal_action(ModalHit::Primary);
                        if let Err(e) = res {
                            self.alert(e);
                        }
                        self.refresh();
                        return handled;
                    }
                    if matches!(self.modal, Some(ModalDialog::ConfirmSave { .. })) {
                        match key {
                            VK_S => {
                                if let Err(e) = self.confirm_modal_action(ModalHit::Primary) {
                                    self.alert(e);
                                }
                                self.refresh();
                                return handled;
                            }
                            VK_D | VK_N => {
                                if let Err(e) = self.confirm_modal_action(ModalHit::Secondary) {
                                    self.alert(e);
                                }
                                self.refresh();
                                return handled;
                            }
                            _ => return handled,
                        }
                    }
                    if let Some(ModalDialog::GotoLine { input, .. }) = &mut self.modal {
                        let mut tb = std::mem::take(input);
                        let used = self.handle_textbox_key(&mut tb, key);
                        if let Some(ModalDialog::GotoLine { input, .. }) = &mut self.modal {
                            *input = tb;
                        }
                        if used {
                            self.redraw();
                        }
                    }
                    return handled;
                }

                // 3. Alt+F / Alt+E / Alt+V mnemonics open Fluent menus
                if alt && !ctrl && !self.settings.open {
                    match key {
                        VK_F => {
                            self.open_menu_bar(0);
                            return handled;
                        }
                        VK_E => {
                            self.open_menu_bar(1);
                            return handled;
                        }
                        VK_V => {
                            self.open_menu_bar(2);
                            return handled;
                        }
                        _ => {}
                    }
                }

                // 4. Settings view keyboard navigation (Esc + Up/Down/PageUp/PageDown/Home/End)
                if self.settings.open {
                    let s = self.layout.scale;
                    let page = (self.layout.h - self.layout.title_h - 56.0 * s).max(120.0) * 0.85;
                    match key {
                        VK_ESCAPE => {
                            self.settings.open = false;
                            self.refresh();
                        }
                        VK_UP => self.scroll_settings_by(-48.0 * s),
                        VK_DOWN => self.scroll_settings_by(48.0 * s),
                        VK_PRIOR => self.scroll_settings_by(-page),
                        VK_NEXT => self.scroll_settings_by(page),
                        VK_HOME => {
                            self.settings.scroll_y = 0.0;
                            self.redraw();
                        }
                        VK_END => self.scroll_settings_by(100_000.0),
                        _ => {}
                    }
                    return handled;
                }

                // 4b. Markdown preview & Print preview block document edits while supporting scroll/Esc
                if self.md_blocks.is_some() {
                    let s = self.layout.scale;
                    let page =
                        (self.layout.editor_bottom - self.layout.editor_top).max(120.0) * 0.85;
                    match key {
                        VK_ESCAPE => {
                            self.hide_preview();
                            self.refresh();
                        }
                        VK_UP => self.scroll_markdown_by(-48.0 * s),
                        VK_DOWN => self.scroll_markdown_by(48.0 * s),
                        VK_PRIOR => self.scroll_markdown_by(-page),
                        VK_NEXT => self.scroll_markdown_by(page),
                        VK_HOME => {
                            self.md_scroll = 0.0;
                            self.redraw();
                        }
                        VK_END => self.scroll_markdown_by(100_000.0),
                        _ if ctrl && matches!(key, VK_W | VK_N | VK_O | VK_TAB) => {
                            if let Some(c) = shortcut(key, ctrl, shift, alt) {
                                if let Err(e) = self.command(c) {
                                    self.alert(e);
                                }
                                self.refresh();
                            }
                        }
                        _ => {}
                    }
                    return handled;
                }
                if self.preview.is_some() {
                    if key == VK_ESCAPE {
                        self.hide_preview();
                        self.refresh();
                    } else if ctrl && key == VK_P {
                        if let Err(e) = self.command(FilePrint) {
                            self.alert(e);
                        }
                        self.refresh();
                    }
                    return handled;
                }

                // 5. Floating Find/Replace bar keyboard handling (STRICTLY isolated — never leaks into editor!)
                if self.find.open && self.find_focused {
                    match key {
                        VK_ESCAPE => {
                            self.command(SearchCloseBar).ok();
                            self.refresh();
                            return handled;
                        }
                        VK_TAB => {
                            if self.find.show_replace {
                                self.find.focus = match self.find.focus {
                                    FindFocus::FindInput => FindFocus::ReplaceInput,
                                    FindFocus::ReplaceInput => FindFocus::FindInput,
                                };
                                self.redraw();
                            }
                            return handled;
                        }
                        VK_RETURN => {
                            let cmd = if self.find.focus == FindFocus::ReplaceInput {
                                SearchReplaceCurrent
                            } else if shift {
                                SearchFindPrev
                            } else {
                                SearchFindNext
                            };
                            if let Err(e) = self.command(cmd) {
                                self.alert(e);
                            }
                            self.refresh();
                            return handled;
                        }
                        VK_F3 => {
                            let cmd = if shift {
                                SearchFindPrev
                            } else {
                                SearchFindNext
                            };
                            if let Err(e) = self.command(cmd) {
                                self.alert(e);
                            }
                            self.refresh();
                            return handled;
                        }
                        VK_UP | VK_DOWN => {
                            let cmd = if key == VK_UP {
                                SearchFindPrev
                            } else {
                                SearchFindNext
                            };
                            if !self.find.find_box.text.is_empty() {
                                if let Err(e) = self.command(cmd) {
                                    self.alert(e);
                                }
                                self.refresh();
                            }
                            return handled;
                        }
                        _ if ctrl
                            && matches!(
                                key,
                                VK_F | VK_H | VK_S | VK_W | VK_N | VK_O | VK_G | VK_TAB
                            ) =>
                        {
                            // Explicit safe global shortcuts pass through
                        }
                        _ => {
                            let mut tb = std::mem::take(self.find.active_box_mut());
                            let used = self.handle_textbox_key(&mut tb, key);
                            *self.find.active_box_mut() = tb;
                            if used {
                                self.find_cache_key = None;
                                self.refresh_find_matches();
                                self.redraw();
                            }
                            // Consume ALL other keys (Ctrl+Z/Y/F5/PageUp/etc.) so nothing ever leaks to the document!
                            return handled;
                        }
                    }
                }

                // 6. Ctrl+Shift direction toggle (deferred to WM_KEYUP)
                if key == VK_SHIFT && ctrl && !alt && l.0 & (1 << 30) == 0 {
                    self.pending = Some(if down(VK_RSHIFT) {
                        ParagraphDirection::Rtl
                    } else {
                        ParagraphDirection::Ltr
                    });
                    return handled;
                }

                // 7. Editor shortcuts & navigation
                if let Some(c) = shortcut(key, ctrl, shift, alt) {
                    if c == EditDelete && ctrl {
                        self.delete(false, true)
                    } else {
                        self.command(c)
                    }
                } else {
                    match key {
                        VK_BACK => self.delete(true, ctrl),
                        VK_HOME | VK_END | VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_PRIOR
                        | VK_NEXT => self.navigate(key, shift, ctrl),
                        _ => return None,
                    }
                }
            }
            WM_IME_COMPOSITION if l.0 as u32 & GCS_RESULTSTR.0 != 0 => {
                let committed = self.ime_result()?;
                self.input = Input::default();
                self.pending = None;
                self.preferred_x = None;
                if let Some(ModalDialog::GotoLine { input, .. }) = &mut self.modal {
                    input.insert(&committed);
                    Ok(())
                } else if self.modal.is_some()
                    || self.settings.open
                    || self.preview.is_some()
                    || self.md_blocks.is_some()
                {
                    return handled;
                } else if self.find.open && self.find_focused {
                    self.find.active_box_mut().insert(&committed);
                    self.find_cache_key = None;
                    self.refresh_find_matches();
                    self.redraw();
                    return handled;
                } else {
                    self.app.insert_text(&committed)
                }
            }
            WM_CHAR => {
                let Some(c) = self.input.push(w.0 as u16) else {
                    return handled;
                };
                if self.popup.is_open()
                    || self.settings.open
                    || self.preview.is_some()
                    || self.md_blocks.is_some()
                {
                    return handled;
                }
                if let Some(ModalDialog::GotoLine { input, error, .. }) = &mut self.modal {
                    if !c.is_control() && c != '\u{7f}' {
                        let mut buf = [0u8; 4];
                        input.insert(c.encode_utf8(&mut buf));
                        *error = None;
                        self.redraw();
                    }
                    return handled;
                }
                if self.modal.is_some() {
                    return handled;
                }
                if self.find.open && self.find_focused {
                    if !c.is_control() && c != '\u{7f}' {
                        let mut buf = [0u8; 4];
                        self.find.active_box_mut().insert(c.encode_utf8(&mut buf));
                        self.find_cache_key = None;
                        self.refresh_find_matches();
                        self.redraw();
                    }
                    return handled;
                }
                self.preferred_x = None;
                if c == '\r' {
                    let nl = self
                        .app
                        .tab()
                        .pending_eol
                        .or_else(|| self.app.metadata().ok().map(|m| eol(m.line_ending)))
                        .unwrap_or(LineEndingKind::Crlf)
                        .as_str();
                    let mut insert = String::from(nl);
                    // Preserve leading indentation automatically in code mode
                    if self.app.tab().language.is_some()
                        && self.app.settings.developer.auto_indent
                        && let Ok(snap) = self.app.snapshot()
                        && let Some(pos) =
                            snap.byte_to_line_utf16(self.app.selection().ordered_range().start)
                        && let Some(lr) = snap.line_byte_range(pos.line)
                    {
                        let end = lr.end.min(self.app.selection().ordered_range().start);
                        let mut line_bytes = Vec::new();
                        if snap.read_bytes(lr.start..end, &mut line_bytes).is_ok()
                            && let Ok(prefix) = std::str::from_utf8(&line_bytes)
                        {
                            let indent: String = prefix
                                .chars()
                                .take_while(|ch| *ch == ' ' || *ch == '\t')
                                .collect();
                            insert.push_str(&indent);
                        }
                    }
                    self.app.insert_text(&insert)
                } else if c == '\t' {
                    if self.app.tab().language.is_some()
                        && self.app.settings.developer.insert_spaces
                    {
                        let n = self.app.settings.developer.tab_size.clamp(1, 16) as usize;
                        self.app.insert_text(&" ".repeat(n))
                    } else {
                        self.app.insert_text("\t")
                    }
                } else if c.is_control() || c == '\u{7f}' {
                    return handled;
                } else {
                    self.app.replace(
                        self.app.selection().ordered_range(),
                        c.encode_utf8(&mut [0; 4]),
                        UndoGroupingPolicy::MergeTyping,
                    )
                }
            }
            WM_MOUSEWHEEL => {
                let delta = (w.0 >> 16) as i16;
                // Mouse wheel over titlebar tab strip scrolls overflowing tabs smoothly!
                if !self.layout.focus_mode && self.modal.is_none() {
                    let mut pt = POINT {
                        x: (l.0 & 0xffff) as i16 as i32,
                        y: (l.0 >> 16) as i16 as i32,
                    };
                    unsafe {
                        let _ = ScreenToClient(h, &mut pt);
                    }
                    if pt.y >= 0
                        && (pt.y as f32) < self.layout.title_h
                        && self.app.tab_count() > self.layout.tab_visible_slots
                    {
                        let max_scroll = self
                            .app
                            .tab_count()
                            .saturating_sub(self.layout.tab_visible_slots);
                        self.tab_scroll = if delta > 0 {
                            self.tab_scroll.saturating_sub(1)
                        } else {
                            (self.tab_scroll + 1).min(max_scroll)
                        };
                        self.recompute_layout();
                        self.redraw();
                        return handled;
                    }
                }
                if self.settings.open {
                    let step = if delta > 0 { -48.0 } else { 48.0 } * self.layout.scale;
                    self.scroll_settings_by(step);
                    return handled;
                }
                if self.md_blocks.is_some() {
                    let step = if delta > 0 { -48.0 } else { 48.0 } * self.layout.scale;
                    self.scroll_markdown_by(step);
                    return handled;
                }
                if down(VK_CONTROL) {
                    self.command(if delta > 0 { ViewZoomIn } else { ViewZoomOut })
                } else if down(VK_SHIFT) && !self.app.settings.editor.word_wrap {
                    let step = if delta > 0 { -60.0 } else { 60.0 } * self.layout.scale;
                    self.scroll_h(self.view.horizontal_base + self.view.scroll_x + step);
                    return handled;
                } else {
                    self.scroll(if delta > 0 { -3 } else { 3 });
                    return handled;
                }
            }
            WM_MOUSEHWHEEL => {
                let delta = (w.0 >> 16) as i16;
                if !self.app.settings.editor.word_wrap && !self.settings.open {
                    let step = if delta > 0 { 60.0 } else { -60.0 } * self.layout.scale;
                    self.scroll_h(self.view.horizontal_base + self.view.scroll_x + step);
                }
                return handled;
            }
            WM_MOUSEMOVE => {
                if !self.tracking_leave {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: h,
                        dwHoverTime: 0,
                    };
                    unsafe {
                        let _ = TrackMouseEvent(&mut tme);
                    }
                    self.tracking_leave = true;
                }
                let px = (l.0 & 0xffff) as i16 as f32;
                let py = (l.0 >> 16) as i16 as f32;

                match self.drag {
                    DragMode::SelectText => {
                        self.drag_mouse_pos = (px as i32, py as i32);
                        let er = self.layout.editor_rect;
                        let outside_v = py < er.y || py > er.y + er.h;
                        let outside_h = !self.app.settings.editor.word_wrap
                            && (px < er.x + 8.0 || px > er.x + er.w - 8.0);
                        if outside_v || outside_h {
                            self.start_autoscroll();
                        } else {
                            self.stop_autoscroll();
                        }
                        if self.click_editor(px as i32, py as i32, true).is_ok() {
                            self.view.blink = true;
                            self.redraw();
                        }
                        return handled;
                    }
                    DragMode::SelectTextBox { target } => {
                        self.click_textbox(target, px, true, false);
                        return handled;
                    }
                    DragMode::VScroll { grab_offset } => {
                        let track = self.layout.vscroll_track;
                        let thumb = self.layout.vscroll_thumb;
                        let span = (track.h - thumb.h).max(1.0);
                        let frac = ((py - grab_offset as f32 - track.y) / span).clamp(0.0, 1.0);
                        self.drag_vertical(frac);
                        return handled;
                    }
                    DragMode::HScroll { grab_offset } => {
                        let track = self.layout.hscroll_track;
                        let thumb = self.layout.hscroll_thumb;
                        let span = (track.w - thumb.w).max(1.0);
                        let frac = ((px - grab_offset as f32 - track.x) / span).clamp(0.0, 1.0);
                        let max_x = (self.view.max_row_width - self.layout.editor_rect.w).max(0.0);
                        self.scroll_h(frac * max_x);
                        return handled;
                    }
                    DragMode::SettingsScroll { grab_offset } => {
                        let area = Rect::new(
                            0.0,
                            self.layout.title_h,
                            self.layout.w,
                            (self.layout.h - self.layout.title_h).max(1.0),
                        );
                        let geom =
                            self.settings
                                .build_geometry(area, self.layout.scale, self.layout.rtl);
                        let span = (geom.vscroll_track.h - geom.vscroll_thumb.h).max(1.0);
                        let frac = ((py - grab_offset as f32 - geom.vscroll_track.y) / span)
                            .clamp(0.0, 1.0);
                        self.settings.scroll_y = frac * geom.max_scroll;
                        self.redraw();
                        return handled;
                    }
                    DragMode::ReorderTab { index, start_x } => {
                        if (px as i32 - start_x).abs() > 8
                            && let HitTarget::Tab(target) | HitTarget::TabClose(target) =
                                self.layout.hit_test(px, py)
                            && target != index
                        {
                            self.app.reorder(index, target);
                            self.drag = DragMode::ReorderTab {
                                index: target,
                                start_x: px as i32,
                            };
                            self.refresh();
                        }
                        return handled;
                    }
                    DragMode::PressChrome(orig) => {
                        let cur = self.layout.hit_test(px, py);
                        let next = if cur == orig { orig } else { HitTarget::None };
                        if next != self.pressed {
                            self.pressed = next;
                            self.redraw();
                        }
                        return handled;
                    }
                    DragMode::PressFind(orig) => {
                        let cur = self.find.hit_test(
                            self.layout.editor_rect,
                            self.layout.scale,
                            self.layout.rtl,
                            px,
                            py,
                        );
                        let next = if cur == orig { orig } else { FindHit::None };
                        if next != self.find.pressed {
                            self.find.pressed = next;
                            self.redraw();
                        }
                        return handled;
                    }
                    DragMode::PressSettings(orig) => {
                        let area = Rect::new(
                            0.0,
                            self.layout.title_h,
                            self.layout.w,
                            (self.layout.h - self.layout.title_h).max(0.0),
                        );
                        let cur = self.settings.hit_test(
                            area,
                            self.layout.scale,
                            self.layout.rtl,
                            px,
                            py,
                        );
                        let next = if cur == orig { orig } else { SettingsHit::None };
                        if next != self.settings.pressed {
                            self.settings.pressed = next;
                            self.redraw();
                        }
                        return handled;
                    }
                    DragMode::PressModal(orig) => {
                        let cur = self.modal.as_ref().map_or(ModalHit::None, |m| {
                            m.hit_test(
                                self.layout.w,
                                self.layout.h,
                                self.layout.scale,
                                self.layout.rtl,
                                px,
                                py,
                            )
                        });
                        let next = if cur == orig { orig } else { ModalHit::None };
                        if next != self.modal_pressed {
                            self.modal_pressed = next;
                            self.redraw();
                        }
                        return handled;
                    }
                    DragMode::None => {}
                }

                let mut dirty = false;
                if let Some(modal) = &self.modal {
                    let mh = modal.hit_test(
                        self.layout.w,
                        self.layout.h,
                        self.layout.scale,
                        self.layout.rtl,
                        px,
                        py,
                    );
                    if mh != self.modal_hover {
                        self.modal_hover = mh;
                        dirty = true;
                    }
                } else {
                    let hit = self.layout.hit_test(px, py);
                    if hit != self.hover {
                        self.hover = hit;
                        dirty = true;
                        if let HitTarget::Menu(i) = hit
                            && let Some(PopupOrigin::MenuBar(cur)) = self.popup.origin
                            && cur != i
                        {
                            self.open_menu_bar(i);
                            return handled;
                        }
                    }
                    if self.settings.open {
                        let area = Rect::new(
                            0.0,
                            self.layout.title_h,
                            self.layout.w,
                            (self.layout.h - self.layout.title_h).max(0.0),
                        );
                        let sh = self.settings.hit_test(
                            area,
                            self.layout.scale,
                            self.layout.rtl,
                            px,
                            py,
                        );
                        if sh != self.settings.hover {
                            self.settings.hover = sh;
                            dirty = true;
                        }
                    } else if self.find.open {
                        let fh = self.find.hit_test(
                            self.layout.editor_rect,
                            self.layout.scale,
                            self.layout.rtl,
                            px,
                            py,
                        );
                        if fh != self.find.hover {
                            self.find.hover = fh;
                            dirty = true;
                        }
                    }
                }
                if dirty {
                    self.redraw();
                }
                return handled;
            }
            WM_MOUSELEAVE_MSG => {
                self.tracking_leave = false;
                self.hover = HitTarget::None;
                self.find.hover = FindHit::None;
                self.settings.hover = SettingsHit::None;
                self.modal_hover = ModalHit::None;
                self.redraw();
                return handled;
            }
            WM_MBUTTONDOWN => {
                let px = (l.0 & 0xffff) as i16 as f32;
                let py = (l.0 >> 16) as i16 as f32;
                if let HitTarget::Tab(idx) | HitTarget::TabClose(idx) = self.layout.hit_test(px, py)
                {
                    self.prompt_close_tab(idx)
                } else {
                    return handled;
                }
            }
            WM_RBUTTONUP => {
                let px = (l.0 & 0xffff) as i16 as i32;
                let py = (l.0 >> 16) as i16 as i32;
                // TextBox context menu in Go to line modal
                if let Some(modal) = &self.modal {
                    if modal.hit_test(
                        self.layout.w,
                        self.layout.h,
                        self.layout.scale,
                        self.layout.rtl,
                        px as f32,
                        py as f32,
                    ) == ModalHit::Input
                    {
                        self.context_textbox = Some(TextBoxTarget::GotoLine);
                        self.open_context_menu(PopupOrigin::ContextTextBox, px, py, false);
                    }
                    return handled;
                }
                if self.settings.open {
                    return handled;
                }
                // TextBox context menu inside Find / Replace bar (never leak through to Editor!)
                if self.find.open {
                    let fh = self.find.hit_test(
                        self.layout.editor_rect,
                        self.layout.scale,
                        self.layout.rtl,
                        px as f32,
                        py as f32,
                    );
                    match fh {
                        FindHit::FindInput => {
                            self.find.focus = FindFocus::FindInput;
                            self.find_focused = true;
                            self.context_textbox = Some(TextBoxTarget::Find);
                            self.open_context_menu(PopupOrigin::ContextTextBox, px, py, false);
                            return handled;
                        }
                        FindHit::ReplaceInput => {
                            self.find.focus = FindFocus::ReplaceInput;
                            self.find_focused = true;
                            self.context_textbox = Some(TextBoxTarget::Replace);
                            self.open_context_menu(PopupOrigin::ContextTextBox, px, py, false);
                            return handled;
                        }
                        FindHit::None => {}
                        _ => return handled,
                    }
                }
                match self.layout.hit_test(px as f32, py as f32) {
                    HitTarget::Tab(idx) | HitTarget::TabClose(idx) => {
                        self.open_context_menu(PopupOrigin::ContextTab(idx), px, py, false);
                    }
                    HitTarget::Editor if self.preview.is_none() && self.md_blocks.is_none() => {
                        self.open_context_menu(PopupOrigin::ContextEditor, px, py, false);
                    }
                    _ => {}
                }
                return handled;
            }
            WM_LBUTTONDBLCLK => {
                let px = (l.0 & 0xffff) as i16 as f32;
                let py = (l.0 >> 16) as i16 as f32;
                // Double-click word selection in Modal or Find/Replace TextBox
                if let Some(modal) = &self.modal
                    && modal.hit_test(
                        self.layout.w,
                        self.layout.h,
                        self.layout.scale,
                        self.layout.rtl,
                        px,
                        py,
                    ) == ModalHit::Input
                {
                    self.click_textbox(TextBoxTarget::GotoLine, px, false, true);
                    return handled;
                }
                if self.modal.is_none() && !self.settings.open && self.find.open {
                    let fh = self.find.hit_test(
                        self.layout.editor_rect,
                        self.layout.scale,
                        self.layout.rtl,
                        px,
                        py,
                    );
                    if fh != FindHit::None {
                        match fh {
                            FindHit::FindInput => {
                                self.find.focus = FindFocus::FindInput;
                                self.find_focused = true;
                                self.click_textbox(TextBoxTarget::Find, px, false, true);
                                return handled;
                            }
                            FindHit::ReplaceInput => {
                                self.find.focus = FindFocus::ReplaceInput;
                                self.find_focused = true;
                                self.click_textbox(TextBoxTarget::Replace, px, false, true);
                                return handled;
                            }
                            _ => {
                                if let Some(res) = self.handle_left_button_down(px, py) {
                                    if let Err(e) = res {
                                        self.alert(e);
                                    }
                                    self.refresh();
                                }
                                return handled;
                            }
                        }
                    }
                }
                if self.modal.is_none()
                    && !self.settings.open
                    && self.preview.is_none()
                    && self.md_blocks.is_none()
                    && self.layout.hit_test(px, py) == HitTarget::Editor
                {
                    self.click_streak = 2;
                    self.last_click_time = Some(Instant::now());
                    self.last_click_pos = (px as i32, py as i32);
                    self.select_word_at(px as i32, py as i32)
                } else if let Some(res) = self.handle_left_button_down(px, py) {
                    res
                } else {
                    return handled;
                }
            }
            WM_LBUTTONDOWN => {
                let px = (l.0 & 0xffff) as i16 as f32;
                let py = (l.0 >> 16) as i16 as f32;
                if let Some(res) = self.handle_left_button_down(px, py) {
                    res
                } else {
                    return handled;
                }
            }
            WM_LBUTTONUP => {
                let px = (l.0 & 0xffff) as i16 as f32;
                let py = (l.0 >> 16) as i16 as f32;
                let prev_drag = self.drag;
                self.drag = DragMode::None;
                self.pressed = HitTarget::None;
                self.find.pressed = FindHit::None;
                self.settings.pressed = SettingsHit::None;
                self.modal_pressed = ModalHit::None;
                self.stop_autoscroll();
                unsafe {
                    let _ = ReleaseCapture();
                }

                match prev_drag {
                    DragMode::PressChrome(orig) => {
                        if self.layout.hit_test(px, py) == orig {
                            match orig {
                                HitTarget::CaptionMin => {
                                    unsafe {
                                        let _ = ShowWindow(h, SW_MINIMIZE);
                                    }
                                    return handled;
                                }
                                HitTarget::CaptionMax => {
                                    unsafe {
                                        let cmd = if IsZoomed(h).as_bool() {
                                            SW_RESTORE
                                        } else {
                                            SW_MAXIMIZE
                                        };
                                        let _ = ShowWindow(h, cmd);
                                    }
                                    return handled;
                                }
                                HitTarget::CaptionClose => self.command(WindowClose),
                                HitTarget::NewTab => {
                                    self.settings.open = false;
                                    self.hide_preview();
                                    self.command(FileNewTab)
                                }
                                HitTarget::TabClose(idx) => self.prompt_close_tab(idx),
                                HitTarget::TabScrollLeft => {
                                    self.tab_scroll = self.tab_scroll.saturating_sub(1);
                                    self.recompute_layout();
                                    self.redraw();
                                    return handled;
                                }
                                HitTarget::TabScrollRight => {
                                    let max_s = self
                                        .app
                                        .tab_count()
                                        .saturating_sub(self.layout.tab_visible_slots);
                                    self.tab_scroll = (self.tab_scroll + 1).min(max_s);
                                    self.recompute_layout();
                                    self.redraw();
                                    return handled;
                                }
                                HitTarget::SettingsButton => self.command(ViewOpenSettings),
                                HitTarget::StatusLnCol => self.command(EditGotoLine),
                                _ => {
                                    self.redraw();
                                    return handled;
                                }
                            }
                        } else {
                            self.redraw();
                            return handled;
                        }
                    }
                    DragMode::PressFind(orig) => {
                        let cur = self.find.hit_test(
                            self.layout.editor_rect,
                            self.layout.scale,
                            self.layout.rtl,
                            px,
                            py,
                        );
                        if cur == orig {
                            if let Err(e) = self.handle_find_click(orig) {
                                self.alert(e);
                            }
                            self.refresh();
                        } else {
                            self.redraw();
                        }
                        return handled;
                    }
                    DragMode::PressSettings(orig) => {
                        let area = Rect::new(
                            0.0,
                            self.layout.title_h,
                            self.layout.w,
                            (self.layout.h - self.layout.title_h).max(0.0),
                        );
                        let cur = self.settings.hit_test(
                            area,
                            self.layout.scale,
                            self.layout.rtl,
                            px,
                            py,
                        );
                        if cur == orig {
                            self.handle_settings_click(orig);
                        } else {
                            self.redraw();
                        }
                        return handled;
                    }
                    DragMode::PressModal(orig) => {
                        let cur = self.modal.as_ref().map_or(ModalHit::None, |m| {
                            m.hit_test(
                                self.layout.w,
                                self.layout.h,
                                self.layout.scale,
                                self.layout.rtl,
                                px,
                                py,
                            )
                        });
                        if cur == orig {
                            if let Err(e) = self.confirm_modal_action(orig) {
                                self.alert(e);
                            }
                            self.refresh();
                        } else {
                            self.redraw();
                        }
                        return handled;
                    }
                    DragMode::SelectText => {
                        self.refresh_find_matches();
                        self.redraw();
                        return handled;
                    }
                    _ => {
                        self.redraw();
                        return handled;
                    }
                }
            }
            WM_CAPTURECHANGED => {
                self.drag = DragMode::None;
                self.pressed = HitTarget::None;
                self.find.pressed = FindHit::None;
                self.settings.pressed = SettingsHit::None;
                self.modal_pressed = ModalHit::None;
                self.stop_autoscroll();
                return None;
            }
            _ => return None,
        };
        if let Err(e) = result {
            self.alert(e);
        }
        self.refresh();
        handled
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notepad_core::CoreEngine;
    use notepad_features::{CatalogLocalization, FeatureMarkdown, FeatureSearchEngine};

    #[test]
    fn megabyte_line_scrolls_to_end() {
        let mut app = UiApp::new(
            CoreEngine::new(),
            CatalogLocalization::new("en-US", "en-US").unwrap(),
            FeatureSearchEngine,
            AppSettings::default(),
        );
        let path = std::env::temp_dir().join(format!("long line {}.txt", std::process::id()));
        let text = format!("{}END", "x".repeat(1024 * 1024 - 3));
        std::fs::write(&path, &text).unwrap();
        app.open(&path).unwrap();
        app.pump(true, |shell| {
            let snap = shell.app.snapshot().unwrap();
            assert_eq!(snap.byte_len(), 1048576);
            assert!(shell.view.byte_scroll.is_some());
            shell.scroll(3);
            shell.paint().unwrap();
            assert!(shell.app.tab().offset > 100);
            shell.scroll(-3);
            assert_eq!(shell.app.tab().offset, 0);
            shell.drag_vertical(0.5);
            shell.paint().unwrap();
            assert_eq!(shell.app.tab().offset, 524288);
            shell.drag_vertical(1.);
            shell.paint().unwrap();
            assert!(shell.app.tab().offset > 1_000_000);
            shell.navigate(VK_END, false, true).unwrap();
            shell.refresh();
            shell.paint().unwrap();
            assert_eq!(shell.app.selection().active, ByteOffset(1048576));
            assert!(shell.view.caret.is_some());
            shell.command(EditSelectAll).unwrap();
            assert_eq!(shell.app.selected_text().unwrap(), text);

            shell.app.settings.editor.word_wrap = false;
            shell.navigate(VK_HOME, false, true).unwrap();
            shell.refresh();
            shell.paint().unwrap();
            shell.scroll_h(shell.view.max_row_width);
            shell.paint().unwrap();
            assert!(shell.app.tab().offset > 1_000_000);
            let area = shell.layout.editor_rect;
            assert_eq!(
                shell
                    .view
                    .hit(&snap, (area.x + area.w - 1.) as i32, (area.y + 18.) as i32),
                Some(ByteOffset(1048576))
            );
        })
        .unwrap();
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn checkpoints_shutdown() {
        use notepad_core::FileSessionStore;
        let dir = std::env::temp_dir()
            .join("rusty-notepad-test-profile")
            .join(format!(
                "close-{}-{}",
                std::process::id(),
                DocumentId::next_unique().0
            ));
        let capture = FileSessionStore::new(&dir);
        let restore = FileSessionStore::new(&dir);
        let mut app = UiApp::new(
            CoreEngine::new(),
            CatalogLocalization::new("en-US", "en-US").unwrap(),
            FeatureSearchEngine,
            AppSettings::default(),
        )
        .with_session_store(FileSessionStore::new(&dir))
        .with_recovery(
            move |e, id, s, l, x| capture.capture_tab(e, id, s, l, x),
            move |e, t, c| restore.restore_tab(e, t, c),
        );
        app.insert_text("unsaved").unwrap();
        app.pump(true, |shell| {
            assert_eq!(
                shell.message(WM_QUERYENDSESSION, WPARAM(0), LPARAM(0)),
                Some(LRESULT(1))
            );
            let first = shell.app.saved_session.borrow().clone();
            shell.app.insert_text(" second").unwrap();
            shell.command(WindowClose).unwrap();
            assert_ne!(*shell.app.saved_session.borrow(), first);
            let mut m = MSG::default();
            while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
                if m.message == WM_QUIT {
                    break;
                }
            }
        })
        .unwrap();
        let session = app
            .session_store()
            .unwrap()
            .load_session()
            .unwrap()
            .unwrap();
        assert!(session.windows[0].tabs[0].draft_file.is_some());
        app.clear_session().unwrap();
    }

    #[test]
    fn shortcuts_do_not_flip_direction() {
        for (k, cmd) in [
            (VK_S, FileSaveAs),
            (VK_T, TabReopenClosed),
            (VK_Z, EditRedo),
            (VK_W, WindowClose),
            (VK_V, EditPastePlain),
            (VK_N, FileNewWindow),
        ] {
            assert_eq!(shortcut(k, true, true, false), Some(cmd));
        }
        assert_eq!(shortcut(VK_SHIFT, true, true, false), None);
        assert_eq!(shortcut(VK_H, true, false, false), Some(SearchOpenReplace));
    }

    #[test]
    fn messages_and_layout_invalidation() {
        let mut a = UiApp::new(
            CoreEngine::new(),
            CatalogLocalization::new("ar-SA", "en-US").unwrap(),
            FeatureSearchEngine,
            AppSettings::default(),
        )
        .with_markdown(FeatureMarkdown::default());
        a.pump(true, |shell| {
            let h = shell.hwnd;
            let slot = RefCell::new(shell as &mut dyn Events);
            unsafe {
                SetWindowLongPtrW(h, GWLP_USERDATA, (&raw const slot) as isize);
                for u in "A\rعَمّان\r👩🏽‍💻".encode_utf16() {
                    SendMessageW(h, WM_CHAR, Some(WPARAM(u as usize)), None);
                }
                SetWindowLongPtrW(h, GWLP_USERDATA, 0);
            }

            shell.paint().unwrap();
            let cached = shell.view.created;
            assert!(cached >= 3);
            shell.delete(true, false).unwrap();
            shell.paint().unwrap();
            assert_eq!(shell.view.created, cached + 1);

            shell.command(EditSelectAll).unwrap();
            assert_eq!(shell.app.selected_text().unwrap(), "A\r\nعَمّان\r\n");

            shell.command(SearchOpenReplace).unwrap();
            shell.find.find_box.set("A");
            shell.find.replace_box.set("B");
            shell.command(SearchReplaceAll).unwrap();
            shell.command(EditSelectAll).unwrap();
            assert!(shell.app.selected_text().unwrap().starts_with('B'));

            shell.command(EditUndo).unwrap();
            shell.command(EditSelectAll).unwrap();
            assert!(shell.app.selected_text().unwrap().starts_with('A'));

            shell.command(SearchCloseBar).unwrap();
            assert!(!shell.find.open);

            // Ctrl+Shift+Arrow must not flip direction
            shell.pending = Some(ParagraphDirection::Rtl);
            shell.message(WM_KEYDOWN, WPARAM(VK_LEFT.0 as usize), LPARAM(0));
            shell.message(WM_KEYUP, WPARAM(VK_SHIFT.0 as usize), LPARAM(0));
            assert_eq!(shell.app.tab().direction, ParagraphDirection::Auto);
            shell.pending = Some(ParagraphDirection::Rtl);
            shell.message(WM_KEYUP, WPARAM(VK_SHIFT.0 as usize), LPARAM(0));
            assert_eq!(shell.app.tab().direction, ParagraphDirection::Rtl);

            // Empty paste preserves selection
            shell.command(EditSelectAll).unwrap();
            let selected = shell.app.selected_text().unwrap();
            shell.paste_text("").unwrap();
            assert_eq!(shell.app.selected_text().unwrap(), selected);

            // Go to line modal preserves last find query
            shell.command(SearchOpenFind).unwrap();
            shell.find.find_box.set("A");
            shell.command(EditGotoLine).unwrap();
            assert!(matches!(shell.modal, Some(ModalDialog::GotoLine { .. })));
            shell.confirm_modal_action(ModalHit::Cancel).unwrap();
            assert!(shell.modal.is_none());
            assert_eq!(shell.find.find_box.text, "A");
            shell.command(SearchFindNext).unwrap();
            assert_eq!(shell.app.selected_text().unwrap(), "A");

            // Print preview & Markdown preview & Settings page paint cleanly
            shell.app.goto_line(1).unwrap();
            shell.paint().unwrap();
            assert!(shell.view.has_frame());

            shell.command(FilePrintPreview).unwrap();
            assert!(!shell.view.has_frame());
            assert!(shell.preview.is_some());
            shell.paint().unwrap();
            shell.command(SearchCloseBar).unwrap();
            assert!(shell.preview.is_none());

            shell.command(ViewOpenSettings).unwrap();
            assert!(shell.settings.open);
            shell.paint().unwrap();
            shell.command(SearchCloseBar).unwrap();
            assert!(!shell.settings.open);

            shell.command(FileNewTab).unwrap();
            assert_eq!(shell.app.tab_count(), 2);
            shell.refresh();

            shell
                .command(MarkdownSetViewMode(MarkdownViewMode::Preview))
                .unwrap();
            assert!(shell.md_blocks.is_some());
            shell.paint().unwrap();
            shell.hide_preview();
            assert!(shell.md_blocks.is_none());

            // Regex option builds Regex query
            shell.find.regex = true;
            assert!(matches!(
                shell.find.build_query(false).mode,
                SearchMode::Regex { .. }
            ));

            shell.command(TabClose).unwrap();
            assert_eq!(shell.app.tab_count(), 1);

            // Status bar must have ZERO FSI/PDI tofu glyphs
            let st = shell.app.status_data().unwrap();
            assert!(!st.line_col.contains(['\u{2068}', '\u{2069}']));
            assert!(!st.chars.contains(['\u{2068}', '\u{2069}']));
        })
        .unwrap();
    }

    #[test]
    fn regression_find_isolation_word_select_preferred_x_and_chrome_bounds() {
        let mut app = UiApp::new(
            CoreEngine::new(),
            CatalogLocalization::new("en-US", "en-US").unwrap(),
            FeatureSearchEngine,
            AppSettings::default(),
        )
        .with_markdown(FeatureMarkdown::default());
        app.insert_text("hello   world\r\n\r\nhello   again\r\nfoo bar foo baz")
            .unwrap();
        app.pump(true, |shell| {
            // 1. Undo/Redo state accuracy
            assert!(shell.app.can_undo());
            assert!(!shell.app.can_redo());

            // 2. Double-click word selection selects ONLY "hello", never trailing spaces or next word
            let snap = shell.app.snapshot().unwrap();
            let (s, e) = word_range_at(
                &snap,
                LineUtf16Pos {
                    line: LineIndex(0),
                    col: LineUtf16Col(2),
                },
            )
            .unwrap();
            assert_eq!((s.0, e.0), (0, 5));
            let (ws, we) = word_range_at(
                &snap,
                LineUtf16Pos {
                    line: LineIndex(0),
                    col: LineUtf16Col(9),
                },
            )
            .unwrap();
            assert_eq!((ws.0, we.0), (8, 13));

            // 3. Caret Up/Down preserves preferred horizontal X across blank line
            shell.paint().unwrap();
            let col9 = snap
                .line_utf16_to_byte(LineUtf16Pos {
                    line: LineIndex(0),
                    col: LineUtf16Col(9),
                })
                .unwrap();
            shell.app.select(Selection::caret(col9)).unwrap();
            shell.paint().unwrap();
            shell.navigate(VK_DOWN, false, false).unwrap();
            assert_eq!(
                snap.byte_to_line_utf16(shell.app.selection().active)
                    .unwrap()
                    .line
                    .0,
                1
            );
            shell.navigate(VK_DOWN, false, false).unwrap();
            let p2 = snap
                .byte_to_line_utf16(shell.app.selection().active)
                .unwrap();
            assert_eq!(p2.line.0, 2);
            assert!(
                p2.col.0 >= 7,
                "expected preserved column >= 7, got {}",
                p2.col.0
            );

            // 4. Find bar keyboard isolation + TextBox undo + invalid regex sets error flag (no modal!)
            let rev_before = shell.app.metadata().unwrap().revision;
            shell.command(SearchOpenFind).unwrap();
            shell.find.find_box.set("foo");
            shell.find.find_box.insert("X");
            assert_eq!(shell.find.find_box.text, "fooX");
            assert!(shell.find.find_box.undo());
            assert_eq!(shell.find.find_box.text, "foo");
            // Pressing F5 while Find is focused MUST NOT insert timestamp into the editor!
            shell.message(WM_KEYDOWN, WPARAM(VK_F5.0 as usize), LPARAM(0));
            assert_eq!(shell.app.metadata().unwrap().revision, rev_before);

            shell.find.regex = true;
            shell.find.find_box.set("(unclosed");
            shell.find_cache_key = None;
            shell.refresh_find_matches();
            assert!(shell.find.regex_error);
            assert!(shell.modal.is_none());
            shell.command(SearchFindNext).unwrap();
            assert!(shell.find.regex_error);
            assert!(shell.modal.is_none());

            // 5. Bounded single-pass search returns exact matches + truncation flag
            let q = SearchQuery {
                pattern: "foo".into(),
                mode: SearchMode::PlainText,
                case_sensitive: false,
                whole_word: false,
                wrap_around: false,
                direction: SearchDirection::Forward,
            };
            let (hits, trunc) = shell
                .app
                .search
                .find_bounded(&snap, &q, 1, &CancellationToken::none())
                .unwrap();
            assert_eq!(hits.len(), 1);
            assert!(trunc);

            // 6. Preview mode blocks WM_CHAR from editing hidden document
            shell.command(SearchCloseBar).unwrap();
            shell
                .command(MarkdownSetViewMode(MarkdownViewMode::Preview))
                .unwrap();
            let rev_preview = shell.app.metadata().unwrap().revision;
            shell.message(WM_CHAR, WPARAM('Z' as usize), LPARAM(0));
            assert_eq!(shell.app.metadata().unwrap().revision, rev_preview);
            shell.hide_preview();

            // 7. Pending EOL is honored on Enter before save
            shell.app.set_line_ending(LineEndingKind::Lf).unwrap();
            let len_before = shell.app.snapshot().unwrap().byte_len();
            shell.message(WM_CHAR, WPARAM('\r' as usize), LPARAM(0));
            assert_eq!(shell.app.snapshot().unwrap().byte_len(), len_before + 1);

            // 8. Select All does not jump viewport to bottom even across refresh() + paint()
            shell.app.tab_mut().top = 0;
            shell.command(EditSelectAll).unwrap();
            shell.refresh();
            shell.paint().unwrap();
            assert_eq!(shell.app.tab().top, 0);

            // 9. Find matches stay populated across viewport jumps (never dropped by old tab.top)
            shell.command(SearchOpenFind).unwrap();
            shell.find.regex = false;
            shell.find.find_box.set("hello");
            shell.find_cache_key = None;
            shell.app.tab_mut().top = 3;
            shell.refresh_find_matches();
            assert!(shell.find_matches.iter().any(|m| m.0 == 0));

            // 10. Narrow window & 15 tabs never overlap caption buttons or status bar segments
            let labels = shell.menu_labels();
            let st = shell.cached_status();
            let sc = ScrollState::default();
            let narrow = ChromeLayout::compute(
                440, 280, 96, false, false, true, 15, 14, 0, &labels, &st, &sc, false,
            );
            assert!(narrow.tab_scroll_left.w > 0.0);
            assert!(narrow.tab_scroll_right.w > 0.0);
            if narrow.new_tab_rect.w > 0.0 {
                assert!(narrow.new_tab_rect.x + narrow.new_tab_rect.w <= narrow.min_rect.x + 0.5);
            }
            if narrow.status_chars.w > 0.0 && narrow.status_zoom.w > 0.0 {
                assert!(narrow.status_chars.x + narrow.status_chars.w <= narrow.status_zoom.x);
            }
        })
        .unwrap();
    }
}

#[cfg(test)]
mod timing {
    use super::*;
    #[test]
    #[ignore = "manual, samples local dispatch through D2D EndDraw"]
    fn typing_200() {
        let mut app = UiApp::new(
            notepad_core::CoreEngine::new(),
            notepad_features::CatalogLocalization::new("en-US", "en-US").unwrap(),
            notepad_features::FeatureSearchEngine,
            AppSettings::default(),
        );
        app.settings.editor.word_wrap = false;
        app.settings.appearance.font_size_pt = 12.;
        let seed = include_str!("../../../benchmarks/fixtures/mixed.txt");
        app.insert_text(&seed.repeat(1024)).unwrap();
        assert_eq!(app.snapshot().unwrap().byte_len(), 10 * 1024 * 1024);
        app.goto_line(2).unwrap();
        let mut csv = String::from("index,utf16,elapsed_us,dispatch_us,created,width,height,dpi\n");
        app.pump(true, |shell| {
            let mut expected = shell.app.snapshot().unwrap().byte_len();
            for i in 0..200 {
                let ch = if i % 2 == 0 { 'A' } else { 'ع' };
                let start = std::time::Instant::now();
                let old = shell.view.created;
                shell.message(WM_CHAR, WPARAM(ch as usize), LPARAM(0));
                let dispatch = start.elapsed().as_micros();
                shell.paint().unwrap();
                let elapsed = start.elapsed().as_micros();
                let created = shell.view.created - old;
                expected += ch.len_utf8() as u64;
                assert_eq!(shell.app.snapshot().unwrap().byte_len(), expected);
                assert_eq!(created, 1);
                csv.push_str(&format!(
                    "{i},{},{elapsed},{dispatch},{created},{},{},{}\n",
                    ch as u32, shell.w, shell.layout.editor_rect.h as i32, shell.dpi
                ));
            }
        })
        .unwrap();
        let dir = std::env::temp_dir().join("rusty-notepad-test-profile");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("typing-ui.csv"), csv).unwrap();
    }
}
