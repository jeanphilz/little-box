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
