//! Frappes envoyées par little-box : remplacement d'une lettre et remappage.

use lb_core::keys;
use lb_core::remap::Stroke;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC, MapVirtualKeyW,
    SendInput, VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_NUMLOCK, VK_PAUSE, VK_V,
};

/// Marque nos remplacements de lettre pour que le hook les ignore.
pub const MAGIC: usize = 0x4C42_4F58;
/// Marque les touches remappées : le hook les traite comme de vraies frappes
/// pour les accents, sans les remapper à nouveau.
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

/// Efface un caractère puis écrit `ch`, en un seul envoi pour qu'aucune frappe
/// ne s'intercale.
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
        // Pause et Verr. Num partagent un scancode : on les nomme.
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

/// Envoie les frappes qui remplacent une touche remappée.
pub fn send_strokes(strokes: &[Stroke]) {
    let inputs: Vec<INPUT> = strokes.iter().copied().map(stroke_input).collect();
    send(&inputs);
}

/// Touche sans fonction, envoyée après un raccourci pris par le hook : relâcher
/// Win ou Alt n'ouvre alors ni le menu Démarrer ni le menu de la fenêtre.
pub fn mask() {
    const NEUTRAL: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
    send(&[
        key(NEUTRAL, 0, KEYBD_EVENT_FLAGS(0), MAGIC),
        key(NEUTRAL, 0, KEYEVENTF_KEYUP, MAGIC),
    ]);
}

/// Ctrl+V, pour coller un élément de l'historique.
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
