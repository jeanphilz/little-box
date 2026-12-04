//! Fenêtre des variantes : dessinée avec Direct2D, transparente, et qui ne
//! prend jamais le focus.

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

// Dimensions en pixels indépendants de la résolution (96 DPI).
const CELL_WIDTH: f32 = 40.0;
const PADDING: f32 = 8.0;
const HEIGHT: f32 = 64.0;
const GAP: f32 = 8.0;
// Trait, ombre franche, et marge pour que le trait ne soit pas rogné.
const STROKE: f32 = 1.75;
const SHADOW: f32 = 3.0;
const MARGIN: f32 = 1.0;

const WM_APP_WAKE: u32 = WM_APP + 1;

/// Apparence demandée par les réglages.
#[derive(Debug, Clone, Copy)]
pub struct Style {
    /// 1.0 : taille normale.
    pub zoom: f32,
    pub theme: Theme,
}

/// Action de la souris sur la fenêtre.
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

/// Accès à la fenêtre depuis le thread du hook.
pub struct PopupHandle {
    sender: Sender<Command>,
    window: isize,
    thread: Option<JoinHandle<()>>,
}

/// Fenêtre actuellement visible, pour que le hook souris reconnaisse ses clics.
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
        // Tout de suite, pour que le hook souris ne la voie plus.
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
    /// Coin supérieur gauche et taille à l'écran, en pixels.
    position: POINT,
    size: SIZE,
    /// Pixels écran par unité de dessin : DPI et taille choisie.
    scale: f32,
    dark: bool,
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
        // Échoue sans conséquence si la classe existe déjà.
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

/// Ignore les messages reçus pendant qu'un autre est déjà en cours de traitement.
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

    /// Calcule taille et position : au-dessus du curseur, sinon en dessous ;
    /// à défaut de curseur, en bas de la fenêtre active.
    fn place(&mut self, zoom: f32) {
        let caret = self.caret.find();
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
            // Beaucoup de variantes en grand format : ne pas dépasser l'écran.
            let outer_width = self.width() + MARGIN * 2.0 + SHADOW;
            self.scale = (dpi_scale * zoom).min((work.right - work.left) as f32 / outer_width);
            self.size = SIZE {
                cx: (outer_width * self.scale).ceil() as i32,
                cy: ((HEIGHT + MARGIN * 2.0 + SHADOW) * self.scale).ceil() as i32,
            };
            let gap = (GAP * dpi_scale) as i32;

            let (x, y) = match caret {
                Some(caret) => {
                    // La première case se centre sur la lettre qui précède le curseur.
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
            // Les ressources seront recréées à la prochaine ouverture.
            self.painter = None;
        }
    }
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

/// Couleurs « papier et encre » du design system.
struct Palette {
    surface: D2D1_COLOR_F,
    ink: D2D1_COLOR_F,
    secondary: D2D1_COLOR_F,
    inverse: D2D1_COLOR_F,
    shadow: D2D1_COLOR_F,
}

impl Palette {
    fn new(dark: bool) -> Self {
        if dark {
            Self {
                surface: rgb(0x1F1F1F),
                ink: rgb(0xF2F2EF),
                secondary: rgb(0x9A9A94),
                inverse: rgb(0x141414),
                shadow: rgb(0x000000),
            }
        } else {
            Self {
                surface: rgb(0xFFFFFF),
                ink: rgb(0x141414),
                secondary: rgb(0x5E5E5A),
                inverse: rgb(0xFFFFFF),
                shadow: rgb(0x141414),
            }
        }
    }
}

/// Coins asymétriques « faits main », comme en CSS : rayons horizontaux puis
/// verticaux, dans l'ordre haut-gauche, haut-droit, bas-droit, bas-gauche.
type Corners = ([f32; 4], [f32; 4]);
// Très arrondis : le conteneur a presque la forme d'une capsule.
const PANEL_CORNERS: Corners = ([28.0, 30.0, 27.0, 29.0], [29.0, 27.0, 30.0, 28.0]);
const CELL_CORNERS: Corners = ([18.0, 17.0, 18.0, 17.0], [18.0, 17.0, 18.0, 17.0]);

impl Painter {
    fn new() -> Result<Self> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            // Rendu logiciel : évite de charger le pilote graphique.
            let target = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                ..Default::default()
            })?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            Ok(Self {
                factory,
                target,
                letter: text_format(&write, 22.0, DWRITE_FONT_WEIGHT_SEMI_BOLD)?,
                number: text_format(&write, 11.0, DWRITE_FONT_WEIGHT_NORMAL)?,
            })
        }
    }

    /// Dessine dans une image 32 bits puis la confie au compositeur.
    fn present(&self, popup: &Popup) -> Result<()> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: popup.size.cx,
                    // Hauteur négative : première ligne en haut.
                    biHeight: -popup.size.cy,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            {
                Ok(bitmap) => bitmap,
                Err(error) => {
                    let _ = DeleteDC(dc);
                    return Err(error);
                }
            };
            let previous = SelectObject(dc, bitmap.into());

            let result = self.draw(dc, popup).and_then(|()| {
                UpdateLayeredWindow(
                    popup.window,
                    None,
                    Some(&popup.position),
                    Some(&popup.size),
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
            });

            SelectObject(dc, previous);
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(dc);
            result
        }
    }

    fn draw(&self, dc: HDC, popup: &Popup) -> Result<()> {
        let palette = Palette::new(popup.dark);
        let width = popup.width();
        let panel = rect(MARGIN, MARGIN, MARGIN + width, MARGIN + HEIGHT);
        let outline = self.sketch(panel, PANEL_CORNERS)?;
        let shadow = self.sketch(
            rect(
                panel.left + SHADOW,
                panel.top + SHADOW,
                panel.right + SHADOW,
                panel.bottom + SHADOW,
            ),
            PANEL_CORNERS,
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

            target.FillGeometry(&shadow, &hard_shadow, None);
            target.FillGeometry(&outline, &surface, None);
            target.DrawGeometry(&outline, &ink, STROKE, None);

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
                        CELL_CORNERS,
                    )?;
                    target.FillGeometry(&cell, &ink, None);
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
                // Les variantes au-delà de 9 se choisissent aux flèches ou à la souris.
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

    /// Rectangle aux coins elliptiques inégaux.
    fn sketch(&self, r: D2D_RECT_F, (h, v): Corners) -> Result<ID2D1PathGeometry> {
        // Deux coins voisins ne doivent pas se chevaucher (fenêtre étroite).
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
            let geometry = self.factory.CreatePathGeometry()?;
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
}

fn text_format(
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

fn rect(left: f32, top: f32, right: f32, bottom: f32) -> D2D_RECT_F {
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

/// Thème des applications choisi dans Windows.
fn system_uses_dark_theme() -> bool {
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
