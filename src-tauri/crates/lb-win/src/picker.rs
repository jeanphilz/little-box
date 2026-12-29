//! Colour picker: the screen is frozen under a window that covers it, and a
//! magnifier follows the pointer. A click takes the colour; Escape or a right
//! click gives up.

use std::cell::RefCell;
use std::ffi::c_void;

use lb_core::colors::{self, Rgb};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_DRAW_TEXT_OPTIONS_NONE,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, ID2D1DCRenderTarget, ID2D1Factory,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL,
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat,
};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, BitBlt, CAPTUREBLT, CreateCompatibleDC,
    CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, EndPaint, GetDC, GetMonitorInfoW,
    HBITMAP, HDC, HGDIOBJ, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, PAINTSTRUCT,
    ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
    SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SPACE, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

use crate::popup::{Corners, on_bitmap, rect, renderer, rounded_rect, text_format, update_layered};

/// Pixels shown on each side of the one that is pointed at.
const REACH: i32 = 6;
/// Side of a magnified pixel, in units of 96 DPI.
const CELL: f32 = 12.0;
const GRID: f32 = CELL * (REACH * 2 + 1) as f32;
const LABEL: f32 = 38.0;
const BORDER: f32 = 4.0;
const WIDTH: f32 = GRID + BORDER * 2.0;
const HEIGHT: f32 = GRID + LABEL + BORDER * 2.0;
const CORNERS: Corners = ([16.0; 4], [16.0; 4]);
/// From the pointer to the magnifier.
const GAP: f32 = 18.0;
/// The magnifier stays this long on what was copied.
const SAID_MS: u32 = 800;

const WATCH_TIMER: usize = 1;
const SAID_TIMER: usize = 2;

/// The screens as they were, in memory.
struct Shot {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *const u8,
    /// All the screens together, in pixels.
    area: RECT,
}

impl Shot {
    fn take() -> Result<Self> {
        unsafe {
            let left = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let top = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let width = GetSystemMetrics(SM_CXVIRTUALSCREEN);
            let height = GetSystemMetrics(SM_CYVIRTUALSCREEN);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    // Negative height: first row at the top.
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let dc = CreateCompatibleDC(None);
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            {
                Ok(bitmap) => bitmap,
                Err(error) => {
                    let _ = DeleteDC(dc);
                    return Err(error);
                }
            };
            let shot = Self {
                dc,
                bitmap,
                previous: SelectObject(dc, bitmap.into()),
                bits: bits.cast(),
                area: RECT {
                    left,
                    top,
                    right: left + width,
                    bottom: top + height,
                },
            };
            let screen = GetDC(None);
            let copied = BitBlt(
                dc,
                0,
                0,
                width,
                height,
                Some(screen),
                left,
                top,
                SRCCOPY | CAPTUREBLT,
            );
            ReleaseDC(None, screen);
            copied?;
            Ok(shot)
        }
    }

    /// Colour at this point of the screens; `None` outside.
    fn color(&self, x: i32, y: i32) -> Option<Rgb> {
        let area = &self.area;
        if x < area.left || x >= area.right || y < area.top || y >= area.bottom {
            return None;
        }
        let width = (area.right - area.left) as usize;
        let at = ((y - area.top) as usize * width + (x - area.left) as usize) * 4;
        // Blue, green, red, unused: the point is inside the picture.
        let pixel = unsafe { std::slice::from_raw_parts(self.bits.add(at), 3) };
        Some([pixel[2], pixel[1], pixel[0]])
    }
}

impl Drop for Shot {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

struct Painter {
    factory: ID2D1Factory,
    target: ID2D1DCRenderTarget,
    label: IDWriteTextFormat,
}

struct Picker {
    shot: Shot,
    painter: Painter,
    /// Follows the pointer; the mouse goes through it.
    magnifier: HWND,
    /// How the colour will be written.
    write: Box<dyn Fn(Rgb) -> String>,
    chosen: Option<Rgb>,
    /// Escape was already down when it opened.
    escaped: bool,
}

thread_local! {
    static PICKER: RefCell<Option<Picker>> = const { RefCell::new(None) };
}

fn with_picker<T>(action: impl FnOnce(&mut Picker) -> T) -> Option<T> {
    PICKER.with(|cell| {
        cell.try_borrow_mut()
            .ok()
            .and_then(|mut picker| picker.as_mut().map(action))
    })
}

/// Lets the user point at a colour. `picked` receives it as soon as it is chosen,
/// while the magnifier still shows it. `None`: they gave up. Blocks.
pub fn pick_color(
    write: impl Fn(Rgb) -> String + 'static,
    picked: impl FnOnce(Rgb),
) -> Result<Option<Rgb>> {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let (factory, target) = renderer()?;
        let texts: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let painter = Painter {
            label: text_format(&texts, 15.0, DWRITE_FONT_WEIGHT_SEMI_BOLD)?,
            factory,
            target,
        };
        let shot = Shot::take()?;
        let area = shot.area;
        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_CROSS)?,
            lpszClassName: w!("LittleBoxPicker"),
            ..Default::default()
        };
        // Fails harmlessly if the class already exists.
        RegisterClassW(&class);
        let create = |style, name, owner| {
            CreateWindowExW(
                style | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                w!("LittleBoxPicker"),
                name,
                WS_POPUP,
                area.left,
                area.top,
                area.right - area.left,
                area.bottom - area.top,
                owner,
                None,
                Some(instance),
                None,
            )
        };
        let screen = create(WINDOW_EX_STYLE(0), w!("Colour picker"), None)?;
        // Owned by the screen: always above it.
        let magnifier = match create(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
            w!("Magnifier"),
            Some(screen),
        ) {
            Ok(magnifier) => magnifier,
            Err(error) => {
                let _ = DestroyWindow(screen);
                return Err(error);
            }
        };
        PICKER.set(Some(Picker {
            shot,
            painter,
            magnifier,
            write: Box::new(write),
            chosen: None,
            escaped: is_down(VK_ESCAPE.0),
        }));

        let _ = ShowWindow(screen, SW_SHOW);
        let _ = SetForegroundWindow(screen);
        follow();
        let _ = ShowWindow(magnifier, SW_SHOWNOACTIVATE);
        SetTimer(Some(screen), WATCH_TIMER, 30, None);

        let mut picked = Some(picked);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            DispatchMessageW(&message);
            if let Some(Some(color)) = with_picker(|picker| picker.chosen)
                && let Some(picked) = picked.take()
            {
                // The screen is live again; only the magnifier says what was taken.
                let _ = DestroyWindow(screen);
                SetTimer(Some(magnifier), SAID_TIMER, SAID_MS, None);
                picked(color);
            }
        }
        let _ = DestroyWindow(screen);
        let _ = DestroyWindow(magnifier);
        Ok(PICKER.take().and_then(|picker| picker.chosen))
    }
}

fn is_down(key: u16) -> bool {
    unsafe { GetAsyncKeyState(i32::from(key)) < 0 }
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_PAINT => {
            paint(window);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEMOVE => {
            follow();
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            choose();
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        WM_KEYDOWN => {
            key(wparam.0 as u16);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == WATCH_TIMER => {
            // Windows can refuse the keyboard to this window: Escape works anyway.
            let pressed = is_down(VK_ESCAPE.0);
            let leave = with_picker(|picker| {
                picker.escaped &= pressed;
                pressed && !picker.escaped && picker.chosen.is_none()
            });
            if leave == Some(true) {
                unsafe { PostQuitMessage(0) };
            }
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == SAID_TIMER => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // Another window came in front: the frozen screen must not hide it.
        WM_ACTIVATE if wparam.0 as u32 & 0xFFFF == WA_INACTIVE => {
            if with_picker(|picker| picker.chosen.is_none()) == Some(true) {
                unsafe { PostQuitMessage(0) };
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

/// The arrows move by one pixel: the mouse alone is not that precise.
fn key(key: u16) {
    let step = |x: i32, y: i32| unsafe {
        let mut at = POINT::default();
        if GetCursorPos(&mut at).is_ok() {
            let _ = SetCursorPos(at.x + x, at.y + y);
        }
    };
    match key {
        key if key == VK_LEFT.0 => step(-1, 0),
        key if key == VK_RIGHT.0 => step(1, 0),
        key if key == VK_UP.0 => step(0, -1),
        key if key == VK_DOWN.0 => step(0, 1),
        key if key == VK_RETURN.0 || key == VK_SPACE.0 => choose(),
        _ => {}
    }
}

fn paint(window: HWND) {
    unsafe {
        let mut paint = PAINTSTRUCT::default();
        let dc = BeginPaint(window, &mut paint);
        let area = paint.rcPaint;
        with_picker(|picker| {
            let _ = BitBlt(
                dc,
                area.left,
                area.top,
                area.right - area.left,
                area.bottom - area.top,
                Some(picker.shot.dc),
                area.left,
                area.top,
                SRCCOPY,
            );
        });
        let _ = EndPaint(window, &paint);
    }
}

fn choose() {
    let mut at = POINT::default();
    if unsafe { GetCursorPos(&mut at) }.is_err() {
        return;
    }
    with_picker(|picker| {
        if picker.chosen.is_none() {
            picker.chosen = picker.shot.color(at.x, at.y);
            let _ = picker.magnify(at);
        }
    });
}

/// Draws the magnifier next to the pointer.
fn follow() {
    let mut at = POINT::default();
    if unsafe { GetCursorPos(&mut at) }.is_ok() {
        with_picker(|picker| {
            if picker.chosen.is_none() {
                let _ = picker.magnify(at);
            }
        });
    }
}

/// Corner of the magnifier: below and to the right of the pointer, or on the other
/// side near an edge.
fn beside(at: POINT, screen: RECT, size: SIZE, gap: i32) -> POINT {
    let side = |at: i32, size: i32, start: i32, end: i32| {
        let after = at + gap;
        let place = if after + size > end {
            at - gap - size
        } else {
            after
        };
        place.max(start)
    };
    POINT {
        x: side(at.x, size.cx, screen.left, screen.right),
        y: side(at.y, size.cy, screen.top, screen.bottom),
    }
}

impl Picker {
    fn magnify(&self, at: POINT) -> Result<()> {
        let (screen, scale) = unsafe {
            let monitor = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST);
            let (mut dpi_x, mut dpi_y) = (96, 96);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let _ = GetMonitorInfoW(monitor, &mut info);
            (info.rcMonitor, dpi_x as f32 / 96.0)
        };
        let size = SIZE {
            cx: (WIDTH * scale).ceil() as i32,
            cy: (HEIGHT * scale).ceil() as i32,
        };
        let position = beside(at, screen, size, (GAP * scale) as i32);
        on_bitmap(size, |dc, _| {
            self.draw(dc, size, scale, at)?;
            update_layered(self.magnifier, position, size, dc, 1.0)
        })
    }

    fn draw(&self, dc: HDC, size: SIZE, scale: f32, at: POINT) -> Result<()> {
        let Painter {
            factory,
            target,
            label,
        } = &self.painter;
        let paint = |[red, green, blue]: Rgb| D2D1_COLOR_F {
            r: f32::from(red) / 255.0,
            g: f32::from(green) / 255.0,
            b: f32::from(blue) / 255.0,
            a: 1.0,
        };
        let pointed = self
            .chosen
            .or_else(|| self.shot.color(at.x, at.y))
            .unwrap_or_default();
        let (black, white) = ([20, 20, 22], [255, 255, 255]);
        unsafe {
            target.BindDC(
                dc,
                &RECT {
                    left: 0,
                    top: 0,
                    right: size.cx,
                    bottom: size.cy,
                },
            )?;
            target.SetDpi(96.0 * scale, 96.0 * scale);
            target.BeginDraw();
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            target.Clear(Some(&D2D1_COLOR_F::default()));
            let brush = target.CreateSolidColorBrush(&paint(white), None)?;
            let shape = |inset: f32| {
                rounded_rect(
                    factory,
                    rect(inset, inset, WIDTH - inset, HEIGHT - inset),
                    (
                        CORNERS.0.map(|radius| radius - inset),
                        CORNERS.1.map(|radius| radius - inset),
                    ),
                )
            };
            // The whole plate takes the colour, with a rim that shows on any
            // background.
            brush.SetColor(&paint(black));
            target.FillGeometry(&shape(0.0)?, &brush, None);
            brush.SetColor(&paint(white));
            target.FillGeometry(&shape(1.0)?, &brush, None);
            brush.SetColor(&paint(pointed));
            target.FillGeometry(&shape(2.5)?, &brush, None);

            // Between two pixels, nothing must show.
            target.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
            for row in -REACH..=REACH {
                for column in -REACH..=REACH {
                    let color = self.shot.color(at.x + column, at.y + row).unwrap_or(black);
                    let left = BORDER + (column + REACH) as f32 * CELL;
                    let top = BORDER + (row + REACH) as f32 * CELL;
                    // The corners of the plate stay round.
                    let corner = row.abs() == REACH && column.abs() == REACH;
                    if row == -REACH && corner {
                        continue;
                    }
                    brush.SetColor(&paint(color));
                    target.FillRectangle(&rect(left, top, left + CELL, top + CELL), &brush);
                }
            }
            target.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            let start = BORDER + REACH as f32 * CELL;
            for (inset, color) in [(0.0, black), (1.5, white)] {
                brush.SetColor(&paint(color));
                let mark = rect(
                    start - 2.0 + inset,
                    start - 2.0 + inset,
                    start + CELL + 2.0 - inset,
                    start + CELL + 2.0 - inset,
                );
                target.DrawRectangle(&mark, &brush, 1.5, None);
            }

            brush.SetColor(&paint(if colors::is_light(pointed) {
                black
            } else {
                white
            }));
            let mut written = (self.write)(pointed);
            if self.chosen.is_some() {
                written.insert_str(0, "✓  ");
            }
            let units: Vec<u16> = written.encode_utf16().collect();
            target.DrawText(
                &units,
                label,
                &rect(BORDER, BORDER + GRID, WIDTH - BORDER, HEIGHT - BORDER),
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
                DWRITE_MEASURING_MODE_NATURAL,
            );
            target.EndDraw(None, None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_magnifier_stays_on_the_screen() {
        let screen = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let size = SIZE { cx: 160, cy: 200 };
        let place = |x, y| {
            let POINT { x, y } = beside(POINT { x, y }, screen, size, 18);
            (x, y)
        };
        assert_eq!(place(100, 100), (118, 118));
        assert_eq!(place(1919, 1079), (1741, 861));
        assert_eq!(place(0, 1000), (18, 782));
    }

    #[test]
    fn the_colours_of_a_shot() {
        let shot = Shot::take().unwrap();
        assert!(shot.color(shot.area.left, shot.area.top).is_some());
        assert!(
            shot.color(shot.area.right - 1, shot.area.bottom - 1)
                .is_some()
        );
        assert_eq!(shot.color(shot.area.right, shot.area.top), None);
    }
}
