use crate::{
    fan,
    graphics::Canvas,
    layout::{Control, Layout, MIN_H, MIN_W},
    panel::{Action, Panel},
};
use msi_argb::{Error, Language, Options};
use std::{
    cell::RefCell,
    ptr::{null, null_mut},
    time::Instant,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::DwmSetWindowAttribute, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::WM_MOUSELEAVE, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*,
        },
    },
    core::w,
};

const STYLE: u32 = WS_OVERLAPPEDWINDOW;
const TASK: usize = 1;
const OCCLUDED: usize = 2;
const RELEASE_GRAPHICS: usize = 3;
const MOVE_FRAME: usize = 4;
const RELEASE_DELAY_MS: u32 = 1500;
const INITIAL: (u32, u32) = (956, 666);
struct Window {
    model: Panel,
    gfx: Option<Canvas>,
    layout: Layout,
    size: (u32, u32),
    dpi: f32,
    last: Option<Instant>,
    hidden: bool,
    tracking: bool,
    failed: Option<String>,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn window_title(lang: Language) -> Vec<u16> {
    wide(&format!(
        "MSI-ARGB  ·  {}  v{}",
        lang.text("主板灯效", "Motherboard lighting"),
        env!("CARGO_PKG_VERSION")
    ))
}
pub fn error(s: &str) {
    unsafe {
        MessageBoxW(null_mut(), wide(s).as_ptr(), w!("MSI-ARGB"), MB_ICONERROR);
    }
}

fn layout(size: (u32, u32), dpi: f32, p: &Panel) -> Layout {
    Layout::new(size.0 as f32 * 96. / dpi, size.1 as f32 * 96. / dpi, p)
}
impl Window {
    fn new(hwnd: HWND, options: Options) -> Self {
        let mut model = Panel::new(options);
        model.start(Action::Refresh);
        let mut state = Self {
            gfx: None,
            layout: layout(INITIAL, 96., &model),
            model,
            size: INITIAL,
            dpi: 96.,
            last: None,
            hidden: false,
            tracking: false,
            failed: None,
        };
        state.resize(hwnd);
        unsafe {
            SetTimer(hwnd, TASK, 32, None);
        }
        state
    }
    fn resize(&mut self, hwnd: HWND) {
        let mut rc = RECT::default();
        unsafe {
            if IsIconic(hwnd) != 0 {
                return;
            }
            KillTimer(hwnd, RELEASE_GRAPHICS);
            GetClientRect(hwnd, &mut rc);
        }
        self.size = (rc.right.max(1) as u32, rc.bottom.max(1) as u32);
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
        self.dpi = dpi
            .min(self.size.0 as f32 * 96. / MIN_W)
            .min(self.size.1 as f32 * 96. / MIN_H);
        self.layout = layout(self.size, self.dpi, &self.model);
        self.hidden = false;
        // Resizing does not interrupt the animation clock. Repeated WM_SIZE
        // messages may arrive on every frame during a native sizing loop.
    }
    fn update(&mut self, hwnd: HWND) {
        self.layout = layout(self.size, self.dpi, &self.model);
        unsafe {
            if self.model.pending.is_some() {
                SetTimer(hwnd, TASK, 32, None);
            }
            InvalidateRect(hwnd, null(), 0);
        }
    }
    fn poll(&mut self, hwnd: HWND) -> bool {
        if self.model.pending.is_none() {
            return false;
        }
        self.model.poll();
        if self.model.pending.is_none() {
            unsafe {
                KillTimer(hwnd, TASK);
                self.layout = layout(self.size, self.dpi, &self.model);
            }
            return true;
        }
        false
    }
    fn draw(&mut self, hwnd: HWND, mut full: bool) {
        if self.failed.is_some() || unsafe { IsIconic(hwnd) != 0 } {
            self.hidden = true;
            return;
        }
        full |= self.poll(hwnd);
        if !self.hidden && self.model.observe() {
            self.layout = layout(self.size, self.dpi, &self.model);
            full = true;
        }
        let now = Instant::now();
        if let Some(last) = self.last.replace(now) {
            self.model.advance(now.duration_since(last).as_secs_f32());
        }
        // Device resources can become invalid while the PC is asleep. Rebuild
        // them once and redraw the complete window, never replay a HID action.
        for attempt in 0..2 {
            let frame = (|| -> windows::core::Result<()> {
                if self.gfx.is_none() {
                    self.gfx = Some(Canvas::new(hwnd, self.size, self.dpi, self.model.lang)?);
                    full = true;
                }
                let gfx = self.gfx.as_mut().unwrap();
                gfx.draw(&self.layout, &self.model, self.size, self.dpi, full)?;
                self.hidden = gfx.occluded();
                if self.hidden {
                    unsafe {
                        if SetTimer(hwnd, OCCLUDED, 250, None) == 0 {
                            self.hidden = false;
                        }
                    }
                }
                Ok(())
            })();
            match frame {
                Ok(()) => return,
                Err(e) => {
                    self.gfx = None;
                    if attempt == 1 {
                        self.failed = Some(match self.model.lang {
                            Language::Chinese => format!("无法创建或绘制 Direct2D 窗口。{e}"),
                            Language::English => format!(
                                "Could not create or draw the Direct2D window (HRESULT 0x{:08X}).",
                                e.code().0 as u32
                            ),
                        });
                        unsafe {
                            PostMessageW(hwnd, WM_CLOSE, 0, 0);
                        }
                    }
                }
            }
        }
    }
    fn point(&self, lp: LPARAM) -> (f32, f32) {
        let factor = 96. / self.dpi;
        (lp as i16 as f32 * factor, (lp >> 16) as i16 as f32 * factor)
    }
    fn event(&mut self, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        // SAFETY: dispatch is synchronous on the owning thread. WM_* values
        // determine the parameter types, and nested events cannot reborrow us.
        let old_lang = self.model.lang;
        unsafe {
            match msg {
                WM_PAINT => {
                    let mut paint = PAINTSTRUCT::default();
                    BeginPaint(hwnd, &mut paint);
                    self.draw(hwnd, true);
                    EndPaint(hwnd, &paint);
                    return Some(0);
                }
                WM_SIZE if wp == SIZE_MINIMIZED as usize => {
                    self.hidden = true;
                    self.last = None;
                    KillTimer(hwnd, OCCLUDED);
                    KillTimer(hwnd, MOVE_FRAME);
                    // Stop immediately, but let quick task switches reuse the device
                    // instead of repeatedly rebuilding the driver and glyph caches.
                    if SetTimer(hwnd, RELEASE_GRAPHICS, RELEASE_DELAY_MS, None) == 0 {
                        self.gfx = None;
                    }
                    return Some(0);
                }
                WM_SIZE | WM_DISPLAYCHANGE => self.resize(hwnd),
                WM_ENTERSIZEMOVE | WM_ENTERMENULOOP => {
                    // Windows runs a nested message loop while moving the
                    // window or using its menu. The normal frame loop is blocked.
                    if IsIconic(hwnd) == 0 {
                        SetTimer(hwnd, MOVE_FRAME, 16, None);
                    }
                    return Some(0);
                }
                WM_EXITSIZEMOVE | WM_EXITMENULOOP => {
                    KillTimer(hwnd, MOVE_FRAME);
                    self.resize(hwnd);
                }
                WM_TIMER if wp == MOVE_FRAME => {
                    if !self.hidden {
                        self.draw(hwnd, false);
                    }
                    return Some(0);
                }
                WM_TIMER if wp == RELEASE_GRAPHICS => {
                    KillTimer(hwnd, RELEASE_GRAPHICS);
                    if IsIconic(hwnd) != 0 {
                        self.gfx = None;
                    }
                    return Some(0);
                }
                WM_TIMER if wp == TASK => {
                    if !self.poll(hwnd) {
                        return Some(0);
                    }
                }
                WM_TIMER if wp == OCCLUDED => {
                    // Retry a real frame instead of waiting indefinitely for a
                    // cached occlusion result to change. EndDraw re-arms this
                    // one-shot timer only if the surface is still occluded.
                    KillTimer(hwnd, OCCLUDED);
                    if IsIconic(hwnd) != 0 {
                        return Some(0);
                    }
                    self.hidden = false;
                }
                WM_SETFOCUS | WM_KILLFOCUS => {
                    self.model.active = msg == WM_SETFOCUS;
                    if !self.model.active {
                        self.model.picker = false;
                        self.model.pressed = None;
                        self.model.hover = None;
                    }
                }
                WM_MOUSEMOVE => {
                    if !self.tracking {
                        self.tracking = TrackMouseEvent(&mut TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        }) != 0;
                    }
                    let (x, y) = self.point(lp);
                    if !self.model.mouse_move(&self.layout, x, y) {
                        return Some(0);
                    }
                }
                WM_MOUSELEAVE => {
                    self.model.hover = None;
                    self.tracking = false;
                }
                WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                    SetFocus(hwnd);
                    self.model.active = true;
                    let (x, y) = self.point(lp);
                    self.model
                        .mouse_down(&self.layout, x, y, msg == WM_LBUTTONDBLCLK);
                    if self.model.pressed.is_some() {
                        SetCapture(hwnd);
                    }
                }
                WM_LBUTTONUP => {
                    let (x, y) = self.point(lp);
                    self.model.mouse_up(&self.layout, x, y);
                    if GetCapture() == hwnd {
                        ReleaseCapture();
                    }
                }
                WM_CAPTURECHANGED | WM_CANCELMODE => self.model.pressed = None,
                WM_MOUSEWHEEL if self.model.hover == Some(Control::Level) => {
                    self.model
                        .level_delta(i32::from((wp >> 16) as i16).signum());
                }
                WM_KEYDOWN => self
                    .model
                    .key(&self.layout, hwnd, wp as u16, lp & (1 << 30) != 0),
                WM_CHAR => self.model.character(wp),
                WM_SETCURSOR if lp as u16 == HTCLIENT as u16 => {
                    let id = match self.model.hover {
                        Some(Control::Hex) => IDC_IBEAM,
                        Some(Control::Saturation | Control::Hue) => IDC_CROSS,
                        Some(c) if self.model.enabled(c) => IDC_HAND,
                        _ => IDC_ARROW,
                    };
                    SetCursor(LoadCursorW(null_mut(), id));
                    return Some(1);
                }
                _ => return None,
            }
            if self.model.lang != old_lang {
                SetWindowTextW(hwnd, window_title(self.model.lang).as_ptr());
                self.model.language_unsaved = self.model.lang.save().is_err();
            }
            self.update(hwnd);
            Some(0)
        }
    }
}

thread_local! {
    static WINDOW:RefCell<Option<Window>>=const { RefCell::new(None) };
}
fn with_window<T>(f: impl FnOnce(&mut Window) -> T) -> Option<T> {
    WINDOW.with(|cell| cell.try_borrow_mut().ok()?.as_mut().map(f))
}

fn frame(w: f32, h: f32, dpi: u32) -> (i32, i32) {
    let s = dpi as f32 / 96.;
    let mut r = RECT {
        right: (w * s).ceil() as i32,
        bottom: (h * s).ceil() as i32,
        ..Default::default()
    };
    unsafe {
        AdjustWindowRectExForDpi(&mut r, STYLE, 0, 0, dpi);
    }
    (r.right - r.left, r.bottom - r.top)
}
fn workarea() -> RECT {
    let mut r = RECT {
        right: 1920,
        bottom: 1080,
        ..Default::default()
    };
    unsafe {
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut r as *mut RECT).cast(), 0);
    }
    r
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: Win32 supplies pointers valid for the duration of these messages.
    unsafe {
        match msg {
            WM_ERASEBKGND => 1,
            WM_GETMINMAXINFO => {
                let dpi = GetDpiForWindow(hwnd).max(96);
                let (w, h) = frame(MIN_W, MIN_H, dpi);
                let work = workarea();
                (*(lp as *mut MINMAXINFO)).ptMinTrackSize = POINT {
                    x: w.min(work.right - work.left),
                    y: h.min(work.bottom - work.top),
                };
                0
            }
            WM_DPICHANGED => {
                let rc = *(lp as *const RECT);
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    rc.left,
                    rc.top,
                    rc.right - rc.left,
                    rc.bottom - rc.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                with_window(|state| {
                    state.resize(hwnd);
                    state.update(hwnd);
                });
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => with_window(|s| s.event(hwnd, msg, wp, lp))
                .flatten()
                .unwrap_or_else(|| DefWindowProcW(hwnd, msg, wp, lp)),
        }
    }
}

fn icon(instance: HINSTANCE) -> HICON {
    let mut pixels = [0u32; 64 * 64];
    for (i, pixel) in pixels.iter_mut().enumerate() {
        let x = (i % 64) as f32 - 31.5;
        let y = (i / 64) as f32 - 31.5;
        let r = (x * x + y * y).sqrt();
        if r < 30. {
            let [red, g, b] = if r < 18. {
                [16, 19, 24]
            } else {
                fan::hsv(y.atan2(x) / std::f32::consts::TAU + 0.5, 0.8, 1.)
            };
            *pixel = u32::from_le_bytes([b, g, red, 255]);
        }
    }
    unsafe {
        CreateIcon(
            instance,
            64,
            64,
            1,
            32,
            [0u8; 512].as_ptr(),
            pixels.as_ptr().cast(),
        )
    }
}

pub fn run(options: Options) -> Result<(), String> {
    // SAFETY: everything runs on this UI thread and the class and icon outlive
    // the one window. No borrowed Rust pointers are stored in Win32.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(null());
        let name = w!("MsiArgbDirect2D");
        let icon = icon(instance);
        let class = WNDCLASSW {
            hInstance: instance,
            lpszClassName: name,
            style: CS_DBLCLKS | CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(proc),
            hIcon: icon,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(Error::windows(
                "创建窗口",
                "Creating the window",
                std::io::Error::last_os_error(),
            )
            .text(options.language)
            .to_owned());
        }
        let area = workarea();
        let (aw, ah) = (area.right - area.left, area.bottom - area.top);
        let (w, h) = frame(INITIAL.0 as f32, INITIAL.1 as f32, GetDpiForSystem());
        let (w, h) = (w.min(aw), h.min(ah));
        let title = window_title(options.language);
        let hwnd = CreateWindowExW(
            0,
            name,
            title.as_ptr(),
            STYLE,
            area.left + (aw - w) / 2,
            area.top + (ah - h) / 2,
            w,
            h,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return Err(Error::windows(
                "创建窗口",
                "Creating the window",
                std::io::Error::last_os_error(),
            )
            .text(options.language)
            .to_owned());
        }
        let dark = 1i32;
        DwmSetWindowAttribute(hwnd, 20, (&dark as *const i32).cast(), 4);
        WINDOW.with(|cell| cell.replace(Some(Window::new(hwnd, options))));
        ShowWindow(hwnd, SW_SHOW);
        let mut message = MSG::default();
        loop {
            let animate =
                with_window(|s| !s.hidden && s.gfx.is_some() && !s.model.channels().is_empty())
                    .unwrap_or(false);
            if animate {
                if PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) == 0 {
                    with_window(|s| s.draw(hwnd, false));
                    continue;
                }
                if message.message == WM_QUIT {
                    break;
                }
            } else if GetMessageW(&mut message, null_mut(), 0, 0) <= 0 {
                break;
            }
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        let failed = WINDOW.with(|cell| cell.take().and_then(|mut w| w.failed.take()));
        UnregisterClassW(name, instance);
        DestroyIcon(icon);
        failed.map_or(Ok(()), Err)
    }
}
