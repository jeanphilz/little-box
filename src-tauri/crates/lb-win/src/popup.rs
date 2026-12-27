//! Variants popup, also used to offer the text of an abbreviation: drawn with Direct2D, transparent, and never takes the
//! focus.

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use lb_core::config::{GeneralConfig, NativeColors, Theme};
use windows::Win32::Foundation::{
    COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_END_CLOSED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_SMALL, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_SWEEP_DIRECTION_CLOCKWISE,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory,
    ID2D1PathGeometry,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_METRICS, DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory, IDWriteFactory,
    IDWriteTextFormat,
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
use windows::core::{PCWSTR, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

use crate::caret::CaretFinder;

// Dimensions in device-independent pixels (96 DPI).
const CELL_WIDTH: f32 = 40.0;
const PADDING: f32 = 8.0;
const HEIGHT: f32 = 64.0;
/// Height of an offered text, and of the keys drawn after it.
const OFFER_HEIGHT: f32 = 44.0;
const OFFER_PADDING: f32 = 16.0;
/// Widest offered text: beyond, the bounce would leave the margin.
const OFFER_TEXT: f32 = 340.0;
const KEY_HEIGHT: f32 = 24.0;
/// Keys that take the offered text, with their width.
const OFFER_KEYS: [(&str, f32); 2] = [("Tab", 36.0), ("↵", 28.0)];
const KEY_GAP: f32 = 6.0;
/// Between the text cursor and the window, whose margin is transparent.
const GAP: f32 = 2.0;
/// Room kept around the drawing for its shadow.
const SHADOW: f32 = 3.0;
/// Also the room for the bounce, which goes a little beyond the final size.
const MARGIN: f32 = 8.0;

/// Bounce of the popup when it opens.
const BOUNCE: Duration = Duration::from_millis(340);
/// The popup shrinks and fades when it closes. The keys no longer reach it.
const FADE: Duration = Duration::from_millis(120);
/// The selection slides from one variant to the next.
const SLIDE: Duration = Duration::from_millis(260);
/// Shared by these three.
const MOTION_TIMER: usize = 1;

const WM_APP_WAKE: u32 = WM_APP + 1;

const CLASS: PCWSTR = w!("LittleBoxAccents");
/// Title of the popup, never displayed.
const INSTALLED: PCWSTR = w!("Accents");
const TITLE: PCWSTR = if cfg!(debug_assertions) {
    w!("Accents (development)")
} else {
    INSTALLED
};

/// Appearance requested by the settings.
#[derive(Debug, Clone, Copy)]
pub struct Style {
    /// 1.0: normal size.
    pub zoom: f32,
    pub theme: Theme,
    /// Colours of the chosen theme and accent (light or dark variant, as chosen).
    pub colors: NativeColors,
    /// The settings want animations; Windows can refuse them.
    pub animated: bool,
}

/// Mouse action on the popup.
pub enum PopupEvent {
    Click(usize),
    Hover,
}

enum Command {
    Show(Vec<char>, Style),
    Offer(String, Style),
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

/// Whether the installed little-box runs. A development build has other settings
/// and thus its own instance: both would open a popup for the same held key.
pub fn installed_is_running() -> bool {
    unsafe { FindWindowW(CLASS, INSTALLED) }.is_ok()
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

    /// Offers a text; a click on it is reported as a click on the first cell.
    pub fn offer(&self, text: String, style: Style) {
        self.send(Command::Offer(text, style));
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
    /// Offered text and its width, in place of the variants.
    offer: Option<(String, f32)>,
    selected: Option<usize>,
    /// Top-left corner and size on screen, in pixels.
    position: POINT,
    size: SIZE,
    /// Screen pixels per drawing unit: DPI and chosen size.
    scale: f32,
    dark: bool,
    colors: NativeColors,
    /// Start of the bounce, while it lasts.
    opened: Option<Instant>,
    /// Start of the fade, while it lasts.
    closed: Option<Instant>,
    /// Cell that the selection comes from, and when it left it.
    slid: Option<(f32, Instant)>,
    animated: bool,
    /// Below the text cursor: grows from its top edge.
    below: bool,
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
                    offer: None,
                    selected: None,
                    position: POINT::default(),
                    size: SIZE::default(),
                    scale: 1.0,
                    dark: false,
                    colors: GeneralConfig::default().native_colors(false),
                    opened: None,
                    closed: None,
                    slid: None,
                    animated: false,
                    below: false,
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
        let class_name = CLASS;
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
            TITLE,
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
        WM_TIMER => {
            with_popup(Popup::next_image);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            with_popup(|popup| {
                if let Some(index) = popup.cell_at(lparam)
                    && popup.selected != Some(index)
                    && popup.closed.is_none()
                {
                    popup.select(index);
                    (popup.on_event)(PopupEvent::Hover);
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            with_popup(|popup| {
                let cell = if popup.offer.is_some() {
                    Some(0)
                } else {
                    popup.cell_at(lparam)
                };
                if let Some(index) = cell
                    && popup.closed.is_none()
                {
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
                Command::Show(variants, style) => {
                    self.variants = variants;
                    self.offer = None;
                    self.show(style);
                }
                Command::Offer(text, style) => {
                    let width = self.painter().map_or(OFFER_TEXT, |p| p.text_width(&text));
                    self.variants.clear();
                    self.offer = Some((text, width));
                    self.show(style);
                }
                Command::Select(index) => self.select(index),
                Command::Hide => self.hide(),
                Command::Quit => unsafe { PostQuitMessage(0) },
            }
        }
    }

    fn show(&mut self, style: Style) {
        self.selected = None;
        self.dark = match style.theme {
            Theme::Auto => system_uses_dark_theme(),
            Theme::Light => false,
            Theme::Dark => true,
        };
        self.colors = style.colors;
        self.place(style.zoom);
        self.animated = style.animated && animations_enabled();
        self.opened = self.animated.then(Instant::now);
        self.closed = None;
        self.slid = None;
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
            if self.opened.is_some() {
                SetTimer(Some(self.window), MOTION_TIMER, 10, None);
            }
        }
        VISIBLE_WINDOW.store(self.window.0 as isize, Ordering::Relaxed);
    }

    fn select(&mut self, index: usize) {
        let from = self.cell();
        self.selected = Some(index);
        self.slid = from
            .filter(|_| self.animated)
            .map(|from| (from, Instant::now()));
        self.paint();
        if self.slid.is_some() {
            unsafe {
                SetTimer(Some(self.window), MOTION_TIMER, 10, None);
            }
        }
    }

    /// Where the selection is drawn, in cells.
    fn cell(&self) -> Option<f32> {
        let to = self.selected? as f32;
        Some(self.slid.map_or(to, |(from, at)| {
            from + (to - from) * settle(at.elapsed(), SLIDE)
        }))
    }

    /// Next image of what moves. The keys answer from the first one.
    fn next_image(&mut self) {
        if self.closed.is_some_and(|at| at.elapsed() >= FADE) {
            return self.vanish();
        }
        if self.opened.is_some_and(|at| at.elapsed() >= BOUNCE) {
            self.opened = None;
        }
        if self.slid.is_some_and(|(_, at)| at.elapsed() >= SLIDE) {
            self.slid = None;
        }
        if self.opened.is_none() && self.slid.is_none() && self.closed.is_none() {
            self.stop_motion();
        }
        self.paint();
    }

    fn stop_motion(&mut self) {
        self.opened = None;
        self.slid = None;
        self.closed = None;
        unsafe {
            let _ = KillTimer(Some(self.window), MOTION_TIMER);
        }
    }

    fn hide(&mut self) {
        VISIBLE_WINDOW.store(0, Ordering::Relaxed);
        let visible = unsafe { IsWindowVisible(self.window) }.as_bool();
        if !self.animated || !visible {
            return self.vanish();
        }
        if self.closed.is_none() {
            self.closed = Some(Instant::now());
            unsafe {
                SetTimer(Some(self.window), MOTION_TIMER, 10, None);
            }
        }
    }

    fn vanish(&mut self) {
        self.stop_motion();
        unsafe {
            let _ = ShowWindow(self.window, SW_HIDE);
        }
    }

    /// Size and opacity of the drawing, from 0 to 1.
    fn look(&self) -> (f32, f32) {
        let size = self.opened.map_or(1.0, |at| spring(at.elapsed()));
        self.closed.map_or((size, 1.0), |at| {
            let left = 1.0 - (at.elapsed().as_secs_f32() / FADE.as_secs_f32()).min(1.0);
            (size * (0.9 + 0.1 * left), left)
        })
    }

    fn width(&self) -> f32 {
        match &self.offer {
            Some((_, text)) => {
                let keys: f32 = OFFER_KEYS.iter().map(|(_, width)| width + KEY_GAP).sum();
                // The last key is as far from the edge as from the top.
                OFFER_PADDING + text + KEY_GAP + keys + (OFFER_HEIGHT - KEY_HEIGHT) / 2.0
            }
            None => PADDING * 2.0 + CELL_WIDTH * self.variants.len() as f32,
        }
    }

    fn height(&self) -> f32 {
        if self.offer.is_some() {
            OFFER_HEIGHT
        } else {
            HEIGHT
        }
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
                cy: ((self.height() + MARGIN * 2.0 + SHADOW) * self.scale).ceil() as i32,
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
                    self.below = y > caret.top;
                    (x, y)
                }
                None => {
                    self.below = false;
                    (
                        (anchor.left + anchor.right - self.size.cx) / 2,
                        anchor.bottom - self.size.cy - (48.0 * dpi_scale) as i32,
                    )
                }
            };
            self.position = POINT {
                x: x.min(work.right - self.size.cx).max(work.left),
                y: y.min(work.bottom - self.size.cy).max(work.top),
            };
        }
    }

    fn painter(&mut self) -> Option<&Painter> {
        if self.painter.is_none() {
            self.painter = Painter::new().ok();
        }
        self.painter.as_ref()
    }

    fn paint(&mut self) {
        self.painter();
        let Some(painter) = &self.painter else {
            return;
        };
        if painter.present(self).is_err() {
            // The resources will be recreated the next time it opens.
            self.painter = None;
        }
    }
}

/// A damped spring that goes from 0 to 1 in this time, with a small overshoot.
fn settle(elapsed: Duration, time: Duration) -> f32 {
    let progress = elapsed.as_secs_f32() / time.as_secs_f32();
    if progress >= 1.0 {
        return 1.0;
    }
    1.0 - (-4.8 * progress).exp() * (progress * 6.0).cos()
}

/// Size during the bounce, from 0.72 to 1.
fn spring(elapsed: Duration) -> f32 {
    0.72 + 0.28 * settle(elapsed, BOUNCE)
}

/// Windows setting "Animation effects".
pub fn animations_enabled() -> bool {
    let mut enabled = windows::core::BOOL(1);
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut enabled).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    enabled.as_bool()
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
    write: IDWriteFactory,
    target: ID2D1DCRenderTarget,
    letter: IDWriteTextFormat,
    number: IDWriteTextFormat,
    /// Offered text.
    text: IDWriteTextFormat,
    /// Names of the keys after it.
    key: IDWriteTextFormat,
}

/// How the native drawings look: light or dark, and the colours of the chosen
/// theme and accent (see DESIGN.md).
#[derive(Clone, Copy)]
pub(crate) struct Appearance {
    pub(crate) dark: bool,
    pub(crate) colors: NativeColors,
}

/// Colors of the design system: the neutrals of the chosen theme and the accent.
pub(crate) struct Palette {
    pub(crate) surface: D2D1_COLOR_F,
    pub(crate) ink: D2D1_COLOR_F,
    secondary: D2D1_COLOR_F,
    inverse: D2D1_COLOR_F,
    pub(crate) shadow: D2D1_COLOR_F,
    /// Fill of the selected item.
    pub(crate) accent: D2D1_COLOR_F,
    /// Thin outline.
    pub(crate) line: D2D1_COLOR_F,
}

/// Text on an accent fill: the `--on-accent` of the design system.
fn on_accent(dark: bool) -> u32 {
    if dark { 0x101012 } else { 0xFFFFFF }
}

impl Palette {
    pub(crate) fn new(look: Appearance) -> Self {
        let colors = look.colors;
        Self {
            surface: rgb(colors.surface),
            ink: rgb(colors.ink),
            secondary: rgb(colors.secondary),
            inverse: rgb(on_accent(look.dark)),
            shadow: if look.dark {
                D2D1_COLOR_F {
                    a: 0.55,
                    ..rgb(0x000000)
                }
            } else {
                D2D1_COLOR_F {
                    a: 0.14,
                    ..rgb(0x141820)
                }
            },
            accent: rgb(colors.accent),
            line: rgb(colors.line),
        }
    }
}

/// Asymmetric "hand-made" corners, as in CSS: horizontal then vertical radii,
/// in top-left, top-right, bottom-right, bottom-left order.
pub(crate) type Corners = ([f32; 4], [f32; 4]);
const PANEL_CORNERS: Corners = ([26.0; 4], [26.0; 4]);
const CELL_CORNERS: Corners = ([16.0; 4], [16.0; 4]);
const KEY_CORNERS: Corners = ([8.0; 4], [8.0; 4]);
const PANEL_SHADOW: f32 = 2.0;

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
                text: {
                    let format = text_format(&write, 15.0, DWRITE_FONT_WEIGHT_NORMAL)?;
                    format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                    format
                },
                key: text_format(&write, 12.0, DWRITE_FONT_WEIGHT_SEMI_BOLD)?,
                write,
            })
        }
    }

    /// Width of an offered text, at most `OFFER_TEXT`.
    fn text_width(&self, text: &str) -> f32 {
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut metrics = DWRITE_TEXT_METRICS::default();
        let measured = unsafe {
            self.write
                .CreateTextLayout(&units, &self.text, 4000.0, OFFER_HEIGHT)
                .and_then(|layout| layout.GetMetrics(&mut metrics))
        };
        match measured {
            Ok(()) => (metrics.width.ceil() + 1.0).min(OFFER_TEXT),
            Err(_) => OFFER_TEXT,
        }
    }

    /// Draws into a 32-bit image then hands it to the compositor.
    fn present(&self, popup: &Popup) -> Result<()> {
        on_bitmap(popup.size, |dc, _| {
            self.draw(dc, popup)?;
            let (_, opacity) = popup.look();
            update_layered(popup.window, popup.position, popup.size, dc, opacity)
        })
    }

    fn draw(&self, dc: HDC, popup: &Popup) -> Result<()> {
        let palette = Palette::new(Appearance {
            dark: popup.dark,
            colors: popup.colors,
        });
        let (panel_corners, cell_corners) = (PANEL_CORNERS, CELL_CORNERS);
        let offset = PANEL_SHADOW;
        let width = popup.width();
        let panel = rect(MARGIN, MARGIN, MARGIN + width, MARGIN + popup.height());
        let outline = self.rounded(panel, panel_corners)?;
        let shadow = self.rounded(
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
            // From the middle of the edge next to the text.
            let (size, _) = popup.look();
            let edge = if popup.below { panel.top } else { panel.bottom };
            target.SetTransform(&Matrix3x2 {
                M11: size,
                M12: 0.0,
                M21: 0.0,
                M22: size,
                M31: (panel.left + panel.right) / 2.0 * (1.0 - size),
                M32: edge * (1.0 - size),
            });

            let surface = target.CreateSolidColorBrush(&palette.surface, None)?;
            let ink = target.CreateSolidColorBrush(&palette.ink, None)?;
            let secondary = target.CreateSolidColorBrush(&palette.secondary, None)?;
            let inverse = target.CreateSolidColorBrush(&palette.inverse, None)?;
            let hard_shadow = target.CreateSolidColorBrush(&palette.shadow, None)?;
            let accent = target.CreateSolidColorBrush(&palette.accent, None)?;
            let line = target.CreateSolidColorBrush(&palette.line, None)?;

            target.FillGeometry(&shadow, &hard_shadow, None);
            target.FillGeometry(&outline, &surface, None);
            target.DrawGeometry(&outline, &line, 1.0, None);

            if let Some((text, text_width)) = &popup.offer {
                let units: Vec<u16> = text.encode_utf16().collect();
                let left = panel.left + OFFER_PADDING;
                target.DrawText(
                    &units,
                    &self.text,
                    &rect(left, panel.top, left + text_width, panel.bottom),
                    &ink,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
                let top = panel.top + (OFFER_HEIGHT - KEY_HEIGHT) / 2.0;
                let mut left = left + text_width + KEY_GAP * 2.0;
                for (index, (name, width)) in OFFER_KEYS.into_iter().enumerate() {
                    let area = rect(left, top, left + width, top + KEY_HEIGHT);
                    let cap = self.rounded(area, KEY_CORNERS)?;
                    let brush = if index == 0 {
                        target.FillGeometry(&cap, &accent, None);
                        &inverse
                    } else {
                        target.DrawGeometry(&cap, &line, 1.0, None);
                        &secondary
                    };
                    let units: Vec<u16> = name.encode_utf16().collect();
                    target.DrawText(
                        &units,
                        &self.key,
                        &area,
                        brush,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                    left += width + KEY_GAP;
                }
            }

            let chosen = popup.cell();
            if let Some(cell) = chosen.filter(|_| !popup.variants.is_empty()) {
                let left = MARGIN + PADDING + CELL_WIDTH * cell;
                let shape = self.rounded(
                    rect(
                        left + 2.0,
                        MARGIN + PADDING,
                        left + CELL_WIDTH - 2.0,
                        MARGIN + HEIGHT - PADDING,
                    ),
                    cell_corners,
                )?;
                target.FillGeometry(&shape, &accent, None);
            }
            for (index, &variant) in popup.variants.iter().enumerate() {
                let left = MARGIN + PADDING + CELL_WIDTH * index as f32;
                let right = left + CELL_WIDTH;
                // The letter that the selection covers, even on its way.
                let selected = chosen.is_some_and(|cell| (cell - index as f32).abs() < 0.5);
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

    fn rounded(&self, r: D2D_RECT_F, corners: Corners) -> Result<ID2D1PathGeometry> {
        rounded_rect(&self.factory, r, corners)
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
/// `opacity`: from 0 to 1.
pub(crate) fn update_layered(
    window: HWND,
    position: POINT,
    size: SIZE,
    dc: HDC,
    opacity: f32,
) -> Result<()> {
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
                SourceConstantAlpha: (opacity.clamp(0.0, 1.0) * 255.0).round() as u8,
                AlphaFormat: AC_SRC_ALPHA as u8,
            }),
            ULW_ALPHA,
        )
    }
}

/// Rectangle with unequal elliptical corners.
pub(crate) fn rounded_rect(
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_selection_lands_on_its_cell() {
        assert_eq!(settle(Duration::ZERO, SLIDE), 0.0);
        assert_eq!(settle(SLIDE, SLIDE), 1.0);
        let end = settle(SLIDE - Duration::from_millis(1), SLIDE);
        assert!((end - 1.0).abs() < 0.02, "no jump at the end: {end}");
    }

    #[test]
    fn the_bounce_starts_small_and_stays_in_the_margin() {
        assert!(spring(Duration::ZERO) < 0.8);
        assert_eq!(spring(BOUNCE), 1.0);
        let biggest = (0..=340)
            .map(|ms| spring(Duration::from_millis(ms)))
            .fold(0.0, f32::max);
        assert!(biggest > 1.01, "it goes beyond its size: {biggest}");
        // Twelve variants, the widest popup of the languages.
        let width = PADDING * 2.0 + CELL_WIDTH * 12.0;
        assert!(width * (biggest - 1.0) / 2.0 < MARGIN, "{biggest}");
        // The widest offered text.
        let keys: f32 = OFFER_KEYS.iter().map(|(_, width)| width + KEY_GAP).sum();
        let width = OFFER_PADDING * 2.0 + OFFER_TEXT + KEY_GAP + keys;
        assert!(width * (biggest - 1.0) / 2.0 < MARGIN, "{biggest}");
    }
}
