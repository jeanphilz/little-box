//! Keystroke injection, Unicode character replacement, and lightweight PCM
//! sound playback on Linux.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use lb_core::remap::Stroke;
use lb_core::shortcut::x_keycode;
use lb_core::sounds::SAMPLE_RATE;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt as _, KEY_PRESS_EVENT, KEY_RELEASE_EVENT, KeyButMask};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::{CURRENT_TIME, NONE};

use crate::session::is_wayland;
use crate::x11::Display;

const XK_BACKSPACE: u32 = 0xFF08;
const XK_TAB: u32 = 0xFF09;
const XK_RETURN: u32 = 0xFF0D;
const XK_LEFT: u32 = 0xFF51;
const XK_SHIFT_L: u32 = 0xFFE1;
const XK_ISO_LEVEL3_SHIFT: u32 = 0xFE03;

/// Maximum XTest press/release events sent in a single `grab_server` burst so
/// large snippets never overflow the X11 server or target socket buffer.
const X11_BATCH_EVENTS: usize = 300;
/// Delay between chunks for unusually large snippets (> ~150 characters).
const X11_BATCH_PAUSE: Duration = Duration::from_millis(5);
/// How long temporary Unicode keycode mappings stay bound so target apps
/// finish processing `MappingNotify` before the slot is cleared.
const TEMP_KEYMAP_TTL: Duration = Duration::from_millis(250);

/// Serializes all keystroke injection calls so concurrent triggers cannot
/// interleave with each other.
static INJECT_LOCK: Mutex<()> = Mutex::new(());

#[derive(Default)]
struct TempKeymapState {
    bound: Vec<(u8, u32)>,
    generation: u64,
}

static TEMP_KEYMAP: Mutex<TempKeymapState> = Mutex::new(TempKeymapState {
    bound: Vec::new(),
    generation: 0,
});

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// An X11 key event emitted by our injector, used by `keyboard.rs` to swallow
/// our own XInput2 echoes without blinding live user typing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExpectedEvent {
    pub code: u8,
    pub pressed: bool,
    /// True for defensive pre-releases that Xorg may omit if the key was not
    /// currently held on the XTest slave keyboard.
    pub optional: bool,
}

/// Outcome of a `type_text` or `replace_with` injection.
#[derive(Debug, Default)]
pub struct InjectionResult {
    /// Exact X11 `(keycode, pressed)` events sent via XTest, in order.
    pub x11_events: Vec<ExpectedEvent>,
    /// True when an external tool (`wtype` or `xdotool`) performed the work.
    pub used_external: bool,
}

/// Injects remapped key strokes via X11 XTest (when not on pure Wayland).
pub fn send_strokes(strokes: &[Stroke]) {
    if strokes.is_empty() {
        return;
    }
    let _guard = lock(&INJECT_LOCK);
    let Some(display) = Display::open() else {
        return;
    };
    let connection = &display.connection;
    for stroke in strokes {
        let Some(code) = x_keycode(stroke.key) else {
            continue;
        };
        let kind = if stroke.pressed {
            KEY_PRESS_EVENT
        } else {
            KEY_RELEASE_EVENT
        };
        let _ = connection.xtest_fake_input(kind, code, CURRENT_TIME, NONE, 0, 0, 0);
    }
    let _ = connection.flush();
}

/// Erases the held base letter (BackSpace) and writes `ch` into the focused app.
pub fn replace_with(ch: char) -> InjectionResult {
    let mut buf = [0u8; 4];
    type_text(1, ch.encode_utf8(&mut buf), 0, true)
}

fn run(program: &str, args: &[String]) -> bool {
    Command::new(program)
        .args(args)
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Erases `erase` characters, types `text`, then moves the caret `left` times.
///
/// Uses a single `wtype` invocation on Wayland, direct atomic X11 XTest via
/// `x11rb` on X11/XWayland, and falls back to `--delay 0` `xdotool` only when
/// direct XTest cannot satisfy the request.
pub fn type_text(erase: usize, text: &str, left: usize, plain_enter: bool) -> InjectionResult {
    if erase == 0 && text.is_empty() && left == 0 {
        return InjectionResult::default();
    }
    let _guard = lock(&INJECT_LOCK);

    if is_wayland() {
        let args = build_wtype_args(erase, text, left, plain_enter);
        if args.is_empty() || run("wtype", &args) {
            return InjectionResult {
                x11_events: Vec::new(),
                used_external: true,
            };
        }
    }

    if let Some(x11_events) = type_text_x11(erase, text, left, plain_enter) {
        return InjectionResult {
            x11_events,
            used_external: false,
        };
    }

    type_text_xdotool_fallback(erase, text, left, plain_enter);
    InjectionResult {
        x11_events: Vec::new(),
        used_external: true,
    }
}

/// Builds a single `wtype` argument vector covering BackSpaces, text (with
/// newlines and tabs), and Left arrows without spawning multiple processes.
fn build_wtype_args(erase: usize, text: &str, left: usize, plain_enter: bool) -> Vec<String> {
    let mut args = Vec::new();
    for _ in 0..erase {
        args.push("-k".into());
        args.push("BackSpace".into());
    }
    for (line_idx, line) in text.split('\n').enumerate() {
        if line_idx > 0 {
            if plain_enter {
                args.push("-k".into());
                args.push("Return".into());
            } else {
                args.extend(
                    ["-M", "shift", "-k", "Return", "-m", "shift"]
                        .into_iter()
                        .map(String::from),
                );
            }
        }
        for (tab_idx, chunk) in line.split('\t').enumerate() {
            if tab_idx > 0 {
                args.push("-k".into());
                args.push("Tab".into());
            }
            // In wtype, arguments starting with '-' (including bare "-") are
            // parsed as flags/stdin until "--". Emit leading hyphens via
            // `-k minus` so we never need `--` and can keep chaining `-k`
            // options in the same process.
            let mut rest = chunk;
            while let Some(stripped) = rest.strip_prefix('-') {
                args.push("-k".into());
                args.push("minus".into());
                rest = stripped;
            }
            if !rest.is_empty() {
                args.push(rest.to_string());
            }
        }
    }
    for _ in 0..left {
        args.push("-k".into());
        args.push("Left".into());
    }
    args
}

fn type_text_xdotool_fallback(erase: usize, text: &str, left: usize, plain_enter: bool) {
    // Fast single-invocation chain when text is single-line without tabs/left.
    if left == 0 && !text.contains(['\n', '\t']) {
        let mut args: Vec<String> = Vec::new();
        if erase > 0 {
            args.extend(
                ["key", "--clearmodifiers", "--delay", "0"]
                    .into_iter()
                    .map(String::from),
            );
            args.extend(std::iter::repeat_n("BackSpace".to_string(), erase));
        }
        if !text.is_empty() {
            args.extend(
                ["type", "--clearmodifiers", "--delay", "0", "--", text]
                    .into_iter()
                    .map(String::from),
            );
        }
        if !args.is_empty() {
            run("xdotool", &args);
        }
        return;
    }

    let press = |name: &str, times: usize| {
        if times == 0 {
            return;
        }
        let mut args: Vec<String> = ["key", "--clearmodifiers", "--delay", "0"]
            .into_iter()
            .map(String::from)
            .collect();
        args.extend(std::iter::repeat_n(name.to_string(), times));
        run("xdotool", &args);
    };
    press("BackSpace", erase);
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            if plain_enter {
                press("Return", 1);
            } else {
                press("shift+Return", 1);
            }
        }
        for (tab_idx, chunk) in line.split('\t').enumerate() {
            if tab_idx > 0 {
                press("Tab", 1);
            }
            if !chunk.is_empty() {
                let args: Vec<String> = ["type", "--clearmodifiers", "--delay", "0", "--", chunk]
                    .into_iter()
                    .map(String::from)
                    .collect();
                run("xdotool", &args);
            }
        }
    }
    press("Left", left);
}

fn keysym_to_char(keysym: u32) -> Option<char> {
    match keysym {
        0x0020..=0x007E | 0x00A0..=0x00FF => char::from_u32(keysym),
        0x0100_0000..=0x0110_FFFF => char::from_u32(keysym - 0x0100_0000),
        0x20AC => Some('€'),
        0x13BC => Some('Œ'),
        0x13BD => Some('œ'),
        0x13BE => Some('Ÿ'),
        0x0AA9 => Some('\u{2014}'),
        0x0AAA => Some('\u{2013}'),
        0x0AAE => Some('\u{2026}'),
        0x0AD0 => Some('\u{2018}'),
        0x0AD1 => Some('\u{2019}'),
        0x0AD2 => Some('\u{201C}'),
        0x0AD3 => Some('\u{201D}'),
        _ => None,
    }
}

fn char_to_unicode_keysym(ch: char) -> u32 {
    let code = u32::from(ch);
    if matches!(code, 0x0020..=0x007E | 0x00A0..=0x00FF) {
        code
    } else {
        0x0100_0000 | code
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct KeyStroke {
    keycode: u8,
    shift: bool,
    altgr: bool,
}

#[derive(Debug, Clone, Copy)]
struct MappedChar {
    keycode: u8,
    shift: bool,
    altgr: bool,
    alpha_pair: bool,
    priority: u8,
}

struct X11Keymap {
    chars: HashMap<char, MappedChar>,
    shift_kc: Option<u8>,
    altgr_kc: Option<u8>,
}

impl X11Keymap {
    fn from_mapping(
        first_keycode: u8,
        step: usize,
        keysyms: &[u32],
        shift_kc: Option<u8>,
        altgr_kc: Option<u8>,
    ) -> Self {
        let step = step.max(1);
        let mut chars: HashMap<char, MappedChar> = HashMap::new();
        let mut insert = |ch: char, entry: MappedChar| {
            let replace = match chars.get(&ch) {
                None => true,
                Some(existing) => {
                    entry.priority < existing.priority
                        || (entry.priority == existing.priority && entry.keycode < existing.keycode)
                }
            };
            if replace {
                chars.insert(ch, entry);
            }
        };

        for (idx, chunk) in keysyms.chunks(step).enumerate() {
            let Ok(keycode) = u8::try_from(usize::from(first_keycode) + idx) else {
                break;
            };
            let sym = |col: usize| chunk.get(col).copied().unwrap_or(0);
            let sym0 = sym(0);
            if sym0 == 0 {
                continue;
            }
            let ch0 = keysym_to_char(sym0);
            let sym1 = sym(1);
            let ch1 = if sym1 != 0 {
                keysym_to_char(sym1)
            } else {
                // X11 Section 12.7: when Level 1 is NoSymbol and Level 0 is a
                // lowercase letter, Shift produces its single-char uppercase.
                ch0.filter(|c| c.is_lowercase()).and_then(|c| {
                    let mut up = c.to_uppercase();
                    match (up.next(), up.next()) {
                        (Some(upper), None) if upper != c => Some(upper),
                        _ => None,
                    }
                })
            };
            let alpha_pair_01 = matches!(
                (ch0, ch1),
                (Some(a), Some(b))
                    if a.is_alphabetic()
                        && b.is_alphabetic()
                        && a != b
                        && a.to_uppercase().eq(b.to_uppercase())
            );
            if let Some(c) = ch0 {
                insert(
                    c,
                    MappedChar {
                        keycode,
                        shift: false,
                        altgr: false,
                        alpha_pair: alpha_pair_01,
                        priority: 0,
                    },
                );
            }
            if let Some(c) = ch1
                && shift_kc.is_some()
            {
                insert(
                    c,
                    MappedChar {
                        keycode,
                        shift: true,
                        altgr: false,
                        alpha_pair: alpha_pair_01,
                        priority: 1,
                    },
                );
            }

            if altgr_kc.is_some() && step > 4 {
                let ch4 = keysym_to_char(sym(4));
                let ch5 = (step > 5).then(|| keysym_to_char(sym(5))).flatten();
                let alpha_pair_45 = matches!(
                    (ch4, ch5),
                    (Some(a), Some(b))
                        if a.is_alphabetic()
                            && b.is_alphabetic()
                            && a != b
                            && a.to_uppercase().eq(b.to_uppercase())
                );
                if let Some(c) = ch4 {
                    insert(
                        c,
                        MappedChar {
                            keycode,
                            shift: false,
                            altgr: true,
                            alpha_pair: alpha_pair_45,
                            priority: 2,
                        },
                    );
                }
                if let Some(c) = ch5
                    && shift_kc.is_some()
                {
                    insert(
                        c,
                        MappedChar {
                            keycode,
                            shift: true,
                            altgr: true,
                            alpha_pair: alpha_pair_45,
                            priority: 3,
                        },
                    );
                }
            }
        }

        Self {
            chars,
            shift_kc,
            altgr_kc,
        }
    }

    fn resolve(&self, ch: char, caps_lock: bool) -> Option<KeyStroke> {
        let entry = *self.chars.get(&ch)?;
        let shift = if entry.alpha_pair && caps_lock {
            !entry.shift
        } else {
            entry.shift
        };
        if shift && self.shift_kc.is_none() {
            return None;
        }
        if entry.altgr && self.altgr_kc.is_none() {
            return None;
        }
        Some(KeyStroke {
            keycode: entry.keycode,
            shift,
            altgr: entry.altgr,
        })
    }
}

fn key_is_down(keymap: &[u8; 32], keycode: u8) -> bool {
    let byte = usize::from(keycode / 8);
    let bit = keycode % 8;
    (keymap[byte] & (1u8 << bit)) != 0
}

#[derive(Debug, Clone, Copy)]
struct PlannedStroke {
    keycode: u8,
    shift: bool,
    altgr: bool,
}

fn plan_x11_events(
    strokes: &[PlannedStroke],
    shift_kc: Option<u8>,
    altgr_kc: Option<u8>,
) -> Vec<(u8, bool)> {
    let mut ops: Vec<(u8, bool)> = Vec::with_capacity(strokes.len() * 3);
    let mut shift_down = false;
    let mut altgr_down = false;

    for stroke in strokes {
        if stroke.shift != shift_down
            && let Some(kc) = shift_kc
        {
            ops.push((kc, stroke.shift));
            shift_down = stroke.shift;
        }
        if stroke.altgr != altgr_down
            && let Some(kc) = altgr_kc
        {
            ops.push((kc, stroke.altgr));
            altgr_down = stroke.altgr;
        }
        ops.push((stroke.keycode, true));
        ops.push((stroke.keycode, false));
    }

    if altgr_down && let Some(kc) = altgr_kc {
        ops.push((kc, false));
    }
    if shift_down && let Some(kc) = shift_kc {
        ops.push((kc, false));
    }
    ops
}

struct TempKeymapRestoreGuard(Option<u64>);

impl Drop for TempKeymapRestoreGuard {
    fn drop(&mut self) {
        if let Some(expected_gen) = self.0.take() {
            schedule_temp_keymap_restore(expected_gen);
        }
    }
}

fn type_text_x11(
    erase: usize,
    text: &str,
    left: usize,
    plain_enter: bool,
) -> Option<Vec<ExpectedEvent>> {
    let display = Display::open()?;
    let connection = &display.connection;

    // Ensure the XTest extension is available before doing any work.
    connection.xtest_get_version(2, 1).ok()?.reply().ok()?;

    let setup = connection.setup();
    let (first, last) = (setup.min_keycode, setup.max_keycode);
    let mapping = connection
        .get_keyboard_mapping(first, last.checked_sub(first)?.checked_add(1)?)
        .ok()?
        .reply()
        .ok()?;
    let step = usize::from(mapping.keysyms_per_keycode).max(1);

    let mod_map = connection.get_modifier_mapping().ok()?.reply().ok()?;
    let kpm = usize::from(mod_map.keycodes_per_modifier());
    let mod_row = |row: usize| -> Vec<u8> {
        let start = row * kpm;
        let end = (start + kpm).min(mod_map.keycodes.len());
        mod_map.keycodes[start..end]
            .iter()
            .copied()
            .filter(|&kc| kc != 0)
            .collect()
    };

    let all_mod_keycodes: HashSet<u8> = mod_map
        .keycodes
        .iter()
        .copied()
        .filter(|&kc| kc != 0)
        .collect();
    // Non-lock modifiers to release if held during injection:
    // Shift (0), Control (2), Mod1/Alt (3), Mod3 (5), Mod4/Super (6), Mod5/AltGr (7).
    // Skip Lock (1, CapsLock) and Mod2 (4, NumLock) because they are toggles.
    let mut clearable_mods: Vec<u8> = Vec::new();
    for row in [0, 2, 3, 5, 6, 7] {
        for kc in mod_row(row) {
            if !clearable_mods.contains(&kc) {
                clearable_mods.push(kc);
            }
        }
    }

    let keycode_of_sym = |target: u32| -> Option<u8> {
        mapping
            .keysyms
            .chunks(step)
            .enumerate()
            .find(|(_, syms)| syms.first() == Some(&target))
            .and_then(|(idx, _)| u8::try_from(usize::from(first) + idx).ok())
    };

    let shift_kc = keycode_of_sym(XK_SHIFT_L).or_else(|| mod_row(0).into_iter().next());
    let altgr_kc = keycode_of_sym(XK_ISO_LEVEL3_SHIFT).or_else(|| mod_row(7).into_iter().next());
    let backspace_kc = keycode_of_sym(XK_BACKSPACE);
    let return_kc = keycode_of_sym(XK_RETURN);
    let tab_kc = keycode_of_sym(XK_TAB);
    let left_kc = keycode_of_sym(XK_LEFT);

    if erase > 0 && backspace_kc.is_none() {
        return None;
    }
    if text.contains('\n') && (return_kc.is_none() || (!plain_enter && shift_kc.is_none())) {
        return None;
    }
    if text.contains('\t') && tab_kc.is_none() {
        return None;
    }
    if left > 0 && left_kc.is_none() {
        return None;
    }

    let pointer = connection.query_pointer(display.root).ok()?.reply().ok()?;
    let caps_lock = pointer.mask.contains(KeyButMask::LOCK);

    let keymap = X11Keymap::from_mapping(first, step, &mapping.keysyms, shift_kc, altgr_kc);

    // Check if any printable characters need temporary keycode mappings.
    let mut unmapped_chars: Vec<char> = Vec::new();
    for ch in text.chars() {
        if matches!(ch, '\n' | '\t') {
            continue;
        }
        if keymap.resolve(ch, caps_lock).is_none() && !unmapped_chars.contains(&ch) {
            unmapped_chars.push(ch);
        }
    }

    let mut temp_bindings: HashMap<char, u8> = HashMap::new();
    let mut restore_guard = TempKeymapRestoreGuard(None);

    if !unmapped_chars.is_empty() {
        let initial_down = connection.query_keymap().ok()?.reply().ok()?.keys;
        let mut temp = lock(&TEMP_KEYMAP);
        let bound_codes: HashSet<u8> = temp.bound.iter().map(|&(kc, _)| kc).collect();
        let mut free_keycodes: Vec<u8> = mapping
            .keysyms
            .chunks(step)
            .enumerate()
            .filter_map(|(idx, syms)| {
                let kc = u8::try_from(usize::from(first) + idx).ok()?;
                let unused = syms.iter().all(|&s| s == 0);
                (unused
                    && !all_mod_keycodes.contains(&kc)
                    && !bound_codes.contains(&kc)
                    && !key_is_down(&initial_down, kc))
                .then_some(kc)
            })
            .collect();

        let mut newly_bound: Vec<(u8, u32)> = Vec::new();
        for ch in unmapped_chars {
            let sym = char_to_unicode_keysym(ch);
            if let Some(&(kc, _)) = temp.bound.iter().find(|&&(_, existing)| existing == sym) {
                temp_bindings.insert(ch, kc);
                continue;
            }
            let kc = free_keycodes.pop()?;
            temp_bindings.insert(ch, kc);
            newly_bound.push((kc, sym));
        }

        // Bump generation and arm the restore guard before modifying the X11
        // keymap so any early `None` return still schedules cleanup of all
        // bound slots.
        temp.generation = temp.generation.wrapping_add(1);
        restore_guard.0 = Some(temp.generation);

        if !newly_bound.is_empty() {
            for &(kc, sym) in &newly_bound {
                // Bind both Level 0 and Level 1 to `sym` so Caps Lock never
                // alters the character emitted by a temporary Unicode keycode.
                connection
                    .change_keyboard_mapping(1, kc, 2, &[sym, sym])
                    .ok()?;
                temp.bound.push((kc, sym));
            }
            connection.flush().ok()?;
            // Roundtrip so MappingNotify is queued strictly ahead of our XTest events.
            let _ = connection
                .get_input_focus()
                .ok()
                .and_then(|c| c.reply().ok());
        }
    }

    // Build the full ordered list of strokes: BackSpace x erase, text, Left x left.
    let mut strokes: Vec<PlannedStroke> = Vec::with_capacity(erase + text.len() + left);
    if let Some(bs) = backspace_kc {
        for _ in 0..erase {
            strokes.push(PlannedStroke {
                keycode: bs,
                shift: false,
                altgr: false,
            });
        }
    }
    for ch in text.chars() {
        match ch {
            '\n' => strokes.push(PlannedStroke {
                keycode: return_kc?,
                shift: !plain_enter,
                altgr: false,
            }),
            '\t' => strokes.push(PlannedStroke {
                keycode: tab_kc?,
                shift: false,
                altgr: false,
            }),
            _ => {
                if let Some(stroke) = keymap.resolve(ch, caps_lock) {
                    strokes.push(PlannedStroke {
                        keycode: stroke.keycode,
                        shift: stroke.shift,
                        altgr: stroke.altgr,
                    });
                } else if let Some(&kc) = temp_bindings.get(&ch) {
                    strokes.push(PlannedStroke {
                        keycode: kc,
                        shift: false,
                        altgr: false,
                    });
                } else {
                    return None;
                }
            }
        }
    }
    if let Some(l) = left_kc {
        for _ in 0..left {
            strokes.push(PlannedStroke {
                keycode: l,
                shift: false,
                altgr: false,
            });
        }
    }

    let needed_keycodes: HashSet<u8> = strokes.iter().map(|s| s.keycode).collect();
    let ops = plan_x11_events(&strokes, shift_kc, altgr_kc);
    let mut emitted: Vec<ExpectedEvent> = Vec::with_capacity(ops.len() + 8);

    // Grab the X server while sending our XTest burst so no other X11 client
    // can interleave keystrokes between BackSpaces and expansion text.
    let mut grabbed = connection.grab_server().is_ok();

    if let Some(reply) = connection.query_keymap().ok().and_then(|c| c.reply().ok()) {
        let down = reply.keys;
        // Release any held non-lock modifiers so they do not turn BackSpace or
        // characters into shortcuts (e.g. Ctrl+BackSpace deleting whole words).
        for &kc in &clearable_mods {
            if key_is_down(&down, kc) {
                let _ =
                    connection.xtest_fake_input(KEY_RELEASE_EVENT, kc, CURRENT_TIME, NONE, 0, 0, 0);
                emitted.push(ExpectedEvent {
                    code: kc,
                    pressed: false,
                    optional: true,
                });
            }
        }
        // Release any keycode we are about to press if it is currently still
        // down (for example the final trigger character of an abbreviation).
        for &kc in &needed_keycodes {
            if key_is_down(&down, kc) && !clearable_mods.contains(&kc) {
                let _ =
                    connection.xtest_fake_input(KEY_RELEASE_EVENT, kc, CURRENT_TIME, NONE, 0, 0, 0);
                emitted.push(ExpectedEvent {
                    code: kc,
                    pressed: false,
                    optional: true,
                });
            }
        }
    }

    let mut shift_down = false;
    let mut altgr_down = false;
    let mut batch_count = 0usize;

    for &(kc, pressed) in &ops {
        let kind = if pressed {
            KEY_PRESS_EVENT
        } else {
            KEY_RELEASE_EVENT
        };
        if connection
            .xtest_fake_input(kind, kc, CURRENT_TIME, NONE, 0, 0, 0)
            .is_err()
        {
            if grabbed {
                let _ = connection.ungrab_server();
                let _ = connection.flush();
            }
            return None;
        }
        emitted.push(ExpectedEvent {
            code: kc,
            pressed,
            optional: false,
        });
        if Some(kc) == shift_kc {
            shift_down = pressed;
        }
        if Some(kc) == altgr_kc {
            altgr_down = pressed;
        }
        batch_count += 1;

        // Chunk unusually long snippets only at safe boundaries where neither
        // synthetic Shift nor AltGr is held down.
        if batch_count >= X11_BATCH_EVENTS && !shift_down && !altgr_down {
            if grabbed {
                let _ = connection.ungrab_server();
            }
            let _ = connection.flush();
            let _ = connection
                .get_input_focus()
                .ok()
                .and_then(|c| c.reply().ok());
            std::thread::sleep(X11_BATCH_PAUSE);
            grabbed = connection.grab_server().is_ok();
            batch_count = 0;
        }
    }

    if grabbed {
        let _ = connection.ungrab_server();
    }
    let _ = connection.flush();
    // Roundtrip sync ensures the X server has processed every XTest event and
    // enqueued all resulting XInput2 notifications before we return.
    let _ = connection
        .get_input_focus()
        .ok()
        .and_then(|c| c.reply().ok());

    // `restore_guard` drops here (or on any early `None` return) to schedule
    // delayed cleanup of any temporary Unicode keycode bindings.
    drop(restore_guard);

    Some(emitted)
}

fn schedule_temp_keymap_restore(expected_gen: u64) {
    let _ = std::thread::Builder::new()
        .name("lb-keymap-restore".into())
        .spawn(move || {
            std::thread::sleep(TEMP_KEYMAP_TTL);
            let _guard = lock(&INJECT_LOCK);
            let mut temp = lock(&TEMP_KEYMAP);
            if temp.generation != expected_gen || temp.bound.is_empty() {
                return;
            }
            if let Some(display) = Display::open() {
                for &(kc, _) in &temp.bound {
                    let _ = display.connection.change_keyboard_mapping(1, kc, 1, &[0]);
                }
                let _ = display.connection.flush();
            }
            temp.bound.clear();
        });
}

/// Scales 16-bit mono PCM samples by `volume` (0..=100) and plays them on a
/// background thread using `pw-play`, `paplay`, or `aplay` when available.
pub fn play_pcm(samples: Vec<i16>, volume: u32) {
    if samples.is_empty() || volume == 0 {
        return;
    }
    let scale = (volume.min(100) as f32) / 100.0;
    let mut bytes = Vec::with_capacity(samples.len() * 2);
    for sample in samples {
        let scaled = ((f32::from(sample) * scale).round() as i32)
            .clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
        bytes.extend_from_slice(&scaled.to_le_bytes());
    }
    std::thread::spawn(move || {
        let rate = SAMPLE_RATE.to_string();
        let candidates: &[(&str, &[&str])] = &[
            (
                "pw-play",
                &[
                    "--raw",
                    "--format",
                    "s16",
                    "--rate",
                    &rate,
                    "--channels",
                    "1",
                    "-",
                ],
            ),
            (
                "paplay",
                &[
                    "--raw",
                    "--format=s16le",
                    &format!("--rate={rate}"),
                    "--channels=1",
                ],
            ),
            (
                "aplay",
                &["-q", "-f", "S16_LE", "-r", &rate, "-c", "1", "-t", "raw"],
            ),
        ];
        for (program, args) in candidates {
            if let Ok(mut child) = Command::new(program)
                .args(*args)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(&bytes);
                }
                let _ = child.wait();
                return;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wtype_args_batch_erase_text_newlines_tabs_hyphens_and_left() {
        let args = build_wtype_args(4, "EXPANDED_OK 2026-12-25", 0, false);
        assert_eq!(
            args,
            vec![
                "-k",
                "BackSpace",
                "-k",
                "BackSpace",
                "-k",
                "BackSpace",
                "-k",
                "BackSpace",
                "EXPANDED_OK 2026-12-25",
            ]
        );

        let multi = build_wtype_args(2, "-flag\t--ok\n-", 3, false);
        assert_eq!(
            multi,
            vec![
                "-k",
                "BackSpace",
                "-k",
                "BackSpace",
                "-k",
                "minus",
                "flag",
                "-k",
                "Tab",
                "-k",
                "minus",
                "-k",
                "minus",
                "ok",
                "-M",
                "shift",
                "-k",
                "Return",
                "-m",
                "shift",
                "-k",
                "minus",
                "-k",
                "Left",
                "-k",
                "Left",
                "-k",
                "Left",
            ]
        );

        let plain = build_wtype_args(0, "a\nb", 0, true);
        assert_eq!(plain, vec!["a", "-k", "Return", "b"]);
    }

    #[test]
    fn x11_keymap_resolves_shift_altgr_and_caps_lock() {
        // Synthetic mapping starting at keycode 10 (6 keysyms per keycode):
        // kc 10: 'a', 'A', 0, 0, 'æ', 'Æ'
        // kc 11: ';', ':', 0, 0, 0, 0
        // kc 12: 'e', 0 (implicit 'E'), 0, 0, '€', 0
        let syms = vec![
            u32::from('a'),
            u32::from('A'),
            0,
            0,
            u32::from('æ'),
            u32::from('Æ'),
            u32::from(';'),
            u32::from(':'),
            0,
            0,
            0,
            0,
            u32::from('e'),
            0,
            0,
            0,
            0x20AC,
            0,
        ];
        let map = X11Keymap::from_mapping(10, 6, &syms, Some(50), Some(108));

        // Normal (Caps Lock off).
        assert_eq!(
            map.resolve('a', false),
            Some(KeyStroke {
                keycode: 10,
                shift: false,
                altgr: false,
            })
        );
        assert_eq!(
            map.resolve('A', false),
            Some(KeyStroke {
                keycode: 10,
                shift: true,
                altgr: false,
            })
        );
        assert_eq!(
            map.resolve('E', false),
            Some(KeyStroke {
                keycode: 12,
                shift: true,
                altgr: false,
            })
        );
        assert_eq!(
            map.resolve('€', false),
            Some(KeyStroke {
                keycode: 12,
                shift: false,
                altgr: true,
            })
        );
        assert_eq!(
            map.resolve(':', false),
            Some(KeyStroke {
                keycode: 11,
                shift: true,
                altgr: false,
            })
        );

        // Caps Lock on: alphabetic pairs invert Shift; punctuation does not.
        assert_eq!(
            map.resolve('a', true),
            Some(KeyStroke {
                keycode: 10,
                shift: true,
                altgr: false,
            })
        );
        assert_eq!(
            map.resolve('A', true),
            Some(KeyStroke {
                keycode: 10,
                shift: false,
                altgr: false,
            })
        );
        assert_eq!(
            map.resolve(';', true),
            Some(KeyStroke {
                keycode: 11,
                shift: false,
                altgr: false,
            })
        );
        assert_eq!(
            map.resolve(':', true),
            Some(KeyStroke {
                keycode: 11,
                shift: true,
                altgr: false,
            })
        );
        // Unmapped char returns None (handled by temporary keycode allocation).
        assert_eq!(map.resolve('🎉', false), None);
    }

    #[test]
    fn plan_x11_events_batches_shift_and_releases_cleanly() {
        let strokes = vec![
            PlannedStroke {
                keycode: 22,
                shift: false,
                altgr: false,
            },
            PlannedStroke {
                keycode: 26,
                shift: true,
                altgr: false,
            },
            PlannedStroke {
                keycode: 53,
                shift: true,
                altgr: false,
            },
            PlannedStroke {
                keycode: 10,
                shift: false,
                altgr: false,
            },
        ];
        let ops = plan_x11_events(&strokes, Some(50), Some(108));
        assert_eq!(
            ops,
            vec![
                (22, true),
                (22, false),
                (50, true),
                (26, true),
                (26, false),
                (53, true),
                (53, false),
                (50, false),
                (10, true),
                (10, false),
            ]
        );
    }

    #[test]
    fn unicode_keysym_roundtrip() {
        assert_eq!(keysym_to_char(char_to_unicode_keysym('a')), Some('a'));
        assert_eq!(keysym_to_char(char_to_unicode_keysym('é')), Some('é'));
        assert_eq!(
            keysym_to_char(char_to_unicode_keysym('\u{2014}')),
            Some('\u{2014}')
        );
        assert_eq!(keysym_to_char(char_to_unicode_keysym('🎉')), Some('🎉'));
        assert_eq!(keysym_to_char(0x20AC), Some('€'));
    }
}
