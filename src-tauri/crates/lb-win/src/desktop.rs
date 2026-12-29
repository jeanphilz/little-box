//! Clipboard, global shortcuts and desktop actions. A thread with an invisible
//! window receives the notifications; it is also the only one that touches the
//! clipboard.

use std::cell::RefCell;
use std::sync::mpsc::channel;
use std::thread::JoinHandle;

use lb_core::keys;
use lb_core::picture;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize, IPersistFile, STGM_READ,
};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Ole::{CF_DIB, CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{
    BHID_EnumItems, DROPFILES, DragQueryFileW, FOLDERID_AppsFolder, HDROP, IEnumShellItems,
    IShellItem, IShellLinkW, KF_FLAG_DEFAULT, SHCreateItemFromParsingName, SHGetKnownFolderItem,
    SIGDN, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING, SLGP_UNCPRIORITY, ShellExecuteW,
    ShellLink,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Interface, PCWSTR, Result, w};

use crate::files::on_shell_thread;
use crate::inject;

/// Beyond this, a text is not kept.
const MAX_TEXT: usize = 200_000;
const MAX_FILES: usize = 500;
const WM_APP_HOTKEYS: u32 = WM_APP + 1;
const WM_APP_WRITE: u32 = WM_APP + 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    Clipboard = 0,
    Launcher = 1,
    Color = 2,
}

#[derive(Debug)]
pub enum DesktopEvent {
    /// New clipboard content: text, files or image.
    Copied {
        text: String,
        files: Vec<String>,
        picture: Option<Picture>,
    },
    /// Shortcut pressed, with the window that was active.
    Shortcut { shortcut: Shortcut, window: isize },
}

pub type DesktopListener = Box<dyn Fn(DesktopEvent) + Send>;

/// Copied image, as its author provided it.
#[derive(Debug)]
pub enum Picture {
    Png(Vec<u8>),
    Dib(Vec<u8>),
}

/// What gets put in the clipboard.
#[derive(Debug, Clone, Copy)]
pub enum Content<'a> {
    Text(&'a str),
    Files(&'a [String]),
    /// Both formats of the same image.
    Image {
        png: &'a [u8],
        dib: &'a [u8],
    },
}

/// `None`: feature disabled.
#[derive(Debug, Clone, Default)]
pub struct DesktopSettings {
    pub clipboard: Option<Vec<u32>>,
    pub launcher: Option<Vec<u32>>,
    pub color: Option<Vec<u32>>,
    /// Also keep copied images.
    pub images: bool,
}

struct State {
    listener: DesktopListener,
    watch: bool,
    images: bool,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

pub struct Desktop {
    window: isize,
    thread: Option<JoinHandle<()>>,
}

impl Desktop {
    pub fn start(listener: DesktopListener) -> Result<Self> {
        let (ready_tx, ready_rx) = channel();
        let thread = std::thread::Builder::new()
            .name("lb-desktop".into())
            .spawn(move || {
                let window = create_window();
                let ok = window.is_ok();
                STATE.set(Some(State {
                    listener,
                    watch: false,
                    images: false,
                }));
                let _ = ready_tx.send(window.map(|w| w.0 as isize));
                if !ok {
                    return;
                }
                let mut message = MSG::default();
                unsafe {
                    while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                        DispatchMessageW(&message);
                    }
                }
            })
            .map_err(|_| windows::core::Error::from_thread())?;
        let window = ready_rx
            .recv()
            .map_err(|_| windows::core::Error::from_thread())??;
        Ok(Self {
            window,
            thread: Some(thread),
        })
    }

    fn send(&self, message: u32, value: *const std::ffi::c_void) -> isize {
        unsafe {
            SendMessageW(
                HWND(self.window as *mut _),
                message,
                None,
                Some(LPARAM(value as isize)),
            )
            .0
        }
    }

    /// Applies the settings and returns the shortcuts refused by Windows
    /// (already taken by another program).
    pub fn configure(&self, settings: &DesktopSettings) -> Vec<Shortcut> {
        let refused = self.send(WM_APP_HOTKEYS, (&raw const *settings).cast());
        [Shortcut::Clipboard, Shortcut::Launcher, Shortcut::Color]
            .into_iter()
            .filter(|&s| refused & (1 << s as isize) != 0)
            .collect()
    }

    /// Puts a history item in the clipboard.
    pub fn copy(&self, content: Content<'_>) -> bool {
        self.send(WM_APP_WRITE, (&raw const content).cast()) != 0
    }

    /// Window that receives `WM_HOTKEY`, including from the keyboard hook.
    pub fn window(&self) -> isize {
        self.window
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        unsafe {
            let _ = PostMessageW(
                Some(HWND(self.window as *mut _)),
                WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
            );
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn create_window() -> Result<HWND> {
    unsafe {
        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: w!("LittleBoxDesktop"),
            ..Default::default()
        };
        RegisterClassW(&class);
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("LittleBoxDesktop"),
            w!(""),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance),
            None,
        )
    }
}

/// Modifiers and virtual key of a shortcut.
fn hotkey(ids: &[u32]) -> Option<(HOT_KEY_MODIFIERS, u32)> {
    let mut modifiers = MOD_NOREPEAT;
    let mut key = None;
    for &id in ids {
        match id {
            0x1D | 0x11D => modifiers |= MOD_CONTROL,
            0x2A | 0x36 => modifiers |= MOD_SHIFT,
            0x38 | 0x138 => modifiers |= MOD_ALT,
            0x15B | 0x15C => modifiers |= MOD_WIN,
            _ if id & keys::VIRTUAL != 0 => key = Some(id & 0xFF),
            _ => {
                let prefix = if id & keys::EXTENDED != 0 { 0xE000 } else { 0 };
                let vk = unsafe { MapVirtualKeyW(prefix | (id & 0xFF), MAPVK_VSC_TO_VK_EX) };
                key = (vk != 0).then_some(vk);
            }
        }
    }
    key.map(|key| (modifiers, key))
}

fn apply(window: HWND, settings: &DesktopSettings) -> isize {
    let mut refused = 0;
    for (shortcut, ids) in [
        (Shortcut::Clipboard, &settings.clipboard),
        (Shortcut::Launcher, &settings.launcher),
        (Shortcut::Color, &settings.color),
    ] {
        let id = shortcut as i32;
        unsafe {
            let _ = UnregisterHotKey(Some(window), id);
        }
        let Some(ids) = ids else { continue };
        let registered = hotkey(ids).is_some_and(|(modifiers, key)| unsafe {
            RegisterHotKey(Some(window), id, modifiers, key).is_ok()
        });
        if !registered {
            refused |= 1 << shortcut as isize;
        }
    }
    let watch = settings.clipboard.is_some();
    STATE.with_borrow_mut(|state| {
        let Some(state) = state else { return };
        state.images = settings.images;
        if state.watch != watch {
            let done = unsafe {
                if watch {
                    AddClipboardFormatListener(window)
                } else {
                    RemoveClipboardFormatListener(window)
                }
            };
            if done.is_ok() {
                state.watch = watch;
            }
        }
    });
    refused
}

fn emit(event: DesktopEvent) {
    STATE.with_borrow(|state| {
        if let Some(state) = state {
            (state.listener)(event);
        }
    });
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_CLIPBOARDUPDATE => {
            let images = STATE.with_borrow(|state| state.as_ref().is_some_and(|s| s.images));
            // The clipboard is closed again before any processing.
            if let Some(event) = read(window, images) {
                emit(event);
            }
        }
        WM_HOTKEY => {
            let shortcut = match wparam.0 {
                id if id == Shortcut::Clipboard as usize => Shortcut::Clipboard,
                id if id == Shortcut::Color as usize => Shortcut::Color,
                _ => Shortcut::Launcher,
            };
            let active = unsafe { GetForegroundWindow() }.0 as isize;
            emit(DesktopEvent::Shortcut {
                shortcut,
                window: active,
            });
        }
        WM_APP_HOTKEYS => {
            // Synchronous send: the caller keeps the value alive.
            let settings = unsafe { &*(lparam.0 as *const DesktopSettings) };
            return LRESULT(apply(window, settings));
        }
        WM_APP_WRITE => {
            let content = unsafe { *(lparam.0 as *const Content<'_>) };
            return LRESULT(isize::from(write(window, content).is_ok()));
        }
        WM_CLOSE => unsafe {
            let _ = DestroyWindow(window);
        },
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

struct Clipboard;

impl Clipboard {
    /// Another program sometimes holds the clipboard for a brief moment.
    fn open(window: HWND) -> Option<Self> {
        for _ in 0..10 {
            if unsafe { OpenClipboard(Some(window)) }.is_ok() {
                return Some(Self);
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        None
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

/// Content that its author (password manager) asks not to be kept.
fn is_private() -> bool {
    unsafe {
        for name in [
            w!("ExcludeClipboardContentFromMonitorProcessing"),
            w!("Clipboard Viewer Ignore"),
        ] {
            if IsClipboardFormatAvailable(RegisterClipboardFormatW(name)).is_ok() {
                return true;
            }
        }
        let history = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));
        if IsClipboardFormatAvailable(history).is_ok()
            && let Ok(handle) = GetClipboardData(history)
        {
            let memory = HGLOBAL(handle.0);
            let value = GlobalLock(memory).cast::<u32>();
            if !value.is_null() {
                let excluded = GlobalSize(memory) >= 4 && *value == 0;
                let _ = GlobalUnlock(memory);
                return excluded;
            }
        }
    }
    false
}

/// Copy of a clipboard block, if it exists and has a reasonable size.
unsafe fn bytes(format: u32, limit: usize) -> Option<Vec<u8>> {
    unsafe {
        let memory = HGLOBAL(GetClipboardData(format).ok()?.0);
        let size = GlobalSize(memory);
        if size == 0 || size > limit {
            return None;
        }
        let data = GlobalLock(memory).cast::<u8>();
        if data.is_null() {
            return None;
        }
        let copy = std::slice::from_raw_parts(data, size).to_vec();
        let _ = GlobalUnlock(memory);
        Some(copy)
    }
}

/// Format under which most programs offer a PNG image.
fn png_format() -> u32 {
    unsafe { RegisterClipboardFormatW(w!("PNG")) }
}

unsafe fn read_picture() -> Option<Picture> {
    unsafe {
        // Some slack: the block can be larger than the image.
        if let Some(png) = bytes(png_format(), picture::MAX_PNG + 4096)
            && let Some(png) = picture::trim_png(&png)
        {
            return Some(Picture::Png(png.to_vec()));
        }
        bytes(u32::from(CF_DIB.0), picture::MAX_DIB).map(Picture::Dib)
    }
}

unsafe fn read_text() -> Option<String> {
    unsafe {
        let handle = GetClipboardData(u32::from(CF_UNICODETEXT.0)).ok()?;
        let memory = HGLOBAL(handle.0);
        let data = GlobalLock(memory).cast::<u16>();
        if data.is_null() {
            return None;
        }
        let capacity = GlobalSize(memory) / 2;
        let units = std::slice::from_raw_parts(data, capacity);
        let length = units.iter().position(|&u| u == 0).unwrap_or(capacity);
        let text = (length <= MAX_TEXT).then(|| String::from_utf16_lossy(&units[..length]));
        let _ = GlobalUnlock(memory);
        text
    }
}

/// Text on the clipboard, for the `{clipboard}` of a snippet.
pub fn clipboard_text() -> Option<String> {
    let _clipboard = Clipboard::open(HWND::default())?;
    unsafe { read_text() }
}

/// Files first, otherwise text, otherwise an image.
fn read(window: HWND, images: bool) -> Option<DesktopEvent> {
    let _clipboard = Clipboard::open(window)?;
    if is_private() {
        return None;
    }
    unsafe {
        if let Ok(handle) = GetClipboardData(u32::from(CF_HDROP.0)) {
            let drop = HDROP(handle.0);
            let count = DragQueryFileW(drop, u32::MAX, None).min(MAX_FILES as u32);
            let files = (0..count)
                .map(|index| {
                    let length = DragQueryFileW(drop, index, None) as usize;
                    let mut buffer = vec![0u16; length + 1];
                    DragQueryFileW(drop, index, Some(&mut buffer));
                    String::from_utf16_lossy(&buffer[..length])
                })
                .collect();
            return Some(DesktopEvent::Copied {
                text: String::new(),
                files,
                picture: None,
            });
        }
        let text = read_text().unwrap_or_default();
        let picture = if text.trim().is_empty() && images {
            read_picture()
        } else {
            None
        };
        if text.is_empty() && picture.is_none() {
            return None;
        }
        Some(DesktopEvent::Copied {
            text,
            files: Vec::new(),
            picture,
        })
    }
}

/// Copies bytes into a block that the clipboard will take ownership of.
unsafe fn global(bytes: &[u8]) -> Result<HANDLE> {
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
        let target = GlobalLock(memory).cast::<u8>();
        if target.is_null() {
            return Err(windows::core::Error::from_thread());
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), target, bytes.len());
        let _ = GlobalUnlock(memory);
        Ok(HANDLE(memory.0))
    }
}

fn utf16_bytes(units: impl Iterator<Item = u16>) -> Vec<u8> {
    units.flat_map(u16::to_le_bytes).collect()
}

fn write(window: HWND, content: Content<'_>) -> Result<()> {
    let Some(_clipboard) = Clipboard::open(window) else {
        return Err(windows::core::Error::from_thread());
    };
    unsafe {
        EmptyClipboard()?;
        match content {
            Content::Text(text) => {
                let bytes = utf16_bytes(text.encode_utf16().chain([0]));
                SetClipboardData(u32::from(CF_UNICODETEXT.0), Some(global(&bytes)?))?;
            }
            Content::Files(files) => {
                // DROPFILES header, then the paths, zero-separated and zero-terminated.
                let header = DROPFILES {
                    pFiles: size_of::<DROPFILES>() as u32,
                    fWide: true.into(),
                    ..Default::default()
                };
                let mut bytes = std::slice::from_raw_parts(
                    (&raw const header).cast::<u8>(),
                    size_of::<DROPFILES>(),
                )
                .to_vec();
                bytes.extend(utf16_bytes(
                    files
                        .iter()
                        .flat_map(|file| file.encode_utf16().chain([0]))
                        .chain([0]),
                ));
                SetClipboardData(u32::from(CF_HDROP.0), Some(global(&bytes)?))?;
            }
            Content::Image { png, dib } => {
                SetClipboardData(png_format(), Some(global(png)?))?;
                SetClipboardData(u32::from(CF_DIB.0), Some(global(dib)?))?;
            }
        }
    }
    Ok(())
}

/// Goes back to `window` and sends Ctrl+V to it.
pub fn paste_into(window: isize) {
    let window = HWND(window as *mut _);
    unsafe {
        if window.is_invalid() || !SetForegroundWindow(window).as_bool() {
            return;
        }
    }
    std::thread::sleep(std::time::Duration::from_millis(80));
    // Send nothing if going back failed: the text would end up elsewhere.
    if unsafe { GetForegroundWindow() } == window {
        inject::paste();
    }
}

/// Pointer position and work area of its screen: (x, y, left, top, right,
/// bottom), in physical pixels.
pub fn cursor_area() -> (i32, i32, i32, i32, i32, i32) {
    let mut point = POINT::default();
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let _ = GetCursorPos(&mut point);
        let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
        let _ = GetMonitorInfoW(monitor, &mut info);
    }
    let area = info.rcWork;
    (
        point.x,
        point.y,
        area.left,
        area.top,
        area.right,
        area.bottom,
    )
}

/// File of the picture behind the desktop; `None` with a plain colour.
pub fn wallpaper() -> Option<String> {
    let mut path = [0u16; 1024];
    unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            path.len() as u32,
            Some(path.as_mut_ptr().cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .ok()?;
    let end = path.iter().position(|&letter| letter == 0)?;
    (end > 0).then(|| String::from_utf16_lossy(&path[..end]))
}

/// A button of the mouse is held down: something is being dragged or drawn.
pub fn buttons_down() -> bool {
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON]
        .into_iter()
        .any(crate::layout::is_down)
}

pub(crate) const APPS_FOLDER: &str = "shell:AppsFolder";

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn shell(file: &str, arguments: Option<&str>) -> bool {
    let file = wide(file);
    let arguments = arguments.map(wide);
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(file.as_ptr()),
            arguments
                .as_ref()
                .map_or(PCWSTR::null(), |a| PCWSTR(a.as_ptr())),
            None,
            SW_SHOWNORMAL,
        )
    };
    // ShellExecute reports a failure with a value of 32 or less.
    result.0 as isize > 32
}

/// Opens a file, folder, shortcut or web address.
pub fn open_target(target: &str) -> bool {
    shell(target, None)
}

/// Applications of the Microsoft Store: name, and address to open them. The other
/// ones have a shortcut in the Start menu.
pub fn store_apps() -> Vec<(String, String)> {
    // Only the identifier of a packaged application has a "!".
    read_apps(|id| id.contains('!'))
}

/// The application that Windows shows under this name, as an address to open it.
pub fn app_called(name: &str) -> Option<String> {
    let mut apps = read_apps(|_| true).into_iter();
    apps.find_map(|(known, entry)| (known == name).then_some(entry))
}

fn read_apps(keeps: fn(&str) -> bool) -> Vec<(String, String)> {
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let list = unsafe { read_apps_folder(keeps) }.unwrap_or_default();
    if com.is_ok() {
        unsafe { CoUninitialize() };
    }
    list
}

unsafe fn read_apps_folder(
    keeps: fn(&str) -> bool,
) -> windows::core::Result<Vec<(String, String)>> {
    let text = |item: &IShellItem, form: SIGDN| unsafe {
        let raw = item.GetDisplayName(form).ok()?;
        let text = raw.to_string().ok();
        CoTaskMemFree(Some(raw.0.cast()));
        text
    };
    let folder: IShellItem =
        unsafe { SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None) }?;
    let items: IEnumShellItems = unsafe { folder.BindToHandler(None, &BHID_EnumItems) }?;
    let mut list = Vec::new();
    loop {
        let mut item = [None];
        if unsafe { items.Next(&mut item, None) }.is_err() {
            break;
        }
        let [Some(item)] = item else { break };
        if let Some(id) = text(&item, SIGDN_PARENTRELATIVEPARSING)
            && keeps(&id)
            && let Some(name) = text(&item, SIGDN_NORMALDISPLAY)
        {
            list.push((name, format!("{APPS_FOLDER}\\{id}")));
        }
    }
    Ok(list)
}

/// Name that the shell shows for this item; `None` if it does not exist.
pub(crate) fn shell_name(path: &str) -> Option<String> {
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let wide = wide(path);
    let name = unsafe {
        SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(wide.as_ptr()), None)
            .and_then(|item| item.GetDisplayName(SIGDN_NORMALDISPLAY))
            .ok()
            .and_then(|raw| {
                let text = raw.to_string().ok();
                CoTaskMemFree(Some(raw.0.cast()));
                text
            })
    };
    if com.is_ok() {
        unsafe { CoUninitialize() };
    }
    name
}

/// Program that a shortcut opens. `None` if it is gone, or if the shortcut only
/// names a file of the Windows installer.
pub fn shortcut_target(path: &str) -> Option<String> {
    let shortcut = wide(path);
    let target = on_shell_thread(|| unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = link.cast().ok()?;
        file.Load(PCWSTR(shortcut.as_ptr()), STGM_READ).ok()?;
        let mut target = [0u16; 1024];
        link.GetPath(&mut target, std::ptr::null_mut(), SLGP_UNCPRIORITY.0 as u32)
            .ok()?;
        let length = target.iter().position(|&u| u == 0)?;
        Some(String::from_utf16_lossy(&target[..length]))
    })??;
    let installer = target.to_lowercase().contains(r"\windows\installer\");
    (!installer && std::path::Path::new(&target).exists()).then_some(target)
}

/// Shows a file in Explorer: for a shortcut, the program it opens; for an
/// application of the Store, their list.
pub fn reveal(path: &str) -> bool {
    if path.starts_with(APPS_FOLDER) {
        return shell(APPS_FOLDER, None);
    }
    let target = path
        .to_lowercase()
        .ends_with(".lnk")
        .then(|| shortcut_target(path))
        .flatten();
    let path = target.as_deref().unwrap_or(path);
    shell("explorer.exe", Some(&format!("/select,\"{path}\"")))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_shortcut_leads_to_its_program() {
        use super::*;
        let folder = std::env::temp_dir();
        let path = |name: &str| {
            let name = format!("lb-{}-{name}", std::process::id());
            folder.join(name).to_str().unwrap().to_owned()
        };
        let make = |shortcut: &str, target: &str| {
            let (shortcut, target) = (wide(shortcut), wide(target));
            on_shell_thread(|| unsafe {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                link.SetPath(PCWSTR(target.as_ptr()))?;
                let file: IPersistFile = link.cast()?;
                file.Save(PCWSTR(shortcut.as_ptr()), true)
            })
            .unwrap()
            .unwrap();
        };
        let (program, shortcut) = (path("program é.exe"), path("app.lnk"));
        std::fs::write(&program, "").unwrap();
        make(&shortcut, &program);
        let found = shortcut_target(&shortcut);
        std::fs::remove_file(&program).unwrap();
        // Gone: the shortcut itself is shown.
        let gone = shortcut_target(&shortcut);
        std::fs::remove_file(&shortcut).unwrap();
        let same = |a: &str, b: &str| {
            std::path::Path::new(a).file_name() == std::path::Path::new(b).file_name()
        };
        assert!(found.is_some_and(|found| same(&found, &program)));
        assert_eq!(gone, None);
    }

    #[test]
    fn store_applications_have_a_name_an_address_and_an_icon() {
        let apps = super::store_apps();
        // A server edition of Windows, as in CI, may have none.
        for (name, address) in &apps {
            assert!(!name.is_empty());
            assert!(address.starts_with("shell:AppsFolder\\") && address.contains('!'));
        }
        if let Some((name, address)) = apps.iter().find(|(name, _)| name == "Paint") {
            assert!(crate::icon_png(address).is_some(), "{name}");
        }
    }
}
