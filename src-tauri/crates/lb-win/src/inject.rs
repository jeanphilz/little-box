//! Keystrokes sent by little-box: letter replacement, remapping and snippets.

use lb_core::keys;
use lb_core::remap::Stroke;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC, MapVirtualKeyW,
    SendInput, VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_ESCAPE, VK_LCONTROL, VK_LEFT, VK_LSHIFT,
    VK_NUMLOCK, VK_PAUSE, VK_RETURN, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_TAB, VK_V,
};

/// Marks our letter replacements so that the hook ignores them.
pub const MAGIC: usize = 0x4C42_4F58;
/// Marks remapped keys: the hook treats them as real keystrokes for accents,
/// without remapping them again.
pub const REMAP_MAGIC: usize = 0x4C42_524D;

fn key(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS, mark: usize) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: mark,
            },
        },
    }
}

fn send(inputs: &[INPUT]) {
    if !inputs.is_empty() {
        unsafe {
            SendInput(inputs, size_of::<INPUT>() as i32);
        }
    }
}

/// Erases one character then types `ch`, in a single send so that no keystroke
/// can slip in between.
pub fn replace_last_char(ch: char) {
    let back_scan = unsafe { MapVirtualKeyW(u32::from(VK_BACK.0), MAPVK_VK_TO_VSC) } as u16;
    let mut inputs = vec![
        key(VK_BACK, back_scan, KEYBD_EVENT_FLAGS(0), MAGIC),
        key(VK_BACK, back_scan, KEYEVENTF_KEYUP, MAGIC),
    ];
    let mut units = [0u16; 2];
    for &unit in ch.encode_utf16(&mut units).iter() {
        inputs.push(key(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE, MAGIC));
        inputs.push(key(
            VIRTUAL_KEY(0),
            unit,
            KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
            MAGIC,
        ));
    }
    send(&inputs);
}

/// Shift given back after a text. The hook drops it if the user has let go of the
/// key meanwhile: it would stay down.
pub const SHIFT_MAGIC: usize = 0x4C42_5348;

/// Inputs sent at once: beyond, some programs lose characters.
const BATCH: usize = 400;

/// Erases `erase` characters, types `text`, then moves the caret `left` times.
pub fn type_text(erase: usize, text: &str, left: usize, plain_enter: bool) {
    let none = KEYBD_EVENT_FLAGS(0);
    let scan = |vk: VIRTUAL_KEY| unsafe { MapVirtualKeyW(u32::from(vk.0), MAPVK_VK_TO_VSC) } as u16;
    let tap = |vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS| {
        [
            key(vk, scan(vk), flags, MAGIC),
            key(vk, scan(vk), flags | KEYEVENTF_KEYUP, MAGIC),
        ]
    };
    let mut inputs = Vec::new();
    // Keys still held by the user would turn ours into shortcuts.
    let shifts: Vec<VIRTUAL_KEY> = [VK_LSHIFT, VK_RSHIFT]
        .into_iter()
        .filter(|&vk| crate::layout::is_down(vk))
        .collect();
    for &vk in &shifts {
        inputs.push(key(vk, scan(vk), KEYEVENTF_KEYUP, MAGIC));
    }
    if crate::layout::is_down(VK_RMENU) {
        inputs.push(key(
            VK_RMENU,
            scan(VK_RMENU),
            KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY,
            MAGIC,
        ));
        inputs.push(key(VK_LCONTROL, scan(VK_LCONTROL), KEYEVENTF_KEYUP, MAGIC));
    }
    for _ in 0..erase {
        inputs.extend(tap(VK_BACK, none));
    }
    let mut units = [0u16; 2];
    for ch in text.chars() {
        match ch {
            '\n' if plain_enter => inputs.extend(tap(VK_RETURN, none)),
            '\n' => {
                inputs.push(key(VK_LSHIFT, scan(VK_LSHIFT), none, MAGIC));
                inputs.extend(tap(VK_RETURN, none));
                inputs.push(key(VK_LSHIFT, scan(VK_LSHIFT), KEYEVENTF_KEYUP, MAGIC));
            }
            '\t' => inputs.extend(tap(VK_TAB, none)),
            _ => {
                for &unit in ch.encode_utf16(&mut units).iter() {
                    inputs.push(key(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE, MAGIC));
                    inputs.push(key(
                        VIRTUAL_KEY(0),
                        unit,
                        KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                        MAGIC,
                    ));
                }
            }
        }
    }
    for _ in 0..left {
        inputs.extend(tap(VK_LEFT, KEYEVENTF_EXTENDEDKEY));
    }
    // Shift comes back, in case it is held for the next letter.
    for &vk in &shifts {
        inputs.push(key(vk, scan(vk), none, SHIFT_MAGIC));
    }
    for (index, batch) in inputs.chunks(BATCH).enumerate() {
        if index > 0 {
            std::thread::sleep(std::time::Duration::from_millis(8));
        }
        send(batch);
    }
}

fn stroke_input(stroke: Stroke) -> INPUT {
    let up = if stroke.pressed {
        KEYBD_EVENT_FLAGS(0)
    } else {
        KEYEVENTF_KEYUP
    };
    let id = stroke.key;
    let extended = if id & keys::EXTENDED != 0 {
        KEYEVENTF_EXTENDEDKEY
    } else {
        KEYBD_EVENT_FLAGS(0)
    };
    let code = (id & 0xFF) as u16;
    match id {
        // Pause and Num Lock share a scancode: they are named explicitly.
        0x45 => key(VK_PAUSE, 0x45, up, REMAP_MAGIC),
        0x145 => key(VK_NUMLOCK, 0x45, up | KEYEVENTF_EXTENDEDKEY, REMAP_MAGIC),
        _ if id & keys::VIRTUAL != 0 => key(VIRTUAL_KEY(code), 0, up, REMAP_MAGIC),
        _ => key(
            VIRTUAL_KEY(0),
            code,
            up | extended | KEYEVENTF_SCANCODE,
            REMAP_MAGIC,
        ),
    }
}

/// Sends the keystrokes that replace a remapped key.
pub fn send_strokes(strokes: &[Stroke]) {
    let inputs: Vec<INPUT> = strokes.iter().copied().map(stroke_input).collect();
    send(&inputs);
}

/// Key with no function, sent after a shortcut taken by the hook: releasing Win
/// or Alt then opens neither the Start menu nor the window menu.
pub fn mask() {
    const NEUTRAL: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
    send(&[
        key(NEUTRAL, 0, KEYBD_EVENT_FLAGS(0), MAGIC),
        key(NEUTRAL, 0, KEYEVENTF_KEYUP, MAGIC),
    ]);
}

/// Takes the place of the release of the Windows key: with the neutral key before
/// it, the Start menu does not open.
pub fn release_win(vk: u32) {
    mask();
    let scan = if vk == u32::from(VK_RWIN.0) {
        0x5C
    } else {
        0x5B
    };
    send(&[key(
        VIRTUAL_KEY(vk as u16),
        scan,
        KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY,
        MAGIC,
    )]);
}

/// Escape, to close a panel of the shell. The hook lets it through.
pub fn escape() {
    send(&[
        key(VK_ESCAPE, 0, KEYBD_EVENT_FLAGS(0), MAGIC),
        key(VK_ESCAPE, 0, KEYEVENTF_KEYUP, MAGIC),
    ]);
}

/// Ctrl+V, to paste a history item.
pub fn paste() {
    let scan = |vk: VIRTUAL_KEY| unsafe { MapVirtualKeyW(u32::from(vk.0), MAPVK_VK_TO_VSC) } as u16;
    let none = KEYBD_EVENT_FLAGS(0);
    send(&[
        key(VK_CONTROL, scan(VK_CONTROL), none, MAGIC),
        key(VK_V, scan(VK_V), none, MAGIC),
        key(VK_V, scan(VK_V), KEYEVENTF_KEYUP, MAGIC),
        key(VK_CONTROL, scan(VK_CONTROL), KEYEVENTF_KEYUP, MAGIC),
    ]);
}
