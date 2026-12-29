//! Processes, memory and services: reading, suspending, efficiency mode, closing
//! and stopping services. The choices (what to touch) are in `lb_core::memory`.

use std::collections::HashSet;
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use lb_core::memory::{Mark, Process};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_CANCELLED, FILETIME, HANDLE, HWND, LPARAM, WPARAM,
};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::ProcessStatus::{
    K32EmptyWorkingSet, K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    PROCESS_MEMORY_COUNTERS_EX, PROCESS_MEMORY_COUNTERS_EX2,
};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Services::{
    CloseServiceHandle, OpenSCManagerW, OpenServiceW, QueryServiceStatus, SC_MANAGER_CONNECT,
    SERVICE_QUERY_STATUS, SERVICE_RUNNING, SERVICE_START_PENDING, SERVICE_STATUS,
};
use windows::Win32::System::SystemInformation::{
    GetSystemDirectoryW, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetPriorityClass, GetProcessTimes, GetSystemTimes,
    IDLE_PRIORITY_CLASS, INFINITE, OpenProcess, PROCESS_ACCESS_RIGHTS, PROCESS_CREATION_FLAGS,
    PROCESS_NAME_WIN32, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
    PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION, PROCESS_SET_QUOTA,
    PROCESS_SUSPEND_RESUME, PROCESS_SYNCHRONIZE, ProcessPowerThrottling,
    QueryFullProcessImageNameW, SetPriorityClass, SetProcessInformation, WaitForSingleObject,
};
use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, PostMessageW, SW_HIDE, WM_CLOSE,
};
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

use crate::files::on_shell_thread;
use crate::foreground::app_windows;

// Always been in ntdll, absent from the public headers.
#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtSuspendProcess(process: *mut c_void) -> i32;
    fn NtResumeProcess(process: *mut c_void) -> i32;
}

/// Maximum wait for services to stop or start, once consent is given.
const SERVICES_TIMEOUT_MS: u32 = 60_000;

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn open(pid: u32, access: PROCESS_ACCESS_RIGHTS) -> Option<Handle> {
    unsafe { OpenProcess(access, false, pid).ok().map(Handle) }
}

fn started(process: HANDLE) -> Option<u64> {
    let mut times = [FILETIME::default(); 4];
    let [created, exited, kernel, user] = &mut times;
    unsafe { GetProcessTimes(process, created, exited, kernel, user).ok()? };
    Some(u64::from(created.dwHighDateTime) << 32 | u64::from(created.dwLowDateTime))
}

/// Opens the designated process, and only it: its ID may have been reused.
fn open_mark(mark: Mark, access: PROCESS_ACCESS_RIGHTS) -> Option<Handle> {
    let process = open(mark.pid, access | PROCESS_QUERY_LIMITED_INFORMATION)?;
    (started(process.0) == Some(mark.started)).then_some(process)
}

fn path_of(process: HANDLE) -> String {
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    let read = unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        )
    };
    match read {
        Ok(()) => String::from_utf16_lossy(&buffer[..length as usize]),
        Err(_) => String::new(),
    }
}

/// Memory private to the process, as in Task Manager.
fn memory_of(process: HANDLE) -> u64 {
    let mut counters = PROCESS_MEMORY_COUNTERS_EX2::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
    let pointer = (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>();
    if unsafe { K32GetProcessMemoryInfo(process, pointer, size) }.as_bool() {
        return counters.PrivateWorkingSetSize as u64;
    }
    // Older Windows: committed memory, for lack of anything better.
    let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    if unsafe { K32GetProcessMemoryInfo(process, pointer, size) }.as_bool() {
        counters.PrivateUsage as u64
    } else {
        0
    }
}

fn window_pid(window: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    pid
}

/// Processes of the user's session whose path can be read.
pub fn processes() -> Vec<Process> {
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return Vec::new();
    };
    let snapshot = Handle(snapshot);
    let session = |pid| {
        let mut session = 0;
        unsafe { ProcessIdToSessionId(pid, &mut session) }
            .ok()
            .map(|()| session)
    };
    let ours = session(unsafe { GetCurrentProcessId() });
    let windows: HashSet<u32> = app_windows().into_iter().map(window_pid).collect();

    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut found = Vec::new();
    let mut more = unsafe { Process32FirstW(snapshot.0, &mut entry) }.is_ok();
    while more {
        let pid = entry.th32ProcessID;
        // Services live in another session: never offered.
        if pid != 0
            && session(pid) == ours
            && let Some(process) = open(pid, PROCESS_QUERY_LIMITED_INFORMATION)
            && let Some(started) = started(process.0)
        {
            found.push(Process {
                pid,
                parent: entry.th32ParentProcessID,
                started,
                path: path_of(process.0),
                memory: memory_of(process.0),
                window: windows.contains(&pid),
                accessible: open(pid, PROCESS_SUSPEND_RESUME).is_some(),
            });
        }
        more = unsafe { Process32NextW(snapshot.0, &mut entry) }.is_ok();
    }
    found
}

/// (busy, total) since the computer started, all processors together.
pub fn processor_time() -> (u64, u64) {
    let [mut idle, mut kernel, mut user] = [FILETIME::default(); 3];
    let read = unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) };
    if read.is_err() {
        return (0, 0);
    }
    let [idle, kernel, user] = [idle, kernel, user]
        .map(|time| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime));
    // The kernel counts the time spent doing nothing.
    let total = kernel + user;
    (total.saturating_sub(idle), total)
}

/// (installed memory, available memory), in bytes.
pub fn memory_status() -> (u64, u64) {
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    match unsafe { GlobalMemoryStatusEx(&mut status) } {
        Ok(()) => (status.ullTotalPhys, status.ullAvailPhys),
        Err(_) => (0, 0),
    }
}

/// Suspends, then lets Windows take back the little-used memory.
pub fn suspend(mark: Mark) -> bool {
    let Some(process) = open_mark(mark, PROCESS_SUSPEND_RESUME) else {
        return false;
    };
    if unsafe { NtSuspendProcess(process.0.0) } < 0 {
        return false;
    }
    if let Some(trim) = open_mark(mark, PROCESS_SET_QUOTA) {
        unsafe {
            let _ = K32EmptyWorkingSet(trim.0);
        }
    }
    true
}

pub fn resume(mark: Mark) -> bool {
    open_mark(mark, PROCESS_SUSPEND_RESUME)
        .is_some_and(|process| unsafe { NtResumeProcess(process.0.0) } >= 0)
}

/// Efficiency mode: power-saving CPU and lowest priority.
fn throttle(process: HANDLE, on: bool) {
    let speed = PROCESS_POWER_THROTTLING_EXECUTION_SPEED;
    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        // All zeros: Windows decides on its own again.
        ControlMask: if on { speed } else { 0 },
        StateMask: if on { speed } else { 0 },
    };
    unsafe {
        let _ = SetProcessInformation(
            process,
            ProcessPowerThrottling,
            (&raw const state).cast(),
            size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        );
    }
}

/// Current priority, to note down before `lower`.
pub fn priority(mark: Mark) -> Option<u32> {
    let process = open_mark(mark, PROCESS_QUERY_LIMITED_INFORMATION)?;
    Some(unsafe { GetPriorityClass(process.0) }).filter(|&priority| priority != 0)
}

pub fn lower(mark: Mark) -> bool {
    let Some(process) = open_mark(mark, PROCESS_SET_INFORMATION) else {
        return false;
    };
    throttle(process.0, true);
    unsafe { SetPriorityClass(process.0, IDLE_PRIORITY_CLASS) }.is_ok()
}

pub fn restore_priority(mark: Mark, priority: u32) -> bool {
    let Some(process) = open_mark(mark, PROCESS_SET_INFORMATION) else {
        return false;
    };
    throttle(process.0, false);
    unsafe { SetPriorityClass(process.0, PROCESS_CREATION_FLAGS(priority)) }.is_ok()
}

/// Asks to close, like the window's close button: the application may offer to
/// save. Returns the number of windows notified.
pub fn close_windows(marks: &[Mark]) -> usize {
    let pids: HashSet<u32> = marks
        .iter()
        .filter(|&&mark| open_mark(mark, PROCESS_QUERY_LIMITED_INFORMATION).is_some())
        .map(|mark| mark.pid)
        .collect();
    app_windows()
        .into_iter()
        .filter(|&window| pids.contains(&window_pid(window)))
        .filter(|&window| {
            unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok()
        })
        .count()
}

/// Processes of the active window and of the first application window below
/// ours: what the user is currently doing.
pub fn busy_pids() -> Vec<u32> {
    let ours = unsafe { GetCurrentProcessId() };
    let foreground = window_pid(unsafe { GetForegroundWindow() });
    // `EnumWindows` goes from the topmost window to the bottommost.
    let beneath = app_windows()
        .into_iter()
        .map(window_pid)
        .find(|&pid| pid != ours);
    [Some(foreground), beneath]
        .into_iter()
        .flatten()
        .filter(|&pid| pid != 0 && pid != ours)
        .collect()
}

/// System folders, in lowercase: their programs are off limits.
pub fn system_folders() -> Vec<String> {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    vec![format!("{}\\", root.trim_end_matches('\\').to_lowercase())]
}

pub fn own_mark() -> Mark {
    Mark {
        pid: unsafe { GetCurrentProcessId() },
        started: started(unsafe { GetCurrentProcess() }).unwrap_or(0),
    }
}

/// Waits for the designated process to end; returns at once if it is gone.
pub fn wait_for_exit(mark: Mark) {
    if let Some(process) = open_mark(mark, PROCESS_SYNCHRONIZE) {
        unsafe { WaitForSingleObject(process.0, INFINITE) };
    }
}

/// Among these services, those that are running.
pub fn running_services<'a>(names: &[&'a str]) -> Vec<&'a str> {
    let Ok(manager) =
        (unsafe { OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT) })
    else {
        return Vec::new();
    };
    let running = names
        .iter()
        .copied()
        .filter(|name| unsafe {
            let Ok(service) = OpenServiceW(manager, &HSTRING::from(*name), SERVICE_QUERY_STATUS)
            else {
                return false;
            };
            let mut status = SERVICE_STATUS::default();
            let read = QueryServiceStatus(service, &mut status).is_ok();
            let _ = CloseServiceHandle(service);
            read && matches!(
                status.dwCurrentState,
                SERVICE_RUNNING | SERVICE_START_PENDING
            )
        })
        .collect();
    unsafe {
        let _ = CloseServiceHandle(manager);
    }
    running
}

/// Stops or starts services with `sc.exe`, after the administrator consent
/// requested by Windows. The startup type is never changed.
pub fn control_services(stop: bool, names: &[&str]) -> Result<(), String> {
    let valid = |name: &&str| !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric());
    if names.is_empty() {
        return Ok(());
    }
    if !names.iter().all(valid) {
        return Err("invalid service name".into());
    }
    // Full paths: nothing is resolved through the current or search folders.
    let mut buffer = [0u16; 260];
    let length = unsafe { GetSystemDirectoryW(Some(&mut buffer)) } as usize;
    if length == 0 || length >= buffer.len() {
        return Err("system directory".into());
    }
    let system = String::from_utf16_lossy(&buffer[..length]);
    let verb = if stop { "stop" } else { "start" };
    let commands: Vec<String> = names
        .iter()
        .map(|name| format!("\"{system}\\sc.exe\" {verb} {name}"))
        .collect();
    // `/s`: the interpreter only removes the outer quotes.
    let parameters = HSTRING::from(format!("/d /s /c \"{}\"", commands.join(" & ")));
    let program = HSTRING::from(format!("{system}\\cmd.exe"));

    on_shell_thread(move || {
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(program.as_ptr()),
            lpParameters: PCWSTR(parameters.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        if let Err(error) = unsafe { ShellExecuteExW(&mut info) } {
            return Err(if error.code() == ERROR_CANCELLED.to_hresult() {
                "cancelled".into()
            } else {
                error.message()
            });
        }
        if !info.hProcess.is_invalid() {
            let process = Handle(info.hProcess);
            unsafe { WaitForSingleObject(process.0, SERVICES_TIMEOUT_MS) };
        }
        Ok(())
    })
    .unwrap_or_else(|| Err("unavailable".into()))
}

/// Readable name of a program ("Google Chrome"), as it declares it.
pub fn file_description(path: &str) -> Option<String> {
    let file: Vec<u16> = Path::new(path)
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect();
    let file = PCWSTR(file.as_ptr());
    let size = unsafe { GetFileVersionInfoSizeW(file, None) };
    if size == 0 {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    unsafe { GetFileVersionInfoW(file, None, size, data.as_mut_ptr().cast()).ok()? };

    let query = |key: &str| -> Option<(*const u16, usize)> {
        let key = HSTRING::from(key);
        let mut value = std::ptr::null_mut();
        let mut length = 0;
        let found = unsafe { VerQueryValueW(data.as_ptr().cast(), &key, &mut value, &mut length) };
        (found.as_bool() && length > 0).then_some((value.cast_const().cast(), length as usize))
    };
    // Language declared by the file, otherwise the most common ones.
    let declared = query(r"\VarFileInfo\Translation").map(|(value, _)| {
        let pair = unsafe { [value.read_unaligned(), value.add(1).read_unaligned()] };
        format!("{:04x}{:04x}", pair[0], pair[1])
    });
    declared
        .into_iter()
        .chain(["040904b0".into(), "040904e4".into(), "000004b0".into()])
        .find_map(|language| {
            let (value, length) = query(&format!(r"\StringFileInfo\{language}\FileDescription"))?;
            let text = unsafe { std::slice::from_raw_parts(value, length) };
            let text = String::from_utf16_lossy(text);
            let text = text.trim_end_matches('\0').trim();
            (!text.is_empty()).then(|| text.to_string())
        })
}

#[cfg(test)]
mod tests {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use super::*;

    #[test]
    fn a_suspended_process_waits_to_be_resumed() {
        // A two-second wait, in a process that the test launches itself.
        let mut child = Command::new("ping")
            .args(["-n", "3", "127.0.0.1"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let process = open(child.id(), PROCESS_QUERY_LIMITED_INFORMATION).unwrap();
        let mark = Mark {
            pid: child.id(),
            started: started(process.0).unwrap(),
        };
        let other = Mark {
            started: mark.started + 1,
            ..mark
        };
        assert!(
            !suspend(other),
            "a process other than the marked one must not be touched"
        );

        let before = priority(mark).unwrap();
        assert!(lower(mark));
        assert_eq!(priority(mark), Some(IDLE_PRIORITY_CLASS.0));
        assert!(restore_priority(mark, before));
        assert_eq!(priority(mark), Some(before));

        assert!(suspend(mark));
        std::thread::sleep(Duration::from_secs(4));
        assert!(child.try_wait().unwrap().is_none(), "still suspended");
        assert!(resume(mark));
        let deadline = Instant::now() + Duration::from_secs(10);
        while child.try_wait().unwrap().is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(100));
        }
        let finished = child.try_wait().unwrap().is_some();
        let _ = child.kill();
        assert!(finished, "must finish once resumed");
    }

    #[test]
    fn this_machine_reports_processes_and_services() {
        let (total, available) = memory_status();
        assert!(total > available && available > 0);
        let ours = own_mark();
        let listed = processes();
        let me = listed.iter().find(|p| p.pid == ours.pid).unwrap();
        assert!(me.memory > 0 && me.accessible && me.started == ours.started);
        // Always present, and readable without special rights.
        assert_eq!(running_services(&["RpcSs", "absent"]), ["RpcSs"]);
        let shell = format!(r"{}system32\cmd.exe", system_folders()[0]);
        assert!(file_description(&shell).is_some(), "{shell}");
    }
}
