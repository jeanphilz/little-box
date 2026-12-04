//! Module « Mémoire » : pause, mode efficacité, fermeture, profil « petit PC »
//! et services. Tout changement est noté dans un journal avant d'être fait, pour
//! pouvoir être défait en quittant, ou par un petit processus de surveillance si
//! little-box s'arrête brutalement.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use std::{fs, io};

use lb_core::memory::{self, App, Journal, Lowered, Mark};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::desktop;
use crate::settings::{self, AppState};

/// Attente de l'arrêt d'un service après la commande.
const SERVICE_WAIT: Duration = Duration::from_secs(10);

pub struct MemoryState {
    path: PathBuf,
    journal: Mutex<Journal>,
    watcher: Mutex<Option<Child>>,
    /// Noms lisibles, par chemin de programme.
    names: Mutex<HashMap<String, String>>,
    /// Un seul passage de profil ou de services à la fois.
    switching: Mutex<()>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn journal_path(folder: &Path) -> PathBuf {
    folder.join("memory.json")
}

fn load(path: &Path) -> Journal {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Écriture atomique ; un journal vide n'a pas de fichier.
fn store(path: &Path, journal: &Journal) -> io::Result<()> {
    if journal.is_empty() {
        return match fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
    }
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let temporary = path.with_extension("json.tmp");
    fs::write(&temporary, serde_json::to_vec_pretty(journal)?)?;
    fs::rename(temporary, path)
}

/// Remet les applications en marche. Les services restent arrêtés : les relancer
/// demanderait une autorisation, et un redémarrage de l'ordinateur s'en charge.
fn release_apps(journal: &mut Journal) {
    for mark in std::mem::take(&mut journal.paused).into_values().flatten() {
        desktop::resume(mark);
    }
    for lowered in std::mem::take(&mut journal.efficient)
        .into_values()
        .flatten()
    {
        desktop::restore_priority(lowered.process, lowered.priority);
    }
    journal.profile = None;
}

/// Reprise à partir du seul fichier : au démarrage, après un arrêt brutal et à
/// la désinstallation.
pub fn recover(path: &Path) {
    let mut journal = load(path);
    if journal.is_empty() {
        return;
    }
    release_apps(&mut journal);
    if let Err(error) = store(path, &journal) {
        eprintln!("journal de la mémoire : {error}");
    }
}

/// Processus de surveillance : attend la fin de little-box, puis reprend tout.
pub fn watch(arguments: &[String]) {
    let [pid, started, path] = arguments else {
        return;
    };
    let (Ok(pid), Ok(started)) = (pid.parse(), started.parse()) else {
        return;
    };
    desktop::wait_for_exit(Mark { pid, started });
    recover(Path::new(path));
}

impl MemoryState {
    pub fn load(path: PathBuf) -> Self {
        recover(&path);
        Self {
            journal: Mutex::new(load(&path)),
            path,
            watcher: Mutex::new(None),
            names: Mutex::default(),
            switching: Mutex::default(),
        }
    }

    fn save(&self, journal: &Journal) -> Result<(), String> {
        store(&self.path, journal).map_err(|error| error.to_string())
    }

    /// Lance la surveillance avant la première pause.
    fn guard(&self) -> Result<(), String> {
        let mut watcher = lock(&self.watcher);
        if let Some(child) = watcher.as_mut()
            && child.try_wait().is_ok_and(|status| status.is_none())
        {
            return Ok(());
        }
        let me = desktop::own_mark();
        let program = std::env::current_exe().map_err(|error| error.to_string())?;
        let child = Command::new(program)
            .arg("--watch")
            .arg(me.pid.to_string())
            .arg(me.started.to_string())
            .arg(&self.path)
            .spawn()
            .map_err(|error| error.to_string())?;
        *watcher = Some(child);
        Ok(())
    }

    fn name(&self, app: &App) -> String {
        lock(&self.names)
            .entry(app.path.clone())
            .or_insert_with(|| {
                desktop::file_description(&app.path).unwrap_or_else(|| app.id.clone())
            })
            .clone()
    }

    /// (quelque chose est en pause ou ralenti, le profil est actif).
    pub fn summary(&self) -> (bool, bool) {
        let journal = lock(&self.journal);
        (
            !journal.paused.is_empty() || !journal.efficient.is_empty(),
            journal.profile.is_some(),
        )
    }

    fn pause(&self, app: &App) -> Result<(), String> {
        if !app.accessible {
            return Err("elevated".into());
        }
        self.guard()?;
        let mut journal = lock(&self.journal);
        let known = journal.paused.entry(app.id.clone()).or_default();
        // Une seconde pause demanderait une seconde reprise.
        let new: Vec<Mark> = app
            .processes
            .iter()
            .copied()
            .filter(|mark| !known.contains(mark))
            .collect();
        known.extend(&new);
        // Noté avant d'agir.
        self.save(&journal)?;
        let failed: Vec<Mark> = new
            .iter()
            .copied()
            .filter(|&mark| !desktop::suspend(mark))
            .collect();
        if let Some(known) = journal.paused.get_mut(&app.id) {
            known.retain(|mark| !failed.contains(mark));
            if known.is_empty() {
                journal.paused.remove(&app.id);
                self.save(&journal)?;
                return Err("failed".into());
            }
        }
        self.save(&journal)
    }

    fn resume(&self, id: &str) -> Result<(), String> {
        let mut journal = lock(&self.journal);
        for mark in journal.paused.remove(id).unwrap_or_default() {
            desktop::resume(mark);
        }
        self.save(&journal)
    }

    fn slow_down(&self, app: &App) -> Result<(), String> {
        if !app.accessible {
            return Err("elevated".into());
        }
        self.guard()?;
        let mut journal = lock(&self.journal);
        let known = journal.efficient.entry(app.id.clone()).or_default();
        let new: Vec<Lowered> = app
            .processes
            .iter()
            .filter(|&&mark| known.iter().all(|l| l.process != mark))
            .filter_map(|&process| {
                desktop::priority(process).map(|priority| Lowered { process, priority })
            })
            .collect();
        known.extend(&new);
        self.save(&journal)?;
        for lowered in new {
            desktop::lower(lowered.process);
        }
        Ok(())
    }

    fn speed_up(&self, id: &str) -> Result<(), String> {
        let mut journal = lock(&self.journal);
        for lowered in journal.efficient.remove(id).unwrap_or_default() {
            desktop::restore_priority(lowered.process, lowered.priority);
        }
        self.save(&journal)
    }

    pub fn release_all(&self) {
        let mut journal = lock(&self.journal);
        release_apps(&mut journal);
        if let Err(error) = self.save(&journal) {
            eprintln!("journal de la mémoire : {error}");
        }
    }

    /// Arrête les services choisis qui tournent, ou relance ceux que little-box
    /// a arrêtés.
    fn switch_services(&self, stop: bool, chosen: &[String]) -> Result<(), String> {
        if stop {
            let wanted: Vec<&str> = desktop::SERVICES
                .iter()
                .filter(|group| chosen.iter().any(|id| id == group.id))
                .flat_map(|group| group.names.iter().copied())
                .collect();
            let running = desktop::running_services(&wanted);
            if running.is_empty() {
                return Ok(());
            }
            {
                let mut journal = lock(&self.journal);
                for name in &running {
                    if journal.services.iter().all(|known| known != name) {
                        journal.services.push(name.to_string());
                    }
                }
                self.save(&journal)?;
            }
            let done = desktop::control_services(true, &running);
            let deadline = Instant::now() + SERVICE_WAIT;
            let mut left = desktop::running_services(&running);
            while done.is_ok() && !left.is_empty() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(500));
                left = desktop::running_services(&running);
            }
            // Ceux qui tournent encore n'ont pas à être relancés.
            let mut journal = lock(&self.journal);
            journal
                .services
                .retain(|name| !left.contains(&name.as_str()));
            self.save(&journal)?;
            done?;
            if left.is_empty() {
                Ok(())
            } else {
                Err(format!("still running: {}", left.join(", ")))
            }
        } else {
            // Seuls les noms de notre liste sont passés à la commande.
            let stopped = lock(&self.journal).services.clone();
            let names: Vec<&str> = desktop::SERVICES
                .iter()
                .flat_map(|group| group.names.iter().copied())
                .filter(|name| stopped.iter().any(|known| known == name))
                .collect();
            desktop::control_services(false, &names)?;
            let mut journal = lock(&self.journal);
            journal.services.clear();
            self.save(&journal)
        }
    }
}

fn listing() -> Vec<App> {
    memory::apps(
        &desktop::processes(),
        &desktop::system_folders(),
        std::process::id(),
    )
}

fn find(id: &str) -> Result<App, String> {
    listing()
        .into_iter()
        .find(|app| app.id == id)
        .ok_or_else(|| "missing".into())
}

#[derive(Serialize)]
pub struct Row {
    id: String,
    name: String,
    memory: u64,
    count: usize,
    window: bool,
    paused: bool,
    efficient: bool,
    accessible: bool,
}

#[derive(Serialize)]
pub struct Service {
    id: &'static str,
    running: bool,
    /// Arrêté par little-box, à relancer.
    stopped: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    total: u64,
    available: u64,
    apps: Vec<Row>,
    services: Vec<Service>,
    profile_active: bool,
    /// Des applications sont en pause ou ralenties.
    changed: bool,
}

fn snapshot(app: &AppHandle) -> Snapshot {
    let state = app.state::<MemoryState>();
    let processes = desktop::processes();
    let apps = memory::apps(&processes, &desktop::system_folders(), std::process::id());
    let alive: HashSet<Mark> = processes
        .iter()
        .map(|p| Mark {
            pid: p.pid,
            started: p.started,
        })
        .collect();
    let (total, available) = desktop::memory_status();

    let mut journal = lock(&state.journal);
    let before = journal.clone();
    journal.prune(&alive);
    // Un service relancé entre-temps (redémarrage, Windows) n'est plus à relancer.
    let stopped: Vec<&str> = journal.services.iter().map(String::as_str).collect();
    let back: Vec<String> = desktop::running_services(&stopped)
        .into_iter()
        .map(str::to_string)
        .collect();
    journal.services.retain(|name| !back.contains(name));
    let obsolete = journal.profile.as_ref().is_some_and(|paused| {
        journal.services.is_empty() && !paused.iter().any(|id| journal.paused.contains_key(id))
    });
    if obsolete {
        journal.profile = None;
    }
    if *journal != before
        && let Err(error) = state.save(&journal)
    {
        eprintln!("journal de la mémoire : {error}");
    }

    let mut rows: Vec<Row> = apps
        .iter()
        .map(|app| Row {
            id: app.id.clone(),
            name: state.name(app),
            memory: app.memory,
            count: app.processes.len(),
            window: app.has_window,
            paused: journal.paused.contains_key(&app.id),
            efficient: journal.efficient.contains_key(&app.id),
            accessible: app.accessible,
        })
        .collect();
    // Une application en pause dont les processus se regroupent autrement doit
    // rester visible pour pouvoir être reprise.
    for id in journal.paused.keys() {
        if rows.iter().all(|row| row.id != *id) {
            rows.push(Row {
                id: id.clone(),
                name: id.clone(),
                memory: 0,
                count: journal.paused[id].len(),
                window: false,
                paused: true,
                efficient: false,
                accessible: true,
            });
        }
    }
    let services = desktop::SERVICES
        .iter()
        .map(|group| Service {
            id: group.id,
            running: !desktop::running_services(group.names).is_empty(),
            stopped: group
                .names
                .iter()
                .any(|name| journal.services.iter().any(|known| known == name)),
        })
        .collect();
    Snapshot {
        total,
        available,
        apps: rows,
        services,
        profile_active: journal.profile.is_some(),
        changed: !journal.paused.is_empty() || !journal.efficient.is_empty(),
    }
}

/// Prévient le menu de l'icône et la page ouverte.
fn announce(app: &AppHandle) {
    crate::tray::refresh_memory(app);
    let _ = app.emit_to(settings::WINDOW, "memory-changed", ());
}

async fn blocking<T: Send + 'static>(
    app: AppHandle,
    action: impl FnOnce(&AppHandle) -> T + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || action(&app))
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn memory_state(app: AppHandle) -> Result<Snapshot, String> {
    blocking(app, snapshot).await
}

/// `action` : « pause », « resume », « slow », « speed » ou « close ».
#[tauri::command]
pub async fn memory_app(app: AppHandle, id: String, action: String) -> Result<(), String> {
    blocking(app, move |app| {
        let state = app.state::<MemoryState>();
        let done = match action.as_str() {
            "pause" => find(&id).and_then(|found| state.pause(&found)),
            "resume" => state.resume(&id),
            "slow" => find(&id).and_then(|found| state.slow_down(&found)),
            "speed" => state.speed_up(&id),
            "close" => state.resume(&id).and_then(|()| {
                match desktop::close_windows(&find(&id)?.processes) {
                    0 => Err("no window".into()),
                    _ => Ok(()),
                }
            }),
            _ => Err("unknown action".into()),
        };
        crate::tray::refresh_memory(app);
        done
    })
    .await?
}

#[tauri::command]
pub async fn memory_resume_all(app: AppHandle) -> Result<(), String> {
    blocking(app, |app| {
        app.state::<MemoryState>().release_all();
        crate::tray::refresh_memory(app);
    })
    .await
}

#[derive(Default, Serialize)]
pub struct Outcome {
    /// Applications laissées : au premier plan.
    busy: Vec<String>,
    /// Applications impossibles à mettre en pause.
    failed: Vec<String>,
    /// Erreur des services (« cancelled » si l'autorisation est refusée).
    services: Option<String>,
}

/// Active ou désactive le profil. Depuis le menu de l'icône, l'application que
/// l'utilisateur est en train d'utiliser est laissée en marche.
fn switch_profile(app: &AppHandle, on: bool, from_menu: bool) -> Outcome {
    let state = app.state::<MemoryState>();
    let _one_at_a_time = lock(&state.switching);
    let mut outcome = Outcome::default();
    if on {
        let profile = app.state::<AppState>().config().memory;
        let busy = if from_menu {
            desktop::busy_pids()
        } else {
            Vec::new()
        };
        let mut paused = lock(&state.journal).profile.take().unwrap_or_default();
        for found in listing() {
            if !profile.apps.contains(&found.id)
                || lock(&state.journal).paused.contains_key(&found.id)
            {
                continue;
            }
            if found.processes.iter().any(|mark| busy.contains(&mark.pid)) {
                outcome.busy.push(state.name(&found));
            } else if state.pause(&found).is_err() {
                outcome.failed.push(state.name(&found));
            } else {
                paused.push(found.id);
            }
        }
        lock(&state.journal).profile = Some(paused);
        outcome.services = state.switch_services(true, &profile.services).err();
    } else {
        let paused = lock(&state.journal).profile.take().unwrap_or_default();
        for id in paused {
            if let Err(error) = state.resume(&id) {
                eprintln!("{id} : {error}");
            }
        }
        if !lock(&state.journal).services.is_empty() {
            outcome.services = state.switch_services(false, &[]).err();
        }
    }
    let journal = lock(&state.journal);
    if let Err(error) = state.save(&journal) {
        eprintln!("journal de la mémoire : {error}");
    }
    drop(journal);
    announce(app);
    outcome
}

#[tauri::command]
pub async fn memory_profile(app: AppHandle, on: bool) -> Result<Outcome, String> {
    blocking(app, move |app| switch_profile(app, on, false)).await
}

/// Relance les services restés arrêtés (autorisation refusée la première fois).
#[tauri::command]
pub async fn memory_restart_services(app: AppHandle) -> Result<(), String> {
    blocking(app, |app| {
        let state = app.state::<MemoryState>();
        let _one_at_a_time = lock(&state.switching);
        let done = state.switch_services(false, &[]);
        announce(app);
        done
    })
    .await?
}

/// Entrées du menu de l'icône.
pub fn toggle_profile(app: &AppHandle) {
    let app = app.clone();
    // La demande d'autorisation bloquerait le menu.
    std::thread::spawn(move || {
        let active = app.state::<MemoryState>().summary().1;
        switch_profile(&app, !active, true);
    });
}

pub fn resume_from_menu(app: &AppHandle) {
    app.state::<MemoryState>().release_all();
    announce(app);
}
