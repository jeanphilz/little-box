//! Search with Everything (voidtools), when it runs: it knows every file of the
//! NTFS disks. Messages of its SDK, version 1.4.1 or later; nothing is
//! installed nor started.

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

const QUERY2W: usize = 18;
const REQUEST_FULL_PATH: u32 = 0x4;
const SORT_DATE_MODIFIED_DESCENDING: u32 = 14;
/// A folder or a disk.
const FOLDER: u32 = 0x1 | 0x2;
/// Our own number, given back with the answer.
const ANSWER: u32 = 0x4C42;

pub struct FoundFile {
    pub path: String,
    pub folder: bool,
}

thread_local! {
    static REPLY: RefCell<Option<Vec<u8>>> = const { RefCell::new(None) };
}

fn server() -> Option<HWND> {
    [
        w!("EVERYTHING_TASKBAR_NOTIFICATION"),
        w!("EVERYTHING_TASKBAR_NOTIFICATION_(1.5a)"),
    ]
    .into_iter()
    .find_map(|class| unsafe { FindWindowW(class, PCWSTR::null()).ok() })
}

pub fn everything_runs() -> bool {
    server().is_some()
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        if message == WM_COPYDATA {
            let data = &*(lparam.0 as *const COPYDATASTRUCT);
            if data.dwData == ANSWER as usize && !data.lpData.is_null() {
                let bytes =
                    std::slice::from_raw_parts(data.lpData.cast::<u8>(), data.cbData as usize);
                REPLY.set(Some(bytes.to_vec()));
                return LRESULT(1);
            }
        }
        DefWindowProcW(window, message, wparam, lparam)
    }
}

/// Window that receives the answers, destroyed with the search.
struct Mailbox(HWND);

impl Mailbox {
    fn new() -> Option<Self> {
        unsafe {
            let instance = HINSTANCE(GetModuleHandleW(None).ok()?.0);
            let class_name = w!("LittleBoxEverything");
            // Fails harmlessly if the class already exists.
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                lpszClassName: class_name,
                ..Default::default()
            });
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                class_name,
                PCWSTR::null(),
                WINDOW_STYLE::default(),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                Some(instance),
                None,
            )
            .ok()
            .map(Self)
        }
    }
}

impl Drop for Mailbox {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

/// The `most` files modified last that answer to `query`, or nothing without an
/// answer within `patience`.
pub fn everything_search(query: &str, most: u32, patience: Duration) -> Vec<FoundFile> {
    // One search at a time: an answer does not say which query it belongs to.
    static SEARCHING: Mutex<()> = Mutex::new(());
    let _one = SEARCHING.lock().unwrap_or_else(|error| error.into_inner());
    let (Some(server), Some(mailbox)) = (server(), Mailbox::new()) else {
        return Vec::new();
    };
    ask(server, mailbox.0, query, most, Instant::now() + patience)
        .and_then(|bytes| read(&bytes))
        .unwrap_or_default()
}

fn ask(server: HWND, mailbox: HWND, query: &str, most: u32, until: Instant) -> Option<Vec<u8>> {
    REPLY.set(None);
    // reply window, reply number, search flags, offset, maximum, wanted
    // columns, order; then the text.
    let head = [
        mailbox.0 as usize as u32,
        ANSWER,
        0,
        0,
        most,
        REQUEST_FULL_PATH,
        SORT_DATE_MODIFIED_DESCENDING,
    ];
    let mut message: Vec<u8> = head.iter().flat_map(|value| value.to_le_bytes()).collect();
    message.extend(query.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
    let data = COPYDATASTRUCT {
        dwData: QUERY2W,
        cbData: message.len() as u32,
        lpData: message.as_ptr() as *mut c_void,
    };
    unsafe {
        let mut accepted = 0;
        SendMessageTimeoutW(
            server,
            WM_COPYDATA,
            WPARAM(mailbox.0 as usize),
            LPARAM(&raw const data as isize),
            SMTO_ABORTIFHUNG,
            left(until),
            Some(&mut accepted),
        );
        if accepted == 0 {
            return None;
        }
        loop {
            // The answer is sent: it is received while waiting for messages.
            let mut message = MSG::default();
            while PeekMessageW(&mut message, Some(mailbox), 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
            if let Some(bytes) = REPLY.take() {
                return Some(bytes);
            }
            if left(until) == 0 {
                return None;
            }
            MsgWaitForMultipleObjectsEx(None, left(until), QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        }
    }
}

fn left(until: Instant) -> u32 {
    until.saturating_duration_since(Instant::now()).as_millis() as u32
}

/// Answer: total, count, offset, columns, order; then for each item its kind
/// and where its text is (its length, then its characters).
fn read(bytes: &[u8]) -> Option<Vec<FoundFile>> {
    let number = |at: usize| {
        let four = bytes.get(at..at.checked_add(4)?)?;
        Some(u32::from_le_bytes(four.try_into().ok()?))
    };
    let count = number(4)? as usize;
    if number(12)? != REQUEST_FULL_PATH {
        return None;
    }
    let mut found = Vec::new();
    for index in 0..count {
        let item = 20 + index * 8;
        let kind = number(item)?;
        let at = number(item + 4)? as usize;
        let start = at.checked_add(4)?;
        let length = (number(at)? as usize).checked_mul(2)?;
        let text: Vec<u16> = bytes
            .get(start..start.checked_add(length)?)?
            .as_chunks()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        found.push(FoundFile {
            path: String::from_utf16_lossy(&text),
            folder: kind & FOLDER != 0,
        });
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_damaged_answer_is_refused() {
        assert!(read(&[]).is_none());
        let mut answer: Vec<u8> = [1u32, 1, 0, REQUEST_FULL_PATH, 14, 1, 28, 3]
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect();
        assert!(read(&answer).is_none(), "the text is missing");
        answer.extend("C:\\".encode_utf16().flat_map(u16::to_le_bytes));
        let found = read(&answer).unwrap();
        assert_eq!(found[0].path, "C:\\");
        assert!(found[0].folder);
    }

    /// Needs Everything: `cargo test -p lb-win everything -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn everything_answers() {
        assert!(everything_runs());
        let start = Instant::now();
        let found = everything_search("\"notepad\"", 500, Duration::from_secs(1));
        println!("{} results in {:?}", found.len(), start.elapsed());
        assert!(found.iter().all(|file| file.path.contains('\\')));
        assert!(!found.is_empty());
    }
}
