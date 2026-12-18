//! Variants popup: drawn with Direct2D, transparent, and never takes the
//! focus.

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

use lb_core::config::Theme;
use windows::Win32::Foundation::{
    COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_END_CLOSED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_SMALL, D2D1_DRAW_TEXT_OPTIONS_NONE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_SWEEP_DIRECTION_CLOCKWISE,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory,
    ID2D1PathGeometry,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetMonitorInfoW,
    HDC, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect, SelectObject,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
    SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};
use windows_numerics::Vector2;

use crate::caret::CaretFinder;

// Dimensions in device-independent pixels (96 DPI).
const CELL_WIDTH: f32 = 40.0;
const PADDING: f32 = 8.0;
const HEIGHT: f32 = 64.0;
const GAP: f32 = 8.0;
// Stroke, hard shadow, and a margin so that the stroke is not clipped.
const STROKE: f32 = 1.75;
const SHADOW: f32 = 3.0;
const MARGIN: f32 = 1.0;

const WM_APP_WAKE: u32 = WM_APP + 1;

/// Appearance requested by the settings.
#[derive(Debug, Clone, Copy)]
pub struct Style {
    /// 1.0: normal size.
    pub zoom: f32,
    pub theme: Theme,
    /// The soft look (default) rather than the hand-drawn one.
    pub soft: bool,
    /// The Codex look: its own neutrals, drawn with the soft shapes.
    pub codex: bool,
    /// Flat accent colour, `0xRRGGBB` (light or dark variant, as chosen).
    pub accent: u32,
}

/// Mouse action on the popup.
pub enum PopupEvent {
    Click(usize),
    Hover,
}

enum Command {
    Show(Vec<char>, Style),
    Select(usize),
    Hide,
    Quit,
}

pub type OnEvent = Box<dyn Fn(PopupEvent) + Send>;

/// Access to the popup from the hook thread.
pub struct PopupHandle {
    sender: Sender<Command>,
    window: isize,
    thread: Option<JoinHandle<()>>,
}

/// Currently visible popup, so that the mouse hook recognizes clicks on it.
static VISIBLE_WINDOW: AtomicIsize = AtomicIsize::new(0);

pub fn visible_window() -> isize {
    VISIBLE_WINDOW.load(Ordering::Relaxed)
}

impl PopupHandle {
    pub fn spawn(on_event: OnEvent) -> Result<Self> {
        let (sender, receiver) = channel();
        let (ready_tx, ready_rx) = channel();
        let thread = std::thread::Builder::new()
            .name("lb-popup".into())
            .spawn(move || run(receiver, ready_tx, on_event))
            .map_err(|_| windows::core::Error::from_thread())?;
        let window = ready_rx
            .recv()
            .map_err(|_| windows::core::Error::from_thread())??;
        Ok(Self {
            sender,
            window,
            thread: Some(thread),
        })
    }

    pub fn show(&self, variants: Vec<char>, style: Style) {
        self.send(Command::Show(variants, style));
    }

    pub fn select(&self, index: usize) {
        self.send(Command::Select(index));
    }

    pub fn hide(&self) {
        // Right away, so that the mouse hook no longer sees it.
        VISIBLE_WINDOW.store(0, Ordering::Relaxed);
        self.send(Command::Hide);
    }

    fn send(&self, command: Command) {
        if self.sender.send(command).is_ok() {
            unsafe {
                let window = HWND(self.window as *mut c_void);
                let _ = PostMessageW(Some(window), WM_APP_WAKE, WPARAM(0), LPARAM(0));
            }
        }
    }
}

impl Drop for PopupHandle {
    fn drop(&mut self) {
        self.send(Command::Quit);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Popup {
    window: HWND,
    receiver: Receiver<Command>,
    on_event: OnEvent,
    caret: CaretFinder,
    painter: Option<Painter>,
    variants: Vec<char>,
    selected: Option<usize>,
    /// Top-left corner and size on screen, in pixels.
    position: POINT,
    size: SIZE,
    /// Screen pixels per drawing unit: DPI and chosen size.
    scale: f32,
    dark: bool,
    soft: bool,
    codex: bool,
    accent: u32,
}

thread_local! {
    static POPUP: RefCell<Option<Popup>> = const { RefCell::new(None) };
}

fn run(receiver: Receiver<Command>, ready: Sender<Result<isize>>, on_event: OnEvent) {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let com = CoInitializeEx(None, COINIT_MULTITHREADED);

        match create_window() {
            Ok(window) => {
                POPUP.set(Some(Popup {
                    window,
                    receiver,
                    on_event,
                    caret: CaretFinder::default(),
                    painter: None,
                    variants: Vec::new(),
                    selected: None,
                    position: POINT::default(),
                    size: SIZE::default(),
                    scale: 1.0,
                    dark: false,
                    soft: true,
                    codex: false,
                    accent: 0xE8265E,
                }));
                let _ = ready.send(Ok(window.0 as isize));
                let mut message = MSG::default();
                while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                    DispatchMessageW(&message);
                }
                POPUP.take();
                let _ = DestroyWindow(window);
            }
            Err(error) => {
                let _ = ready.send(Err(error));
            }
        }

        if com.is_ok() {
            CoUninitialize();
        }
    }
}

unsafe fn create_window() -> Result<HWND> {
    unsafe {
        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        let class_name = w!("LittleBoxAccents");
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: class_name,
            hCursor: LoadCursorW(None, IDC_HAND)?,
            ..Default::default()
        };
        // Fails harmlessly if the class already exists.
        RegisterClassW(&class);
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class_name,
            w!("Accents"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )
    }
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_APP_WAKE => {
            with_popup(Popup::process_commands);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            with_popup(|popup| {
                if let Some(index) = popup.cell_at(lparam)
                    && popup.selected != Some(index)
                {
                    popup.selected = Some(index);
                    popup.paint();
                    (popup.on_event)(PopupEvent::Hover);
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            with_popup(|popup| {
                if let Some(index) = popup.cell_at(lparam) {
                    (popup.on_event)(PopupEvent::Click(index));
                }
            });
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

/// Ignores messages received while another one is already being handled.
fn with_popup(action: impl FnOnce(&mut Popup)) {
    POPUP.with(|cell| {
        if let Ok(mut popup) = cell.try_borrow_mut()
            && let Some(popup) = popup.as_mut()
        {
            action(popup);
        }
    });
}

impl Popup {
    fn process_commands(&mut self) {
        while let Ok(command) = self.receiver.try_recv() {
            match command {
                Command::Show(variants, style) => self.show(variants, style),
                Command::Select(index) => {
                    self.selected = Some(index);
                    self.paint();
                }
                Command::Hide => self.hide(),
                Command::Quit => unsafe { PostQuitMessage(0) },
            }
        }
    }

    fn show(&mut self, variants: Vec<char>, style: Style) {
        self.variants = variants;
        self.selected = None;
        self.dark = match style.theme {
            Theme::Auto => system_uses_dark_theme(),
            Theme::Light => false,
            Theme::Dark => true,
        };
        self.soft = style.soft;
        self.codex = style.codex;
        self.accent = style.accent;
        self.place(style.zoom);
        self.paint();
        unsafe {
            let _ = SetWindowPos(
                self.window,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
        VISIBLE_WINDOW.store(self.window.0 as isize, Ordering::Relaxed);
    }

    fn hide(&mut self) {
        VISIBLE_WINDOW.store(0, Ordering::Relaxed);
        unsafe {
            let _ = ShowWindow(self.window, SW_HIDE);
        }
    }

    fn width(&self) -> f32 {
        PADDING * 2.0 + CELL_WIDTH * self.variants.len() as f32
    }

    fn cell_at(&self, lparam: LPARAM) -> Option<usize> {
        let x = f32::from((lparam.0 & 0xFFFF) as i16) / self.scale - MARGIN - PADDING;
        let index = (x / CELL_WIDTH).floor();
        (index >= 0.0 && (index as usize) < self.variants.len()).then_some(index as usize)
    }

    /// Computes size and position: above the text cursor, otherwise below it;
    /// failing a cursor, at the mouse pointer when it is over the active
    /// window, and at the bottom of that window otherwise.
    fn place(&mut self, zoom: f32) {
        let caret = self.caret.find().or_else(pointer_in_foreground);
        let anchor = caret.unwrap_or_else(foreground_bottom);
        unsafe {
            let monitor = MonitorFromRect(&anchor, MONITOR_DEFAULTTONEAREST);
            let (mut dpi_x, mut dpi_y) = (96, 96);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
            let dpi_scale = dpi_x as f32 / 96.0;
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let _ = GetMonitorInfoW(monitor, &mut info);
            let work = info.rcWork;
            // Many variants at a large size: do not go beyond the screen.
            let outer_width = self.width() + MARGIN * 2.0 + SHADOW;
            self.scale = (dpi_scale * zoom).min((work.right - work.left) as f32 / outer_width);
            self.size = SIZE {
                cx: (outer_width * self.scale).ceil() as i32,
                cy: ((HEIGHT + MARGIN * 2.0 + SHADOW) * self.scale).ceil() as i32,
            };
            let gap = (GAP * dpi_scale) as i32;

            let (x, y) = match caret {
                Some(caret) => {
                    // The first cell is centered on the letter before the cursor.
                    let x =
                        caret.left - ((MARGIN + PADDING + CELL_WIDTH * 0.75) * self.scale) as i32;
                    let above = caret.top - gap - self.size.cy;
                    let y = if above >= work.top {
                        above
                    } else {
                        caret.bottom + gap
                    };
                    (x, y)
                }
                None => (
                    (anchor.left + anchor.right - self.size.cx) / 2,
                    anchor.bottom - self.size.cy - gap * 6,
                ),
            };
            self.position = POINT {
                x: x.min(work.right - self.size.cx).max(work.left),
                y: y.min(work.bottom - self.size.cy).max(work.top),
            };
        }
    }

    fn paint(&mut self) {
        if self.painter.is_none() {
            self.painter = Painter::new().ok();
        }
        let Some(painter) = &self.painter else {
            return;
        };
        if painter.present(self).is_err() {
            // The resources will be recreated the next time it opens.
            self.painter = None;
        }
    }
}

/// The mouse pointer as a small rectangle, if it is over the active window:
/// where the user is most likely working when no text cursor can be found.
fn pointer_in_foreground() -> Option<RECT> {
    let mut point = POINT::default();
    let mut window = RECT::default();
    unsafe {
        let foreground = GetForegroundWindow();
        if foreground.is_invalid()
            || GetCursorPos(&mut point).is_err()
            || GetWindowRect(foreground, &mut window).is_err()
        {
            return None;
        }
    }
    let inside = point.x >= window.left
        && point.x < window.right
        && point.y >= window.top
        && point.y < window.bottom;
    inside.then_some(RECT {
        left: point.x,
        top: point.y,
        right: point.x + 1,
        bottom: point.y + 20,
    })
}

fn foreground_bottom() -> RECT {
    let mut rect = RECT::default();
    unsafe {
        let window = GetForegroundWindow();
        if window.is_invalid() || GetWindowRect(window, &mut rect).is_err() {
            rect.right = GetSystemMetrics(SM_CXSCREEN);
            rect.bottom = GetSystemMetrics(SM_CYSCREEN);
        }
    }
    rect
}

struct Painter {
    factory: ID2D1Factory,
    target: ID2D1DCRenderTarget,
    letter: IDWriteTextFormat,
    number: IDWriteTextFormat,
}

/// How the native drawings look: theme, look and accent (see DESIGN.md).
#[derive(Clone, Copy)]
pub(crate) struct Appearance {
    pub(crate) dark: bool,
    pub(crate) soft: bool,
    pub(crate) codex: bool,
    pub(crate) accent: u32,
}

/// Colors of the design system: "paper and ink" for the sketch look, the quiet
/// neutrals and the accent for the soft one.
pub(crate) struct Palette {
    pub(crate) surface: D2D1_COLOR_F,
    pub(crate) ink: D2D1_COLOR_F,
    secondary: D2D1_COLOR_F,
    inverse: D2D1_COLOR_F,
    pub(crate) shadow: D2D1_COLOR_F,
    /// Fill of the selected item.
    pub(crate) accent: D2D1_COLOR_F,
    /// Thin outline of the soft look.
    pub(crate) line: D2D1_COLOR_F,
    pub(crate) soft: bool,
}

impl Palette {
    pub(crate) fn new(look: Appearance) -> Self {
        let accent = rgb(look.accent);
        // The Codex look keeps the soft shapes and swaps the neutrals for its
        // blue-greys (the values of src/codex.css).
        if look.soft && look.codex {
            // Text on the accent: dark on a light accent such as amber.
            let [red, green, blue] = [16, 8, 0].map(|shift| ((look.accent >> shift) & 0xFF) as f32);
            let on_accent = if red * 0.299 + green * 0.587 + blue * 0.114 > 150.0 {
                0x1A1405
            } else {
                0xFFFFFF
            };
            return if look.dark {
                Self {
                    surface: rgb(0x161A21),
                    ink: rgb(0xC5C6C8),
                    secondary: rgb(0x84888B),
                    inverse: rgb(on_accent),
                    shadow: D2D1_COLOR_F {
                        a: 0.55,
                        ..rgb(0x000000)
                    },
                    accent,
                    line: rgb(0x262A33),
                    soft: true,
                }
            } else {
                Self {
                    surface: rgb(0xF3F4F6),
                    ink: rgb(0x1A1C20),
                    secondary: rgb(0x6B7078),
                    inverse: rgb(on_accent),
                    shadow: D2D1_COLOR_F {
                        a: 0.14,
                        ..rgb(0x141820)
                    },
                    accent,
                    line: rgb(0xD9DCE1),
                    soft: true,
                }
            };
        }
        match (look.soft, look.dark) {
            (true, false) => Self {
                surface: rgb(0xFCFCFC),
                ink: rgb(0x1F1418),
                secondary: rgb(0x6F6368),
                inverse: rgb(0xFFFFFF),
                shadow: D2D1_COLOR_F {
                    a: 0.14,
                    ..rgb(0x1F1418)
                },
                accent,
                line: rgb(0xD6D0D3),
                soft: true,
            },
            (true, true) => Self {
                surface: rgb(0x1D1A1C),
                ink: rgb(0xF4EEF0),
                secondary: rgb(0xA3969C),
                inverse: rgb(0x1A0A10),
                shadow: D2D1_COLOR_F {
                    a: 0.45,
                    ..rgb(0x000000)
                },
                accent,
                line: rgb(0x433D41),
                soft: true,
            },
            (false, true) => Self {
                surface: rgb(0x1F1F1F),
                ink: rgb(0xF2F2EF),
                secondary: rgb(0x9A9A94),
                inverse: rgb(0x141414),
                shadow: rgb(0x000000),
                accent: rgb(0xF2F2EF),
                line: rgb(0xF2F2EF),
                soft: false,
            },
            (false, false) => Self {
                surface: rgb(0xFFFFFF),
                ink: rgb(0x141414),
                secondary: rgb(0x5E5E5A),
                inverse: rgb(0xFFFFFF),
                shadow: rgb(0x141414),
                accent: rgb(0x141414),
                line: rgb(0x141414),
                soft: false,
            },
        }
    }
}

/// Asymmetric "hand-made" corners, as in CSS: horizontal then vertical radii,
/// in top-left, top-right, bottom-right, bottom-left order.
pub(crate) type Corners = ([f32; 4], [f32; 4]);
// Very rounded: the container is almost capsule-shaped.
const PANEL_CORNERS: Corners = ([28.0, 30.0, 27.0, 29.0], [29.0, 27.0, 30.0, 28.0]);
const CELL_CORNERS: Corners = ([18.0, 17.0, 18.0, 17.0], [18.0, 17.0, 18.0, 17.0]);
// Soft look: even corners.
const SOFT_PANEL_CORNERS: Corners = ([26.0; 4], [26.0; 4]);
const SOFT_CELL_CORNERS: Corners = ([16.0; 4], [16.0; 4]);
const SOFT_SHADOW: f32 = 2.0;

impl Painter {
    fn new() -> Result<Self> {
        unsafe {
            let (factory, target) = renderer()?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            Ok(Self {
                factory,
                target,
                letter: text_format(&write, 22.0, DWRITE_FONT_WEIGHT_SEMI_BOLD)?,
                number: text_format(&write, 11.0, DWRITE_FONT_WEIGHT_NORMAL)?,
            })
        }
    }

    /// Draws into a 32-bit image then hands it to the compositor.
    fn present(&self, popup: &Popup) -> Result<()> {
        on_bitmap(popup.size, |dc, _| {
            self.draw(dc, popup)?;
            update_layered(popup.window, popup.position, popup.size, dc)
        })
    }

    fn draw(&self, dc: HDC, popup: &Popup) -> Result<()> {
        let palette = Palette::new(Appearance {
            dark: popup.dark,
            soft: popup.soft,
            codex: popup.codex,
            accent: popup.accent,
        });
        let soft = palette.soft;
        let (panel_corners, cell_corners) = if soft {
            (SOFT_PANEL_CORNERS, SOFT_CELL_CORNERS)
        } else {
            (PANEL_CORNERS, CELL_CORNERS)
        };
        let offset = if soft { SOFT_SHADOW } else { SHADOW };
        let width = popup.width();
        let panel = rect(MARGIN, MARGIN, MARGIN + width, MARGIN + HEIGHT);
        let outline = self.sketch(panel, panel_corners)?;
        let shadow = self.sketch(
            rect(
                panel.left + offset,
                panel.top + offset,
                panel.right + offset,
                panel.bottom + offset,
            ),
            panel_corners,
        )?;

        unsafe {
            let bounds = RECT {
                left: 0,
                top: 0,
                right: popup.size.cx,
                bottom: popup.size.cy,
            };
            let target = &self.target;
            target.BindDC(dc, &bounds)?;
            target.SetDpi(96.0 * popup.scale, 96.0 * popup.scale);
            target.BeginDraw();
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            target.Clear(Some(&D2D1_COLOR_F::default()));

            let surface = target.CreateSolidColorBrush(&palette.surface, None)?;
            let ink = target.CreateSolidColorBrush(&palette.ink, None)?;
            let secondary = target.CreateSolidColorBrush(&palette.secondary, None)?;
            let inverse = target.CreateSolidColorBrush(&palette.inverse, None)?;
            let hard_shadow = target.CreateSolidColorBrush(&palette.shadow, None)?;
            let accent = target.CreateSolidColorBrush(&palette.accent, None)?;
            let line = target.CreateSolidColorBrush(&palette.line, None)?;

            target.FillGeometry(&shadow, &hard_shadow, None);
            target.FillGeometry(&outline, &surface, None);
            target.DrawGeometry(
                &outline,
                if soft { &line } else { &ink },
                if soft { 1.0 } else { STROKE },
                None,
            );

            for (index, &variant) in popup.variants.iter().enumerate() {
                let left = MARGIN + PADDING + CELL_WIDTH * index as f32;
                let right = left + CELL_WIDTH;
                let selected = popup.selected == Some(index);
                if selected {
                    let cell = self.sketch(
                        rect(
                            left + 2.0,
                            MARGIN + PADDING,
                            right - 2.0,
                            MARGIN + HEIGHT - PADDING,
                        ),
                        cell_corners,
                    )?;
                    target.FillGeometry(&cell, &accent, None);
                }
                let (letter_brush, number_brush) = if selected {
                    (&inverse, &inverse)
                } else {
                    (&ink, &secondary)
                };
                let mut units = [0u16; 2];
                target.DrawText(
                    variant.encode_utf16(&mut units),
                    &self.letter,
                    &rect(left, MARGIN + PADDING, right, MARGIN + 40.0),
                    letter_brush,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
                // Variants beyond 9 are chosen with the arrow keys or the mouse.
                if index < 9 {
                    let digit = [u16::from(b'1') + index as u16];
                    target.DrawText(
                        &digit,
                        &self.number,
                        &rect(left, MARGIN + 40.0, right, MARGIN + HEIGHT - PADDING),
                        number_brush,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }
            }
            target.EndDraw(None, None)
        }
    }

    fn sketch(&self, r: D2D_RECT_F, corners: Corners) -> Result<ID2D1PathGeometry> {
        sketch(&self.factory, r, corners)
    }
}

/// Direct2D factory and render target into a device context.
pub(crate) fn renderer() -> Result<(ID2D1Factory, ID2D1DCRenderTarget)> {
    unsafe {
        let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        // Software rendering: avoids loading the graphics driver.
        let target = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            ..Default::default()
        })?;
        Ok((factory, target))
    }
}

/// Runs `draw` with a blank 32-bit image selected in a device context; the
/// pointer gives its pixels, top row first.
pub(crate) fn on_bitmap(size: SIZE, draw: impl FnOnce(HDC, *const u8) -> Result<()>) -> Result<()> {
    unsafe {
        let dc = CreateCompatibleDC(None);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.cx,
                // Negative height: first row at the top.
                biHeight: -size.cy,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(bitmap) => bitmap,
            Err(error) => {
                let _ = DeleteDC(dc);
                return Err(error);
            }
        };
        let previous = SelectObject(dc, bitmap.into());

        let result = draw(dc, bits.cast());

        SelectObject(dc, previous);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
        result
    }
}

/// Shows the image of `dc` as the content of a layered window.
pub(crate) fn update_layered(window: HWND, position: POINT, size: SIZE, dc: HDC) -> Result<()> {
    unsafe {
        UpdateLayeredWindow(
            window,
            None,
            Some(&position),
            Some(&size),
            Some(dc),
            Some(&POINT::default()),
            COLORREF(0),
            Some(&BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            }),
            ULW_ALPHA,
        )
    }
}

/// Rectangle with unequal elliptical corners.
pub(crate) fn sketch(
    factory: &ID2D1Factory,
    r: D2D_RECT_F,
    (h, v): Corners,
) -> Result<ID2D1PathGeometry> {
    // Two neighboring corners must not overlap (narrow window).
    let h = h.map(|radius| radius.min((r.right - r.left) / 2.0));
    let v = v.map(|radius| radius.min((r.bottom - r.top) / 2.0));
    let point = |x, y| Vector2 { X: x, Y: y };
    let arc = |x, y, width, height| D2D1_ARC_SEGMENT {
        point: point(x, y),
        size: D2D_SIZE_F { width, height },
        rotationAngle: 0.0,
        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
        arcSize: D2D1_ARC_SIZE_SMALL,
    };
    unsafe {
        let geometry = factory.CreatePathGeometry()?;
        let sink = geometry.Open()?;
        sink.BeginFigure(point(r.left + h[0], r.top), D2D1_FIGURE_BEGIN_FILLED);
        sink.AddLine(point(r.right - h[1], r.top));
        sink.AddArc(&arc(r.right, r.top + v[1], h[1], v[1]));
        sink.AddLine(point(r.right, r.bottom - v[2]));
        sink.AddArc(&arc(r.right - h[2], r.bottom, h[2], v[2]));
        sink.AddLine(point(r.left + h[3], r.bottom));
        sink.AddArc(&arc(r.left, r.bottom - v[3], h[3], v[3]));
        sink.AddLine(point(r.left, r.top + v[0]));
        sink.AddArc(&arc(r.left + h[0], r.top, h[0], v[0]));
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close()?;
        Ok(geometry)
    }
}

pub(crate) fn text_format(
    factory: &IDWriteFactory,
    size: f32,
    weight: DWRITE_FONT_WEIGHT,
) -> Result<IDWriteTextFormat> {
    unsafe {
        let format = factory.CreateTextFormat(
            w!("Segoe UI"),
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!("fr-FR"),
        )?;
        format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
        format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        Ok(format)
    }
}

pub(crate) fn rect(left: f32, top: f32, right: f32, bottom: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left,
        top,
        right,
        bottom,
    }
}

fn rgb(value: u32) -> D2D1_COLOR_F {
    let channel = |shift: u32| ((value >> shift) & 0xFF) as f32 / 255.0;
    D2D1_COLOR_F {
        r: channel(16),
        g: channel(8),
        b: channel(0),
        a: 1.0,
    }
}

/// App theme chosen in Windows.
pub(crate) fn system_uses_dark_theme() -> bool {
    let mut light: u32 = 1;
    let mut size = size_of::<u32>() as u32;
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut light).cast()),
            Some(&mut size),
        )
    };
    read.is_ok() && light == 0
}
