//! Translation of a physical key according to the active layout.

use lb_core::accents::{KeyEvent, KeyKind};
use lb_core::config::AccentsConfig;
use lb_core::{keydisplay, keys};
use windows::Win32::Globalization::LCIDToLocaleName;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

pub fn is_down(vk: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(i32::from(vk.0)) < 0 }
}

pub fn key_event(vk: u32, scan: u32, pressed: bool) -> KeyEvent {
    let key = VIRTUAL_KEY(vk as u16);
    let kind = match key {
        VK_SHIFT | VK_LSHIFT | VK_RSHIFT | VK_CAPITAL => KeyKind::Shift,
        VK_CONTROL | VK_LCONTROL | VK_RCONTROL | VK_MENU | VK_LMENU | VK_RMENU | VK_LWIN
        | VK_RWIN => KeyKind::Modifier,
        VK_LEFT => KeyKind::Left,
        VK_RIGHT => KeyKind::Right,
        VK_RETURN => KeyKind::Enter,
        VK_ESCAPE => KeyKind::Escape,
        // By virtual key: on AZERTY, the unshifted top row produces `&é"'` but is
        // still VK_1…VK_9.
        _ if (0x31..=0x39).contains(&vk) => KeyKind::Digit((vk - 0x30) as u8),
        _ if (u32::from(VK_NUMPAD1.0)..=u32::from(VK_NUMPAD9.0)).contains(&vk) => {
            KeyKind::Digit((vk - u32::from(VK_NUMPAD0.0)) as u8)
        }
        _ => KeyKind::Other,
    };

    let mut event = KeyEvent {
        code: vk,
        pressed,
        kind,
        ch: None,
        shortcut: false,
    };
    if !pressed {
        return event;
    }

    let ctrl = is_down(VK_CONTROL);
    let alt = is_down(VK_MENU);
    let win = is_down(VK_LWIN) || is_down(VK_RWIN);
    let alt_gr = is_down(VK_RMENU) && ctrl;
    event.shortcut = ctrl || alt || win;

    if kind != KeyKind::Other {
        return event;
    }
    // Even with AltGr, dead keys must be spotted ("~" on AZERTY).
    if (event.shortcut && !alt_gr) || win {
        return event;
    }
    match translate(vk, scan, alt_gr) {
        Translation::Char(c) => event.ch = Some(c),
        Translation::Dead => event.kind = KeyKind::Dead,
        Translation::None => {}
    }
    event
}

/// What a pressed key does to the text, for the text expander.
pub(crate) enum Written {
    Char(char),
    /// The next key will be combined with this one.
    Dead,
    /// Shift, Ctrl… alone.
    Nothing,
    /// Shortcut, arrow, function key: the caret may have moved.
    Moved,
}

pub(crate) fn written(vk: u32, scan: u32) -> Written {
    let key = VIRTUAL_KEY(vk as u16);
    if matches!(
        key,
        VK_SHIFT
            | VK_LSHIFT
            | VK_RSHIFT
            | VK_CAPITAL
            | VK_CONTROL
            | VK_LCONTROL
            | VK_RCONTROL
            | VK_MENU
            | VK_LMENU
            | VK_RMENU
            | VK_LWIN
            | VK_RWIN
            | VK_PACKET
    ) {
        return Written::Nothing;
    }
    let ctrl = is_down(VK_CONTROL);
    let alt = is_down(VK_MENU);
    let alt_gr = is_down(VK_RMENU) && ctrl;
    if is_down(VK_LWIN) || is_down(VK_RWIN) || ((ctrl || alt) && !alt_gr) {
        return Written::Moved;
    }
    match key {
        VK_RETURN => return Written::Char('\n'),
        VK_TAB => return Written::Char('\t'),
        VK_BACK => return Written::Char('\u{8}'),
        _ => {}
    }
    match translate(vk, scan, alt_gr) {
        Translation::Char(ch) => Written::Char(ch),
        Translation::Dead => Written::Dead,
        Translation::None => Written::Moved,
    }
}

/// A mouse button was pressed since the last call: the caret may have moved.
pub(crate) fn clicked() -> bool {
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON]
        .into_iter()
        // Every button is read: reading also clears its flag.
        .fold(false, |clicked, button| {
            clicked | (unsafe { GetAsyncKeyState(i32::from(button.0)) } != 0)
        })
}

/// Character typed by the pressed key, if it types one.
pub(crate) fn typed_char(vk: u32, scan: u32, alt_gr: bool) -> Option<char> {
    match translate(vk, scan, alt_gr) {
        Translation::Char(ch) => Some(ch),
        _ => None,
    }
}

/// What is printed on a key, for the active window's layout.
pub(crate) fn legend(key: u32, scan: u32) -> String {
    if let Some(label) = keydisplay::legend(key) {
        return label.to_string();
    }
    engraved(scan, foreground_layout()).map_or_else(
        || "?".to_string(),
        |ch| {
            let upper: Vec<char> = ch.to_uppercase().collect();
            // "ß" has no single capital.
            if upper.len() == 1 { upper[0] } else { ch }.to_string()
        },
    )
}

enum Translation {
    Char(char),
    Dead,
    None,
}

fn translate(vk: u32, scan: u32, alt_gr: bool) -> Translation {
    let mut state = [0u8; 256];
    if is_down(VK_SHIFT) {
        state[usize::from(VK_SHIFT.0)] = 0x80;
    }
    if alt_gr {
        state[usize::from(VK_CONTROL.0)] = 0x80;
        state[usize::from(VK_MENU.0)] = 0x80;
    }
    let mut buffer = [0u16; 8];
    let written = unsafe {
        // Syncs this thread's keyboard state before reading Caps Lock.
        GetKeyState(0);
        state[usize::from(VK_CAPITAL.0)] = (GetKeyState(i32::from(VK_CAPITAL.0)) & 1) as u8;

        let layout = foreground_layout();
        // Chinese, Japanese and Korean input methods compose the text themselves.
        if matches!(layout.0 as usize & 0x3FF, 0x04 | 0x11 | 0x12) {
            return Translation::None;
        }
        // Flag 4: do not touch the dead key state.
        ToUnicodeEx(vk, scan, &state, &mut buffer, 4, Some(layout))
    };
    match written {
        n if n < 0 => Translation::Dead,
        1 => char::from_u32(u32::from(buffer[0])).map_or(Translation::None, Translation::Char),
        _ => Translation::None,
    }
}

/// Layout of the active window.
fn foreground_layout() -> HKL {
    unsafe {
        let layout = GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None));
        if layout.is_invalid() {
            // Consoles do not report their layout.
            GetKeyboardLayout(0)
        } else {
            layout
        }
    }
}

/// Identifier of a layout, as stored in the settings.
fn layout_id(layout: HKL) -> String {
    format!("{:08X}", layout.0 as usize as u32)
}

/// Characters added by the user to the pressed key. Empty if the key types
/// nothing (dead key, input method): there would be nothing to replace.
pub fn custom_chars(accents: &AccentsConfig, vk: u32, scan: u32, extended: bool) -> Vec<char> {
    if accents.custom.is_empty() {
        return Vec::new();
    }
    let key = keys::id(vk, scan, extended);
    let chars = accents.custom_chars(key, &layout_id(foreground_layout()));
    if chars.is_empty() || !matches!(translate(vk, scan, false), Translation::Char(_)) {
        return Vec::new();
    }
    chars
}

/// An installed keyboard layout.
#[derive(Debug, Clone)]
pub struct Layout {
    pub id: String,
    /// Input language ("fr-FR").
    pub locale: String,
    /// The first six letters ("AZERTY", "QWERTY").
    pub sample: String,
}

/// Character of a key (scancode) for a layout.
fn engraved(scan: u32, layout: HKL) -> Option<char> {
    let value = unsafe {
        let vk = MapVirtualKeyExW(scan, MAPVK_VSC_TO_VK_EX, Some(layout));
        MapVirtualKeyExW(vk, MAPVK_VK_TO_CHAR, Some(layout))
    };
    // The high bit signals a dead key.
    char::from_u32(value & 0x7FFF_FFFF).filter(|ch| !ch.is_control() && !ch.is_whitespace())
}

pub fn layouts() -> Vec<Layout> {
    let count = unsafe { GetKeyboardLayoutList(None) }.max(0) as usize;
    let mut list = vec![HKL::default(); count];
    let filled = unsafe { GetKeyboardLayoutList(Some(&mut list)) }.max(0) as usize;
    list.truncate(filled);
    list.into_iter()
        .map(|layout| {
            let mut name = [0u16; 85];
            let language = layout.0 as usize as u32 & 0xFFFF;
            let len = unsafe { LCIDToLocaleName(language, Some(&mut name), 0) }.max(1) as usize;
            Layout {
                id: layout_id(layout),
                // The length counts the trailing zero.
                locale: String::from_utf16_lossy(&name[..len - 1]),
                sample: (0x10..=0x15)
                    .filter_map(|scan| engraved(scan, layout))
                    .flat_map(char::to_uppercase)
                    .collect(),
            }
        })
        .collect()
}

/// Character printed on each key according to the layout of the active window
/// ("Q" or "A", for instance), to draw the keyboard. Keys without a character
/// are omitted.
pub fn key_chars(ids: &[u32]) -> Vec<(u32, char)> {
    let layout =
        unsafe { GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None)) };
    ids.iter()
        .filter(|&&id| id <= 0xFF)
        .filter_map(|&id| engraved(id, layout).map(|ch| (id, ch)))
        .collect()
}
