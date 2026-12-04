//! Traduction d'une touche physique selon la disposition active.

use lb_core::accents::{KeyEvent, KeyKind};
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
        // Par touche virtuelle : sur AZERTY, la rangée du haut sans Maj produit
        // « &é"' » mais reste VK_1…VK_9.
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
    // Même avec AltGr, il faut repérer les touches mortes (« ~ » sur AZERTY).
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
        // Synchronise l'état clavier de ce thread avant de lire Verr. Maj.
        GetKeyState(0);
        state[usize::from(VK_CAPITAL.0)] = (GetKeyState(i32::from(VK_CAPITAL.0)) & 1) as u8;

        let foreground = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let mut layout = GetKeyboardLayout(foreground);
        if layout.is_invalid() {
            // Les consoles ne donnent pas leur disposition.
            layout = GetKeyboardLayout(0);
        }
        // Les méthodes de saisie chinoise, japonaise et coréenne composent
        // elles-mêmes le texte.
        if matches!(layout.0 as usize & 0x3FF, 0x04 | 0x11 | 0x12) {
            return Translation::None;
        }
        // Drapeau 4 : ne pas toucher à l'état des touches mortes.
        ToUnicodeEx(vk, scan, &state, &mut buffer, 4, Some(layout))
    };
    match written {
        n if n < 0 => Translation::Dead,
        1 => char::from_u32(u32::from(buffer[0])).map_or(Translation::None, Translation::Char),
        _ => Translation::None,
    }
}

/// Caractère gravé sur chaque touche selon la disposition de la fenêtre active
/// (« Q » ou « A », par exemple), pour dessiner le clavier. Les touches sans
/// caractère sont omises.
pub fn key_chars(ids: &[u32]) -> Vec<(u32, char)> {
    let layout =
        unsafe { GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None)) };
    ids.iter()
        .filter(|&&id| id <= 0xFF)
        .filter_map(|&id| {
            let value = unsafe {
                let vk = MapVirtualKeyExW(id, MAPVK_VSC_TO_VK_EX, Some(layout));
                MapVirtualKeyExW(vk, MAPVK_VK_TO_CHAR, Some(layout))
            };
            // Le bit de poids fort signale une touche morte.
            char::from_u32(value & 0x7FFF_FFFF)
                .filter(|ch| !ch.is_control() && !ch.is_whitespace())
                .map(|ch| (id, ch))
        })
        .collect()
}
