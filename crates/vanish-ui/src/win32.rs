//! Win32 implementation of the Vanish chrome.
//!
//! All code runs on the UI thread (the thread that runs the CEF message
//! loop). Global state is guarded by short-lived mutexes; the application
//! state mutex (`UiHost`) is never held while UI state is locked.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use windows_sys::Win32::Foundation::{GetLastError, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, AlphaBlend, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    BeginPaint, BitBlt, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, ClientToScreen,
    CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection, CreateFontW, CreatePen,
    CreateSolidBrush, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, DT_CALCRECT, DT_CENTER,
    DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK,
    DeleteDC, DeleteObject, DrawTextW, Ellipse, EndPaint, FW_BOLD, FW_NORMAL, FW_SEMIBOLD,
    FillRect, GetMonitorInfoW, HBRUSH, HDC, HFONT, InvalidateRect, LineTo,
    MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, MoveToEx, OUT_DEFAULT_PRECIS,
    PAINTSTRUCT, PS_SOLID, RoundRect, SRCCOPY, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
    UpdateWindow,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, GetKeyState, SetFocus};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    GWL_STYLE, GetClientRect, GetSystemMetrics, GetWindowLongPtrW, GetWindowRect,
    GetWindowTextLengthW, GetWindowTextW, IDC_ARROW, IDI_APPLICATION, IsZoomed, LoadCursorW,
    LoadIconW, MF_CHECKED, MINMAXINFO, RegisterClassExW, SM_CXSCREEN, SM_CYSCREEN, SW_HIDE,
    SW_MAXIMIZE, SW_SHOW, SW_SHOWNA, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOZORDER,
    SendMessageW,
    SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WM_CLOSE, WM_CTLCOLOREDIT, WM_DESTROY,
    WM_DPICHANGED, WM_ERASEBKGND, WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEMOVE,
    WM_NCCREATE, WM_PAINT, WM_SIZE, WM_SYSKEYDOWN, WNDCLASSEXW, WS_CHILD, WS_CLIPCHILDREN,
    WS_CLIPSIBLINGS, WS_EX_WINDOWEDGE, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_OVERLAPPEDWINDOW,
    WS_POPUP, WS_TABSTOP, WS_VISIBLE,
};

use crate::layout::Layout;
use crate::{PanelKind, Rect, Shortcut, UiAction, UiHost, UiModel};

// ---------------------------------------------------------------------------
// Palette (COLORREF = 0x00BBGGRR)
// ---------------------------------------------------------------------------

const fn rgb(r: u32, g: u32, b: u32) -> u32 {
    r | (g << 8) | (b << 16)
}

const BG: u32 = rgb(15, 15, 20);
const TOP_BG: u32 = rgb(23, 23, 30);
const TAB_BG: u32 = rgb(18, 18, 24);
const NAV_BG: u32 = rgb(23, 23, 30);
const STATUS_BG: u32 = rgb(16, 16, 22);
const BORDER: u32 = rgb(42, 42, 54);
const TEXT: u32 = rgb(241, 241, 246);
const MUTED: u32 = rgb(160, 160, 178);
const DIM: u32 = rgb(118, 118, 138);
const ACCENT: u32 = rgb(139, 108, 255);
const ACCENT_BRIGHT: u32 = rgb(178, 154, 255);
const ACCENT_DARK: u32 = rgb(46, 38, 86);
const ACCENT_BORDER: u32 = rgb(96, 78, 190);
const HOVER: u32 = rgb(36, 36, 48);
const FIELD: u32 = rgb(32, 32, 42);
const FIELD_BORDER: u32 = rgb(52, 52, 68);
const SUCCESS: u32 = rgb(74, 222, 128);
const WARN: u32 = rgb(251, 191, 36);
const DANGER: u32 = rgb(248, 113, 113);
const DANGER_BG: u32 = rgb(58, 30, 36);
const DANGER_BORDER: u32 = rgb(122, 51, 64);
const DANGER_TEXT: u32 = rgb(255, 160, 160);
const PANEL_BG: u32 = rgb(16, 16, 22);
const SWITCH_OFF: u32 = rgb(58, 58, 76);

// Messages / control IDs
const EM_SETSEL: u32 = 0x00B1;
const ES_MULTILINE: u32 = 0x0004;
const ES_AUTOVSCROLL: u32 = 0x0040;
const WS_VSCROLL: u32 = 0x0020_0000;
const ES_WANTRETURN: u32 = 0x1000;
const WM_SETFONT: u32 = 0x0030;
#[allow(dead_code)]
#[allow(dead_code)]
mod vk {
    pub const VK_BACK: i32 = 0x08;
    pub const VK_TAB: i32 = 0x09;
    pub const VK_RETURN: i32 = 0x0D;
    pub const VK_ESCAPE: i32 = 0x1B;
    pub const VK_LEFT: i32 = 0x25;
    pub const VK_RIGHT: i32 = 0x27;
    pub const VK_F1: i32 = 0x70;
    pub const VK_F5: i32 = 0x74;
    pub const VK_F11: i32 = 0x7A;
    pub const VK_CONTROL: i32 = 0x11;
    pub const VK_MENU: i32 = 0x12;
    pub const VK_SHIFT: i32 = 0x10;
    pub const VK_OEM_COMMA: i32 = 0xBC;
    pub const VK_KEY_D: i32 = 0x44;
    pub const VK_KEY_J: i32 = 0x4A;
    pub const VK_KEY_L: i32 = 0x4C;
    pub const VK_KEY_N: i32 = 0x4E;
    pub const VK_KEY_P: i32 = 0x50;
    pub const VK_KEY_R: i32 = 0x52;
    pub const VK_KEY_T: i32 = 0x54;
    pub const VK_KEY_W: i32 = 0x57;
    pub const VK_KEY_1: i32 = 0x31;
    pub const VK_KEY_9: i32 = 0x39;
}
use vk::*;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct UiError(pub String);

impl std::fmt::Display for UiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for UiError {}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn rect_from(r: Rect) -> RECT {
    RECT {
        left: r.x,
        top: r.y,
        right: r.right(),
        bottom: r.bottom(),
    }
}

fn lparam_xy(lparam: LPARAM) -> (i32, i32) {
    let x = (lparam & 0xFFFF) as u16 as i16 as i32;
    let y = ((lparam >> 16) & 0xFFFF) as u16 as i16 as i32;
    (x, y)
}

static HOST: OnceLock<Arc<dyn UiHost>> = OnceLock::new();

fn host() -> &'static Arc<dyn UiHost> {
    HOST.get().expect("UI host not set")
}

// ---------------------------------------------------------------------------
// Fonts
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Default)]
struct Fonts {
    dpi: u32,
    normal: isize,
    bold: isize,
    small: isize,
    small_bold: isize,
    title: isize,
    big: isize,
}

static FONTS: Mutex<Fonts> = Mutex::new(Fonts {
    dpi: 0,
    normal: 0,
    bold: 0,
    small: 0,
    small_bold: 0,
    title: 0,
    big: 0,
});

unsafe fn make_font(px: f32, weight: u32, face: &str) -> isize {
    let face_w = wide(face);
    // SAFETY: all arguments are valid values; face_w is NUL-terminated.
    let h = unsafe {
        CreateFontW(
            -(px.round() as i32),
            0,
            0,
            0,
            weight as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            CLEARTYPE_QUALITY as u32,
            DEFAULT_PITCH as u32,
            face_w.as_ptr(),
        )
    };
    h as isize
}

/// Return fonts for the given DPI, recreating them when DPI changes.
fn fonts_for(dpi: u32) -> Fonts {
    let mut guard = match FONTS.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    if guard.dpi == dpi && guard.normal != 0 {
        return *guard;
    }
    let s = dpi as f32 / 96.0;
    // SAFETY: deleting previously created fonts is valid on the UI thread.
    unsafe {
        for h in [
            guard.normal,
            guard.bold,
            guard.small,
            guard.small_bold,
            guard.title,
            guard.big,
        ] {
            if h != 0 {
                DeleteObject(h as _);
            }
        }
    }
    *guard = Fonts {
        dpi,
        // SAFETY: make_font only calls CreateFontW with valid arguments.
        normal: unsafe { make_font(13.5 * s, FW_NORMAL, "Segoe UI") },
        bold: unsafe { make_font(13.5 * s, FW_SEMIBOLD, "Segoe UI") },
        small: unsafe { make_font(11.5 * s, FW_NORMAL, "Segoe UI") },
        small_bold: unsafe { make_font(11.5 * s, FW_SEMIBOLD, "Segoe UI") },
        title: unsafe { make_font(21.0 * s, FW_BOLD, "Segoe UI") },
        big: unsafe { make_font(30.0 * s, FW_BOLD, "Segoe UI") },
    };
    *guard
}

fn scale_of(hwnd: HWND) -> f32 {
    // SAFETY: hwnd is a valid window handle on this thread.
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    (if dpi == 0 { 96 } else { dpi }) as f32 / 96.0
}

/// Window state saved while the main window is in borderless fullscreen.
struct SavedWindow {
    style: isize,
    rect: RECT,
    maximized: bool,
}

static FULLSCREEN: AtomicBool = AtomicBool::new(false);
static SAVED_WINDOW: Mutex<Option<SavedWindow>> = Mutex::new(None);

// ---------------------------------------------------------------------------
// Shared UI state
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Default)]
struct UiShared {
    main: isize,
    content: isize,
    edit: isize,
    panel: isize,
    panel_edit: isize,
    panel_kind: u8,
    content_rect: Rect,
    edit_rect: Rect,
    hover: Option<i32>,
}

static UI: Mutex<UiShared> = Mutex::new(UiShared {
    main: 0,
    content: 0,
    edit: 0,
    panel: 0,
    panel_edit: 0,
    panel_kind: 0,
    content_rect: Rect {
        x: 0,
        y: 0,
        w: 0,
        h: 0,
    },
    edit_rect: Rect {
        x: 0,
        y: 0,
        w: 0,
        h: 0,
    },
    hover: None,
});

fn ui() -> UiShared {
    match UI.lock() {
        Ok(g) => *g,
        Err(p) => *p.into_inner(),
    }
}

fn update_ui(f: impl FnOnce(&mut UiShared)) {
    let mut guard = match UI.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    f(&mut guard);
}

// ---------------------------------------------------------------------------
// GDI drawing primitives
// ---------------------------------------------------------------------------

struct DrawCtx {
    hdc: HDC,
    fonts: Fonts,
    scale: f32,
}

impl DrawCtx {
    fn px(&self, v: f32) -> i32 {
        (v * self.scale).round() as i32
    }

    fn fill(&self, r: Rect, color: u32) {
        if r.w <= 0 || r.h <= 0 {
            return;
        }
        let mut rr = rect_from(r);
        // SAFETY: valid DC, rect and newly created brush.
        unsafe {
            let brush = CreateSolidBrush(color);
            FillRect(self.hdc, &mut rr, brush as HBRUSH);
            DeleteObject(brush as _);
        }
    }

    fn rounded(&self, r: Rect, radius: i32, fill: Option<u32>, border: Option<(u32, i32)>) {
        if r.w <= 0 || r.h <= 0 {
            return;
        }
        // SAFETY: all GDI objects are created and restored within the call.
        unsafe {
            let brush = match fill {
                Some(c) => CreateSolidBrush(c),
                None => CreateSolidBrush(rgb(0, 0, 0)), // replaced by NULL brush below
            };
            let brush_to_use = if fill.is_some() {
                brush
            } else {
                DeleteObject(brush as _);
                std::ptr::null_mut()
            };
            let (pen, border_to_use) = match border {
                Some((c, w)) => {
                    let p = CreatePen(PS_SOLID, w, c);
                    (p, p)
                }
                None => (std::ptr::null_mut(), std::ptr::null_mut()),
            };
            let old_brush = SelectObject(self.hdc, brush_to_use);
            let old_pen = SelectObject(self.hdc, border_to_use);
            RoundRect(
                self.hdc,
                r.x,
                r.y,
                r.right(),
                r.bottom(),
                radius * 2,
                radius * 2,
            );
            SelectObject(self.hdc, old_brush);
            SelectObject(self.hdc, old_pen);
            if !brush_to_use.is_null() {
                DeleteObject(brush_to_use);
            }
            if !pen.is_null() {
                DeleteObject(pen);
            }
        }
    }

    fn line(&self, x1: i32, y1: i32, x2: i32, y2: i32, color: u32, width: i32) {
        // SAFETY: valid DC; pen restored afterwards.
        unsafe {
            let pen = CreatePen(PS_SOLID, width.max(1), color);
            let old = SelectObject(self.hdc, pen);
            MoveToEx(self.hdc, x1, y1, std::ptr::null_mut());
            LineTo(self.hdc, x2, y2);
            SelectObject(self.hdc, old);
            DeleteObject(pen);
        }
    }

    fn dot(&self, cx: i32, cy: i32, radius: i32, color: u32) {
        // SAFETY: valid DC; objects restored.
        unsafe {
            let brush = CreateSolidBrush(color);
            let pen = CreatePen(PS_SOLID, 1, color);
            let ob = SelectObject(self.hdc, brush);
            let op = SelectObject(self.hdc, pen);
            Ellipse(self.hdc, cx - radius, cy - radius, cx + radius, cy + radius);
            SelectObject(self.hdc, ob);
            SelectObject(self.hdc, op);
            DeleteObject(brush);
            DeleteObject(pen);
        }
    }

    fn text(&self, text: &str, r: Rect, color: u32, font: HFONT, flags: u32) {
        if text.is_empty() || r.w <= 0 || r.h <= 0 {
            return;
        }
        let w = wide(text);
        let mut rr = rect_from(r);
        // SAFETY: w is a valid UTF-16 buffer; rr is a valid RECT.
        unsafe {
            let old = SelectObject(self.hdc, font as _);
            SetBkMode(self.hdc, TRANSPARENT as i32);
            SetTextColor(self.hdc, color);
            DrawTextW(
                self.hdc,
                w.as_ptr(),
                (w.len() - 1) as i32,
                &mut rr,
                flags | DT_NOPREFIX,
            );
            SelectObject(self.hdc, old);
        }
    }

    fn text_height(&self, text: &str, width: i32, font: HFONT, flags: u32) -> i32 {
        let w = wide(text);
        let mut rr = RECT {
            left: 0,
            top: 0,
            right: width.max(1),
            bottom: 0,
        };
        // SAFETY: valid DC and buffers.
        unsafe {
            let old = SelectObject(self.hdc, font as _);
            DrawTextW(
                self.hdc,
                w.as_ptr(),
                (w.len() - 1) as i32,
                &mut rr,
                flags | DT_NOPREFIX | DT_CALCRECT,
            );
            SelectObject(self.hdc, old);
        }
        rr.bottom - rr.top
    }

    fn text_width(&self, text: &str, font: HFONT) -> i32 {
        let w = wide(text);
        let mut rr = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: valid DC and buffers.
        unsafe {
            let old = SelectObject(self.hdc, font as _);
            DrawTextW(
                self.hdc,
                w.as_ptr(),
                (w.len() - 1) as i32,
                &mut rr,
                DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
            );
            SelectObject(self.hdc, old);
        }
        rr.right - rr.left
    }
}

fn model_snapshot() -> UiModel {
    HOST.get().map(|h| h.snapshot()).unwrap_or_default()
}

fn layout_for(hwnd: HWND, model: &UiModel) -> (Layout, i32, i32) {
    // SAFETY: valid window handle.
    let mut rc = RECT::default();
    unsafe { GetClientRect(hwnd, &mut rc) };
    let w = rc.right - rc.left;
    let h = rc.bottom - rc.top;
    let s = scale_of(hwnd);
    (crate::layout::compute(w, h, s, model), w, h)
}

fn action_id(a: &UiAction) -> i32 {
    // Small stable id used only for hover tracking.
    match a {
        UiAction::SelectSession(i) => 1000 + *i as i32,
        UiAction::SelectTab(i) => 2000 + *i as i32,
        UiAction::CloseTab(i) => 3000 + *i as i32,
        UiAction::NewSession => 1,
        UiAction::OpenSettings => 2,
        UiAction::OpenDownloads => 3,
        UiAction::OpenPermissions => 4,
        UiAction::OpenAbout => 5,
        UiAction::DestroyAll => 6,
        UiAction::NewTab => 7,
        UiAction::Back => 8,
        UiAction::Forward => 9,
        UiAction::Reload => 10,
        UiAction::Stop => 11,
        UiAction::CloseAndDestroy => 12,
        UiAction::RetryCleanup => 13,
        UiAction::ToggleAllowlist => 14,
        UiAction::ClosePanel => 15,
        UiAction::SearchEngine => 16,
        UiAction::SetSearchEngine(_) => 17,
    }
}

// ---------------------------------------------------------------------------
// Chrome painting
// ---------------------------------------------------------------------------

/// 256x256 top-down BGRA pixels of the Vanish logo mark (transparent PNG
/// converted at build asset time).
const LOGO_PIXELS: &[u8] = include_bytes!("../assets/logo256.bgra");
const LOGO_DIM: i32 = 256;

static LOGO_BMP: Mutex<isize> = Mutex::new(0);

/// Create (once) the 32-bit DIB that holds the Vanish logo.
fn logo_bitmap() -> isize {
    let mut guard = match LOGO_BMP.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    if *guard != 0 {
        return *guard;
    }
    if LOGO_PIXELS.len() != (LOGO_DIM * LOGO_DIM * 4) as usize {
        return 0;
    }
    // SAFETY: valid BITMAPINFO and pixel buffer; the DIB owns its memory.
    unsafe {
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: LOGO_DIM,
            biHeight: -LOGO_DIM,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let bmp = CreateDIBSection(
            std::ptr::null_mut(),
            &bmi,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );
        if bmp.is_null() || bits.is_null() {
            return 0;
        }
        std::ptr::copy_nonoverlapping(LOGO_PIXELS.as_ptr(), bits as *mut u8, LOGO_PIXELS.len());
        *guard = bmp as isize;
        *guard
    }
}

fn draw_logo(d: &DrawCtx, x: i32, y: i32, size: i32) {
    let bmp = logo_bitmap();
    if bmp == 0 || size <= 0 {
        return;
    }
    // SAFETY: valid DCs and bitmap; GDI objects are restored before return.
    unsafe {
        let mem = CreateCompatibleDC(d.hdc);
        if mem.is_null() {
            return;
        }
        let old = SelectObject(mem, bmp as _);
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        AlphaBlend(
            d.hdc, x, y, size, size, mem, 0, 0, LOGO_DIM, LOGO_DIM, blend,
        );
        SelectObject(mem, old);
        DeleteDC(mem);
    }
}

fn paint_main(hwnd: HWND) {
    let model = model_snapshot();
    let (layout, w, h) = layout_for(hwnd, &model);
    if w <= 0 || h <= 0 {
        return;
    }
    let hover = ui().hover;
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    let fonts = fonts_for(dpi);

    // SAFETY: BeginPaint/EndPaint bracket all drawing on this DC.
    unsafe {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let hdc = BeginPaint(hwnd, &mut ps);
        if hdc.is_null() {
            return;
        }
        // Fullscreen: the content window covers the whole client area, so the
        // chrome must not paint over it (or flash through any gap).
        if FULLSCREEN.load(Ordering::SeqCst) {
            EndPaint(hwnd, &ps);
            return;
        }
        let mem = CreateCompatibleDC(hdc);
        let bmp = CreateCompatibleBitmap(hdc, w, h);
        let old_bmp = SelectObject(mem, bmp);
        let d = DrawCtx {
            hdc: mem,
            fonts,
            scale: layout.scale,
        };
        draw_main_frame(&d, hwnd, w, h, &model, &layout, hover);
        BitBlt(hdc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
        SelectObject(mem, old_bmp);
        DeleteObject(bmp);
        DeleteDC(mem);
        EndPaint(hwnd, &ps);
    }
}

fn draw_main_frame(
    d: &DrawCtx,
    hwnd: HWND,
    w: i32,
    h: i32,
    model: &UiModel,
    layout: &Layout,
    hover: Option<i32>,
) {
    d.fill(Rect::new(0, 0, w, h), BG);

    // ---- Top bar ----------------------------------------------------------
    d.fill(layout.top_bar, TOP_BG);
    let logo_size = d.px(24.0);
    draw_logo(d, d.px(14.0), (layout.top_bar.h - logo_size) / 2, logo_size);
    d.text(
        "Vanish",
        Rect::new(d.px(46.0), 0, d.px(60.0), layout.top_bar.h),
        TEXT,
        d.fonts.bold as HFONT,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );

    // Session pills.
    for (i, session) in model.sessions.iter().enumerate() {
        let Some(hit) = layout
            .hits
            .iter()
            .find(|h| h.action == UiAction::SelectSession(i))
        else {
            continue;
        };
        let r = hit.rect;
        let is_hover = hover == Some(action_id(&hit.action));
        if session.active {
            d.rounded(r, r.h / 2, Some(ACCENT_DARK), Some((ACCENT, 1)));
        } else {
            d.rounded(
                r,
                r.h / 2,
                Some(if is_hover { HOVER } else { rgb(30, 30, 40) }),
                Some((if is_hover { ACCENT_BORDER } else { BORDER }, 1)),
            );
        }
        let dot_color = if session.failed {
            DANGER
        } else if session.active {
            SUCCESS
        } else {
            DIM
        };
        let dot_r = d.px(4.0);
        d.dot(r.x + d.px(14.0), r.y + r.h / 2, dot_r, dot_color);
        let label_color = if session.active { TEXT } else { MUTED };
        d.text(
            &session.label,
            Rect::new(r.x + d.px(24.0), r.y, r.w - d.px(30.0), r.h),
            label_color,
            if session.active {
                d.fonts.bold as HFONT
            } else {
                d.fonts.normal as HFONT
            },
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
    }

    // Top bar buttons. "New Session" draws its own plus glyph.
    draw_top_button(
        d,
        layout,
        &UiAction::NewSession,
        "New Session",
        ACCENT_BRIGHT,
        true,
        hover,
        false,
    );
    draw_top_button(
        d,
        layout,
        &UiAction::OpenSettings,
        "Settings",
        MUTED,
        false,
        hover,
        false,
    );
    let downloads = if model.downloads_active > 0 {
        format!("Downloads {}*", model.downloads_total)
    } else if model.downloads_total > 0 {
        format!("Downloads {}", model.downloads_total)
    } else {
        "Downloads".to_string()
    };
    draw_top_button(
        d,
        layout,
        &UiAction::OpenDownloads,
        &downloads,
        MUTED,
        false,
        hover,
        false,
    );
    draw_top_button(
        d,
        layout,
        &UiAction::DestroyAll,
        "Destroy All",
        DANGER,
        false,
        hover,
        false,
    );
    d.line(
        0,
        layout.top_bar.bottom() - 1,
        w,
        layout.top_bar.bottom() - 1,
        BORDER,
        1,
    );

    // ---- Tab bar ----------------------------------------------------------
    d.fill(layout.tab_bar, TAB_BG);
    for (i, tab) in model.tabs.iter().enumerate() {
        let Some(hit) = layout
            .hits
            .iter()
            .find(|h| h.action == UiAction::SelectTab(i))
        else {
            continue;
        };
        let r = hit.rect;
        let is_hover = hover == Some(action_id(&hit.action));
        if tab.active {
            // Active tab joins the toolbar below it, like a modern browser.
            d.rounded(r, d.px(9.0), Some(NAV_BG), Some((BORDER, 1)));
        } else if is_hover {
            d.rounded(r, d.px(9.0), Some(HOVER), None);
        }
        let mut text_x = r.x + d.px(10.0);
        if tab.loading {
            d.dot(r.x + d.px(12.0), r.y + r.h / 2, d.px(3.0), ACCENT);
            text_x = r.x + d.px(22.0);
        }
        d.text(
            &tab.title,
            Rect::new(text_x, r.y, r.right() - d.px(28.0) - text_x, r.h),
            if tab.active { TEXT } else { MUTED },
            if tab.active {
                d.fonts.normal as HFONT
            } else {
                d.fonts.small as HFONT
            },
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
        if let Some(close) = layout
            .hits
            .iter()
            .find(|h| h.action == UiAction::CloseTab(i))
        {
            let cr = close.rect;
            let cx = cr.x + cr.w / 2;
            let cy = cr.y + cr.h / 2;
            let k = d.px(4.0);
            let c = if hover == Some(action_id(&close.action)) {
                DANGER
            } else {
                DIM
            };
            d.line(cx - k, cy - k, cx + k, cy + k, c, d.px(1.4));
            d.line(cx - k, cy + k, cx + k, cy - k, c, d.px(1.4));
        }
    }
    if let Some(new_tab) = layout.hits.iter().find(|h| h.action == UiAction::NewTab) {
        let r = new_tab.rect;
        if hover == Some(action_id(&UiAction::NewTab)) {
            d.rounded(r, d.px(7.0), Some(HOVER), None);
        }
        let cx = r.x + r.w / 2;
        let cy = r.y + r.h / 2;
        let k = d.px(5.0);
        d.line(cx - k, cy, cx + k, cy, MUTED, d.px(1.6));
        d.line(cx, cy - k, cx, cy + k, MUTED, d.px(1.6));
    }
    // ---- Nav bar ----------------------------------------------------------
    d.fill(layout.nav_bar, NAV_BG);
    draw_nav_button(
        d,
        layout,
        &UiAction::Back,
        model.can_back,
        hover,
        NavGlyph::Back,
    );
    draw_nav_button(
        d,
        layout,
        &UiAction::Forward,
        model.can_forward,
        hover,
        NavGlyph::Forward,
    );
    draw_nav_button(
        d,
        layout,
        if model.is_loading {
            &UiAction::Stop
        } else {
            &UiAction::Reload
        },
        true,
        hover,
        if model.is_loading {
            NavGlyph::Stop
        } else {
            NavGlyph::Reload
        },
    );
    // Search engine picker pill (opens a menu of engines on click).
    if let Some(hit) = layout
        .hits
        .iter()
        .find(|h| h.action == UiAction::SearchEngine)
    {
        let r = hit.rect;
        let is_hover = hover == Some(action_id(&hit.action));
        d.rounded(
            r,
            d.px(9.0),
            Some(if is_hover {
                rgb(38, 34, 62)
            } else {
                rgb(30, 30, 42)
            }),
            Some((
                if is_hover {
                    ACCENT_BORDER
                } else {
                    FIELD_BORDER
                },
                1,
            )),
        );
        let name = if model.search_engine.is_empty() {
            "Search"
        } else {
            model.search_engine.as_str()
        };
        d.text(
            name,
            Rect::new(r.x + d.px(12.0), r.y, r.w - d.px(34.0), r.h),
            if is_hover { TEXT } else { ACCENT_BRIGHT },
            d.fonts.small_bold as HFONT,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
        // Down chevron at the right of the pill.
        let cx = r.right() - d.px(15.0);
        let cy = r.y + r.h / 2;
        let k = d.px(4.0);
        d.line(cx - k, cy - k / 2, cx, cy + k / 2, MUTED, d.px(1.6));
        d.line(cx, cy + k / 2, cx + k, cy - k / 2, MUTED, d.px(1.6));
    }
    // Address field background (the EDIT control sits inside this pill).
    let e = layout.address_edit;
    d.rounded(e, e.h / 2, Some(FIELD), Some((FIELD_BORDER, 1)));
    // Small lock glyph at the left inside the address pill.
    let lx = e.x + d.px(14.0);
    let ly = e.y + e.h / 2;
    d.rounded(
        Rect::new(lx - d.px(4.0), ly - d.px(1.0), d.px(8.0), d.px(7.0)),
        d.px(1.5),
        Some(DIM),
        None,
    );
    d.rounded(
        Rect::new(lx - d.px(2.5), ly - d.px(5.0), d.px(5.0), d.px(6.0)),
        d.px(2.5),
        None,
        Some((DIM, 1)),
    );
    d.line(
        0,
        layout.nav_bar.bottom() - 1,
        w,
        layout.nav_bar.bottom() - 1,
        BORDER,
        1,
    );

    // ---- Status bar -------------------------------------------------------
    let sb = layout.status_bar;
    d.fill(sb, STATUS_BG);
    d.line(0, sb.y, w, sb.y, BORDER, 1);
    let (dot_color, prot_label) = if !model.protection_on {
        (DANGER, "Protection off")
    } else if model.lists_loaded {
        (SUCCESS, "Protection on")
    } else {
        (WARN, "Protection on - filters loading")
    };
    let cy = sb.y + sb.h / 2;
    d.dot(d.px(18.0), cy, d.px(4.0), dot_color);
    let mut left_x = d.px(28.0);
    let prot_w = d.text_width(prot_label, d.fonts.small_bold as HFONT);
    d.text(
        prot_label,
        Rect::new(left_x, sb.y, prot_w + 4, sb.h),
        if model.protection_on {
            TEXT
        } else {
            DANGER_TEXT
        },
        d.fonts.small_bold as HFONT,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    left_x += prot_w + d.px(10.0);
    let counters = format!(
        "Ads blocked {}  ·  Trackers blocked {}",
        model.ads_blocked, model.trackers_blocked
    );
    let counters_w = d.text_width(&counters, d.fonts.small as HFONT);
    d.text(
        &counters,
        Rect::new(left_x, sb.y, counters_w + 4, sb.h),
        MUTED,
        d.fonts.small as HFONT,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    left_x += counters_w + d.px(14.0);

    // Middle session info and transient status text.
    let middle_right = layout
        .hits
        .iter()
        .filter(|h| {
            matches!(
                h.action,
                UiAction::CloseAndDestroy | UiAction::RetryCleanup | UiAction::ToggleAllowlist
            )
        })
        .map(|h| h.rect.x)
        .min()
        .unwrap_or(w - d.px(8.0));
    let session_info = if model.has_active_session {
        format!(
            "Session: {} — {}",
            model.active_session_label, model.active_session_state
        )
    } else {
        "No active session".to_string()
    };
    let info_w = d.text_width(&session_info, d.fonts.small as HFONT);
    let info_x = ((left_x + middle_right - info_w) / 2).max(left_x);
    d.text(
        &session_info,
        Rect::new(info_x, sb.y, middle_right - info_x - 4, sb.h),
        if model.cleanup_in_progress {
            WARN
        } else {
            MUTED
        },
        d.fonts.small as HFONT,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );
    if !model.status_text.is_empty() {
        let tw = d.text_width(&model.status_text, d.fonts.small_bold as HFONT);
        let tx = (info_x - tw - d.px(12.0)).max(left_x);
        if tx > left_x + d.px(20.0) {
            d.text(
                &model.status_text,
                Rect::new(tx, sb.y, tw + 4, sb.h),
                ACCENT_BRIGHT,
                d.fonts.small_bold as HFONT,
                DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
            );
        }
    }

    // Status bar buttons.
    if let Some(hit) = layout
        .hits
        .iter()
        .find(|h| h.action == UiAction::ToggleAllowlist)
    {
        let label = if model.site_allowlisted {
            "Allowed for session"
        } else {
            "Allowlist site"
        };
        let active = model.site_allowlisted;
        draw_pill_button(
            d,
            hit.rect,
            label,
            active,
            hover == Some(action_id(&hit.action)),
            ACCENT_BRIGHT,
        );
    }
    if let Some(hit) = layout
        .hits
        .iter()
        .find(|h| h.action == UiAction::RetryCleanup)
    {
        draw_pill_button(
            d,
            hit.rect,
            "Retry cleanup",
            true,
            hover == Some(action_id(&hit.action)),
            WARN,
        );
    }
    if let Some(hit) = layout
        .hits
        .iter()
        .find(|h| h.action == UiAction::CloseAndDestroy)
    {
        let r = hit.rect;
        let is_hover = hover == Some(action_id(&hit.action));
        d.rounded(
            r,
            d.px(6.0),
            Some(if is_hover { rgb(84, 38, 46) } else { DANGER_BG }),
            Some((DANGER_BORDER, 1)),
        );
        d.text(
            "Close & Destroy",
            r,
            DANGER_TEXT,
            d.fonts.small_bold as HFONT,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
    }
    if model.cleanup_in_progress {
        let label = if model.status_text.is_empty() {
            "Destroying…"
        } else {
            model.status_text.as_str()
        };
        let tw = d.text_width(label, d.fonts.small_bold as HFONT);
        d.text(
            label,
            Rect::new(w - tw - d.px(16.0), sb.y, tw + 4, sb.h),
            WARN,
            d.fonts.small_bold as HFONT,
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
        );
    }

    // Keep the EDIT control in sync with the layout (WM_SIZE also does this,
    // but layout can change without a resize, e.g. new buttons appearing).
    // Only call SetWindowPos when the rect actually changed.
    let shared = ui();
    let edit = shared.edit;
    if edit != 0 {
        let er = layout.address_edit;
        let inner = Rect::new(
            er.x + d.px(26.0),
            er.y + d.px(5.0),
            (er.w - d.px(40.0)).max(10),
            (er.h - d.px(10.0)).max(10),
        );
        if inner != shared.edit_rect {
            update_ui(|u| u.edit_rect = inner);
            unsafe {
                SetWindowPos(
                    edit as HWND,
                    std::ptr::null_mut(),
                    inner.x,
                    inner.y,
                    inner.w,
                    inner.h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
    }
    let _ = hwnd;
}

#[derive(Clone, Copy)]
enum NavGlyph {
    Back,
    Forward,
    Reload,
    Stop,
}

fn draw_top_button(
    d: &DrawCtx,
    layout: &Layout,
    action: &UiAction,
    label: &str,
    color: u32,
    accent_outline: bool,
    hover: Option<i32>,
    _primary: bool,
) {
    let Some(hit) = layout.hits.iter().find(|h| h.action == *action) else {
        return;
    };
    let r = hit.rect;
    let is_hover = hover == Some(action_id(action));
    if accent_outline {
        d.rounded(
            r,
            d.px(8.0),
            Some(if is_hover {
                ACCENT_DARK
            } else {
                rgb(26, 23, 44)
            }),
            Some((ACCENT_BORDER, 1)),
        );
    } else if is_hover {
        d.rounded(r, d.px(8.0), Some(HOVER), None);
    }
    let text_color = if action == &UiAction::OpenDownloads && label.ends_with('*') {
        ACCENT_BRIGHT
    } else if is_hover {
        if *action == UiAction::DestroyAll {
            DANGER_TEXT
        } else {
            TEXT
        }
    } else {
        color
    };
    if accent_outline {
        // "+" glyph then label.
        let cx = r.x + d.px(16.0);
        let cy = r.y + r.h / 2;
        let k = d.px(4.0);
        d.line(cx - k, cy, cx + k, cy, text_color, d.px(1.5));
        d.line(cx, cy - k, cx, cy + k, text_color, d.px(1.5));
        d.text(
            label,
            Rect::new(r.x + d.px(26.0), r.y, r.w - d.px(30.0), r.h),
            text_color,
            d.fonts.normal as HFONT,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
    } else {
        d.text(
            label,
            Rect::new(r.x + d.px(4.0), r.y, r.w - d.px(8.0), r.h),
            text_color,
            d.fonts.normal as HFONT,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
    }
}

fn draw_pill_button(d: &DrawCtx, r: Rect, label: &str, active: bool, is_hover: bool, color: u32) {
    d.rounded(
        r,
        d.px(6.0),
        Some(if active {
            if is_hover {
                ACCENT_DARK
            } else {
                rgb(34, 29, 62)
            }
        } else if is_hover {
            HOVER
        } else {
            rgb(26, 26, 36)
        }),
        Some((if active { ACCENT_BORDER } else { BORDER }, 1)),
    );
    d.text(
        label,
        r,
        if active { color } else { DANGER_TEXT },
        d.fonts.small_bold as HFONT,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );
}

fn draw_nav_button(
    d: &DrawCtx,
    layout: &Layout,
    action: &UiAction,
    enabled: bool,
    hover: Option<i32>,
    glyph: NavGlyph,
) {
    let Some(hit) = layout.hits.iter().find(|h| h.action == *action) else {
        return;
    };
    let r = hit.rect;
    let is_hover = hover == Some(action_id(action));
    if is_hover && enabled {
        d.rounded(r, d.px(8.0), Some(HOVER), None);
    }
    let color = if enabled { TEXT } else { rgb(66, 66, 84) };
    let cx = r.x + r.w / 2;
    let cy = r.y + r.h / 2;
    let k = d.px(6.0);
    let lw = d.px(1.8);
    match glyph {
        NavGlyph::Back => {
            d.line(
                cx + k - d.px(1.0),
                cy - k,
                cx - k + d.px(2.0),
                cy,
                color,
                lw,
            );
            d.line(
                cx - k + d.px(2.0),
                cy,
                cx + k - d.px(1.0),
                cy + k,
                color,
                lw,
            );
            d.line(cx - k + d.px(2.5), cy, cx + k + d.px(2.0), cy, color, lw);
        }
        NavGlyph::Forward => {
            d.line(
                cx - k + d.px(1.0),
                cy - k,
                cx + k - d.px(2.0),
                cy,
                color,
                lw,
            );
            d.line(
                cx + k - d.px(2.0),
                cy,
                cx - k + d.px(1.0),
                cy + k,
                color,
                lw,
            );
            d.line(cx + k - d.px(2.5), cy, cx - k - d.px(2.0), cy, color, lw);
        }
        NavGlyph::Reload => {
            // Circular arc approximated with short segments.
            let rad = d.px(6.0);
            let mut prev: Option<(i32, i32)> = None;
            for step in 0..=26 {
                let t = -std::f32::consts::FRAC_PI_2
                    + 0.35
                    + step as f32 * (std::f32::consts::PI * 1.72 / 26.0);
                let px = cx + (rad as f32 * t.cos()) as i32;
                let py = cy + (rad as f32 * t.sin()) as i32;
                if let Some((ox, oy)) = prev {
                    d.line(ox, oy, px, py, color, lw);
                }
                prev = Some((px, py));
            }
            // Arrow head at the arc end.
            let end = -std::f32::consts::FRAC_PI_2 + 0.35 + std::f32::consts::PI * 1.72;
            let ex = cx + (rad as f32 * end.cos()) as i32;
            let ey = cy + (rad as f32 * end.sin()) as i32;
            d.line(ex, ey, ex + d.px(4.0), ey - d.px(1.0), color, lw);
            d.line(ex, ey, ex + d.px(1.0), ey + d.px(4.0), color, lw);
        }
        NavGlyph::Stop => {
            let k = d.px(5.0);
            d.line(cx - k, cy - k, cx + k, cy + k, color, lw);
            d.line(cx - k, cy + k, cx + k, cy - k, color, lw);
        }
    }
}

// ---------------------------------------------------------------------------
// Content window painting (empty state etc.)
// ---------------------------------------------------------------------------

fn paint_content(hwnd: HWND) {
    let model = model_snapshot();
    let (layout, w, h) = layout_for(hwnd, &model);
    if w <= 0 || h <= 0 {
        return;
    }
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    let fonts = fonts_for(dpi);
    // SAFETY: standard BeginPaint usage.
    unsafe {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let hdc = BeginPaint(hwnd, &mut ps);
        if hdc.is_null() {
            return;
        }
        let mem = CreateCompatibleDC(hdc);
        let bmp = CreateCompatibleBitmap(hdc, w, h);
        let old = SelectObject(mem, bmp);
        let d = DrawCtx {
            hdc: mem,
            fonts,
            scale: layout.scale,
        };
        d.fill(Rect::new(0, 0, w, h), BG);
        if model.empty_state {
            draw_empty_state(&d, h, w, &model, &layout);
        } else if !model.has_active_session || model.active_session_state == "Creating" {
            d.text(
                "Creating a clean session…",
                Rect::new(0, 0, w, h),
                MUTED,
                d.fonts.normal as HFONT,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        } else if model.cleanup_in_progress {
            d.text(
                "Destroying session and verifying cleanup…",
                Rect::new(0, 0, w, h),
                WARN,
                d.fonts.normal as HFONT,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        } else if !model.error_text.is_empty() {
            let cx = w / 2;
            let cy = h / 2;
            let px = |v: f32| d.px(v);
            d.text(
                "This page could not be loaded.",
                Rect::new(0, cy - px(64.0), w, px(30.0)),
                TEXT,
                d.fonts.bold as HFONT,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            d.text(
                &model.error_text,
                Rect::new(cx - px(280.0), cy - px(26.0), px(560.0), px(80.0)),
                MUTED,
                d.fonts.normal as HFONT,
                DT_CENTER | DT_WORDBREAK,
            );
            d.text(
                "Press F5 or click Reload to try again.",
                Rect::new(0, cy + px(64.0), w, px(24.0)),
                ACCENT_BRIGHT,
                d.fonts.normal as HFONT,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        }
        BitBlt(hdc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
        SelectObject(mem, old);
        DeleteObject(bmp);
        DeleteDC(mem);
        EndPaint(hwnd, &ps);
    }
}

fn draw_empty_state(d: &DrawCtx, h: i32, w: i32, model: &UiModel, layout: &Layout) {
    let cx = w / 2;
    let cy = h / 2;
    let logo = d.px(80.0);
    draw_logo(d, cx - logo / 2, cy - d.px(170.0), logo);
    d.text(
        "Vanish",
        Rect::new(0, cy - d.px(74.0), w, d.px(46.0)),
        TEXT,
        d.fonts.big as HFONT,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );
    d.text(
        "Nothing stays. Nothing follows.",
        Rect::new(0, cy - d.px(26.0), w, d.px(24.0)),
        ACCENT_BRIGHT,
        d.fonts.normal as HFONT,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );
    let mut msg = String::from(
        "Start a private session to browse. Each session keeps its own data in memory, and closing it deletes everything.",
    );
    if model.retry_available {
        msg = String::from(
            "Cleanup incomplete: some session files could not be deleted yet. Close other programs that may use them, then choose Retry cleanup.",
        );
    }
    d.text(
        &msg,
        Rect::new(cx - d.px(270.0), cy + d.px(6.0), d.px(540.0), d.px(52.0)),
        MUTED,
        d.fonts.normal as HFONT,
        DT_CENTER | DT_WORDBREAK,
    );
    // Short feature line under the message.
    d.text(
        "Sandbox on  ·  Certificate checks on  ·  No telemetry",
        Rect::new(0, cy + d.px(64.0), w, d.px(20.0)),
        DIM,
        d.fonts.small as HFONT,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );
    if let Some(b) = layout.empty_button {
        d.rounded(b, d.px(12.0), Some(ACCENT), None);
        d.text(
            "New Session",
            b,
            rgb(255, 255, 255),
            d.fonts.bold as HFONT,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
    }
}

// ---------------------------------------------------------------------------
// Panel window
// ---------------------------------------------------------------------------

static PANEL_HITS: Mutex<Vec<(Rect, usize)>> = Mutex::new(Vec::new());
static PANEL_EDIT_RECT: Mutex<Rect> = Mutex::new(Rect {
    x: 0,
    y: 0,
    w: 0,
    h: 0,
});

fn panel_kind() -> Option<PanelKind> {
    PanelKind::from_u8(ui().panel_kind)
}

fn panel_edit_text() -> Option<String> {
    let edit = ui().panel_edit;
    if edit == 0 {
        return None;
    }
    unsafe { read_window_text(edit as HWND) }
}

unsafe fn read_window_text(hwnd: HWND) -> Option<String> {
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    if len <= 0 {
        return Some(String::new());
    }
    let mut buf = vec![0u16; (len + 1) as usize];
    let n = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if n < 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..n as usize]))
}

fn paint_panel(hwnd: HWND) {
    let Some(kind) = panel_kind() else {
        return;
    };
    let view = host().panel_view(kind);
    let (w, h, s) = {
        let mut rc = RECT::default();
        unsafe { GetClientRect(hwnd, &mut rc) };
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
        (rc.right - rc.left, rc.bottom - rc.top, dpi as f32 / 96.0)
    };
    if w <= 0 || h <= 0 {
        return;
    }
    let fonts = fonts_for(unsafe { GetDpiForWindow(hwnd) }.max(96));
    let mut hits: Vec<(Rect, usize)> = Vec::new();
    // SAFETY: standard BeginPaint usage.
    unsafe {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let hdc = BeginPaint(hwnd, &mut ps);
        if hdc.is_null() {
            return;
        }
        let mem = CreateCompatibleDC(hdc);
        let bmp = CreateCompatibleBitmap(hdc, w, h);
        let old = SelectObject(mem, bmp);
        let d = DrawCtx {
            hdc: mem,
            fonts,
            scale: s,
        };
        let px = |v: f32| (v * s).round() as i32;
        d.fill(Rect::new(0, 0, w, h), PANEL_BG);
        let pad = px(26.0);
        let mut y = px(20.0);
        d.text(
            kind.title(),
            Rect::new(pad, y, w - pad * 2, px(34.0)),
            TEXT,
            d.fonts.title as HFONT,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );
        y += px(40.0);
        d.line(pad, y, w - pad, y, BORDER, 1);
        y += px(14.0);

        let content_right = w - pad;
        let content_w = content_right - pad;
        let footer_h = if view.footer.is_empty() {
            0
        } else {
            d.text_height(
                &view.footer,
                content_w,
                d.fonts.small as HFONT,
                DT_WORDBREAK,
            ) + px(10.0)
        };
        // Reserve room for the edit box at the bottom if present.
        let edit_area_h = if view.edit.is_some() {
            px(24.0) + px(112.0) + px(20.0)
        } else {
            0
        };
        let list_bottom = h - pad - footer_h - edit_area_h;
        let max_list_h = (list_bottom - y).max(0);

        // Scrollable-free simple layout: lines first (bounded), then items.
        let mut lines_h = 0i32;
        for line in &view.lines {
            lines_h +=
                d.text_height(line, content_w, d.fonts.normal as HFONT, DT_WORDBREAK) + px(8.0);
        }
        if lines_h > max_list_h / 2 && !view.lines.is_empty() {
            // Lines are long (About). Draw what fits.
        }
        for line in &view.lines {
            let lh = d.text_height(line, content_w, d.fonts.normal as HFONT, DT_WORDBREAK);
            if y + lh > list_bottom {
                break;
            }
            let color = if line.starts_with("•") || line.starts_with("-") {
                MUTED
            } else {
                TEXT
            };
            d.text(
                line,
                Rect::new(pad, y, content_w, lh + 1),
                color,
                d.fonts.normal as HFONT,
                DT_LEFT | DT_WORDBREAK,
            );
            y += lh + px(8.0);
        }
        if !view.lines.is_empty() && !view.items.is_empty() {
            y += px(4.0);
        }
        for (i, item) in view.items.iter().enumerate() {
            let row_h = px(46.0);
            if y + row_h > list_bottom {
                break;
            }
            let row = Rect::new(pad - px(8.0), y, content_w + px(16.0), row_h - px(4.0));
            d.rounded(
                row,
                px(8.0),
                Some(if item.toggle.is_some() {
                    rgb(22, 22, 31)
                } else if item.clickable {
                    rgb(24, 22, 40)
                } else {
                    rgb(22, 22, 31)
                }),
                Some((
                    if item.clickable && item.toggle.is_none() {
                        ACCENT_BORDER
                    } else {
                        BORDER
                    },
                    1,
                )),
            );
            d.text(
                &item.label,
                Rect::new(
                    row.x + px(14.0),
                    row.y,
                    row.w - px(70.0),
                    if item.detail.is_empty() {
                        row.h
                    } else {
                        row.h / 2 + px(4.0)
                    },
                ),
                if item.clickable { TEXT } else { MUTED },
                d.fonts.bold as HFONT,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
            if !item.detail.is_empty() {
                d.text(
                    &item.detail,
                    Rect::new(
                        row.x + px(14.0),
                        row.y + row.h / 2 - px(2.0),
                        row.w - px(70.0),
                        row.h / 2,
                    ),
                    MUTED,
                    d.fonts.small as HFONT,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                );
            }
            if let Some(on) = item.toggle {
                let sw = px(40.0);
                let sh = px(22.0);
                let sr = Rect::new(
                    row.right() - sw - px(16.0),
                    row.y + (row.h - sh) / 2,
                    sw,
                    sh,
                );
                d.rounded(sr, sh / 2, Some(if on { ACCENT } else { SWITCH_OFF }), None);
                let kr = sh / 2 - px(2.5);
                let kx = if on {
                    sr.right() - sh / 2
                } else {
                    sr.x + sh / 2
                };
                d.dot(kx, sr.y + sh / 2, kr, rgb(255, 255, 255));
            } else if item.clickable {
                let cx = row.right() - px(20.0);
                let cy = row.y + row.h / 2;
                let k = px(4.5);
                d.line(cx - k / 2, cy - k, cx + k / 2, cy, ACCENT_BRIGHT, px(1.8));
                d.line(cx + k / 2, cy, cx - k / 2, cy + k, ACCENT_BRIGHT, px(1.8));
            }
            if item.clickable {
                hits.push((row, i));
            }
            y += row_h;
        }

        // Edit field for custom rules.
        if let Some(edit) = &view.edit {
            let ey = list_bottom + px(4.0);
            d.text(
                &edit.label,
                Rect::new(pad, ey, content_w, px(20.0)),
                MUTED,
                d.fonts.small_bold as HFONT,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
            let er = Rect::new(pad, ey + px(22.0), content_w, px(112.0));
            *PANEL_EDIT_RECT.lock().unwrap_or_else(|p| p.into_inner()) = er;
        }

        if !view.footer.is_empty() {
            let fh = d.text_height(
                &view.footer,
                content_w,
                d.fonts.small as HFONT,
                DT_WORDBREAK,
            );
            d.text(
                &view.footer,
                Rect::new(pad, h - pad - fh, content_w, fh + 1),
                DIM,
                d.fonts.small as HFONT,
                DT_LEFT | DT_WORDBREAK,
            );
        }
        BitBlt(hdc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
        SelectObject(mem, old);
        DeleteObject(bmp);
        DeleteDC(mem);
        EndPaint(hwnd, &ps);
    }
    *PANEL_HITS.lock().unwrap_or_else(|p| p.into_inner()) = hits;

    // Position the panel edit control.
    let shared = ui();
    if shared.panel_edit != 0 {
        if view.edit.is_some() {
            let er = *PANEL_EDIT_RECT.lock().unwrap_or_else(|p| p.into_inner());
            unsafe {
                SetWindowPos(
                    shared.panel_edit as HWND,
                    std::ptr::null_mut(),
                    er.x,
                    er.y,
                    er.w,
                    er.h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                ShowWindow(shared.panel_edit as HWND, 5); // SW_SHOW
            }
        } else {
            unsafe { ShowWindow(shared.panel_edit as HWND, SW_HIDE) };
        }
    }
}

fn open_panel_native(kind: PanelKind) {
    let err = |m: &str| eprintln!("vanish-ui: {m}");
    let shared = ui();
    if shared.panel == 0 {
        err("panel window missing");
        return;
    }
    update_ui(|u| u.panel_kind = kind.to_u8());
    let view = host().panel_view(kind);
    let main = shared.main as HWND;
    let panel = shared.panel as HWND;
    let s = scale_of(main);
    // Size and center on owner.
    let pw = (660.0 * s).round() as i32;
    let ph = match kind {
        PanelKind::About => (620.0 * s).round() as i32,
        PanelKind::Settings => (600.0 * s).round() as i32,
        _ => (520.0 * s).round() as i32,
    };
    unsafe {
        let mut wr = RECT::default();
        GetWindowRect(main, &mut wr);
        let x = wr.left + ((wr.right - wr.left) - pw) / 2;
        let y = wr.top + ((wr.bottom - wr.top) - ph) / 2;
        SetWindowPos(panel, std::ptr::null_mut(), x, y, pw, ph, SWP_NOZORDER);
        // Ensure the edit control exists.
        if shared.panel_edit == 0 {
            let edit = CreateWindowExW(
                0,
                wide("EDIT").as_ptr(),
                std::ptr::null(),
                WS_CHILD
                    | WS_VISIBLE
                    | ES_MULTILINE
                    | ES_AUTOVSCROLL
                    | WS_VSCROLL
                    | ES_WANTRETURN
                    | WS_TABSTOP,
                0,
                0,
                100,
                100,
                panel,
                std::ptr::null_mut(),
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null(),
            );
            if !edit.is_null() {
                update_ui(|u| u.panel_edit = edit as isize);
                let fonts = fonts_for((96.0 * s) as u32);
                SendMessageW(edit, WM_SETFONT, fonts.normal as WPARAM, 1);
            }
        }
        if let Some(edit) = &view.edit {
            let pe = ui().panel_edit as HWND;
            if !pe.is_null() {
                let text_w = wide(&edit.text);
                SetWindowTextW(pe, text_w.as_ptr());
            }
        }
        let title = wide(kind.title());
        SetWindowTextW(panel, title.as_ptr());
        ShowWindow(panel, SW_SHOW);
        SetForegroundWindow(panel);
        InvalidateRect(panel, std::ptr::null(), 1);
    }
}

fn close_panel_native() {
    let shared = ui();
    if shared.panel != 0 {
        unsafe {
            ShowWindow(shared.panel as HWND, SW_HIDE);
        }
    }
    update_ui(|u| u.panel_kind = 0);
}

// ---------------------------------------------------------------------------
// Shortcut mapping
// ---------------------------------------------------------------------------

fn shortcut_from_key(vk: i32, ctrl: bool, alt: bool, shift: bool) -> Option<Shortcut> {
    // SAFETY: GetKeyState is a simple thread-state query.
    let ctrl_down = ctrl || unsafe { (GetKeyState(VK_CONTROL) as u16 & 0x8000) != 0 };
    let alt_down = alt || unsafe { (GetKeyState(VK_MENU) as u16 & 0x8000) != 0 };
    let shift_down = shift || unsafe { (GetKeyState(VK_SHIFT) as u16 & 0x8000) != 0 };
    crate::shortcut_for_key(vk, ctrl_down, alt_down, shift_down)
}

// ---------------------------------------------------------------------------
// Window procedures
// ---------------------------------------------------------------------------

unsafe extern "system" fn main_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: Win32 window procedure; handles are valid for the window lifetime.
    unsafe {
        match msg {
            // Accept window creation. The chrome handles all painting itself.
            WM_NCCREATE => 1,
            WM_ERASEBKGND => 1,
            WM_PAINT => {
                paint_main(hwnd);
                0
            }
            WM_SIZE => {
                layout_children(hwnd);
                InvalidateRect(hwnd, std::ptr::null(), 1);
                0
            }
            WM_MOUSEMOVE => {
                let (x, y) = lparam_xy(lparam);
                let model = model_snapshot();
                let (layout, _, _) = layout_for(hwnd, &model);
                let id = layout.hit(x, y).map(action_id);
                let mut changed = false;
                update_ui(|u| {
                    if u.hover != id {
                        u.hover = id;
                        changed = true;
                    }
                });
                if changed {
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
                0
            }
            WM_LBUTTONDOWN => {
                let (x, y) = lparam_xy(lparam);
                let model = model_snapshot();
                let (layout, _, _) = layout_for(hwnd, &model);
                if let Some(action) = layout.hit(x, y).cloned() {
                    // Move focus off the address bar so chrome shortcuts work.
                    SetFocus(hwnd);
                    if action == UiAction::SearchEngine {
                        if let Some(hit) = layout
                            .hits
                            .iter()
                            .find(|h| h.action == UiAction::SearchEngine)
                        {
                            open_search_engine_menu(hwnd, hit.rect);
                        }
                    } else {
                        host().on_action(action);
                    }
                } else {
                    SetFocus(hwnd);
                }
                0
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                let vk = wparam as i32;
                if let Some(sc) = shortcut_from_key(vk, false, false, false) {
                    if sc == Shortcut::FocusAddress {
                        focus_address_native();
                        return 0;
                    }
                    if host().on_shortcut(sc) {
                        return 0;
                    }
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_DPICHANGED => {
                let new_dpi = (wparam & 0xFFFF) as u32;
                let _ = new_dpi;
                // Suggested new window rect is in lparam.
                let suggested = lparam as *const RECT;
                if !suggested.is_null() {
                    let r = *suggested;
                    SetWindowPos(
                        hwnd,
                        std::ptr::null_mut(),
                        r.left,
                        r.top,
                        r.right - r.left,
                        r.bottom - r.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                InvalidateRect(hwnd, std::ptr::null(), 1);
                0
            }
            WM_GETMINMAXINFO => {
                let mmi = lparam as *mut MINMAXINFO;
                if !mmi.is_null() {
                    let s = scale_of(hwnd);
                    (*mmi).ptMinTrackSize.x = (760.0 * s) as i32;
                    (*mmi).ptMinTrackSize.y = (500.0 * s) as i32;
                }
                0
            }
            WM_CTLCOLOREDIT => {
                // SAFETY: wparam is the EDIT HDC.
                unsafe fn dark_edit(hdc: WPARAM) -> LRESULT {
                    let hdc = hdc as HDC;
                    unsafe {
                        SetBkMode(hdc, TRANSPARENT as i32);
                        SetTextColor(hdc, TEXT);
                    }
                    let brush = unsafe { CreateSolidBrush(FIELD) };
                    brush as LRESULT
                }
                dark_edit(wparam)
            }
            WM_CLOSE => {
                host().on_window_close();
                0
            }
            WM_DESTROY => 0,
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

/// Show the native popup menu with the search engine choices.
fn open_search_engine_menu(hwnd: HWND, button: Rect) {
    // SAFETY: menu handles are created and destroyed in this function; the
    // window handle is the main chrome window.
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let model = model_snapshot();
        let current = vanish_core::policy::search_engine_index(&model.search_engine);
        for (i, engine) in vanish_core::policy::SEARCH_ENGINES.iter().enumerate() {
            let label = wide(engine.name);
            let flags = if i == current { MF_CHECKED } else { 0 };
            AppendMenuW(menu, flags, i + 1, label.as_ptr());
        }
        let mut pt = POINT {
            x: button.x,
            y: button.bottom() + 2,
        };
        ClientToScreen(hwnd, &mut pt);
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            hwnd,
            std::ptr::null(),
        );
        DestroyMenu(menu);
        if cmd > 0 {
            host().on_action(UiAction::SetSearchEngine((cmd - 1) as usize));
        }
    }
}

fn layout_children(hwnd: HWND) {
    // In fullscreen the content window covers the whole client area and the
    // chrome (tabs, address bar, status bar) is hidden behind it.
    if FULLSCREEN.load(Ordering::SeqCst) {
        let shared = ui();
        if shared.edit != 0 {
            // The address text box is a separate child window and would still
            // draw over the fullscreen content. Hide it while fullscreen.
            unsafe { ShowWindow(shared.edit as HWND, SW_HIDE) };
        }
        if shared.content != 0 {
            let mut rc = RECT::default();
            // SAFETY: valid window handles.
            unsafe { GetClientRect(hwnd, &mut rc) };
            let c = Rect::new(
                0,
                0,
                (rc.right - rc.left).max(1),
                (rc.bottom - rc.top).max(1),
            );
            unsafe {
                // Null insert-after is HWND_TOP: put the content above all
                // sibling windows.
                SetWindowPos(
                    shared.content as HWND,
                    std::ptr::null_mut(),
                    0,
                    0,
                    c.w,
                    c.h,
                    SWP_NOACTIVATE,
                );
                InvalidateRect(shared.content as HWND, std::ptr::null(), 1);
                InvalidateRect(hwnd, std::ptr::null(), 1);
            }
            update_ui(|u| u.content_rect = c);
            host().on_content_rect(c);
        }
        return;
    }
    let model = model_snapshot();
    let (layout, _, _) = layout_for(hwnd, &model);
    let shared = ui();
    let s = layout.scale;
    let px = |v: f32| (v * s).round() as i32;
    let er = layout.address_edit;
    if shared.edit != 0 {
        let inner = Rect::new(
            er.x + px(26.0),
            er.y + px(5.0),
            (er.w - px(40.0)).max(10),
            (er.h - px(10.0)).max(10),
        );
        if inner != shared.edit_rect {
            update_ui(|u| u.edit_rect = inner);
            unsafe {
                SetWindowPos(
                    shared.edit as HWND,
                    std::ptr::null_mut(),
                    inner.x,
                    inner.y,
                    inner.w,
                    inner.h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
        // Show the address box again after leaving fullscreen.
        unsafe { ShowWindow(shared.edit as HWND, SW_SHOWNA) };
    }
    if shared.content != 0 {
        let c = layout.content;
        unsafe {
            SetWindowPos(
                shared.content as HWND,
                std::ptr::null_mut(),
                c.x,
                c.y,
                c.w.max(1),
                c.h.max(1),
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            InvalidateRect(shared.content as HWND, std::ptr::null(), 1);
        }
        update_ui(|u| u.content_rect = c);
        host().on_content_rect(c);
    }
}

fn focus_address_native() {
    // The address box is hidden in fullscreen; do not focus an invisible edit.
    if FULLSCREEN.load(Ordering::SeqCst) {
        return;
    }
    let edit = ui().edit as HWND;
    if !edit.is_null() {
        unsafe {
            SetFocus(edit);
            SendMessageW(edit, EM_SETSEL, 0, -1);
        }
    }
}

fn focus_content_native() {
    let content = ui().content as HWND;
    if !content.is_null() {
        unsafe {
            SetFocus(content);
        }
    }
}

unsafe extern "system" fn edit_subclass(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _uid: usize,
    _refdata: usize,
) -> LRESULT {
    if msg == WM_KEYDOWN {
        let vk = wparam as i32;
        // SAFETY: GetKeyState is thread-local state.
        let ctrl = unsafe { (GetKeyState(VK_CONTROL) as u16 & 0x8000) != 0 };
        let alt = unsafe { (GetKeyState(VK_MENU) as u16 & 0x8000) != 0 };
        let shift = unsafe { (GetKeyState(VK_SHIFT) as u16 & 0x8000) != 0 };
        if vk == VK_RETURN && !alt && !shift {
            if let Some(text) = unsafe { read_window_text(hwnd) } {
                focus_content_native();
                host().on_address_submit(text);
            }
            return 0;
        }
        if vk == VK_ESCAPE && !ctrl && !alt && !shift {
            focus_content_native();
            return 0;
        }
        if let Some(sc) = shortcut_from_key(vk, ctrl, alt, shift) {
            if sc != Shortcut::FocusAddress && host().on_shortcut(sc) {
                return 0;
            }
        }
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

unsafe extern "system" fn content_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            paint_content(hwnd);
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_xy(lparam);
            let model = model_snapshot();
            let (layout, _, _) = layout_for(hwnd, &model);
            if model.empty_state {
                if let Some(b) = layout.empty_button {
                    if b.contains(x, y) {
                        host().on_action(UiAction::NewSession);
                        return 0;
                    }
                }
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let vk = wparam as i32;
            if let Some(sc) = shortcut_from_key(vk, false, false, false) {
                if sc == Shortcut::FocusAddress {
                    focus_address_native();
                    return 0;
                }
                if host().on_shortcut(sc) {
                    return 0;
                }
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe extern "system" fn panel_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: Win32 window procedure; handles are valid for the window lifetime.
    unsafe {
        match msg {
            WM_ERASEBKGND => 1,
            WM_PAINT => {
                paint_panel(hwnd);
                0
            }
            WM_LBUTTONDOWN => {
                let (x, y) = lparam_xy(lparam);
                let hit = {
                    let hits = PANEL_HITS.lock().unwrap_or_else(|p| p.into_inner());
                    hits.iter()
                        .rev()
                        .find(|(r, _)| r.contains(x, y))
                        .map(|(_, i)| *i)
                };
                if let Some(index) = hit {
                    let text = panel_edit_text();
                    host().on_panel_item(index, text);
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
                0
            }
            WM_KEYDOWN => {
                if wparam as i32 == VK_ESCAPE {
                    host().on_action(UiAction::ClosePanel);
                    return 0;
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_CLOSE => {
                host().on_action(UiAction::ClosePanel);
                0
            }
            WM_CTLCOLOREDIT => {
                // Panel edit box (custom rules) uses dark colors.
                let hdc = wparam as HDC;
                SetBkMode(hdc, TRANSPARENT as i32);
                SetTextColor(hdc, TEXT);
                CreateSolidBrush(FIELD) as *mut std::ffi::c_void as LRESULT
            }
            WM_SIZE => {
                InvalidateRect(hwnd, std::ptr::null(), 1);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

// ---------------------------------------------------------------------------
// Registration and Chrome handle
// ---------------------------------------------------------------------------

static CLASSES: OnceLock<()> = OnceLock::new();

fn register_classes() -> Result<(), UiError> {
    CLASSES.get_or_init(|| {
        // SAFETY: all pointers reference valid static/lifetime-bound data.
        unsafe {
            // Per-monitor DPI awareness for sharp text on scaled displays.
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let hinst = GetModuleHandleW(std::ptr::null());
            let cursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
            // App icon from the embedded resources (group 1), with a stock
            // fallback when the exe has no Vanish icon resources.
            let app_icon = LoadIconW(hinst, 1 as *const u16);
            let icon = if app_icon.is_null() {
                LoadIconW(std::ptr::null_mut(), IDI_APPLICATION)
            } else {
                app_icon
            };
            let main_class = wide("VanishMainWindow");
            let cls = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfnWndProc: Some(main_wndproc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: icon,
                hCursor: cursor,
                hbrBackground: std::ptr::null_mut(),
                lpszMenuName: std::ptr::null(),
                lpszClassName: main_class.as_ptr(),
                hIconSm: icon,
            };
            RegisterClassExW(&cls);
            let content_class = wide("VanishContent");
            let cls2 = WNDCLASSEXW {
                lpszClassName: content_class.as_ptr(),
                lpfnWndProc: Some(content_wndproc),
                hCursor: cursor,
                ..cls
            };
            RegisterClassExW(&cls2);
            let panel_class = wide("VanishPanelWindow");
            let cls3 = WNDCLASSEXW {
                lpszClassName: panel_class.as_ptr(),
                lpfnWndProc: Some(panel_wndproc),
                ..cls
            };
            RegisterClassExW(&cls3);
        }
    });
    Ok(())
}

/// Native chrome window handle. Cheap to clone; methods must be called on the
/// UI thread.
#[derive(Debug, Clone, Copy)]
pub struct Chrome {
    main: isize,
}

impl Chrome {
    /// Create the main window. `host` must be ready to answer `snapshot()`.
    pub fn create(host_impl: Arc<dyn UiHost>) -> Result<Chrome, UiError> {
        if HOST.set(host_impl).is_err() {
            return Err(UiError("UI host already set".into()));
        }
        register_classes()?;
        let s = 1.0f32;
        let w = (1280.0 * s) as i32;
        let h = (820.0 * s) as i32;
        let (sx, sy) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        let x = ((sx - w) / 2).max(0);
        let y = ((sy - h) / 2).max(0);
        // SAFETY: class is registered; strings are NUL-terminated.
        let main = unsafe {
            CreateWindowExW(
                0,
                wide("VanishMainWindow").as_ptr(),
                wide("Vanish Browser").as_ptr(),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN | WS_VISIBLE,
                x,
                y,
                w,
                h,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null(),
            )
        };
        if main.is_null() {
            return Err(UiError(format!(
                "failed to create main window (error {})",
                unsafe { GetLastError() }
            )));
        }
        update_ui(|u| u.main = main as isize);
        // Dark system title bar (Windows 10 2004+ attribute 20; Windows 11
        // caption/text colors 35/36). Failures on older builds are ignored.
        unsafe {
            let dark: i32 = 1;
            let _ = DwmSetWindowAttribute(
                main,
                20,
                &dark as *const i32 as *const std::ffi::c_void,
                std::mem::size_of::<i32>() as u32,
            );
            let caption = rgb(18, 18, 24);
            let _ = DwmSetWindowAttribute(
                main,
                35,
                &caption as *const u32 as *const std::ffi::c_void,
                std::mem::size_of::<u32>() as u32,
            );
            let caption_text = TEXT;
            let _ = DwmSetWindowAttribute(
                main,
                36,
                &caption_text as *const u32 as *const std::ffi::c_void,
                std::mem::size_of::<u32>() as u32,
            );
        }

        let edit = unsafe {
            CreateWindowExW(
                0,
                wide("EDIT").as_ptr(),
                std::ptr::null(),
                WS_CHILD | WS_VISIBLE | 0x0080 /* ES_AUTOHSCROLL */ | WS_TABSTOP,
                0,
                0,
                100,
                24,
                main,
                std::ptr::null_mut(),
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null(),
            )
        };
        if edit.is_null() {
            unsafe { DestroyWindow(main) };
            return Err(UiError("failed to create address control".into()));
        }
        update_ui(|u| u.edit = edit as isize);
        unsafe {
            SetWindowSubclass(edit, Some(edit_subclass), 1, 0);
            let dpi = GetDpiForWindow(main).max(96);
            let fonts = fonts_for(dpi);
            SendMessageW(edit, WM_SETFONT, fonts.normal as WPARAM, 1);
            // Placeholder text inside the address pill (EM_SETCUEBANNER).
            let cue = wide("Search or type a web address");
            SendMessageW(edit, 0x1501, 1, cue.as_ptr() as LPARAM);
        }

        let content = unsafe {
            CreateWindowExW(
                0,
                wide("VanishContent").as_ptr(),
                std::ptr::null(),
                WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN | WS_TABSTOP,
                0,
                0,
                100,
                100,
                main,
                std::ptr::null_mut(),
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null(),
            )
        };
        if content.is_null() {
            unsafe { DestroyWindow(main) };
            return Err(UiError("failed to create content window".into()));
        }
        update_ui(|u| u.content = content as isize);

        let panel = unsafe {
            CreateWindowExW(
                WS_EX_WINDOWEDGE,
                wide("VanishPanelWindow").as_ptr(),
                wide("Vanish").as_ptr(),
                (WS_OVERLAPPEDWINDOW & !WS_MAXIMIZEBOX & !WS_MINIMIZEBOX) | WS_CLIPCHILDREN,
                x + 100,
                y + 100,
                660,
                560,
                main,
                std::ptr::null_mut(),
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null(),
            )
        };
        if panel.is_null() {
            unsafe { DestroyWindow(main) };
            return Err(UiError("failed to create panel window".into()));
        }
        update_ui(|u| u.panel = panel as isize);

        let chrome = Chrome {
            main: main as isize,
        };
        layout_children(main);
        unsafe {
            ShowWindow(main, 5); // SW_SHOW
            UpdateWindow(main);
        }
        Ok(chrome)
    }

    /// True while the main window is in borderless fullscreen.
    pub fn is_fullscreen(&self) -> bool {
        FULLSCREEN.load(Ordering::SeqCst)
    }

    /// Enter or leave borderless window fullscreen. In fullscreen the window
    /// covers its monitor without a frame, and the content window fills the
    /// whole window so the page (for example a video player) uses the screen.
    /// The previous window style, position and maximized state are restored
    /// when fullscreen ends.
    pub fn set_fullscreen(&self, on: bool) {
        let hwnd = self.main as HWND;
        if hwnd.is_null() || on == FULLSCREEN.load(Ordering::SeqCst) {
            return;
        }
        // SAFETY: valid main window handle; all Win32 calls use that handle.
        unsafe {
            if on {
                let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
                let mut rc = RECT::default();
                GetWindowRect(hwnd, &mut rc);
                let maximized = IsZoomed(hwnd) != 0;
                {
                    let mut guard = match SAVED_WINDOW.lock() {
                        Ok(g) => g,
                        Err(p) => p.into_inner(),
                    };
                    *guard = Some(SavedWindow {
                        style,
                        rect: rc,
                        maximized,
                    });
                }
                let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                let mut mi = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                let target = if GetMonitorInfoW(monitor, &mut mi) != 0 {
                    mi.rcMonitor
                } else {
                    rc
                };
                let chrome_bits = WS_OVERLAPPEDWINDOW as isize;
                let new_style = (style & !chrome_bits)
                    | WS_POPUP as isize
                    | WS_VISIBLE as isize
                    | WS_CLIPCHILDREN as isize;
                SetWindowLongPtrW(hwnd, GWL_STYLE, new_style);
                FULLSCREEN.store(true, Ordering::SeqCst);
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    target.left,
                    target.top,
                    target.right - target.left,
                    target.bottom - target.top,
                    SWP_FRAMECHANGED,
                );
                layout_children(hwnd);
                focus_content_native();
            } else {
                FULLSCREEN.store(false, Ordering::SeqCst);
                let saved = {
                    let mut guard = match SAVED_WINDOW.lock() {
                        Ok(g) => g,
                        Err(p) => p.into_inner(),
                    };
                    guard.take()
                };
                if let Some(s) = saved {
                    let current = GetWindowLongPtrW(hwnd, GWL_STYLE);
                    let chrome_bits = !(WS_OVERLAPPEDWINDOW as isize);
                    let restored = (current & chrome_bits) | (s.style & !chrome_bits);
                    SetWindowLongPtrW(hwnd, GWL_STYLE, restored);
                    SetWindowPos(
                        hwnd,
                        std::ptr::null_mut(),
                        s.rect.left,
                        s.rect.top,
                        s.rect.right - s.rect.left,
                        s.rect.bottom - s.rect.top,
                        SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    if s.maximized {
                        ShowWindow(hwnd, SW_MAXIMIZE);
                    }
                }
                layout_children(hwnd);
            }
            InvalidateRect(hwnd, std::ptr::null(), 1);
        }
    }

    pub fn hwnd(&self) -> isize {
        self.main
    }

    pub fn content_hwnd(&self) -> isize {
        ui().content
    }

    pub fn content_rect(&self) -> Rect {
        ui().content_rect
    }

    pub fn scale(&self) -> f32 {
        scale_of(self.main as HWND)
    }

    /// Repaint chrome and content, and bring the address edit in line with
    /// layout (the address text is only replaced when the edit is unfocused).
    pub fn refresh(&self) {
        let shared = ui();
        unsafe {
            if shared.main != 0 {
                InvalidateRect(shared.main as HWND, std::ptr::null(), 0);
            }
            if shared.content != 0 {
                InvalidateRect(shared.content as HWND, std::ptr::null(), 0);
            }
            if shared.panel != 0 {
                InvalidateRect(shared.panel as HWND, std::ptr::null(), 0);
            }
        }
        let model = model_snapshot();
        self.set_search_engine_cue(&model.search_engine);
        let (layout, _, _) = layout_for(self.main as HWND, &model);
        let er = layout.address_edit;
        let s = layout.scale;
        let px = |v: f32| (v * s).round() as i32;
        let shared = ui();
        if shared.edit != 0 {
            let inner = Rect::new(
                er.x + px(26.0),
                er.y + px(5.0),
                (er.w - px(40.0)).max(10),
                (er.h - px(10.0)).max(10),
            );
            if inner != shared.edit_rect {
                update_ui(|u| u.edit_rect = inner);
                unsafe {
                    SetWindowPos(
                        shared.edit as HWND,
                        std::ptr::null_mut(),
                        inner.x,
                        inner.y,
                        inner.w,
                        inner.h,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
            }
        }
    }

    /// Update the address bar placeholder to name the selected engine.
    pub fn set_search_engine_cue(&self, name: &str) {
        let shared = ui();
        if shared.edit == 0 || name.is_empty() {
            return;
        }
        static CUE: Mutex<String> = Mutex::new(String::new());
        {
            let mut last = match CUE.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            if *last == name {
                return;
            }
            *last = name.to_string();
        }
        let cue = wide(&format!("Search with {name} or type a web address"));
        // SAFETY: valid edit handle and NUL-terminated string.
        unsafe {
            SendMessageW(shared.edit as HWND, 0x1501, 1, cue.as_ptr() as LPARAM);
        }
    }

    /// Replace address bar text unless the user is typing in it.
    pub fn set_address(&self, text: &str) {
        let shared = ui();
        if shared.edit == 0 {
            return;
        }
        let edit = shared.edit as HWND;
        // SAFETY: GetFocus/SetWindowTextW on valid handles.
        unsafe {
            if GetFocus() != edit {
                let current = read_window_text(edit).unwrap_or_default();
                if current != text {
                    let w = wide(text);
                    SetWindowTextW(edit, w.as_ptr());
                }
            }
        }
    }

    pub fn address_text(&self) -> String {
        let shared = ui();
        if shared.edit == 0 {
            return String::new();
        }
        // SAFETY: valid handle.
        unsafe { read_window_text(shared.edit as HWND).unwrap_or_default() }
    }

    pub fn focus_address(&self) {
        focus_address_native();
    }

    pub fn focus_content(&self) {
        focus_content_native();
    }

    pub fn open_panel(&self, kind: PanelKind) {
        open_panel_native(kind);
    }

    pub fn close_panel(&self) {
        close_panel_native();
    }

    pub fn set_title(&self, title: &str) {
        let w = wide(title);
        // SAFETY: valid window and string.
        unsafe { SetWindowTextW(self.main as HWND, w.as_ptr()) };
    }

    /// Tell the OS which window has focus after a browser window is shown.
    pub fn focus_window(&self) {
        // SAFETY: valid handle.
        unsafe {
            SetForegroundWindow(self.main as HWND);
        }
    }

    pub fn destroy(&self) {
        let shared = ui();
        unsafe {
            if shared.panel != 0 {
                DestroyWindow(shared.panel as HWND);
            }
            if shared.main != 0 {
                DestroyWindow(shared.main as HWND);
            }
        }
    }
}
