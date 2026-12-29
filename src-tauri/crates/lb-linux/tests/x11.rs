//! End-to-end test on an X server: see `docker/x11-tests.sh`. Ignored by
//! default, because it takes over the session's clipboard and shortcuts.
//!
//! Requires an EWMH-compliant window manager (such as `openbox`) because
//! `paste_into` relies on `_NET_ACTIVE_WINDOW` focus activation. Running under
//! bare `xvfb-run` fails with `Ctrl+V never received`.
//!
//! Run with:
//! - `sh docker/x11-tests.sh` (recommended), or
//! - `xvfb-run -a -s "-screen 0 1280x800x24" bash -c 'openbox & sleep 1; cargo test -p lb-linux --test x11 -- --ignored --nocapture'`
#![cfg(target_os = "linux")]

use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use arboard::SetExtLinux;
use lb_linux::{Content, Desktop, DesktopEvent, DesktopSettings, Shortcut};
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{ConnectionExt, CreateWindowAux, EventMask, KeyButMask, WindowClass};
use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT};

const PATIENCE: Duration = Duration::from_secs(5);

fn run(program: &str, arguments: &[&str]) -> Vec<u8> {
    let output = Command::new(program).args(arguments).output().unwrap();
    assert!(output.status.success(), "{program} {arguments:?}");
    output.stdout
}

/// `xclip` keeps owning the clipboard until someone else takes it.
fn offer(kind: &str, data: &[u8]) {
    let mut child = Command::new("xclip")
        .args(["-selection", "clipboard", "-t", kind, "-i"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(data).unwrap();
    std::thread::spawn(move || child.wait());
}

fn clipboard(kind: &str) -> Vec<u8> {
    run("xclip", &["-selection", "clipboard", "-t", kind, "-o"])
}

fn next(events: &Receiver<DesktopEvent>) -> DesktopEvent {
    events.recv_timeout(PATIENCE).expect("no event")
}

fn silence(events: &Receiver<DesktopEvent>) {
    std::thread::sleep(Duration::from_millis(600));
    let seen = events.try_recv();
    assert!(seen.is_err(), "unexpected event: {seen:?}");
}

#[test]
#[ignore = "needs an X server and an EWMH window manager (e.g. openbox); run via docker/x11-tests.sh"]
fn the_desktop_functions_work_on_an_x_server() {
    let (sender, events) = channel();
    let desktop = Desktop::start(Box::new(move |event| {
        let _ = sender.send(event);
    }))
    .unwrap();
    let settings = DesktopSettings {
        color: None,
        // Alt+Shift+V and Super+Space.
        clipboard: Some(vec![0x38, 0x2A, 0x2F]),
        launcher: Some(vec![0x15B, 0x39]),
        images: true,
    };
    assert_eq!(desktop.configure(&settings), []);

    // Shortcuts, also with Caps Lock on.
    run("xdotool", &["key", "alt+shift+v"]);
    assert!(matches!(
        next(&events),
        DesktopEvent::Shortcut {
            shortcut: Shortcut::Clipboard,
            ..
        }
    ));
    run("xdotool", &["key", "Caps_Lock", "super+space", "Caps_Lock"]);
    assert!(matches!(
        next(&events),
        DesktopEvent::Shortcut {
            shortcut: Shortcut::Launcher,
            ..
        }
    ));
    run("xdotool", &["key", "alt+v"]);
    silence(&events);
    // Applying the settings again does not lose the shortcuts.
    assert_eq!(desktop.configure(&settings), []);
    run("xdotool", &["key", "alt+shift+v"]);
    assert!(matches!(next(&events), DesktopEvent::Shortcut { .. }));

    // Copies made by another program.
    offer("UTF8_STRING", "bonjour é".as_bytes());
    match next(&events) {
        DesktopEvent::Copied { text, files, .. } => {
            assert_eq!(text, "bonjour é");
            assert!(files.is_empty());
        }
        other => panic!("{other:?}"),
    }
    let points = [255, 0, 0, 255, 0, 255, 0, 128];
    let png = lb_core::picture::rgba_to_png(2, 1, &points).unwrap().data;
    offer("image/png", &png);
    match next(&events) {
        DesktopEvent::Copied {
            picture: Some(lb_linux::Picture::Png(found)),
            ..
        } => assert_eq!(
            lb_core::picture::png_to_rgba(&found).unwrap().2,
            points.to_vec()
        ),
        other => panic!("{other:?}"),
    }
    offer("text/uri-list", b"file:///etc/hostname\r\n");
    match next(&events) {
        DesktopEvent::Copied { files, .. } => assert_eq!(files, ["/etc/hostname"]),
        other => panic!("{other:?}"),
    }

    // A password marked by its manager is not kept.
    let mut secrets = arboard::Clipboard::new().unwrap();
    secrets
        .set()
        .exclude_from_history()
        .text("password")
        .unwrap();
    silence(&events);

    // Our copies, read back by another program.
    assert!(desktop.copy(Content::Text("recollé")));
    assert_eq!(clipboard("UTF8_STRING"), "recollé".as_bytes());
    assert!(desktop.copy(Content::Image {
        png: &png,
        dib: &[]
    }));
    let copied = clipboard("image/png");
    assert_eq!(
        lb_core::picture::png_to_rgba(&copied).unwrap().2,
        points.to_vec()
    );
    assert!(desktop.copy(Content::Files(&["/etc/hostname".into()])));
    let list = String::from_utf8(clipboard("text/uri-list")).unwrap();
    assert!(list.contains("file:///etc/hostname"), "{list}");

    // No more watching once the feature is turned off. First discard what our
    // own copies reported.
    std::thread::sleep(Duration::from_millis(600));
    while events.try_recv().is_ok() {}
    desktop.configure(&DesktopSettings::default());
    offer("UTF8_STRING", b"after");
    silence(&events);
    run("xdotool", &["key", "alt+shift+v"]);
    silence(&events);

    pasting_goes_to_the_given_window();

    // Screen, layout and Trash.
    let (_, _, left, top, right, bottom) = lb_linux::cursor_area();
    assert!(right - left > 600 && bottom - top > 400, "{right} {bottom}");
    assert_eq!(lb_linux::key_chars(&[0x2F]), [(0x2F, 'v')]);
    let file = std::path::PathBuf::from(std::env::var("HOME").unwrap())
        .join(format!("lb-test-{}.txt", std::process::id()));
    std::fs::write(&file, "x").unwrap();
    assert_eq!(lb_linux::recycle(&file), Ok(()));
    assert!(!file.exists());
    assert!(lb_linux::recycle(&file).is_err());

    // Release earlier grabs before testing the keyboard engine and text expander.
    drop(desktop);
    text_expander_serializes_typing_and_recovers_from_shortcuts_on_x11();
}

/// Minimal X11 text editor receiver used to verify text expansion end-to-end.
struct TextTarget {
    connection: x11rb::rust_connection::RustConnection,
    window: u32,
    first_keycode: u8,
    step: usize,
    keysyms: Vec<u32>,
    buf: Vec<char>,
    cursor: usize,
}

impl TextTarget {
    fn open() -> Self {
        let (connection, screen) = x11rb::connect(None).unwrap();
        let root = connection.setup().roots[screen].root;
        let window = connection.generate_id().unwrap();
        connection
            .create_window(
                COPY_DEPTH_FROM_PARENT,
                window,
                root,
                100,
                100,
                300,
                120,
                0,
                WindowClass::INPUT_OUTPUT,
                COPY_FROM_PARENT,
                &CreateWindowAux::new().event_mask(EventMask::KEY_PRESS),
            )
            .unwrap();
        connection.map_window(window).unwrap();
        connection.flush().unwrap();
        std::thread::sleep(Duration::from_millis(250));
        assert!(lb_linux::focus_window(window as isize));
        std::thread::sleep(Duration::from_millis(250));

        let mut target = Self {
            connection,
            window,
            first_keycode: 0,
            step: 1,
            keysyms: Vec::new(),
            buf: Vec::new(),
            cursor: 0,
        };
        target.refresh_keymap();
        target
    }

    fn refresh_keymap(&mut self) {
        let setup = self.connection.setup();
        let (first, last) = (setup.min_keycode, setup.max_keycode);
        let reply = self
            .connection
            .get_keyboard_mapping(first, last - first + 1)
            .unwrap()
            .reply()
            .unwrap();
        self.first_keycode = first;
        self.step = usize::from(reply.keysyms_per_keycode).max(1);
        self.keysyms = reply.keysyms;
    }

    fn clear(&mut self) {
        self.drain(Duration::from_millis(100));
        self.buf.clear();
        self.cursor = 0;
    }

    fn text(&self) -> String {
        self.buf.iter().collect()
    }

    fn lookup_keysym(&self, keycode: u8, state: KeyButMask) -> u32 {
        let Some(idx) = keycode.checked_sub(self.first_keycode) else {
            return 0;
        };
        let start = usize::from(idx) * self.step;
        let slice = self
            .keysyms
            .get(start..start + self.step)
            .unwrap_or_default();
        let sym0 = slice.first().copied().unwrap_or(0);
        let sym1 = slice.get(1).copied().unwrap_or(0);
        let shift = state.contains(KeyButMask::SHIFT);
        let caps = state.contains(KeyButMask::LOCK);

        let is_alpha_0 = matches!(sym0, 0x61..=0x7A | 0x41..=0x5A);
        let level1 = if sym1 != 0 {
            sym1
        } else if matches!(sym0, 0x61..=0x7A) {
            sym0 - 0x20
        } else {
            sym0
        };
        let use_level1 = if is_alpha_0 && sym0 != level1 {
            shift ^ caps
        } else {
            shift
        };
        if use_level1 { level1 } else { sym0 }
    }

    fn drain(&mut self, idle: Duration) {
        let mut last_event = Instant::now();
        while last_event.elapsed() < idle {
            match self.connection.poll_for_event().unwrap() {
                Some(Event::MappingNotify(_)) => {
                    self.refresh_keymap();
                    last_event = Instant::now();
                }
                Some(Event::KeyPress(key)) if key.event == self.window => {
                    last_event = Instant::now();
                    let ctrl = key.state.contains(KeyButMask::CONTROL);
                    let alt = key.state.contains(KeyButMask::MOD1);
                    let super_key = key.state.contains(KeyButMask::MOD4);
                    let sym = self.lookup_keysym(key.detail, key.state);
                    match sym {
                        0xFF08 => {
                            // BackSpace: Ctrl+BackSpace deletes a word (like GTK/Mousepad).
                            if ctrl {
                                while self.cursor > 0 && self.buf[self.cursor - 1].is_whitespace() {
                                    self.cursor -= 1;
                                    self.buf.remove(self.cursor);
                                }
                                while self.cursor > 0 && !self.buf[self.cursor - 1].is_whitespace()
                                {
                                    self.cursor -= 1;
                                    self.buf.remove(self.cursor);
                                }
                            } else if self.cursor > 0 {
                                self.cursor -= 1;
                                self.buf.remove(self.cursor);
                            }
                        }
                        0xFF51 => {
                            if self.cursor > 0 {
                                self.cursor -= 1;
                            }
                        }
                        0xFF0D if !ctrl && !alt && !super_key => {
                            self.buf.insert(self.cursor, '\n');
                            self.cursor += 1;
                        }
                        0xFF09 if !ctrl && !alt && !super_key => {
                            self.buf.insert(self.cursor, '\t');
                            self.cursor += 1;
                        }
                        _ if !ctrl && !alt && !super_key => {
                            let ch = match sym {
                                0x20..=0x7E | 0xA0..=0xFF => char::from_u32(sym),
                                0x0100_0000..=0x0110_FFFF => char::from_u32(sym - 0x0100_0000),
                                0x20AC => Some('€'),
                                _ => None,
                            };
                            if let Some(ch) = ch {
                                self.buf.insert(self.cursor, ch);
                                self.cursor += 1;
                            }
                        }
                        _ => {}
                    }
                }
                Some(_) => {}
                None => std::thread::sleep(Duration::from_millis(10)),
            }
        }
    }

    fn wait_for_text(&mut self, expected: &str, timeout: Duration) -> String {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            self.drain(Duration::from_millis(80));
            if self.text() == expected {
                return self.text();
            }
        }
        self.text()
    }
}

/// Verifies serialized X11 text expansion and stuck-modifier recovery on Xvfb.
fn text_expander_serializes_typing_and_recovers_from_shortcuts_on_x11() {
    let mut target = TextTarget::open();

    // Also grab Ctrl+Alt+Space (Launcher shortcut) via Desktop to reproduce
    // real X11 passive grab interactions with XInput2 modifier tracking.
    let (shortcut_tx, shortcut_rx) = channel();
    let desktop = Desktop::start(Box::new(move |event| {
        let _ = shortcut_tx.send(event);
    }))
    .unwrap();
    let desktop_settings = DesktopSettings {
        color: None,
        clipboard: None,
        launcher: Some(vec![0x1D, 0x38, 0x39]), // Ctrl+Alt+Space
        images: false,
    };
    assert_eq!(desktop.configure(&desktop_settings), []);

    let mut config = lb_core::config::Config::default();
    config.snippets.enabled = true;
    config.snippets.trigger = lb_core::snippets::Trigger::Instant;
    config.snippets.follow_case = false;
    config.snippets.items = vec![
        lb_core::snippets::Snippet {
            abbreviation: ";e2e".into(),
            label: "e2e".into(),
            text: "EXPANDED_OK 2026-12-25".into(),
        },
        lb_core::snippets::Snippet {
            abbreviation: ";uni".into(),
            label: "unicode".into(),
            text: "café {cursor}€ ok".into(),
        },
        lb_core::snippets::Snippet {
            abbreviation: ";;1".into(),
            label: "caps".into(),
            text: "Hello World".into(),
        },
    ];

    let _engine = lb_linux::Engine::start(config, lb_linux::Options::default()).unwrap();
    std::thread::sleep(Duration::from_millis(250));

    // 1. Continuous typing before and after an instant abbreviation (Issue #36).
    target.clear();
    run("xdotool", &["type", "--delay", "80", "Test: ;e2e done"]);
    assert_eq!(
        target.wait_for_text("Test: EXPANDED_OK 2026-12-25 done", PATIENCE),
        "Test: EXPANDED_OK 2026-12-25 done"
    );

    // 2. Faster continuous typing + back-to-back instant expansions with no blackout.
    target.clear();
    run("xdotool", &["type", "--delay", "30", "Fast: ;e2e ;e2e end"]);
    assert_eq!(
        target.wait_for_text(
            "Fast: EXPANDED_OK 2026-12-25 EXPANDED_OK 2026-12-25 end",
            PATIENCE
        ),
        "Fast: EXPANDED_OK 2026-12-25 EXPANDED_OK 2026-12-25 end"
    );

    // 3. Grabbed Ctrl+Alt+Space and Ctrl+A shortcuts must not leave modifiers stuck.
    run("xdotool", &["key", "ctrl+alt+space"]);
    assert!(matches!(
        next(&shortcut_rx),
        DesktopEvent::Shortcut {
            shortcut: Shortcut::Launcher,
            ..
        }
    ));
    run("xdotool", &["key", "ctrl+a"]);
    std::thread::sleep(Duration::from_millis(100));

    target.clear();
    run("xdotool", &["type", "--delay", "40", "After: ;e2e world"]);
    assert_eq!(
        target.wait_for_text("After: EXPANDED_OK 2026-12-25 world", PATIENCE),
        "After: EXPANDED_OK 2026-12-25 world"
    );

    // 4. Unmapped Unicode characters + {cursor} positioning.
    target.clear();
    run("xdotool", &["type", "--delay", "40", ";uni!"]);
    assert_eq!(target.wait_for_text("café !€ ok", PATIENCE), "café !€ ok");

    // 5. Caps Lock active during expansion must not invert letter case.
    target.clear();
    run("xdotool", &["key", "Caps_Lock"]);
    std::thread::sleep(Duration::from_millis(50));
    run("xdotool", &["type", "--delay", "40", ";;1"]);
    run("xdotool", &["key", "Caps_Lock"]);
    assert_eq!(target.wait_for_text("Hello World", PATIENCE), "Hello World");
}

/// Does a window of ours receive Ctrl+V?
fn pasting_goes_to_the_given_window() {
    let (connection, screen) = x11rb::connect(None).unwrap();
    let root = connection.setup().roots[screen].root;
    let window = connection.generate_id().unwrap();
    connection
        .create_window(
            COPY_DEPTH_FROM_PARENT,
            window,
            root,
            0,
            0,
            200,
            100,
            0,
            WindowClass::INPUT_OUTPUT,
            COPY_FROM_PARENT,
            &CreateWindowAux::new().event_mask(EventMask::KEY_PRESS),
        )
        .unwrap();
    connection.map_window(window).unwrap();
    connection.flush().unwrap();
    std::thread::sleep(Duration::from_millis(500));

    lb_linux::paste_into(window as isize);
    let deadline = Instant::now() + PATIENCE;
    while Instant::now() < deadline {
        match connection.poll_for_event().unwrap() {
            Some(Event::KeyPress(key)) if u16::from(key.state & KeyButMask::CONTROL) != 0 => {
                return;
            }
            Some(_) => {}
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    }
    panic!("Ctrl+V never received");
}
