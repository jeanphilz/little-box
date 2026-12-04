//! Presse-papiers, raccourcis globaux et actions sur le bureau. Un thread avec
//! une fenêtre invisible reçoit les notifications ; il est aussi le seul à
//! toucher au presse-papiers.

use std::cell::RefCell;
use std::sync::mpsc::channel;
use std::thread::JoinHandle;

use lb_core::keys;
use lb_core::picture;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Ole::{CF_DIB, CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{DROPFILES, DragQueryFileW, HDROP, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result, w};

use crate::inject;

/// Au-delà, un texte n'est pas conservé.
const MAX_TEXT: usize = 200_000;
const MAX_FILES: usize = 500;
const WM_APP_HOTKEYS: u32 = WM_APP + 1;
const WM_APP_WRITE: u32 = WM_APP + 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    Clipboard = 0,
    Launcher = 1,
}

#[derive(Debug)]
pub enum DesktopEvent {
    /// Nouveau contenu dans le presse-papiers : texte, fichiers ou image.
    Copied {
        text: String,
        files: Vec<String>,
        picture: Option<Picture>,
    },
    /// Raccourci pressé, avec la fenêtre qui était active.
    Shortcut { shortcut: Shortcut, window: isize },
}

pub type DesktopListener = Box<dyn Fn(DesktopEvent) + Send>;

/// Image copiée, telle que son auteur l'a fournie.
#[derive(Debug)]
pub enum Picture {
    Png(Vec<u8>),
    Dib(Vec<u8>),
}

/// Ce qu'on place dans le presse-papiers.
#[derive(Debug, Clone, Copy)]
pub enum Content<'a> {
    Text(&'a str),
    Files(&'a [String]),
    /// Les deux formats d'une même image.
    Image {
        png: &'a [u8],
        dib: &'a [u8],
    },
}

/// `None` : fonction désactivée.
#[derive(Debug, Clone, Default)]
pub struct DesktopSettings {
    pub clipboard: Option<Vec<u32>>,
    pub launcher: Option<Vec<u32>>,
    /// Conserver aussi les images copiées.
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

    /// Applique les réglages et renvoie les raccourcis refusés par Windows
    /// (déjà pris par un autre programme).
    pub fn configure(&self, settings: &DesktopSettings) -> Vec<Shortcut> {
        let refused = self.send(WM_APP_HOTKEYS, (&raw const *settings).cast());
        [Shortcut::Clipboard, Shortcut::Launcher]
            .into_iter()
            .filter(|&s| refused & (1 << s as isize) != 0)
            .collect()
    }

    /// Place un élément de l'historique dans le presse-papiers.
    pub fn copy(&self, content: Content<'_>) -> bool {
        self.send(WM_APP_WRITE, (&raw const content).cast()) != 0
    }

    /// Fenêtre qui reçoit `WM_HOTKEY`, y compris de la part du hook clavier.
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

/// Modificateurs et touche virtuelle d'un raccourci.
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
            // Le presse-papiers est refermé avant tout traitement.
            if let Some(event) = read(window, images) {
                emit(event);
            }
        }
        WM_HOTKEY => {
            let shortcut = if wparam.0 == Shortcut::Clipboard as usize {
                Shortcut::Clipboard
            } else {
                Shortcut::Launcher
            };
            let active = unsafe { GetForegroundWindow() }.0 as isize;
            emit(DesktopEvent::Shortcut {
                shortcut,
                window: active,
            });
        }
        WM_APP_HOTKEYS => {
            // Envoi synchrone : l'appelant garde la valeur en vie.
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
    /// Un autre programme tient parfois le presse-papiers un court instant.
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

/// Contenu que son auteur (gestionnaire de mots de passe) demande de ne pas
/// conserver.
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

/// Copie d'un bloc du presse-papiers, s'il existe et reste raisonnable.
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

/// Format sous lequel la plupart des programmes proposent une image PNG.
fn png_format() -> u32 {
    unsafe { RegisterClipboardFormatW(w!("PNG")) }
}

unsafe fn read_picture() -> Option<Picture> {
    unsafe {
        // Une marge : la taille du bloc peut dépasser celle de l'image.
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

/// Des fichiers d'abord, sinon du texte, sinon une image.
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

/// Copie des octets dans un bloc que le presse-papiers prendra en charge.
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
                // En-tête DROPFILES, puis les chemins séparés et terminés par zéro.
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

/// Revient à `window` et y envoie Ctrl+V.
pub fn paste_into(window: isize) {
    let window = HWND(window as *mut _);
    unsafe {
        if window.is_invalid() || !SetForegroundWindow(window).as_bool() {
            return;
        }
    }
    std::thread::sleep(std::time::Duration::from_millis(80));
    // Ne rien envoyer si le retour a échoué : le texte irait ailleurs.
    if unsafe { GetForegroundWindow() } == window {
        inject::paste();
    }
}

/// Position du pointeur et zone de travail de son écran : (x, y, gauche, haut,
/// droite, bas), en pixels réels.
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
    // ShellExecute signale un échec par une valeur inférieure ou égale à 32.
    result.0 as isize > 32
}

/// Ouvre un fichier, un dossier, un raccourci ou une adresse web.
pub fn open_target(target: &str) -> bool {
    shell(target, None)
}

/// Montre un fichier dans l'Explorateur.
pub fn reveal(path: &str) -> bool {
    shell("explorer.exe", Some(&format!("/select,\"{path}\"")))
}
