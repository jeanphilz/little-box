//! Processes, memory and services: reading, pausing, efficiency mode, closing,
//! and stopping services. The choices (what to touch) are in `lb_core::memory`.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use lb_core::memory::{self, App, Mark, Process};
use serde_json::Value;

use crate::apps::{Application, applications};
use crate::hyprland;
use crate::session::is_wayland;
use crate::x11::Display;

/// Prefix of the user session's services.
const USER: &str = "user:";
const IOPRIO_WHO_PROCESS: libc::c_int = 1;
/// `IOPRIO_CLASS_IDLE` (3) shifted into the class bits (13..15).
const IOPRIO_CLASS_IDLE: libc::c_int = 3 << 13;
const MAX_TRIM_IOVECS: usize = 512;

struct Stat {
    state: char,
    parent: u32,
    /// Start time, in clock ticks since boot.
    started: u64,
}

fn parse_stat(text: &str) -> Option<Stat> {
    // The name, in parentheses, may contain spaces and parentheses.
    let fields: Vec<&str> = text
        .get(text.rfind(')')? + 1..)?
        .split_ascii_whitespace()
        .collect();
    Some(Stat {
        state: fields.first()?.chars().next()?,
        parent: fields.get(1)?.parse().ok()?,
        started: fields.get(19)?.parse().ok()?,
    })
}

fn stat(pid: u32) -> Option<Stat> {
    parse_stat(&fs::read_to_string(format!("/proc/{pid}/stat")).ok()?)
}

/// Does the number still refer to the same process?
fn alive(mark: Mark) -> bool {
    stat(mark.pid).is_some_and(|stat| stat.started == mark.started)
}

/// Last part of the control group: the systemd unit.
fn unit(pid: u32) -> Option<String> {
    let groups = fs::read_to_string(format!("/proc/{pid}/cgroup")).ok()?;
    let path = groups.lines().find_map(|line| line.strip_prefix("0::"))?;
    path.rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .map(str::to_string)
}

/// Own memory, with shared memory counted pro rata.
fn memory_of(pid: u32) -> u64 {
    let kilobytes = |file: &str, field: &str| -> Option<u64> {
        let text = fs::read_to_string(format!("/proc/{pid}/{file}")).ok()?;
        let line = text.lines().find_map(|line| line.strip_prefix(field))?;
        line.split_ascii_whitespace().next()?.parse().ok()
    };
    kilobytes("smaps_rollup", "Pss:")
        .or_else(|| kilobytes("status", "VmRSS:"))
        .unwrap_or(0)
        * 1024
}

fn has_sway() -> bool {
    env::var_os("SWAYSOCK").is_some_and(|v| !v.is_empty())
}

/// Whether the foreground window can be identified in this session.
pub fn knows_foreground() -> bool {
    !is_wayland() || hyprland::is_active() || has_sway()
}

fn run_json(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout).ok()
}

fn parse_hyprland_clients(json: &str) -> Vec<(u32, String)> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    items
        .into_iter()
        .filter_map(|item| {
            let pid = u32::try_from(item.get("pid")?.as_i64()?).ok()?;
            if pid == 0 {
                return None;
            }
            let address = item
                .get("address")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            Some((pid, address))
        })
        .collect()
}

fn parse_hyprland_active_pid(json: &str) -> Option<u32> {
    let value: Value = serde_json::from_str(json).ok()?;
    let pid = u32::try_from(value.get("pid")?.as_i64()?).ok()?;
    (pid > 0).then_some(pid)
}

fn walk_sway_node(node: &Value, pids: &mut HashSet<u32>, focused: &mut Option<u32>) {
    if let Some(pid) = node
        .get("pid")
        .and_then(Value::as_i64)
        .and_then(|p| u32::try_from(p).ok())
        .filter(|&p| p > 0)
    {
        pids.insert(pid);
        if node.get("focused").and_then(Value::as_bool) == Some(true) {
            *focused = Some(pid);
        }
    }
    for key in ["nodes", "floating_nodes"] {
        if let Some(children) = node.get(key).and_then(Value::as_array) {
            for child in children {
                walk_sway_node(child, pids, focused);
            }
        }
    }
}

fn parse_sway_tree(json: &str) -> (HashSet<u32>, Option<u32>) {
    let mut pids = HashSet::new();
    let mut focused = None;
    if let Ok(root) = serde_json::from_str::<Value>(json) {
        walk_sway_node(&root, &mut pids, &mut focused);
    }
    (pids, focused)
}

fn wayland_window_pids() -> HashSet<u32> {
    if hyprland::is_active()
        && let Some(json) = hyprland::run_json(&["-j", "clients"])
    {
        return parse_hyprland_clients(&json)
            .into_iter()
            .map(|(pid, _)| pid)
            .collect();
    }
    if has_sway()
        && let Some(json) = run_json("swaymsg", &["-t", "get_tree"])
    {
        return parse_sway_tree(&json).0;
    }
    HashSet::new()
}

fn window_pids() -> HashSet<u32> {
    let mut pids: HashSet<u32> = Display::open()
        .map(|display| {
            display
                .windows()
                .into_iter()
                .map(|window| display.window_pid(window))
                .filter(|&pid| pid != 0)
                .collect()
        })
        .unwrap_or_default();
    if is_wayland() {
        pids.extend(wayland_window_pids());
    }
    pids
}

/// The user's processes, without their memory.
fn processes() -> Vec<Process> {
    // SAFETY: takes no argument and cannot fail.
    let user = unsafe { libc::getuid() };
    let windows = window_pids();
    let Ok(listing) = fs::read_dir("/proc") else {
        return Vec::new();
    };
    listing
        .flatten()
        .filter_map(|item| {
            let pid: u32 = item.file_name().to_str()?.parse().ok()?;
            if item.metadata().ok()?.uid() != user {
                return None;
            }
            let stat = stat(pid)?;
            // Unreadable: a process we have no business touching.
            let path = fs::read_link(item.path().join("exe")).ok()?;
            let path = path.to_string_lossy();
            Some(Process {
                pid,
                parent: stat.parent,
                started: stat.started,
                path: path.strip_suffix(" (deleted)").unwrap_or(&path).to_string(),
                memory: 0,
                window: windows.contains(&pid),
                accessible: true,
            })
        })
        .collect()
}

/// Deterministically resolves an application ID (systemd desktop ID or binary
/// name) to its `.desktop` entry. When multiple entries launch the same binary
/// (e.g. `org.xfce.mousepad.desktop` and `org.xfce.mousepad-settings.desktop`),
/// prefers an exact desktop ID, then a reverse-DNS last segment match, then the
/// shortest desktop ID.
fn match_application<'a>(installed: &'a [Application], id: &str) -> Option<&'a Application> {
    if let Some(exact) = installed.iter().find(|a| a.id == id) {
        return Some(exact);
    }
    installed
        .iter()
        .filter(|a| a.program == id && a.shown)
        .min_by_key(|a| {
            let last_segment = a.id.rsplit('.').next().unwrap_or(&a.id);
            let segment_mismatch = usize::from(last_segment != id);
            (segment_mismatch, a.id.len(), a.id.as_str())
        })
}

/// Desktop applications, matched with the `.desktop` file that names them, and
/// all of the user's live processes.
pub fn listing() -> (Vec<App>, HashSet<Mark>) {
    let processes = processes();
    let units: HashMap<u32, String> = processes
        .iter()
        .filter_map(|p| Some((p.pid, unit(p.pid)?)))
        .collect();
    let mut apps = memory::desktop_apps(&processes, &units, std::process::id());
    let installed = applications();
    let existing_ids: HashSet<String> = apps.iter().map(|a| a.id.clone()).collect();
    let mut assigned_ids: HashSet<String> = HashSet::new();
    for app in &mut apps {
        app.memory = app.processes.iter().map(|mark| memory_of(mark.pid)).sum();
        if let Some(known) = match_application(&installed, &app.id) {
            app.path = known.path.clone();
            // Normalize non-unit executable IDs to their .desktop ID when unique,
            // so app-picker .desktop selections match consistently.
            if known.id != app.id
                && !existing_ids.contains(&known.id)
                && assigned_ids.insert(known.id.clone())
            {
                app.id = known.id.clone();
            }
        }
    }
    apps.sort_by_key(|app| Reverse(app.memory));
    let alive = processes
        .iter()
        .map(|p| Mark {
            pid: p.pid,
            started: p.started,
        })
        .collect();
    (apps, alive)
}

/// (id, name) of the open applications.
pub fn running_apps() -> Vec<(String, String)> {
    let mut apps: Vec<(String, String)> = listing()
        .0
        .into_iter()
        .map(|app| {
            let name = file_description(&app.path).unwrap_or_else(|| app.id.clone());
            (app.id, name)
        })
        .collect();
    apps.sort_by_key(|(_, name)| name.to_lowercase());
    apps
}

/// Readable name, taken from the `.desktop` file.
pub fn file_description(path: &str) -> Option<String> {
    if Path::new(path).extension()? != "desktop" {
        return None;
    }
    applications()
        .into_iter()
        .find(|app| app.path == path)
        .map(|app| app.name)
}

/// (busy, total) since the computer started, all processors together.
pub fn processor_time() -> (u64, u64) {
    let text = fs::read_to_string("/proc/stat").unwrap_or_default();
    let times: Vec<u64> = text
        .lines()
        .next()
        .unwrap_or_default()
        .split_ascii_whitespace()
        .skip(1)
        // The last two, for the guests, are already in the first ones.
        .take(8)
        .filter_map(|time| time.parse().ok())
        .collect();
    let total: u64 = times.iter().sum();
    // Idle, and waiting for a disk.
    let idle: u64 = times.iter().skip(3).take(2).sum();
    (total - idle, total)
}

/// (installed memory, available memory), in bytes.
pub fn memory_status() -> (u64, u64) {
    let text = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let read = |field: &str| {
        text.lines()
            .find_map(|line| line.strip_prefix(field))
            .and_then(|rest| rest.split_ascii_whitespace().next()?.parse::<u64>().ok())
            .map_or(0, |kilobytes| kilobytes * 1024)
    };
    (read("MemTotal:"), read("MemAvailable:"))
}

fn signal(mark: Mark, signal: libc::c_int) -> bool {
    let Ok(pid) = libc::pid_t::try_from(mark.pid) else {
        return false;
    };
    // Never 0 or 1: the signal would target a group or the system.
    // SAFETY: `kill` accesses no memory.
    pid > 1 && alive(mark) && unsafe { libc::kill(pid, signal) } == 0
}

fn parse_private_anon_maps(maps: &str) -> Vec<(usize, usize)> {
    let mut regions = Vec::new();
    for line in maps.lines() {
        if regions.len() >= MAX_TRIM_IOVECS {
            break;
        }
        let mut parts = line.split_ascii_whitespace();
        let Some(range) = parts.next() else {
            continue;
        };
        let Some(perms) = parts.next() else {
            continue;
        };
        let _offset = parts.next();
        let Some(dev) = parts.next() else {
            continue;
        };
        let Some(inode) = parts.next() else {
            continue;
        };
        let pathname = parts.next().unwrap_or("");
        // Only private writable anonymous memory (excludes file-backed code/data and stacks).
        if perms != "rw-p" || dev != "00:00" || inode != "0" {
            continue;
        }
        if !pathname.is_empty() && pathname != "[heap]" && !pathname.starts_with("[anon:") {
            continue;
        }
        let Some((start_hex, end_hex)) = range.split_once('-') else {
            continue;
        };
        let (Ok(start), Ok(end)) = (
            usize::from_str_radix(start_hex, 16),
            usize::from_str_radix(end_hex, 16),
        ) else {
            continue;
        };
        if end > start {
            regions.push((start, end - start));
        }
    }
    regions
}

/// Best-effort working-set reclamation on Linux 5.10+ via `process_madvise(MADV_PAGEOUT)`.
/// Silently ignored if unsupported or restricted by `yama.ptrace_scope`.
fn trim_memory(mark: Mark) {
    let Ok(pid) = libc::pid_t::try_from(mark.pid) else {
        return;
    };
    if pid <= 1 || !alive(mark) {
        return;
    }
    let Ok(maps) = fs::read_to_string(format!("/proc/{pid}/maps")) else {
        return;
    };
    let regions = parse_private_anon_maps(&maps);
    if regions.is_empty() {
        return;
    }
    let iovecs: Vec<libc::iovec> = regions
        .into_iter()
        .map(|(start, len)| libc::iovec {
            iov_base: start as *mut libc::c_void,
            iov_len: len,
        })
        .collect();
    // SAFETY: `pidfd_open` and `process_madvise` take valid scalar arguments and
    // a slice of initialized `iovec` descriptors; `pidfd` is always closed.
    unsafe {
        let pidfd = libc::syscall(libc::SYS_pidfd_open, pid, 0 as libc::c_uint) as libc::c_int;
        if pidfd < 0 {
            return;
        }
        let _ = libc::syscall(
            libc::SYS_process_madvise,
            pidfd,
            iovecs.as_ptr(),
            iovecs.len(),
            libc::MADV_PAGEOUT,
            0 as libc::c_uint,
        );
        libc::close(pidfd);
    }
}

pub fn suspend(mark: Mark) -> bool {
    if !signal(mark, libc::SIGSTOP) {
        return false;
    }
    trim_memory(mark);
    true
}

pub fn resume(mark: Mark) -> bool {
    signal(mark, libc::SIGCONT)
}

/// Packs the current CPU scheduling policy (low 16 bits) and I/O priority
/// (high 16 bits) so efficiency mode can restore both without root privileges.
pub fn priority(mark: Mark) -> Option<u32> {
    let pid = libc::pid_t::try_from(mark.pid).ok()?;
    if pid <= 1 || !alive(mark) {
        return None;
    }
    // SAFETY: read-only kernel queries for a live process ID.
    let policy = unsafe { libc::sched_getscheduler(pid) };
    if policy < 0 {
        return None;
    }
    let ioprio = unsafe { libc::syscall(libc::SYS_ioprio_get, IOPRIO_WHO_PROCESS, pid) };
    let io_bits = if ioprio >= 0 {
        (ioprio as u32) & 0xFFFF
    } else {
        0
    };
    Some(((policy as u32) & 0xFFFF) | (io_bits << 16))
}

/// Switches a process to unprivileged, reversible efficiency mode:
/// `SCHED_BATCH` for CPU scheduling and `IOPRIO_CLASS_IDLE` for disk I/O.
pub fn lower(mark: Mark) -> bool {
    let Ok(pid) = libc::pid_t::try_from(mark.pid) else {
        return false;
    };
    if pid <= 1 || !alive(mark) {
        return false;
    }
    let param = libc::sched_param { sched_priority: 0 };
    // SAFETY: `sched_setscheduler` and `ioprio_set` operate on a validated PID.
    let cpu_ok = unsafe { libc::sched_setscheduler(pid, libc::SCHED_BATCH, &param) } == 0;
    let io_ok = unsafe {
        libc::syscall(
            libc::SYS_ioprio_set,
            IOPRIO_WHO_PROCESS,
            pid,
            IOPRIO_CLASS_IDLE,
        )
    } == 0;
    cpu_ok || io_ok
}

/// Restores the CPU scheduling policy and I/O priority saved by `priority()`.
pub fn restore_priority(mark: Mark, saved: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(mark.pid) else {
        return false;
    };
    if pid <= 1 || !alive(mark) {
        return false;
    }
    let policy = (saved & 0xFFFF) as libc::c_int;
    let ioprio = ((saved >> 16) & 0xFFFF) as libc::c_int;
    let param = libc::sched_param { sched_priority: 0 };
    // SAFETY: restoring previously observed policy and ioprio for a live PID.
    let cpu_ok = unsafe { libc::sched_setscheduler(pid, policy, &param) } == 0;
    let io_ok =
        unsafe { libc::syscall(libc::SYS_ioprio_set, IOPRIO_WHO_PROCESS, pid, ioprio) } == 0;
    cpu_ok || io_ok
}

/// Asks to close, like the window's close button. Supports X11/XWayland
/// (`_NET_CLOSE_WINDOW`), Hyprland (`hyprctl dispatch closewindow`), Sway
/// (`swaymsg [pid=...] kill`), and falls back to graceful `SIGTERM` on other
/// Wayland compositors. Returns the number of windows/processes notified.
pub fn close_windows(marks: &[Mark]) -> usize {
    let live: Vec<Mark> = marks.iter().copied().filter(|&mark| alive(mark)).collect();
    if live.is_empty() {
        return 0;
    }
    let pids: HashSet<u32> = live.iter().map(|mark| mark.pid).collect();

    if is_wayland() {
        if hyprland::is_active()
            && let Some(json) = hyprland::run_json(&["-j", "clients"])
        {
            let mut closed = 0;
            for (pid, address) in parse_hyprland_clients(&json) {
                if pids.contains(&pid) && hyprland::close_window(&address) {
                    closed += 1;
                }
            }
            if closed > 0 {
                return closed;
            }
        }
        if has_sway()
            && let Some(json) = run_json("swaymsg", &["-t", "get_tree"])
        {
            let (window_pids, _) = parse_sway_tree(&json);
            let mut closed = 0;
            for pid in pids.iter().copied().filter(|p| window_pids.contains(p)) {
                let criteria = format!("[pid={pid}]");
                if Command::new("swaymsg")
                    .args([&criteria, "kill"])
                    .status()
                    .is_ok_and(|s| s.success())
                {
                    closed += 1;
                }
            }
            if closed > 0 {
                return closed;
            }
        }
    }

    if let Some(display) = Display::open() {
        let closed = display
            .windows()
            .into_iter()
            .filter(|&window| pids.contains(&display.window_pid(window)))
            .filter(|&window| display.ask(window, "_NET_CLOSE_WINDOW", [0, 2, 0, 0, 0]))
            .count();
        if closed > 0 {
            return closed;
        }
    }

    if is_wayland() {
        return live
            .into_iter()
            .filter(|&mark| signal(mark, libc::SIGTERM))
            .count();
    }
    0
}

/// Processes of the active window (and on X11, the first window below ours).
pub fn busy_pids() -> Vec<u32> {
    let ours = std::process::id();
    if is_wayland() {
        if hyprland::is_active()
            && let Some(json) = hyprland::run_json(&["-j", "activewindow"])
        {
            return parse_hyprland_active_pid(&json)
                .into_iter()
                .filter(|&pid| pid != ours)
                .collect();
        }
        if has_sway()
            && let Some(json) = run_json("swaymsg", &["-t", "get_tree"])
        {
            return parse_sway_tree(&json)
                .1
                .into_iter()
                .filter(|&pid| pid != ours)
                .collect();
        }
        return Vec::new();
    }
    let Some(display) = Display::open() else {
        return Vec::new();
    };
    let active = display.window_pid(display.active_window());
    let beneath = display
        .windows()
        .into_iter()
        .rev()
        .map(|window| display.window_pid(window))
        .find(|&pid| pid != ours);
    [Some(active), beneath]
        .into_iter()
        .flatten()
        .filter(|&pid| pid != 0 && pid != ours)
        .collect()
}

pub fn own_mark() -> Mark {
    let pid = std::process::id();
    Mark {
        pid,
        started: stat(pid).map_or(0, |stat| stat.started),
    }
}

/// Waits for the given process to end; returns at once if it no longer exists.
pub fn wait_for_exit(mark: Mark) {
    // A process that has ended but is not reaped yet counts as finished.
    while stat(mark.pid)
        .is_some_and(|stat| stat.started == mark.started && !matches!(stat.state, 'Z' | 'X'))
    {
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// A unit name that cannot pass for a `systemctl` option.
fn valid(name: &str) -> bool {
    !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "@._-".contains(c))
        && [".service", ".socket", ".path"]
            .iter()
            .any(|kind| name.ends_with(kind))
}

/// Names of the system services, then of the session ones.
fn split<'a>(names: &[&'a str]) -> (Vec<&'a str>, Vec<&'a str>) {
    let mut system = Vec::new();
    let mut user = Vec::new();
    for name in names {
        match name.strip_prefix(USER) {
            Some(name) => user.push(name),
            None => system.push(*name),
        }
    }
    system.retain(|name| valid(name));
    user.retain(|name| valid(name));
    (system, user)
}

/// Among these units, the ones that are running.
fn active<'a>(scope: &str, units: &[&'a str]) -> Vec<&'a str> {
    if units.is_empty() {
        return Vec::new();
    }
    let Ok(output) = Command::new("systemctl")
        .arg(scope)
        .arg("is-active")
        .args(units)
        .output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .zip(units)
        .filter(|(state, _)| matches!(state.trim(), "active" | "activating" | "reloading"))
        .map(|(_, unit)| *unit)
        .collect()
}

/// Among these services, the ones that are running.
pub fn running_services<'a>(names: &[&'a str]) -> Vec<&'a str> {
    let (system, user) = split(names);
    let (system, user) = (active("--system", &system), active("--user", &user));
    names
        .iter()
        .copied()
        .filter(|name| match name.strip_prefix(USER) {
            Some(name) => user.contains(&name),
            None => system.contains(name),
        })
        .collect()
}

/// Stops or starts services: session ones directly, system ones after the
/// authorization requested by the desktop. Their automatic startup is never
/// changed.
pub fn control_services(stop: bool, names: &[&str]) -> Result<(), String> {
    let (system, user) = split(names);
    if system.len() + user.len() != names.len() {
        return Err("invalid service name".into());
    }
    let verb = if stop { "stop" } else { "start" };
    let run = |program: &str, first: &[&str], units: &[&str]| -> Result<(), String> {
        let output = Command::new(program)
            .args(first)
            .arg(verb)
            .args(units)
            .output()
            .map_err(|error| format!("{program}: {error}"))?;
        match output.status.code() {
            Some(0) => Ok(()),
            // Authorization dialog closed or refused.
            Some(126 | 127) if program == "pkexec" => Err("cancelled".into()),
            _ => Err(String::from_utf8_lossy(&output.stderr).trim().to_string()),
        }
    };
    if !user.is_empty() {
        run("systemctl", &["--user"], &user)?;
    }
    if !system.is_empty() {
        let systemctl = ["/usr/bin/systemctl", "/bin/systemctl"]
            .into_iter()
            .find(|path| Path::new(path).is_file())
            .ok_or("systemctl not found")?;
        run("pkexec", &[systemctl], &system)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::process::Stdio;
    use std::time::Instant;

    use super::*;

    #[test]
    fn stat_is_read_after_the_name() {
        let line = "42 (a ) b) S 7 42 42 0 -1 0 0 0 0 0 0 0 0 0 20 0 1 0 987 0 0";
        let stat = parse_stat(line).unwrap();
        assert_eq!((stat.state, stat.parent, stat.started), ('S', 7, 987));
    }

    #[test]
    fn only_unit_names_reach_the_command() {
        assert!(valid("cups.service") && valid("whoopsie.path"));
        assert!(!valid("--force.service") && !valid("a;b.service") && !valid("cups"));
        assert_eq!(
            split(&["user:a.service", "b.socket"]),
            (vec!["b.socket"], vec!["a.service"])
        );
        assert_eq!(
            control_services(true, &["x y.service"]),
            Err("invalid service name".into())
        );
        // The whole offered list is accepted.
        for group in memory::LINUX_SERVICES {
            let (system, user) = split(group.names);
            assert_eq!(system.len() + user.len(), group.names.len());
        }
    }

    #[test]
    fn a_suspended_process_waits_to_be_resumed() {
        let mut child = Command::new("sleep")
            .arg("2")
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let mark = Mark {
            pid: child.id(),
            started: stat(child.id()).unwrap().started,
        };
        let other = Mark {
            started: mark.started + 1,
            ..mark
        };
        assert!(
            !suspend(other),
            "a different process with this pid must not be touched"
        );
        assert!(suspend(mark));
        std::thread::sleep(Duration::from_secs(3));
        assert_eq!(stat(mark.pid).unwrap().state, 'T');
        assert!(child.try_wait().unwrap().is_none(), "still paused");
        assert!(resume(mark));
        let deadline = Instant::now() + Duration::from_secs(10);
        while child.try_wait().unwrap().is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(
            child.try_wait().unwrap().is_some(),
            "must finish after being resumed"
        );
        wait_for_exit(mark);
    }

    #[test]
    fn efficiency_mode_lowers_and_restores_without_root() {
        let mut child = Command::new("sleep")
            .arg("30")
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let mark = Mark {
            pid: child.id(),
            started: stat(child.id()).unwrap().started,
        };
        let original = priority(mark).expect("priority must be readable for own child");
        assert!(lower(mark), "efficiency mode must succeed without root");
        let lowered = priority(mark).unwrap();
        assert_eq!((lowered & 0xFFFF) as libc::c_int, libc::SCHED_BATCH);
        assert_eq!(((lowered >> 16) & 0xFFFF) as libc::c_int, IOPRIO_CLASS_IDLE);
        assert!(
            restore_priority(mark, original),
            "restoring original priority must succeed without root"
        );
        assert_eq!(priority(mark).unwrap(), original);
        let _ = child.kill();
        let _ = child.wait();
    }

    #[test]
    fn match_application_prefers_main_desktop_entry_over_settings_entry() {
        let installed = vec![
            Application {
                id: "org.xfce.mousepad-settings".into(),
                name: "Text Editor Settings".into(),
                path: "/usr/share/applications/org.xfce.mousepad-settings.desktop".into(),
                program: "mousepad".into(),
                categories: String::new(),
                shown: true,
            },
            Application {
                id: "org.xfce.mousepad".into(),
                name: "Mousepad".into(),
                path: "/usr/share/applications/org.xfce.mousepad.desktop".into(),
                program: "mousepad".into(),
                categories: String::new(),
                shown: true,
            },
        ];
        let matched = match_application(&installed, "mousepad").unwrap();
        assert_eq!(matched.id, "org.xfce.mousepad");
        assert_eq!(matched.name, "Mousepad");
    }

    #[test]
    fn parse_hyprland_clients_and_active_window() {
        let clients = r#"[
            {"address": "0x55a1", "pid": 1234, "class": "ghostty"},
            {"address": "0x55a2", "pid": 0, "class": "ignored"}
        ]"#;
        assert_eq!(
            parse_hyprland_clients(clients),
            vec![(1234, "0x55a1".into())]
        );
        assert_eq!(
            parse_hyprland_active_pid(r#"{"address":"0x55a1","pid":1234}"#),
            Some(1234)
        );
        assert_eq!(parse_hyprland_active_pid("{}"), None);
    }

    #[test]
    fn parse_sway_tree_windows_and_focused_pid() {
        let tree = r#"{
            "nodes": [
                {"pid": 100, "focused": false, "nodes": []},
                {"nodes": [], "floating_nodes": [{"pid": 200, "focused": true}]}
            ]
        }"#;
        let (pids, focused) = parse_sway_tree(tree);
        assert!(pids.contains(&100) && pids.contains(&200));
        assert_eq!(focused, Some(200));
    }

    #[test]
    fn parse_private_anon_maps_selects_only_rw_anonymous_regions() {
        let maps = "\
555555554000-555555556000 r-xp 00000000 08:01 12345 /usr/bin/app
555555558000-555555579000 rw-p 00000000 00:00 0     [heap]
7f0000000000-7f0000020000 rw-p 00000000 00:00 0
7f0000020000-7f0000040000 rw-s 00000000 00:00 0
7ffffffde000-7ffffffff000 rw-p 00000000 00:00 0     [stack]
";
        let regions = parse_private_anon_maps(maps);
        assert_eq!(
            regions,
            vec![(0x555555558000, 0x21000), (0x7f0000000000, 0x20000),]
        );
    }

    #[test]
    fn this_machine_reports_its_memory() {
        let (total, available) = memory_status();
        assert!(total > available && available > 0);
        let ours = own_mark();
        assert!(ours.started > 0 && alive(ours) && memory_of(ours.pid) > 0);
        assert!(listing().1.contains(&ours));
    }
}
