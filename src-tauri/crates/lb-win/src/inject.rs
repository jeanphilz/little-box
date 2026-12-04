//! Remplacement de la lettre tapée.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC, MapVirtualKeyW, SendInput, VIRTUAL_KEY, VK_BACK,
};

/// Marque nos propres événements pour que le hook les ignore.
pub const MAGIC: usize = 0x4C42_4F58;

fn key(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: MAGIC,
            },
        },
    }
}

/// Efface un caractère puis écrit `ch`, en un seul envoi pour qu'aucune frappe
/// ne s'intercale.
pub fn replace_last_char(ch: char) {
    let back_scan = unsafe { MapVirtualKeyW(u32::from(VK_BACK.0), MAPVK_VK_TO_VSC) } as u16;
    let mut inputs = vec![
        key(VK_BACK, back_scan, KEYBD_EVENT_FLAGS(0)),
        key(VK_BACK, back_scan, KEYEVENTF_KEYUP),
    ];
    let mut units = [0u16; 2];
    for &unit in ch.encode_utf16(&mut units).iter() {
        inputs.push(key(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE));
        inputs.push(key(
            VIRTUAL_KEY(0),
            unit,
            KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
        ));
    }
    unsafe {
        SendInput(&inputs, size_of::<INPUT>() as i32);
    }
}
