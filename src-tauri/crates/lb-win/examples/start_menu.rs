//! Accents in the search of the Start menu: `cargo run -p lb-win --example start_menu`.
//!
//! Opens the Start menu, types "ca", holds "e" until its second accent, reads the
//! field back, then closes the menu. Also tells whether a topmost window can be
//! seen above the menu. Types nothing if the menu is not in front.

#[cfg(windows)]
mod test {
    use std::thread::sleep;
    use std::time::Duration;

    use lb_core::config::{AccentsConfig, Config};
    use lb_win::{Engine, Options};
    use windows::Win32::Foundation::{COLORREF, CloseHandle, HWND, RECT};
    use windows::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC};
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationValuePattern, UIA_ValuePatternId,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::{PWSTR, w};

    const MAGENTA: u32 = 0x00FF_00FF;

    fn pause(ms: u64) {
        sleep(Duration::from_millis(ms));
    }

    /// Program in front, in lowercase.
    fn front() -> String {
        let mut pid = 0;
        let mut name = [0u16; 512];
        let mut length = name.len() as u32;
        unsafe {
            GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
            let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                return String::new();
            };
            let _ = QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_WIN32,
                PWSTR(name.as_mut_ptr()),
                &mut length,
            );
            let _ = CloseHandle(process);
        }
        let path = String::from_utf16_lossy(&name[..length as usize]).to_lowercase();
        path.rsplit('\\').next().unwrap_or_default().to_owned()
    }

    fn in_the_menu() -> bool {
        let program = front();
        program.starts_with("search") || program.starts_with("startmenu")
    }

    fn key(vk: VIRTUAL_KEY, up: bool) {
        let input = INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: unsafe { MapVirtualKeyW(u32::from(vk.0), MAPVK_VK_TO_VSC) } as u16,
                    dwFlags: if up {
                        KEYEVENTF_KEYUP
                    } else {
                        KEYBD_EVENT_FLAGS(0)
                    },
                    ..Default::default()
                },
            },
        };
        unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
        pause(40);
    }

    fn tap(vk: VIRTUAL_KEY) {
        key(vk, false);
        key(vk, true);
    }

    fn field(automation: &IUIAutomation) -> Option<String> {
        unsafe {
            let focused = automation.GetFocusedElement().ok()?;
            let value: IUIAutomationValuePattern =
                focused.GetCurrentPatternAs(UIA_ValuePatternId).ok()?;
            Some(value.CurrentValue().ok()?.to_string())
        }
    }

    /// Whether a topmost window shows over the menu.
    fn shows_above() -> Option<bool> {
        unsafe {
            let mut area = RECT::default();
            GetWindowRect(GetForegroundWindow(), &mut area).ok()?;
            let (x, y) = (
                i32::midpoint(area.left, area.right),
                i32::midpoint(area.top, area.bottom),
            );
            let window = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
                w!("STATIC"),
                w!(""),
                WS_POPUP,
                x - 30,
                y - 30,
                60,
                60,
                None,
                None,
                None,
                None,
            )
            .ok()?;
            let _ = SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA);
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            let screen = GetDC(None);
            let own = GetDC(Some(window));
            let brush = windows::Win32::Graphics::Gdi::CreateSolidBrush(COLORREF(MAGENTA));
            let all = RECT {
                right: 60,
                bottom: 60,
                ..Default::default()
            };
            windows::Win32::Graphics::Gdi::FillRect(own, &all, brush);
            pause(300);
            let seen = GetPixel(screen, x, y).0 == MAGENTA;
            ReleaseDC(Some(window), own);
            ReleaseDC(None::<HWND>, screen);
            let _ = DestroyWindow(window);
            Some(seen)
        }
    }

    pub fn run() {
        let config = Config {
            accents: AccentsConfig {
                enabled: true,
                languages: vec!["fr".into()],
                ..AccentsConfig::default()
            },
            ..Config::default()
        };
        let hold = u64::from(config.accents.hold_ms);
        let options = Options {
            accept_injected: true,
            ..Options::default()
        };
        let _engine = Engine::start(config, options).expect("engine");
        let automation: IUIAutomation = unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).expect("automation")
        };
        tap(VK_LWIN);
        pause(1_500);
        if !in_the_menu() {
            println!("The Start menu did not open: {}", front());
            return;
        }
        tap(VK_C);
        pause(900);
        if !in_the_menu() {
            println!("The search did not open: {}", front());
            return;
        }
        tap(VK_A);
        let before = field(&automation);
        println!("program: {}, field: {before:?}", front());
        println!("topmost window seen above the menu: {:?}", shows_above());
        // Two accents, with a margin before the third one.
        key(VK_E, false);
        for _ in 0..(hold + 700 + 300) / 50 {
            pause(10);
            if in_the_menu() {
                key(VK_E, false);
            }
        }
        key(VK_E, true);
        pause(400);
        println!("program: {}, field: {:?}", front(), field(&automation));
        if in_the_menu() {
            tap(VK_ESCAPE);
            pause(300);
        }
        if in_the_menu() {
            tap(VK_ESCAPE);
        }
    }
}

fn main() {
    #[cfg(windows)]
    test::run();
}
