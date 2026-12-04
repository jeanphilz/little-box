//! Optimiseur de mémoire : regroupement des processus en applications, liste des
//! intouchables, services proposés et journal de reprise.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

/// Processus de la session de l'utilisateur, tel que la plateforme le décrit.
#[derive(Debug, Clone, Default)]
pub struct Process {
    pub pid: u32,
    pub parent: u32,
    /// Heure de démarrage : un numéro de processus est réutilisé, pas elle.
    pub started: u64,
    /// Chemin de l'exécutable ; vide s'il est illisible.
    pub path: String,
    /// Mémoire propre au processus, en octets.
    pub memory: u64,
    /// Il a une fenêtre à l'écran ou dans la barre des tâches.
    pub window: bool,
    /// Nous avons le droit de le mettre en pause.
    pub accessible: bool,
}

/// Désigne un processus sans risque de confusion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Mark {
    pub pid: u32,
    pub started: u64,
}

/// Une application : des processus que l'on traite ensemble.
#[derive(Debug, Clone)]
pub struct App {
    /// Nom de l'exécutable principal, en minuscules.
    pub id: String,
    pub path: String,
    pub memory: u64,
    pub processes: Vec<Mark>,
    pub has_window: bool,
    /// Faux si un de ses processus nous est interdit (lancé en administrateur).
    pub accessible: bool,
}

/// Jamais mis en pause ni fermés : bureau, saisie, sécurité et son quand ils sont
/// hors des dossiers du système.
const PROTECTED: &[&str] = &[
    "audiodg.exe",
    "avastsvc.exe",
    "avastui.exe",
    "avgsvc.exe",
    "avguard.exe",
    "avgui.exe",
    "avira.exe",
    "avp.exe",
    "avpui.exe",
    "bdagent.exe",
    "bdservicehost.exe",
    "csfalconservice.exe",
    "dolbydax2api.exe",
    "egui.exe",
    "ekrn.exe",
    "explorer.exe",
    "mbam.exe",
    "mbamservice.exe",
    "mbamtray.exe",
    "mcshield.exe",
    "mcuicnt.exe",
    "mpdefendercoreservice.exe",
    "msmpeng.exe",
    "nahimicservice.exe",
    "nahimicsvc64.exe",
    "nissrv.exe",
    "nortonsecurity.exe",
    "nortonui.exe",
    "ravbg64.exe",
    "rtkauduservice64.exe",
    "securityhealthservice.exe",
    "securityhealthsystray.exe",
    "sophosui.exe",
    "tabtip.exe",
    "vsserv.exe",
];
/// Outils du clavier, de la souris, des touches spéciales et du son, et
/// nous-mêmes.
const PROTECTED_PREFIXES: &[&str] = &[
    "autohotkey",
    "icue",
    "lghub",
    "little-box",
    "logioptions",
    "powertoys",
    "razer",
    "samsungsettings",
    "steelseries",
    "voicemeeter",
];
/// Composants d'une autre application : jamais listés seuls.
const COMPONENTS: &[&str] = &[
    "crashpad_handler.exe",
    "msedgewebview2.exe",
    "openconsole.exe",
];

pub fn file_name(path: &str) -> String {
    path.rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
        .to_lowercase()
}

/// `system` : dossiers du système, en minuscules, séparateur final compris.
fn is_protected(process: &Process, system: &[String]) -> bool {
    if process.path.is_empty() {
        return true;
    }
    let path = process.path.to_lowercase();
    let name = file_name(&path);
    system.iter().any(|folder| path.starts_with(folder))
        || PROTECTED.contains(&name.as_str())
        || PROTECTED_PREFIXES.iter().any(|p| name.starts_with(p))
}

/// Applications à proposer, de la plus gourmande à la moins gourmande. `own` est
/// notre processus, écarté avec tous ses descendants.
pub fn apps(processes: &[Process], system: &[String], own: u32) -> Vec<App> {
    let by_pid: HashMap<u32, &Process> = processes.iter().map(|p| (p.pid, p)).collect();
    // Le parent annoncé peut être mort et son numéro repris par un plus jeune.
    let parent = |child: &Process| {
        by_pid
            .get(&child.parent)
            .copied()
            .filter(|p| p.pid != child.pid && p.started <= child.started)
    };
    let is_ours = |process: &Process| {
        std::iter::successors(Some(process), |&p| parent(p))
            .take(64)
            .any(|p| p.pid == own)
    };

    let mut groups: BTreeMap<String, App> = BTreeMap::new();
    for process in processes {
        if is_protected(process, system) || is_ours(process) {
            continue;
        }
        let mut root = process;
        for _ in 0..64 {
            let Some(above) = parent(root).filter(|p| !is_protected(p, system)) else {
                break;
            };
            // Une application ouverte depuis une autre reste à part.
            if root.window && file_name(&root.path) != file_name(&above.path) {
                break;
            }
            root = above;
        }
        let id = file_name(&root.path);
        if COMPONENTS.contains(&id.as_str()) {
            continue;
        }
        let app = groups.entry(id.clone()).or_insert_with(|| App {
            id,
            path: root.path.clone(),
            memory: 0,
            processes: Vec::new(),
            has_window: false,
            accessible: true,
        });
        app.memory += process.memory;
        app.processes.push(Mark {
            pid: process.pid,
            started: process.started,
        });
        app.has_window |= process.window;
        app.accessible &= process.accessible;
    }
    let mut apps: Vec<App> = groups.into_values().collect();
    apps.sort_by_key(|app| Reverse(app.memory));
    apps
}

/// Services que le profil peut arrêter : un choix, un ou plusieurs services.
pub struct ServiceGroup {
    pub id: &'static str,
    pub names: &'static [&'static str],
}

/// Liste fermée. Jamais l'antivirus, le pare-feu, le réseau, le son ni les mises
/// à jour.
pub const WINDOWS_SERVICES: &[ServiceGroup] = &[
    ServiceGroup {
        id: "search",
        names: &["WSearch"],
    },
    ServiceGroup {
        id: "preload",
        names: &["SysMain"],
    },
    ServiceGroup {
        id: "telemetry",
        names: &["DiagTrack"],
    },
    ServiceGroup {
        id: "printing",
        names: &["Spooler"],
    },
    ServiceGroup {
        id: "xbox",
        names: &[
            "XblAuthManager",
            "XblGameSave",
            "XboxGipSvc",
            "XboxNetApiSvc",
        ],
    },
    ServiceGroup {
        id: "maps",
        names: &["MapsBroker"],
    },
];

/// Sous Linux, un nom « user: » désigne un service de la session de
/// l'utilisateur, arrêté sans autorisation. Les choix portent les mêmes
/// identifiants que sous Windows.
pub const LINUX_SERVICES: &[ServiceGroup] = &[
    ServiceGroup {
        id: "search",
        names: &[
            "user:tracker-miner-fs-3.service",
            "user:tracker-extract-3.service",
            "user:kde-baloo.service",
        ],
    },
    ServiceGroup {
        id: "telemetry",
        names: &["whoopsie.path", "whoopsie.service", "kerneloops.service"],
    },
    ServiceGroup {
        id: "printing",
        names: &[
            "cups.socket",
            "cups.path",
            "cups.service",
            "cups-browsed.service",
        ],
    },
];

/// Jamais mis en pause sous Linux : bureau, son, saisie, accessibilité,
/// sécurité et services de session. Noms d'exécutables ou d'applications.
const LINUX_PROTECTED: &[&str] = &[
    "autokey-gtk",
    "autokey-qt",
    "bash",
    "caja",
    "cinnamon",
    "clamd",
    "dbus-broker",
    "dbus-daemon",
    "fcitx",
    "fcitx5",
    "gnome-keyring-daemon",
    "gnome-session-binary",
    "gnome-shell",
    "gpg-agent",
    "input-remapper-service",
    "keyd",
    "kwalletd5",
    "kwalletd6",
    "kwin_wayland",
    "kwin_x11",
    "marco",
    "mate-panel",
    "mate-session",
    "mutter",
    "nemo",
    "nemo-desktop",
    "onboard",
    "orca",
    "pipewire",
    "pipewire-pulse",
    "plasmashell",
    "polkit-gnome-authentication-agent-1",
    "pulseaudio",
    "ssh-agent",
    "sxhkd",
    "systemd",
    "wireplumber",
    "xbindkeys",
    "xfce4-panel",
    "xfce4-session",
    "xfdesktop",
    "xfwm4",
    "xorg",
    "xwayland",
];
const LINUX_PROTECTED_PREFIXES: &[&str] = &[
    "at-spi",
    "gsd-",
    "gvfsd",
    "ibus-",
    "little-box",
    "org.gnome.settingsdaemon",
    "org.gnome.shell",
    "xdg-",
];

fn is_linux_protected(name: &str) -> bool {
    // Un shell mis en pause bloquerait le terminal qui l'héberge, mais pas
    // l'application lancée par lui.
    name.is_empty()
        || LINUX_PROTECTED.contains(&name)
        || LINUX_PROTECTED_PREFIXES
            .iter()
            .any(|prefix| name.starts_with(prefix))
}

/// `\x2d` redevient `-` : systemd protège ainsi les noms de ses unités.
fn unit_unescape(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&first, after)) = rest.split_first() {
        let code = (first == b'\\' && after.first() == Some(&b'x'))
            .then(|| after.get(1..3))
            .flatten()
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match code {
            Some(code) => {
                bytes.push(code);
                rest = &after[3..];
            }
            None => {
                bytes.push(first);
                rest = after;
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Application d'une unité systemd créée par un bureau (`app-…`, `snap.…`), en
/// minuscules ; `None` pour le reste : services, terminaux, session.
pub fn unit_app(unit: &str) -> Option<String> {
    let id = if let Some(body) = unit.strip_prefix("snap.") {
        // « snap.<paquet>.<programme>-<uuid>.scope », ou « .<uuid>.scope ».
        let mut parts = body.strip_suffix(".scope")?.split('.');
        let (package, mut command) = (parts.next()?, parts.next()?);
        let length = command.len();
        if length > 37
            && command.as_bytes()[length - 37] == b'-'
            && command[length - 36..]
                .chars()
                .all(|c| c.is_ascii_hexdigit() || c == '-')
        {
            command = &command[..length - 37];
        }
        format!("{package}_{command}")
    } else {
        let body = unit.strip_prefix("app-")?;
        // La portée finit par un numéro au hasard, le service par « @… ».
        let (body, random) = match body.strip_suffix(".scope") {
            Some(body) => (body, true),
            None => (body.strip_suffix(".service")?.split('@').next()?, false),
        };
        let mut parts: Vec<&str> = body.split('-').collect();
        if random && parts.len() > 1 {
            parts.pop();
        }
        // Les tirets de l'identifiant sont protégés : le premier restant
        // sépare le nom du lanceur.
        if parts.len() > 1 {
            parts.remove(0);
        }
        unit_unescape(&parts.join("-"))
    };
    Some(id.to_lowercase()).filter(|id| !id.is_empty())
}

/// Linux : applications du bureau, de la plus gourmande à la moins gourmande.
/// `units` donne la dernière partie du groupe de contrôle de chaque processus.
/// Sur un bureau qui ne crée pas ces unités, les programmes à fenêtre et leurs
/// descendants.
pub fn desktop_apps(processes: &[Process], units: &HashMap<u32, String>, own: u32) -> Vec<App> {
    let by_pid: HashMap<u32, &Process> = processes.iter().map(|p| (p.pid, p)).collect();
    let parent = |child: &Process| {
        by_pid
            .get(&child.parent)
            .copied()
            .filter(|p| p.pid != child.pid && p.started <= child.started)
    };
    let usable = |process: &Process| {
        !is_linux_protected(&file_name(&process.path))
            && !std::iter::successors(Some(process), |&p| parent(p))
                .take(64)
                .any(|p| p.pid == own)
    };
    let unit_of = |process: &Process| units.get(&process.pid).and_then(|unit| unit_app(unit));

    let mut groups: BTreeMap<String, App> = BTreeMap::new();
    for process in processes.iter().filter(|p| usable(p)) {
        let (id, path) = match unit_of(process) {
            Some(id) => (id, process.path.clone()),
            None => {
                let owner = std::iter::successors(Some(process), |&p| parent(p))
                    .take(64)
                    .take_while(|p| usable(p) && unit_of(p).is_none())
                    .find(|p| p.window);
                let Some(owner) = owner else { continue };
                (file_name(&owner.path), owner.path.clone())
            }
        };
        if is_linux_protected(&id) {
            continue;
        }
        let app = groups.entry(id.clone()).or_insert_with(|| App {
            id,
            path,
            memory: 0,
            processes: Vec::new(),
            has_window: false,
            accessible: true,
        });
        app.memory += process.memory;
        app.processes.push(Mark {
            pid: process.pid,
            started: process.started,
        });
        app.has_window |= process.window;
        app.accessible &= process.accessible;
    }
    let mut apps: Vec<App> = groups.into_values().collect();
    apps.sort_by_key(|app| Reverse(app.memory));
    apps
}

/// Processus passé en mode efficacité, avec sa priorité d'origine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lowered {
    pub process: Mark,
    pub priority: u32,
}

/// Ce que little-box a changé et doit pouvoir défaire, y compris après un arrêt
/// brutal : il est écrit sur le disque avant d'agir.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Journal {
    /// Application → processus mis en pause.
    pub paused: BTreeMap<String, Vec<Mark>>,
    /// Application → processus en mode efficacité.
    pub efficient: BTreeMap<String, Vec<Lowered>>,
    /// Services arrêtés par little-box.
    pub services: Vec<String>,
    /// Applications mises en pause par le profil ; présent tant qu'il est actif.
    pub profile: Option<Vec<String>>,
}

impl Journal {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Oublie les processus disparus.
    pub fn prune(&mut self, alive: &HashSet<Mark>) {
        for marks in self.paused.values_mut() {
            marks.retain(|mark| alive.contains(mark));
        }
        for lowered in self.efficient.values_mut() {
            lowered.retain(|l| alive.contains(&l.process));
        }
        self.paused.retain(|_, marks| !marks.is_empty());
        self.efficient.retain(|_, lowered| !lowered.is_empty());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(pid: u32, parent: u32, path: &str, memory: u64, window: bool) -> Process {
        Process {
            pid,
            parent,
            started: pid.into(),
            path: path.into(),
            memory,
            window,
            accessible: true,
        }
    }

    fn listing(processes: &[Process]) -> Vec<(String, u64, usize)> {
        let system = [r"c:\windows\".to_string()];
        apps(processes, &system, 900)
            .into_iter()
            .map(|a| (a.id, a.memory, a.processes.len()))
            .collect()
    }

    fn row(id: &str, memory: u64, processes: usize) -> (String, u64, usize) {
        (id.into(), memory, processes)
    }

    #[test]
    fn an_app_gathers_its_tree() {
        let processes = [
            process(10, 1, r"C:\Windows\explorer.exe", 50, true),
            process(20, 10, r"C:\Apps\Chat\chat.exe", 100, true),
            process(21, 20, r"C:\Apps\Chat\chat.exe", 30, false),
            process(22, 20, r"C:\Edge\msedgewebview2.exe", 40, false),
            process(23, 22, r"C:\Edge\msedgewebview2.exe", 5, false),
            process(24, 20, r"C:\Windows\System32\conhost.exe", 7, false),
            // Ouverte depuis la première, mais c'est une autre application.
            process(30, 20, r"C:\Games\game.exe", 500, true),
        ];
        assert_eq!(
            listing(&processes),
            [row("game.exe", 500, 1), row("chat.exe", 175, 4)]
        );
    }

    #[test]
    fn system_tools_and_ourselves_are_left_alone() {
        let processes = [
            process(10, 1, r"C:\Windows\System32\svchost.exe", 50, false),
            process(11, 1, r"C:\Program Files\PowerToys\PowerToys.exe", 50, true),
            process(12, 1, r"C:\Apps\AutoHotkey64.exe", 50, false),
            process(13, 1, r"D:\AV\AvastUI.exe", 50, true),
            process(16, 1, r"C:\Apps\Logi\logioptionsplus_agent.exe", 50, false),
            process(14, 1, "", 50, false),
            process(900, 1, r"C:\Apps\little-box\little-box.exe", 50, true),
            process(901, 900, r"C:\Edge\msedgewebview2.exe", 50, false),
            process(902, 901, r"C:\Apps\helper.exe", 50, false),
            // Composant d'une application du système : jamais seul.
            process(15, 10, r"C:\Edge\msedgewebview2.exe", 50, false),
        ];
        assert!(listing(&processes).is_empty(), "{:?}", listing(&processes));
    }

    #[test]
    fn a_reused_parent_number_is_ignored() {
        let processes = [
            process(50, 1, r"C:\Apps\young.exe", 10, true),
            process(40, 50, r"C:\Apps\old.exe", 20, false),
        ];
        assert_eq!(
            listing(&processes),
            [row("old.exe", 20, 1), row("young.exe", 10, 1)]
        );
    }

    #[test]
    fn separate_launches_of_one_program_make_one_app() {
        let processes = [
            process(20, 1, r"C:\Apps\Browser\browser.exe", 10, true),
            process(30, 2, r"C:\Apps\Browser\browser.exe", 15, false),
        ];
        assert_eq!(listing(&processes), [row("browser.exe", 25, 2)]);
    }

    #[test]
    fn vanished_processes_leave_the_journal() {
        let mark = |pid| Mark { pid, started: 1 };
        let mut journal = Journal::default();
        journal
            .paused
            .insert("a.exe".into(), vec![mark(1), mark(2)]);
        journal.efficient.insert(
            "b.exe".into(),
            vec![Lowered {
                process: mark(3),
                priority: 32,
            }],
        );
        journal.prune(&HashSet::from([mark(2)]));
        assert_eq!(journal.paused["a.exe"], [mark(2)]);
        assert!(journal.efficient.is_empty());
        journal.prune(&HashSet::new());
        assert!(journal.is_empty());
    }

    #[test]
    fn desktop_units_name_their_application() {
        let cases = [
            (
                "app-gnome-org.gnome.Calculator-4821.scope",
                "org.gnome.calculator",
            ),
            (
                "app-flatpak-org.mozilla.firefox-993.scope",
                "org.mozilla.firefox",
            ),
            ("app-org.kde.konsole-0a1b2c3d.scope", "org.kde.konsole"),
            (
                r"app-gnome-gnome\x2dsystem\x2dmonitor-12.scope",
                "gnome-system-monitor",
            ),
            ("app-littlebox-code-77.scope", "code"),
            ("app-discord@autostart.service", "discord"),
            (
                "snap.firefox.firefox-0f3c1e6e-52a1-4b6e-9d0e-3f1f9a1b2c3d.scope",
                "firefox_firefox",
            ),
            (
                "snap.spotify.spotify.0f3c1e6e-52a1-4b6e-9d0e-3f1f9a1b2c3d.scope",
                "spotify_spotify",
            ),
        ];
        for (unit, expected) in cases {
            assert_eq!(unit_app(unit).as_deref(), Some(expected), "{unit}");
        }
        for other in [
            "vte-spawn-12ab.scope",
            "session-2.scope",
            "gnome-terminal-server.service",
            "pipewire.service",
            r"dbus-:1.2-org.gnome.Nautilus@0.service",
        ] {
            assert_eq!(unit_app(other), None, "{other}");
        }
    }

    #[test]
    fn linux_lists_desktop_apps_and_windows_only() {
        let processes = [
            process(10, 1, "/usr/bin/gnome-shell", 900, true),
            process(
                20,
                10,
                "/snap/firefox/1/usr/lib/firefox/firefox",
                100,
                false,
            ),
            process(21, 20, "/snap/firefox/1/usr/lib/firefox/firefox", 50, false),
            // Dans l'unité d'une application, mais jamais mis en pause.
            process(22, 20, "/usr/bin/ssh-agent", 5, false),
            // Sans unité : une fenêtre et son enfant, pas le voisin sans fenêtre.
            process(30, 10, "/usr/bin/xterm", 7, true),
            process(31, 30, "/usr/bin/make", 3, false),
            process(40, 1, "/usr/libexec/some-helper", 80, false),
            process(900, 1, "/usr/bin/little-box", 60, true),
            process(901, 900, "/usr/bin/xterm", 60, true),
        ];
        let unit = "snap.firefox.firefox-0f3c1e6e-52a1-4b6e-9d0e-3f1f9a1b2c3d.scope";
        let units = HashMap::from([
            (20, unit.to_string()),
            (21, unit.to_string()),
            (22, unit.to_string()),
        ]);
        let listed: Vec<(String, u64, usize)> = desktop_apps(&processes, &units, 900)
            .into_iter()
            .map(|a| (a.id, a.memory, a.processes.len()))
            .collect();
        assert_eq!(
            listed,
            [row("firefox_firefox", 150, 2), row("xterm", 10, 2)]
        );
    }

    #[test]
    fn linux_services_stay_within_the_known_choices() {
        for group in LINUX_SERVICES {
            assert!(
                WINDOWS_SERVICES.iter().any(|known| known.id == group.id),
                "{}",
                group.id
            );
            for name in group.names {
                for essential in [
                    "network",
                    "resolved",
                    "pipewire",
                    "pulse",
                    "ufw",
                    "firewall",
                    "apparmor",
                    "upgrade",
                    "snapd",
                    "bluetooth",
                    "dbus",
                    "gdm",
                ] {
                    assert!(!name.to_lowercase().contains(essential), "{name}");
                }
            }
        }
    }

    #[test]
    fn essential_services_are_not_offered() {
        let names: Vec<String> = WINDOWS_SERVICES
            .iter()
            .flat_map(|group| group.names)
            .map(|name| name.to_lowercase())
            .collect();
        for essential in [
            "windefend",
            "mpssvc",
            "dnscache",
            "audiosrv",
            "rpcss",
            "wuauserv",
        ] {
            assert!(!names.contains(&essential.to_string()), "{essential}");
        }
        // Les noms passent par la ligne de commande de `sc.exe`.
        assert!(
            names
                .iter()
                .all(|name| name.chars().all(|c| c.is_ascii_alphanumeric()))
        );
    }
}
