//! Processus, mémoire et services : lecture, pause, fermeture et arrêt des
//! services. Les choix (quoi toucher) sont dans `lb_core::memory`.
//!
//! Pas de mode efficacité : sans droits, une priorité baissée ne peut plus être
//! remontée.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use lb_core::memory::{self, App, Mark, Process};

use crate::apps::{Application, applications};
use crate::session::is_wayland;
use crate::x11::Display;

/// Préfixe des services de la session de l'utilisateur.
const USER: &str = "user:";

struct Stat {
    state: char,
    parent: u32,
    /// Heure de démarrage, en tops d'horloge depuis l'amorçage.
    started: u64,
}

fn parse_stat(text: &str) -> Option<Stat> {
    // Le nom, entre parenthèses, peut contenir des espaces et des parenthèses.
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

/// Le numéro désigne-t-il toujours le même processus ?
fn alive(mark: Mark) -> bool {
    stat(mark.pid).is_some_and(|stat| stat.started == mark.started)
}

/// Dernière partie du groupe de contrôle : l'unité systemd.
fn unit(pid: u32) -> Option<String> {
    let groups = fs::read_to_string(format!("/proc/{pid}/cgroup")).ok()?;
    let path = groups.lines().find_map(|line| line.strip_prefix("0::"))?;
    path.rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .map(str::to_string)
}

/// Mémoire propre, la mémoire partagée comptée au prorata.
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

fn window_pids() -> HashSet<u32> {
    Display::open()
        .map(|display| {
            display
                .windows()
                .into_iter()
                .map(|window| display.window_pid(window))
                .collect()
        })
        .unwrap_or_default()
}

/// Processus de l'utilisateur, sans leur mémoire.
fn processes() -> Vec<Process> {
    // SAFETY: sans argument ni échec possible.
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
            // Illisible : un processus que nous n'avons pas à toucher.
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

/// Applications du bureau, avec celle des fichiers `.desktop` qui les nomme, et
/// tous les processus vivants de l'utilisateur.
pub fn listing() -> (Vec<App>, HashSet<Mark>) {
    let processes = processes();
    let units: HashMap<u32, String> = processes
        .iter()
        .filter_map(|p| Some((p.pid, unit(p.pid)?)))
        .collect();
    let mut apps = memory::desktop_apps(&processes, &units, std::process::id());
    let installed = applications();
    let named = |id: &str| -> Option<&Application> {
        installed
            .iter()
            .find(|a| a.id == id)
            .or_else(|| installed.iter().find(|a| a.program == id && a.shown))
    };
    for app in &mut apps {
        app.memory = app.processes.iter().map(|mark| memory_of(mark.pid)).sum();
        if let Some(known) = named(&app.id) {
            app.path = known.path.clone();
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

/// (identifiant, nom) des applications ouvertes.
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

/// Nom lisible, pris dans le fichier `.desktop`.
pub fn file_description(path: &str) -> Option<String> {
    if Path::new(path).extension()? != "desktop" {
        return None;
    }
    applications()
        .into_iter()
        .find(|app| app.path == path)
        .map(|app| app.name)
}

/// (mémoire installée, mémoire disponible), en octets.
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
    // Jamais 0 ni 1 : le signal viserait un groupe ou le système.
    // SAFETY: `kill` n'accède à aucune mémoire.
    pid > 1 && alive(mark) && unsafe { libc::kill(pid, signal) } == 0
}

pub fn suspend(mark: Mark) -> bool {
    signal(mark, libc::SIGSTOP)
}

pub fn resume(mark: Mark) -> bool {
    signal(mark, libc::SIGCONT)
}

/// Demande à fermer, comme la croix de la fenêtre. Impossible sous Wayland.
/// Renvoie le nombre de fenêtres prévenues.
pub fn close_windows(marks: &[Mark]) -> usize {
    let Some(display) = Display::open().filter(|_| !is_wayland()) else {
        return 0;
    };
    let pids: HashSet<u32> = marks
        .iter()
        .filter(|&&mark| alive(mark))
        .map(|mark| mark.pid)
        .collect();
    display
        .windows()
        .into_iter()
        .filter(|&window| pids.contains(&display.window_pid(window)))
        .filter(|&window| display.ask(window, "_NET_CLOSE_WINDOW", [0, 2, 0, 0, 0]))
        .count()
}

/// Processus de la fenêtre active et de la première fenêtre sous la nôtre.
/// Inconnus sous Wayland.
pub fn busy_pids() -> Vec<u32> {
    let Some(display) = Display::open().filter(|_| !is_wayland()) else {
        return Vec::new();
    };
    let ours = std::process::id();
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

/// Attend la fin du processus désigné ; revient aussitôt s'il n'existe plus.
pub fn wait_for_exit(mark: Mark) {
    // Un processus terminé mais pas encore ramassé compte comme fini.
    while stat(mark.pid)
        .is_some_and(|stat| stat.started == mark.started && !matches!(stat.state, 'Z' | 'X'))
    {
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Un nom d'unité qui ne peut pas passer pour une option de `systemctl`.
fn valid(name: &str) -> bool {
    !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "@._-".contains(c))
        && [".service", ".socket", ".path"]
            .iter()
            .any(|kind| name.ends_with(kind))
}

/// Noms des services du système, puis de la session.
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

/// Parmi ces unités, celles qui tournent.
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

/// Parmi ces services, ceux qui tournent.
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

/// Arrête ou démarre des services : ceux de la session directement, ceux du
/// système après l'autorisation demandée par le bureau. Leur démarrage
/// automatique n'est jamais modifié.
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
            .map_err(|error| format!("{program} : {error}"))?;
        match output.status.code() {
            Some(0) => Ok(()),
            // Fenêtre d'autorisation fermée ou refusée.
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
        // Toute la liste proposée est acceptée.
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
            "un autre processus ne doit pas être touché"
        );
        assert!(suspend(mark));
        std::thread::sleep(Duration::from_secs(3));
        assert_eq!(stat(mark.pid).unwrap().state, 'T');
        assert!(child.try_wait().unwrap().is_none(), "toujours en pause");
        assert!(resume(mark));
        let deadline = Instant::now() + Duration::from_secs(10);
        while child.try_wait().unwrap().is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(
            child.try_wait().unwrap().is_some(),
            "doit finir après la reprise"
        );
        wait_for_exit(mark);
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
