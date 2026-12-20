//! Icons of shortcuts and files, as Explorer shows them.

use std::ffi::c_void;
use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;

use lb_core::picture;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits,
    GetObjectW, HBITMAP, HDC, HGDIOBJ, ReleaseDC,
};
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON,
    SHGetFileInfoW, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY,
};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};
use windows::core::PCWSTR;

/// Largest side accepted, in pixels: Explorer's "large" icons are 32.
const MAX_SIDE: i32 = 256;
/// Side asked from the shell, in pixels: sharp up to 150 % display scaling.
const WANTED_SIDE: i32 = 64;

/// PNG of the icon of a file, folder or shortcut (a `.lnk` gives the icon of
/// its target). `None` if the shell has none.
pub fn icon_png(path: &str) -> Option<Vec<u8>> {
    // The shell loads icon handlers that need a COM apartment on this thread.
    // S_FALSE (already initialised) also needs its uninitialisation; a thread
    // already in another mode must not be touched.
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    // The image factory gives the icon of the target, without the arrow
    // Explorer draws over a shortcut, and in a larger size. Older shells and
    // odd items only answer the plain icon.
    let png = unsafe { item_image(path).or_else(|| shell_icon(path)) };
    if com.is_ok() {
        unsafe { CoUninitialize() };
    }
    png
}

unsafe fn item_image(path: &str) -> Option<Vec<u8>> {
    let wide = wide(path);
    let factory: IShellItemImageFactory =
        unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None) }.ok()?;
    let bitmap = unsafe {
        factory.GetImage(
            SIZE {
                cx: WANTED_SIDE,
                cy: WANTED_SIDE,
            },
            SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK,
        )
    }
    .ok()?;
    let png = unsafe { premultiplied_to_png(bitmap) };
    let _ = unsafe { DeleteObject(HGDIOBJ(bitmap.0)) };
    png
}

/// The shell gives 32-bit bitmaps with premultiplied alpha.
unsafe fn premultiplied_to_png(bitmap: HBITMAP) -> Option<Vec<u8>> {
    let (width, height) = unsafe { size_of_bitmap(bitmap)? };
    let dc = unsafe { GetDC(None) };
    let pixels = unsafe { pixels(dc, bitmap, width, height) };
    unsafe { ReleaseDC(None, dc) };
    let mut bgra = pixels?;
    if bgra.as_chunks::<4>().0.iter().all(|px| px[3] == 0) {
        return None;
    }
    for px in bgra.as_chunks_mut::<4>().0 {
        let alpha = u32::from(px[3]);
        if alpha != 0 && alpha != 255 {
            for channel in &mut px[..3] {
                *channel = (u32::from(*channel) * 255 / alpha).min(255) as u8;
            }
        }
        px.swap(0, 2);
    }
    picture::rgba_to_png(width as u32, height as u32, &bgra).map(|png| png.data)
}

unsafe fn size_of_bitmap(bitmap: HBITMAP) -> Option<(i32, i32)> {
    let mut size = BITMAP::default();
    let read = unsafe {
        GetObjectW(
            HGDIOBJ(bitmap.0),
            size_of::<BITMAP>() as i32,
            Some((&mut size as *mut BITMAP).cast::<c_void>()),
        )
    };
    let (width, height) = (size.bmWidth, size.bmHeight);
    (read != 0 && width > 0 && height > 0 && width <= MAX_SIDE && height <= MAX_SIDE)
        .then_some((width, height))
}

fn wide(text: &str) -> Vec<u16> {
    std::ffi::OsStr::new(text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

unsafe fn shell_icon(path: &str) -> Option<Vec<u8>> {
    let wide = wide(path);
    let mut info = SHFILEINFOW::default();
    let found = unsafe {
        SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if found == 0 || info.hIcon.is_invalid() {
        return None;
    }
    let png = unsafe { icon_to_png(info.hIcon) };
    let _ = unsafe { DestroyIcon(info.hIcon) };
    png
}

unsafe fn icon_to_png(icon: HICON) -> Option<Vec<u8>> {
    let mut parts = ICONINFO::default();
    unsafe { GetIconInfo(icon, &mut parts) }.ok()?;
    let png = unsafe { bitmaps_to_png(parts.hbmColor, parts.hbmMask) };
    for bitmap in [parts.hbmColor, parts.hbmMask] {
        if !bitmap.is_invalid() {
            let _ = unsafe { DeleteObject(HGDIOBJ(bitmap.0)) };
        }
    }
    png
}

/// Pixels of a bitmap, blue-green-red-alpha, row by row from the top.
unsafe fn pixels(dc: HDC, bitmap: HBITMAP, width: i32, height: i32) -> Option<Vec<u8>> {
    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            // Negative: top-down.
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut data = vec![0u8; width as usize * height as usize * 4];
    let lines = unsafe {
        GetDIBits(
            dc,
            bitmap,
            0,
            height as u32,
            Some(data.as_mut_ptr().cast::<c_void>()),
            &mut header,
            DIB_RGB_COLORS,
        )
    };
    (lines == height).then_some(data)
}

unsafe fn bitmaps_to_png(color: HBITMAP, mask: HBITMAP) -> Option<Vec<u8>> {
    if color.is_invalid() {
        return None;
    }
    let (width, height) = unsafe { size_of_bitmap(color)? };
    let dc = unsafe { GetDC(None) };
    let mut bgra = unsafe { pixels(dc, color, width, height) };
    let mut cut_out = None;
    // Old icons have no alpha channel: their transparency is in the mask.
    if bgra
        .as_ref()
        .is_some_and(|p| p.as_chunks::<4>().0.iter().all(|px| px[3] == 0))
        && !mask.is_invalid()
    {
        cut_out = unsafe { pixels(dc, mask, width, height) };
    }
    unsafe { ReleaseDC(None, dc) };

    let bgra = bgra.as_mut()?;
    if let Some(mask) = cut_out {
        for (px, hole) in bgra
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(mask.as_chunks::<4>().0)
        {
            px[3] = if hole[0] == 0 { 255 } else { 0 };
        }
    }
    for px in bgra.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    picture::rgba_to_png(width as u32, height as u32, bgra).map(|png| png.data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_icon_of_a_program() {
        let windows = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let png = icon_png(&format!(r"{windows}\System32\notepad.exe")).expect("an icon");
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        let (width, height) = lb_core::picture::png_size(&png).expect("a PNG");
        assert!(width >= 16 && width == height);
    }

    #[test]
    fn a_missing_file_has_no_icon_and_does_not_panic() {
        // The shell may still answer with a generic icon: only no crash is required.
        let _ = icon_png(r"C:\this\does\not\exist.lnk");
    }
}
