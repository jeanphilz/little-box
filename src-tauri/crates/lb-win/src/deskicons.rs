//! Where the icons of the desktop are, as Explorer placed them.

use std::sync::atomic::{AtomicIsize, Ordering};

use lb_core::widgets::{Area, Icons};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::{
    CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, IDispatch, IServiceProvider,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Controls::LVM_GETITEMCOUNT;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::{
    FOLDERFLAGS, FOLDERVIEWMODE, FWF_AUTOARRANGE, FWF_NOICONS, FWF_SNAPTOGRID, IFolderView2,
    IShellBrowser, IShellWindows, SID_STopLevelBrowser, SVGIO_ALLVIEW, SWC_DESKTOP,
    SWFO_NEEDDISPATCH, ShellWindows,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, IsWindowVisible, SMTO_ABORTIFHUNG, SendMessageTimeoutW,
};
use windows::core::{Interface, Result, w};

use crate::files::on_shell_thread;

/// Window of Explorer that holds the icons, once it was found.
static VIEW: AtomicIsize = AtomicIsize::new(0);

/// Nothing if Explorer does not answer.
pub fn desktop_icons() -> Icons {
    on_shell_thread(|| unsafe { read(false) }.unwrap_or_default()).unwrap_or_default()
}

/// Whether the icons are shown, and how many: quick to ask, to know when they
/// have to be read again.
pub fn desktop_icons_mark() -> (bool, isize) {
    let view = HWND(VIEW.load(Ordering::Acquire) as *mut _);
    unsafe {
        let Ok(list) = FindWindowExW(Some(view), None, w!("SysListView32"), None) else {
            return (false, 0);
        };
        let mut count = 0usize;
        SendMessageTimeoutW(
            list,
            LVM_GETITEMCOUNT,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            200,
            Some(&mut count),
        );
        (IsWindowVisible(list).as_bool(), count as isize)
    }
}

/// `hidden`: even those that are not shown, for the tests.
unsafe fn read(hidden: bool) -> Result<Icons> {
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
        let mut handle = 0i32;
        let desktop: IDispatch = windows.FindWindowSW(
            &VARIANT::from(0i32),
            &VARIANT::default(),
            SWC_DESKTOP,
            &mut handle,
            SWFO_NEEDDISPATCH,
        )?;
        let browser: IShellBrowser = desktop
            .cast::<IServiceProvider>()?
            .QueryService(&SID_STopLevelBrowser)?;
        let shown = browser.QueryActiveShellView()?;
        let window = shown.GetWindow()?;
        let view: IFolderView2 = shown.cast()?;
        VIEW.store(window.0 as isize, Ordering::Release);
        let flags = view.GetCurrentFolderFlags()?;
        let has = |flag: FOLDERFLAGS| flags & flag.0 as u32 != 0;
        let free = !has(FWF_SNAPTOGRID) && !has(FWF_AUTOARRANGE);
        if has(FWF_NOICONS) && !hidden {
            return Ok(Icons {
                places: Vec::new(),
                free,
            });
        }
        Ok(Icons {
            places: places(&view, window)?,
            free,
        })
    }
}

unsafe fn places(view: &IFolderView2, window: HWND) -> Result<Vec<Area>> {
    unsafe {
        let mut spacing = POINT::default();
        view.GetSpacing(&mut spacing)?;
        let mut mode = FOLDERVIEWMODE::default();
        let mut icon = 0i32;
        view.GetViewModeAndIconSize(&mut mode, &mut icon)?;
        // The only size that is not in pixels of the screen.
        let icon = icon * GetDpiForWindow(window).max(96) as i32 / 96;
        let mut corner = POINT::default();
        let _ = ClientToScreen(window, &mut corner);

        let count = view.ItemCount(SVGIO_ALLVIEW)?;
        let mut found = Vec::with_capacity(count.max(0) as usize);
        for index in 0..count {
            let item = view.Item(index)?;
            let place = view.GetItemPosition(item);
            CoTaskMemFree(Some(item as *const _));
            // Gone in the meantime.
            let Ok(place) = place else { continue };
            found.push(around(place, corner, spacing, icon));
        }
        Ok(found)
    }
}

/// The icon is in the middle of its cell, its name below.
fn around(place: POINT, corner: POINT, spacing: POINT, icon: i32) -> Area {
    let left = corner.x + place.x - (spacing.x - icon).max(0) / 2;
    [
        f64::from(left),
        f64::from(corner.y + place.y),
        f64::from(spacing.x),
        f64::from(spacing.y),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_icon_takes_its_whole_cell() {
        let point = |x, y| POINT { x, y };
        assert_eq!(
            around(point(20, 2), point(-1920, 0), point(76, 100), 48),
            [-1914.0, 2.0, 76.0, 100.0]
        );
    }

    /// `cargo test -p lb-win desktop_icons -- --ignored --nocapture`
    #[test]
    #[ignore = "reads the desktop of this session"]
    fn shows_the_desktop_icons() {
        let icons = on_shell_thread(|| unsafe { read(true) }).unwrap().unwrap();
        let first = &icons.places[..icons.places.len().min(4)];
        println!(
            "{} icons, the first ones at {first:?}, free: {}, mark: {:?}",
            icons.places.len(),
            icons.free,
            desktop_icons_mark()
        );
    }
}
