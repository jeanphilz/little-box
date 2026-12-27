//! Key display: keycaps drawn with Direct2D over everything else. The window
//! lets the mouse through and never takes the focus.

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use lb_core::config::{NativeColors, Theme};
use lb_core::keydisplay::Group;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
use windows::Win32::Graphics::Direct2D::{
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, ID2D1DCRenderTarget,
    ID2D1Factory, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_TEXT_METRICS, DWriteCreateFactory, IDWriteFactory,
    IDWriteTextFormat,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, HDC, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
    SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};
use windows_numerics::Matrix3x2;

use crate::popup::{
    Appearance, Corners, Palette, animations_enabled, on_bitmap, rect, renderer, rounded_rect,
    system_uses_dark_theme, text_format, update_layered,
};

// Dimensions in device-independent pixels (96 DPI).
const CAP_HEIGHT: f32 = 48.0;
const CAP_MIN_WIDTH: f32 = 48.0;
const CAP_PADDING: f32 = 16.0;
/// Room for the "+" between two keys of a combination.
const PLUS_WIDTH: f32 = 28.0;
/// Between two typed characters, and between two other groups.
const TYPED_GAP: f32 = 6.0;
const GROUP_GAP: f32 = 18.0;
/// Room kept around the drawing for the shadow.
const SHADOW: f32 = 3.0;
/// Around the drawing, so that strokes and halos are not clipped.
const MARGIN: f32 = 4.0;
/// Between the display and the edges of the screen.
const SCREEN_MARGIN: f32 = 56.0;
/// Thickness of the outline that keeps the "+" readable on any background.
const HALO: f32 = 1.75;

/// Even corners and a faint shadow.
const CAP_CORNERS: Corners = ([14.0; 4], [14.0; 4]);
const CAP_SHADOW: f32 = 1.5;

const WM_APP_WAKE: u32 = WM_APP + 1;
const HIDE_TIMER: usize = 1;
const MOTION_TIMER: usize = 2;
/// The keys grow when they appear, and fade when they go.
const APPEAR: Duration = Duration::from_millis(180);
const FADE: Duration = Duration::from_millis(160);

/// Appearance requested by the settings.
#[derive(Debug, Clone)]
pub struct Look {
    /// 1.0: normal size.
    pub zoom: f32,
    pub theme: Theme,
    /// Colours of the chosen theme and accent (the keycaps do not use the accent yet).
    pub colors: NativeColors,
    /// A value of `lb_core::config::DISPLAY_POSITIONS`.
    pub position: String,
    pub hide_after_ms: u32,
    /// The settings want animations; Windows can refuse them.
    pub animated: bool,
}

enum Command {
    Show(Vec<Group>, Look),
    Hide,
    Quit,
}

/// Access to the display from the hook thread. Dropping it removes the window.
pub struct OverlayHandle {
    sender: Sender<Command>,
    window: isize,
    thread: Option<JoinHandle<()>>,
}

impl OverlayHandle {
    pub fn spawn() -> Result<Self> {
        let (sender, receiver) = channel();
        let (ready_tx, ready_rx) = channel();
        let thread = std::thread::Builder::new()
            .name("lb-overlay".into())
            .spawn(move || run(receiver, ready_tx))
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

    pub fn show(&self, groups: Vec<Group>, look: Look) {
        self.send(Command::Show(groups, look));
    }

    pub fn hide(&self) {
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

impl Drop for OverlayHandle {
    fn drop(&mut self) {
        self.send(Command::Quit);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Overlay {
    window: HWND,
    receiver: Receiver<Command>,
    painter: Option<Painter>,
    /// What is on screen, to draw it again while it moves.
    shown: Option<(Vec<Group>, Look)>,
    opened: Option<Instant>,
    closed: Option<Instant>,
}

thread_local! {
    static OVERLAY: RefCell<Option<Overlay>> = const { RefCell::new(None) };
}

fn run(receiver: Receiver<Command>, ready: Sender<Result<isize>>) {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        match create_window() {
            Ok(window) => {
                OVERLAY.set(Some(Overlay {
                    window,
                    receiver,
                    painter: None,
                    shown: None,
                    opened: None,
                    closed: None,
                }));
                let _ = ready.send(Ok(window.0 as isize));
                let mut message = MSG::default();
                while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                    DispatchMessageW(&message);
                }
                OVERLAY.take();
                let _ = DestroyWindow(window);
            }
            Err(error) => {
                let _ = ready.send(Err(error));
            }
        }
    }
}

unsafe fn create_window() -> Result<HWND> {
    unsafe {
        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        let class_name = w!("LittleBoxKeys");
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: class_name,
            ..Default::default()
        };
        // Fails harmlessly if the class already exists.
        RegisterClassW(&class);
        CreateWindowExW(
            // Transparent: clicks go to the window underneath.
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class_name,
            w!("Keys"),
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
        WM_APP_WAKE => {
            with_overlay(Overlay::process_commands);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == HIDE_TIMER => {
            with_overlay(Overlay::hide);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == MOTION_TIMER => {
            with_overlay(Overlay::next_image);
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

fn with_overlay(action: impl FnOnce(&mut Overlay)) {
    OVERLAY.with(|cell| {
        if let Ok(mut overlay) = cell.try_borrow_mut()
            && let Some(overlay) = overlay.as_mut()
        {
            action(overlay);
        }
    });
}

impl Overlay {
    /// Only the latest keystrokes are worth drawing.
    fn process_commands(&mut self) {
        let mut latest = None;
        while let Ok(command) = self.receiver.try_recv() {
            match command {
                Command::Show(groups, look) => latest = Some((groups, look)),
                Command::Hide => {
                    latest = None;
                    self.hide();
                }
                Command::Quit => unsafe { PostQuitMessage(0) },
            }
        }
        if let Some((groups, look)) = latest {
            self.show(groups, look);
        }
    }

    fn show(&mut self, groups: Vec<Group>, look: Look) {
        let hide_after = look.hide_after_ms;
        let animated = look.animated && animations_enabled();
        // Keys that follow others take their place at once.
        if self.shown.is_none() || self.closed.is_some() {
            self.opened = animated.then(Instant::now);
        }
        self.closed = None;
        self.shown = Some((groups, look));
        if !self.paint() {
            return;
        }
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
            SetTimer(Some(self.window), HIDE_TIMER, hide_after, None);
            if self.opened.is_some() {
                SetTimer(Some(self.window), MOTION_TIMER, 10, None);
            }
        }
    }

    fn paint(&mut self) -> bool {
        if self.painter.is_none() {
            self.painter = Painter::new().ok();
        }
        let (Some(painter), Some((groups, look))) = (&self.painter, &self.shown) else {
            return false;
        };
        let progress = |at: Option<Instant>, time: Duration| {
            at.map_or(1.0, |at| {
                (at.elapsed().as_secs_f32() / time.as_secs_f32()).min(1.0)
            })
        };
        let left = self.closed.map_or(1.0, |at| 1.0 - progress(Some(at), FADE));
        let missing = (1.0 - progress(self.opened, APPEAR)).powi(3);
        let size = (1.0 - 0.14 * missing) * (0.94 + 0.06 * left);
        let opacity = (1.0 - missing) * left;
        if painter
            .present(self.window, groups, look, size, opacity)
            .is_err()
        {
            // The resources will be recreated at the next keystroke.
            self.painter = None;
            return false;
        }
        true
    }

    fn next_image(&mut self) {
        if self.closed.is_some_and(|at| at.elapsed() >= FADE) {
            return self.vanish();
        }
        if self.opened.is_some_and(|at| at.elapsed() >= APPEAR) {
            self.opened = None;
        }
        if self.opened.is_none() && self.closed.is_none() {
            unsafe {
                let _ = KillTimer(Some(self.window), MOTION_TIMER);
            }
        }
        self.paint();
    }

    fn hide(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.window), HIDE_TIMER);
        }
        let animated = self.shown.as_ref().is_some_and(|(_, look)| look.animated);
        if !animated || !animations_enabled() {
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
        self.shown = None;
        self.opened = None;
        self.closed = None;
        unsafe {
            let _ = KillTimer(Some(self.window), MOTION_TIMER);
            let _ = ShowWindow(self.window, SW_HIDE);
        }
    }
}

/// Something to draw, from left to right.
#[derive(Debug, Clone, PartialEq)]
enum Piece {
    Cap(String),
    Plus,
    /// "×3": the same stroke several times.
    Count(String),
}

#[derive(Debug, Clone)]
struct Placed {
    piece: Piece,
    left: f32,
    width: f32,
}

struct Painter {
    factory: ID2D1Factory,
    target: ID2D1DCRenderTarget,
    write: IDWriteFactory,
    label: IDWriteTextFormat,
    plus: IDWriteTextFormat,
    count: IDWriteTextFormat,
}

impl Painter {
    fn new() -> Result<Self> {
        let (factory, target) = renderer()?;
        let write: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        Ok(Self {
            label: text_format(&write, 20.0, DWRITE_FONT_WEIGHT_SEMI_BOLD)?,
            plus: text_format(&write, 24.0, DWRITE_FONT_WEIGHT_BOLD)?,
            count: text_format(&write, 16.0, DWRITE_FONT_WEIGHT_BOLD)?,
            factory,
            target,
            write,
        })
    }

    fn text_width(&self, text: &str, format: &IDWriteTextFormat) -> Result<f32> {
        let units: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let layout = self
                .write
                .CreateTextLayout(&units, format, 1000.0, CAP_HEIGHT)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            Ok(metrics.widthIncludingTrailingWhitespace)
        }
    }

    /// Positions of the pieces and total width. The oldest groups are left out
    /// until the rest fits in `available`.
    fn arrange(&self, groups: &[Group], available: f32) -> Result<(Vec<Placed>, f32)> {
        let mut first = 0;
        loop {
            let mut placed = Vec::new();
            let mut x = 0.0;
            let mut put = |piece: Piece, x: &mut f32, width: f32| {
                placed.push(Placed {
                    piece,
                    left: *x,
                    width,
                });
                *x += width;
            };
            let mut previous_typed = None;
            for group in &groups[first..] {
                if let Some(previous) = previous_typed {
                    x += if previous && group.typed {
                        TYPED_GAP
                    } else {
                        GROUP_GAP
                    };
                }
                previous_typed = Some(group.typed);
                for (index, cap) in group.caps.iter().enumerate() {
                    if index > 0 {
                        put(Piece::Plus, &mut x, PLUS_WIDTH);
                    }
                    let width = self.text_width(cap, &self.label)? + CAP_PADDING * 2.0;
                    put(
                        Piece::Cap(cap.clone()),
                        &mut x,
                        width.max(CAP_MIN_WIDTH).ceil(),
                    );
                }
                if group.count > 1 {
                    let text = format!("×{}", group.count);
                    let width = self.text_width(&text, &self.count)? + SHADOW + 10.0;
                    put(Piece::Count(text), &mut x, width.ceil());
                }
            }
            if x <= available || first + 1 >= groups.len() {
                return Ok((placed, x));
            }
            first += 1;
        }
    }

    /// Places the window on the screen of the active window, then draws.
    fn present(
        &self,
        window: HWND,
        groups: &[Group],
        look: &Look,
        grown: f32,
        opacity: f32,
    ) -> Result<()> {
        let (work, dpi_scale) = unsafe {
            let monitor = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTONEAREST);
            let (mut dpi_x, mut dpi_y) = (96, 96);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let _ = GetMonitorInfoW(monitor, &mut info);
            (info.rcWork, dpi_x as f32 / 96.0)
        };
        let scale = dpi_scale * look.zoom;
        let margin = (SCREEN_MARGIN * dpi_scale) as i32;
        let available = (work.right - work.left - margin * 2) as f32 / scale - MARGIN * 2.0;
        let (placed, width) = self.arrange(groups, available)?;
        let size = drawing_size(width, scale);
        let position = place(&look.position, work, size, margin);
        on_bitmap(size, |dc, _| {
            let appearance = Appearance {
                dark: is_dark(look.theme),
                colors: look.colors,
            };
            self.draw(dc, size, scale, &placed, appearance, grown)?;
            update_layered(window, position, size, dc, opacity)
        })
    }

    fn draw(
        &self,
        dc: HDC,
        size: SIZE,
        scale: f32,
        placed: &[Placed],
        look: Appearance,
        grown: f32,
    ) -> Result<()> {
        let palette = Palette::new(look);
        unsafe {
            let bounds = RECT {
                left: 0,
                top: 0,
                right: size.cx,
                bottom: size.cy,
            };
            let target = &self.target;
            target.BindDC(dc, &bounds)?;
            target.SetDpi(96.0 * scale, 96.0 * scale);
            target.BeginDraw();
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            target.Clear(Some(&D2D1_COLOR_F::default()));
            // From the middle of the keys.
            let middle = |pixels: i32| pixels as f32 / scale / 2.0 * (1.0 - grown);
            target.SetTransform(&Matrix3x2 {
                M11: grown,
                M12: 0.0,
                M21: 0.0,
                M22: grown,
                M31: middle(size.cx),
                M32: middle(size.cy),
            });

            let surface = target.CreateSolidColorBrush(&palette.surface, None)?;
            let ink = target.CreateSolidColorBrush(&palette.ink, None)?;
            let shadow = target.CreateSolidColorBrush(&palette.shadow, None)?;
            let line = target.CreateSolidColorBrush(&palette.line, None)?;
            let (corners, offset) = (CAP_CORNERS, CAP_SHADOW);

            for item in placed {
                let left = MARGIN + item.left;
                let area = rect(left, MARGIN, left + item.width, MARGIN + CAP_HEIGHT);
                match &item.piece {
                    Piece::Cap(label) => {
                        let outline = rounded_rect(&self.factory, area, corners)?;
                        let below = rounded_rect(
                            &self.factory,
                            rect(
                                area.left + offset,
                                area.top + offset,
                                area.right + offset,
                                area.bottom + offset,
                            ),
                            corners,
                        )?;
                        target.FillGeometry(&below, &shadow, None);
                        target.FillGeometry(&outline, &surface, None);
                        target.DrawGeometry(&outline, &line, 1.0, None);
                        self.text(label, &self.label, area, &ink);
                    }
                    // No keycap behind these two: only an outline around the
                    // glyphs.
                    Piece::Plus => self.outlined("+", &self.plus, area, &ink, &surface),
                    Piece::Count(text) => {
                        self.outlined(text, &self.count, area, &ink, &surface);
                    }
                }
            }
            target.EndDraw(None, None)
        }
    }

    fn text(
        &self,
        text: &str,
        format: &IDWriteTextFormat,
        area: D2D_RECT_F,
        brush: &ID2D1SolidColorBrush,
    ) {
        let units: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            self.target.DrawText(
                &units,
                format,
                &area,
                brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    fn outlined(
        &self,
        text: &str,
        format: &IDWriteTextFormat,
        area: D2D_RECT_F,
        ink: &ID2D1SolidColorBrush,
        halo: &ID2D1SolidColorBrush,
    ) {
        const DIAGONAL: f32 = 0.707;
        for (x, y) in [
            (1.0, 0.0),
            (DIAGONAL, DIAGONAL),
            (0.0, 1.0),
            (-DIAGONAL, DIAGONAL),
            (-1.0, 0.0),
            (-DIAGONAL, -DIAGONAL),
            (0.0, -1.0),
            (DIAGONAL, -DIAGONAL),
        ] {
            let moved = rect(
                area.left + x * HALO,
                area.top + y * HALO,
                area.right + x * HALO,
                area.bottom + y * HALO,
            );
            self.text(text, format, moved, halo);
        }
        self.text(text, format, area, ink);
    }
}

fn is_dark(theme: Theme) -> bool {
    match theme {
        Theme::Auto => system_uses_dark_theme(),
        Theme::Light => false,
        Theme::Dark => true,
    }
}

/// Size in pixels of a drawing `width` units wide.
fn drawing_size(width: f32, scale: f32) -> SIZE {
    SIZE {
        cx: ((width + MARGIN * 2.0 + SHADOW) * scale).ceil() as i32,
        cy: ((CAP_HEIGHT + MARGIN * 2.0 + SHADOW) * scale).ceil() as i32,
    }
}

/// Top-left corner for a position such as "bottom-center".
fn place(position: &str, work: RECT, size: SIZE, margin: i32) -> POINT {
    let x = if position.ends_with("-left") {
        work.left + margin
    } else if position.ends_with("-right") {
        work.right - margin - size.cx
    } else {
        (work.left + work.right - size.cx) / 2
    };
    let y = if position.starts_with("top-") {
        work.top + margin
    } else {
        work.bottom - margin - size.cy
    };
    POINT {
        x: x.max(work.left),
        y: y.max(work.top),
    }
}

#[cfg(test)]
mod tests {
    use lb_core::config::GeneralConfig;

    use super::*;

    fn group(caps: &[&str], count: u32, typed: bool) -> Group {
        Group {
            caps: caps.iter().map(|cap| cap.to_string()).collect(),
            count,
            typed,
        }
    }

    #[test]
    fn positions_stay_on_the_work_area() {
        let work = RECT {
            left: -100,
            top: 0,
            right: 900,
            bottom: 600,
        };
        let size = SIZE { cx: 200, cy: 60 };
        let at = |position| {
            let point = place(position, work, size, 40);
            (point.x, point.y)
        };
        assert_eq!(at("bottom-center"), (300, 500));
        assert_eq!(at("top-left"), (-60, 40));
        assert_eq!(at("bottom-right"), (660, 500));
    }

    #[test]
    fn combinations_get_plus_signs_and_old_groups_leave_first() {
        let painter = Painter::new().unwrap();
        let groups = [group(&["a"], 1, true), group(&["Ctrl", "C"], 2, false)];
        let (placed, width) = painter.arrange(&groups, 1000.0).unwrap();
        let pieces: Vec<Piece> = placed.iter().map(|item| item.piece.clone()).collect();
        assert_eq!(
            pieces,
            [
                Piece::Cap("a".into()),
                Piece::Cap("Ctrl".into()),
                Piece::Plus,
                Piece::Cap("C".into()),
                Piece::Count("×2".into()),
            ]
        );
        let (narrow, narrower) = painter.arrange(&groups, width - 1.0).unwrap();
        assert_eq!(narrow.len(), 4);
        assert!(narrower < width);
    }

    /// Writes sample drawings to look at: set `LB_RENDER` to a folder.
    #[test]
    #[ignore = "writes pictures"]
    fn render_samples() {
        let folder = std::path::PathBuf::from(std::env::var_os("LB_RENDER").unwrap());
        let painter = Painter::new().unwrap();
        let typed = |ch: &str| group(&[ch], 1, true);
        let samples = [
            (
                "shortcuts",
                vec![
                    group(&["Ctrl", "C"], 1, false),
                    group(&["Win", "Shift", "S"], 1, false),
                    group(&["←"], 5, false),
                    group(&["Esc"], 1, false),
                ],
            ),
            (
                "typing",
                vec![
                    typed("B"),
                    typed("o"),
                    typed("n"),
                    typed("␣"),
                    typed("é"),
                    typed("@"),
                    group(&["Enter"], 1, false),
                    group(&["Ctrl", "Alt", "Del"], 1, false),
                ],
            ),
        ];
        for (name, groups) in samples {
            for (theme, dark) in [("light", false), ("dark", true)] {
                let scale = 2.0;
                let (placed, width) = painter.arrange(&groups, 2000.0).unwrap();
                let size = drawing_size(width, scale);
                on_bitmap(size, |dc, bits| {
                    painter.draw(
                        dc,
                        size,
                        scale,
                        &placed,
                        Appearance {
                            dark,
                            colors: GeneralConfig::default().native_colors(dark),
                        },
                        1.0,
                    )?;
                    let length = (size.cx * size.cy * 4) as usize;
                    let pixels = unsafe { std::slice::from_raw_parts(bits, length) };
                    // Width, height, then premultiplied BGRA rows.
                    let mut file = Vec::with_capacity(length + 8);
                    file.extend(size.cx.to_le_bytes());
                    file.extend(size.cy.to_le_bytes());
                    file.extend_from_slice(pixels);
                    std::fs::write(folder.join(format!("{name}-{theme}.bgra")), file).unwrap();
                    Ok(())
                })
                .unwrap();
            }
        }
    }
}
