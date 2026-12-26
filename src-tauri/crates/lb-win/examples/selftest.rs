//! End-to-end test: `cargo run -p lb-win --example selftest [-- capture.bmp]`.
//!
//! Opens a window with a text field, simulates keystrokes in it and checks the
//! result. Types nothing if that window is not in the foreground.

#[cfg(windows)]
mod test {
    use std::thread::sleep;
    use std::time::Duration;

    use std::sync::{Arc, Mutex};

    use lb_core::config::{AccentsConfig, Config, RemapRule, Theme};
    use std::sync::atomic::Ordering;

    use lb_core::snippets::{Snippet, TRYING, Trigger};
    use lb_win::{Engine, KeyReport, Options};
    use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows::Win32::System::Threading::{
        AttachThreadInput, GetCurrentProcess, GetCurrentThreadId,
    };
    use windows::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::w;

    fn pause(ms: u64) {
        sleep(Duration::from_millis(ms));
    }

    struct Test {
        window: HWND,
        edit: HWND,
        failures: u32,
        capture: Option<String>,
    }

    impl Test {
        fn send(&self, key: VIRTUAL_KEY, up: bool) {
            let foreground = unsafe { GetForegroundWindow() };
            assert!(
                foreground == self.window,
                "the test window is no longer in the foreground ({}): test aborted",
                class_of(foreground)
            );
            let input = INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: key,
                        wScan: unsafe { MapVirtualKeyW(u32::from(key.0), MAPVK_VK_TO_VSC) } as u16,
                        dwFlags: if up {
                            KEYEVENTF_KEYUP
                        } else {
                            KEYBD_EVENT_FLAGS(0)
                        },
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            };
            unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
            pause(30);
        }

        fn down(&self, key: VIRTUAL_KEY) {
            self.send(key, false);
        }

        fn up(&self, key: VIRTUAL_KEY) {
            self.send(key, true);
        }

        fn tap(&self, key: VIRTUAL_KEY) {
            self.down(key);
            self.up(key);
        }

        fn clear(&self) {
            unsafe {
                SendMessageW(
                    self.edit,
                    WM_SETTEXT,
                    None,
                    Some(LPARAM(w!("").as_ptr() as isize)),
                );
            }
            pause(100);
        }

        fn text(&self) -> String {
            let mut buffer = [0u16; 256];
            let len = unsafe {
                SendMessageW(
                    self.edit,
                    WM_GETTEXT,
                    Some(WPARAM(buffer.len())),
                    Some(LPARAM(buffer.as_mut_ptr() as isize)),
                )
            };
            String::from_utf16_lossy(&buffer[..len.0 as usize])
        }

        fn check(&mut self, name: &str, ok: bool, detail: String) {
            println!("{} {name} {detail}", if ok { "OK   " } else { "FAIL " });
            if !ok {
                self.failures += 1;
            }
        }

        fn expect(&mut self, name: &str, expected: &str) {
            pause(200);
            let text = self.text();
            self.check(
                name,
                text == expected,
                format!("(expected {expected:?}, got {text:?})"),
            );
        }

        fn popup_visible(&self) -> bool {
            let popup = unsafe { FindWindowW(w!("LittleBoxAccents"), None) }.unwrap_or_default();
            unsafe { IsWindowVisible(popup) }.as_bool()
        }

        /// Clicks a cell of the popup, then puts the pointer back.
        fn click_cell(&self, index: i32) {
            let popup = unsafe { FindWindowW(w!("LittleBoxAccents"), None) }.unwrap_or_default();
            let mut area = RECT::default();
            let mut previous = POINT::default();
            unsafe {
                let _ = GetWindowRect(popup, &mut area);
                let _ = GetCursorPos(&mut previous);
                let scale = GetDpiForWindow(self.window) as f32 / 96.0;
                let target = POINT {
                    x: area.left + ((1.0 + 6.0 + 40.0 * (index as f32 + 0.5)) * scale) as i32,
                    y: (area.top + area.bottom) / 2,
                };
                let _ = SetCursorPos(target.x, target.y);
                pause(100);
                let under = WindowFromPoint(target);
                assert!(
                    under == popup,
                    "the cell is hidden behind {}",
                    class_of(under)
                );
                let button = |flags| INPUT {
                    r#type: INPUT_MOUSE,
                    Anonymous: INPUT_0 {
                        mi: MOUSEINPUT {
                            dwFlags: flags,
                            ..Default::default()
                        },
                    },
                };
                SendInput(
                    &[button(MOUSEEVENTF_LEFTDOWN), button(MOUSEEVENTF_LEFTUP)],
                    size_of::<INPUT>() as i32,
                );
                pause(200);
                let _ = SetCursorPos(previous.x, previous.y);
            }
        }

        fn run_context(&mut self, engine: &Engine, config: &Config) {
            self.clear();
            self.down(VK_E);
            pause(700);
            self.up(VK_E);
            self.click_cell(7);
            self.expect("click on the 8th cell", "ė");
            let kept = unsafe { GetForegroundWindow() } == self.window;
            self.check("the click does not steal focus", kept, String::new());

            // "^" dead key: only exists on the AZERTY layout (high word), whatever the
            // input language.
            let layout = unsafe { GetKeyboardLayout(0) }.0 as usize >> 16 & 0xFFFF;
            if layout == 0x040C {
                self.clear();
                self.tap(VK_OEM_6);
                self.down(VK_E);
                pause(700);
                let visible = self.popup_visible();
                self.check("nothing after a dead key", !visible, String::new());
                self.up(VK_E);
                self.expect("the dead key still composes", "ê");
            } else {
                println!("SKIPPED dead key (layout without '^': {layout:04x})");
            }

            let with = |change: fn(&mut AccentsConfig)| {
                let mut changed = config.clone();
                change(&mut changed.accents);
                changed
            };

            engine.set_config(with(|a| a.excluded_apps = vec!["selftest.exe".into()]));
            pause(300);
            self.clear();
            self.down(VK_E);
            pause(700);
            let visible = self.popup_visible();
            self.check("nothing in an excluded app", !visible, String::new());
            self.up(VK_E);

            engine.set_config(with(|a| a.hold_ms = 1000));
            pause(300);
            self.clear();
            self.down(VK_E);
            pause(500);
            let early = self.popup_visible();
            pause(800);
            let late = self.popup_visible();
            self.check(
                "new duration applied on the fly",
                !early && late,
                String::new(),
            );
            self.up(VK_E);
            self.tap(VK_ESCAPE);

            engine.set_config(with(|a| {
                a.auto_hide = true;
                a.auto_hide_secs = 1;
            }));
            pause(300);
            self.clear();
            self.down(VK_E);
            pause(700);
            let shown = self.popup_visible();
            pause(1200);
            let gone = !self.popup_visible();
            self.check("auto hide", shown && gone, String::new());
            self.up(VK_E);
            self.expect("the letter stays", "e");

            // Size and themes.
            let normal = self.popup_width(engine, config);
            let large = self.popup_width(engine, &with(|a| a.popup_scale = 150));
            let ratio = large as f32 / normal.max(1) as f32;
            self.check(
                "size at 150%",
                (1.45..1.55).contains(&ratio),
                format!("({normal} px then {large} px)"),
            );
        }

        /// Opens then closes the popup, and returns its width.
        fn popup_width(&mut self, engine: &Engine, config: &Config) -> i32 {
            engine.set_config(config.clone());
            pause(300);
            self.clear();
            self.down(VK_E);
            pause(700);
            self.up(VK_E);
            let popup = unsafe { FindWindowW(w!("LittleBoxAccents"), None) }.unwrap_or_default();
            let mut area = RECT::default();
            unsafe {
                let _ = GetWindowRect(popup, &mut area);
            }
            self.tap(VK_ESCAPE);
            area.right - area.left
        }

        /// One capture per theme, with the second cell selected.
        fn capture_themes(&mut self, engine: &Engine, config: &Config) {
            let Some(path) = self.capture.clone() else {
                return;
            };
            for (name, theme) in [("light", Theme::Light), ("dark", Theme::Dark)] {
                let mut themed = config.clone();
                themed.general.theme = theme;
                engine.set_config(themed);
                pause(300);
                self.clear();
                self.down(VK_E);
                pause(700);
                self.up(VK_E);
                self.tap(VK_RIGHT);
                self.tap(VK_RIGHT);
                pause(200);
                let popup =
                    unsafe { FindWindowW(w!("LittleBoxAccents"), None) }.unwrap_or_default();
                capture(popup, &format!("{path}-{name}.bmp"));
                self.tap(VK_ESCAPE);
            }
        }

        /// Remapping, keyboard test and sounds.
        fn run_keyboard(&mut self, engine: &Engine, config: &Config) {
            // Scancodes of the active layout: the test also holds on AZERTY.
            let scan =
                |key: VIRTUAL_KEY| unsafe { MapVirtualKeyW(u32::from(key.0), MAPVK_VK_TO_VSC) };
            let rule = |from, to: &[VIRTUAL_KEY]| RemapRule {
                from: scan(from),
                to: to.iter().map(|&key| scan(key)).collect(),
            };
            let mut changed = config.clone();
            changed.remap.rules = vec![
                rule(VK_A, &[VK_B]),
                rule(VK_S, &[]),
                rule(VK_D, &[VK_LSHIFT, VK_F]),
                rule(VK_Q, &[VK_E]),
            ];
            // Zero volume: the audio path is exercised without any noise.
            changed.sound.enabled = true;
            changed.sound.volume = 0;
            changed.sound.release = true;
            engine.set_config(changed.clone());
            pause(300);
            for sound in lb_core::sounds::ids() {
                engine.preview_sound(sound, 0);
            }

            self.clear();
            self.tap(VK_A);
            self.expect("remapped key", "b");

            self.clear();
            self.tap(VK_S);
            self.expect("disabled key", "");

            self.clear();
            self.tap(VK_D);
            self.expect("shortcut instead of a key", "F");
            let stuck = unsafe { GetAsyncKeyState(i32::from(VK_SHIFT.0)) } < 0;
            self.check("Shift released afterwards", !stuck, String::new());

            self.clear();
            self.down(VK_Q);
            pause(700);
            self.up(VK_Q);
            self.tap(VK_2);
            self.expect("accents on a remapped key", "é");

            changed.remap.enabled = false;
            engine.set_config(changed);
            pause(300);
            self.clear();
            self.tap(VK_A);
            self.expect("remapping disabled", "a");

            let seen = Arc::new(Mutex::new(Vec::new()));
            let sink = seen.clone();
            engine.set_capture(Some(Box::new(move |report: KeyReport| {
                sink.lock().unwrap().push((report.key, report.pressed));
            })));
            pause(300);
            self.clear();
            self.tap(VK_A);
            self.expect("the tested key types nothing", "");
            let reports = seen.lock().unwrap().clone();
            let expected = [(scan(VK_A), true), (scan(VK_A), false)];
            self.check(
                "the test sees the press and the release",
                reports == expected,
                format!("({reports:?})"),
            );
            engine.set_capture(None);
            pause(300);
            self.clear();
            self.tap(VK_A);
            self.expect("after the test", "a");
            engine.set_config(config.clone());
        }

        /// Text expander that offers the text instead of writing it.
        fn run_offers(&mut self, engine: &Engine, config: &Config) {
            let mut changed = config.clone();
            changed.snippets.enabled = true;
            changed.snippets.trigger = Trigger::Suggest;
            changed.snippets.items = vec![Snippet {
                abbreviation: "stp".into(),
                text: "s'il te plaît".into(),
                ..Default::default()
            }];
            // This window belongs to the engine's own program, like the try-out field.
            TRYING.store(true, Ordering::Relaxed);
            engine.set_config(changed.clone());
            pause(300);
            let word = |test: &Self| {
                test.clear();
                for key in [VK_S, VK_T, VK_P] {
                    test.tap(key);
                }
                pause(500);
            };

            word(self);
            let shown = self.popup_visible();
            self.check("the text is offered", shown, String::new());
            self.expect("nothing is replaced by itself", "stp");
            self.down(VK_TAB);
            self.down(VK_TAB); // auto-repeat
            self.up(VK_TAB);
            self.expect("Tab takes the text", "s'il te plaît");
            let hidden = !self.popup_visible();
            self.check("the offer closes", hidden, String::new());

            word(self);
            self.tap(VK_RETURN);
            self.expect("Enter takes the text", "s'il te plaît");

            word(self);
            self.click_cell(1);
            self.expect("a click takes the text", "s'il te plaît");

            word(self);
            self.tap(VK_ESCAPE);
            let hidden = !self.popup_visible();
            self.check("Escape refuses the offer", hidden, String::new());
            self.expect("the word stays", "stp");

            word(self);
            self.tap(VK_SPACE);
            self.tap(VK_A);
            let hidden = !self.popup_visible();
            self.check("typing on refuses the offer", hidden, String::new());
            self.expect("the sentence goes on", "stp a");

            if let Some(path) = self.capture.clone() {
                for (name, theme) in [("light", Theme::Light), ("dark", Theme::Dark)] {
                    changed.general.theme = theme;
                    engine.set_config(changed.clone());
                    pause(300);
                    word(self);
                    let popup =
                        unsafe { FindWindowW(w!("LittleBoxAccents"), None) }.unwrap_or_default();
                    capture(popup, &format!("{path}-offer-{name}.bmp"));
                    self.tap(VK_ESCAPE);
                }
            }
            engine.set_config(config.clone());
            pause(300);
        }

        fn run(&mut self) {
            self.clear();
            self.tap(VK_E);
            self.expect("short press", "e");

            self.clear();
            self.down(VK_E);
            pause(700);
            let popup = unsafe { FindWindowW(w!("LittleBoxAccents"), None) }.unwrap_or_default();
            let visible = unsafe { IsWindowVisible(popup) }.as_bool();
            self.check("the popup opens", visible, String::new());
            let kept = unsafe { GetForegroundWindow() } == self.window;
            self.check("it does not steal focus", kept, String::new());
            self.down(VK_E); // auto-repeat
            self.up(VK_E);
            self.tap(VK_2);
            self.expect("digit 2", "é");
            let hidden = !unsafe { IsWindowVisible(popup) }.as_bool();
            self.check("the popup closes", hidden, String::new());

            self.clear();
            self.down(VK_SHIFT);
            self.down(VK_E);
            pause(700);
            self.up(VK_E);
            self.up(VK_SHIFT);
            self.tap(VK_1);
            self.expect("uppercase", "È");

            self.clear();
            self.down(VK_E);
            pause(700);
            self.up(VK_E);
            self.tap(VK_NUMPAD3);
            self.expect("numeric keypad", "ê");

            self.clear();
            self.down(VK_E);
            pause(700);
            self.up(VK_E);
            self.tap(VK_RIGHT);
            self.tap(VK_RIGHT);
            self.tap(VK_RETURN);
            self.expect("arrows and Enter", "é");

            self.clear();
            self.down(VK_E);
            pause(700);
            self.up(VK_E);
            self.tap(VK_ESCAPE);
            self.expect("Escape", "e");

            self.clear();
            self.down(VK_E);
            self.down(VK_A);
            self.up(VK_E);
            self.up(VK_A);
            pause(700);
            self.up(VK_A);
            self.expect("fast typing", "ea");
        }
    }

    /// Saves as BMP the screen area covered by the accent popup.
    fn capture(popup: HWND, path: &str) {
        let mut area = RECT::default();
        unsafe {
            if GetWindowRect(popup, &mut area).is_err() {
                return;
            }
            let (left, top) = (area.left, area.top);
            let (width, height) = (area.right - area.left, area.bottom - area.top);

            let screen = GetDC(None);
            let dc = CreateCompatibleDC(Some(screen));
            let bitmap = CreateCompatibleBitmap(screen, width, height);
            let previous = SelectObject(dc, bitmap.into());
            let _ = BitBlt(
                dc,
                0,
                0,
                width,
                height,
                Some(screen),
                left,
                top,
                SRCCOPY | CAPTUREBLT,
            );
            SelectObject(dc, previous);

            let mut info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut pixels = vec![0u8; (width * height * 4) as usize];
            GetDIBits(
                dc,
                bitmap,
                0,
                height as u32,
                Some(pixels.as_mut_ptr().cast()),
                &mut info,
                DIB_RGB_COLORS,
            );
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(dc);
            ReleaseDC(None, screen);

            let mut file = Vec::new();
            file.extend_from_slice(b"BM");
            file.extend_from_slice(&(54 + pixels.len() as u32).to_le_bytes());
            file.extend_from_slice(&[0; 4]);
            file.extend_from_slice(&54u32.to_le_bytes());
            file.extend_from_slice(&40u32.to_le_bytes());
            file.extend_from_slice(&width.to_le_bytes());
            file.extend_from_slice(&height.to_le_bytes());
            file.extend_from_slice(&1u16.to_le_bytes());
            file.extend_from_slice(&32u16.to_le_bytes());
            file.extend_from_slice(&[0; 24]);
            file.extend_from_slice(&pixels);
            let _ = std::fs::write(path, file);
        }
    }

    /// After an interruption, leaves no simulated key held down.
    fn release_stuck_keys() {
        for key in [VK_E, VK_A, VK_Q, VK_SHIFT] {
            if unsafe { GetAsyncKeyState(i32::from(key.0)) } < 0 {
                let release = INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: key,
                            dwFlags: KEYEVENTF_KEYUP,
                            ..Default::default()
                        },
                    },
                };
                unsafe { SendInput(&[release], size_of::<INPUT>() as i32) };
            }
        }
    }

    fn private_bytes() -> usize {
        let mut counters = PROCESS_MEMORY_COUNTERS_EX::default();
        unsafe {
            let _ = K32GetProcessMemoryInfo(
                GetCurrentProcess(),
                (&raw mut counters).cast(),
                size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            );
        }
        counters.PrivateUsage
    }

    fn class_of(window: HWND) -> String {
        let mut class = [0u16; 128];
        let len = unsafe { GetClassNameW(window, &mut class) }.max(0) as usize;
        String::from_utf16_lossy(&class[..len])
    }

    fn bring_to_front(window: HWND) -> bool {
        unsafe {
            // A null mouse move: Windows only lets the program that produced the last
            // input move to the foreground.
            let nudge = INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dwFlags: MOUSEEVENTF_MOVE,
                        ..Default::default()
                    },
                },
            };
            SendInput(&[nudge], size_of::<INPUT>() as i32);
            let ours = GetCurrentThreadId();
            let theirs = GetWindowThreadProcessId(GetForegroundWindow(), None);
            let _ = AttachThreadInput(ours, theirs, true);
            let _ = SetForegroundWindow(window);
            let _ = BringWindowToTop(window);
            let _ = AttachThreadInput(ours, theirs, false);
            GetForegroundWindow() == window
        }
    }

    pub fn main() {
        // Coordinates in physical pixels, like those of the accent popup.
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
        let capture = std::env::args().nth(1);
        let (window, edit) = unsafe {
            let window = CreateWindowExW(
                WS_EX_TOPMOST,
                w!("STATIC"),
                w!("little-box test"),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                200,
                200,
                700,
                300,
                None,
                None,
                None,
                None,
            )
            .expect("test window");
            let edit = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("EDIT"),
                w!(""),
                WS_CHILD | WS_VISIBLE | WS_BORDER,
                60,
                140,
                400,
                28,
                Some(window),
                None,
                None,
                None,
            )
            .expect("text field");
            (window, edit)
        };
        if !bring_to_front(window) {
            let current = class_of(unsafe { GetForegroundWindow() });
            eprintln!(
                "Could not bring the test window to the foreground (active: {current:?}): not run."
            );
            std::process::exit(2);
        }
        unsafe {
            let _ = SetFocus(Some(edit));
        }

        let mut config = Config::default();
        config.accents.disable_in_fullscreen = false;
        let before = private_bytes();
        let engine = Engine::start(
            config.clone(),
            Options {
                accept_injected: true,
                yield_accents: false,
            },
        )
        .expect("hook");

        let (window_id, edit_id) = (window.0 as isize, edit.0 as isize);
        let thread_id = unsafe { GetCurrentThreadId() };
        let worker = std::thread::spawn(move || {
            let mut test = Test {
                window: HWND(window_id as *mut _),
                edit: HWND(edit_id as *mut _),
                failures: 0,
                capture,
            };
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                pause(500);
                test.run();
                test.run_context(&engine, &config);
                test.run_keyboard(&engine, &config);
                test.run_offers(&engine, &config);
                test.capture_themes(&engine, &config);
            }));
            release_stuck_keys();
            let used = private_bytes().saturating_sub(before);
            println!(
                "memory committed by the feature after display: {:.1} MB",
                used as f64 / 1048576.0
            );
            unsafe {
                let _ = PostThreadMessageW(thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
            if outcome.is_err() { 1 } else { test.failures }
        });

        let mut message = MSG::default();
        unsafe {
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        let failures = worker.join().unwrap_or(1);
        unsafe {
            let _ = DestroyWindow(window);
        }
        println!("{failures} failure(s)");
        std::process::exit(i32::from(failures > 0));
    }
}

#[cfg(windows)]
fn main() {
    test::main();
}

#[cfg(not(windows))]
fn main() {}
