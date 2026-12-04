//! Traduction d'une touche physique selon la disposition active.

use lb_core::accents::{KeyEvent, KeyKind};
use lb_core::config::AccentsConfig;
use lb_core::keys;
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

        let layout = foreground_layout();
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

/// Disposition de la fenêtre active.
fn foreground_layout() -> HKL {
    unsafe {
        let layout = GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None));
        if layout.is_invalid() {
            // Les consoles ne donnent pas leur disposition.
            GetKeyboardLayout(0)
        } else {
            layout
        }
    }
}

/// Identifiant d'une disposition, tel qu'enregistré dans les réglages.
fn layout_id(layout: HKL) -> String {
    format!("{:08X}", layout.0 as usize as u32)
}

/// Caractères ajoutés par l'utilisateur à la touche pressée. Vide si la touche
/// n'écrit rien (touche morte, méthode de saisie) : il n'y aurait rien à
/// remplacer.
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

/// Une disposition de clavier installée.
#[derive(Debug, Clone)]
pub struct Layout {
    pub id: String,
    /// Langue de saisie (« fr-FR »).
    pub locale: String,
    /// Les six premières lettres (« AZERTY », « QWERTY »).
    pub sample: String,
}

/// Caractère d'une touche (scancode) pour une disposition.
fn engraved(scan: u32, layout: HKL) -> Option<char> {
    let value = unsafe {
        let vk = MapVirtualKeyExW(scan, MAPVK_VSC_TO_VK_EX, Some(layout));
        MapVirtualKeyExW(vk, MAPVK_VK_TO_CHAR, Some(layout))
    };
    // Le bit de poids fort signale une touche morte.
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
                // La longueur compte le zéro final.
                locale: String::from_utf16_lossy(&name[..len - 1]),
                sample: (0x10..=0x15)
                    .filter_map(|scan| engraved(scan, layout))
                    .flat_map(char::to_uppercase)
                    .collect(),
            }
        })
        .collect()
}

/// Caractère gravé sur chaque touche selon la disposition de la fenêtre active
/// (« Q » ou « A », par exemple), pour dessiner le clavier. Les touches sans
/// caractère sont omises.
pub fn key_chars(ids: &[u32]) -> Vec<(u32, char)> {
    let layout =
        unsafe { GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None)) };
    ids.iter()
        .filter(|&&id| id <= 0xFF)
        .filter_map(|&id| engraved(id, layout).map(|ch| (id, ch)))
        .collect()
}
