//! Session de l'utilisateur : Wayland ou X11, et lancement de programmes
//! détachés de little-box.

use std::env;
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub fn is_wayland() -> bool {
    env::var_os("WAYLAND_DISPLAY").is_some()
        || env::var("XDG_SESSION_TYPE").is_ok_and(|kind| kind == "wayland")
}

/// Ce qu'il faut lancer pour relancer little-box : l'AppImage elle-même (son
/// contenu disparaît avec elle), sinon notre programme.
pub fn own_program() -> io::Result<PathBuf> {
    match env::var_os("APPIMAGE") {
        Some(path) => Ok(path.into()),
        None => env::current_exe(),
    }
}

/// Retire ce que l'AppImage a ajouté à l'environnement : les programmes lancés
/// chercheraient sinon leurs bibliothèques chez nous.
fn restore_environment(command: &mut Command) {
    let Ok(folder) = env::var("APPDIR") else {
        return;
    };
    for (name, value) in env::vars_os() {
        let (Some(name), Some(value)) = (name.to_str(), value.to_str()) else {
            continue;
        };
        if !value.contains(&folder) {
            continue;
        }
        let kept: Vec<&str> = value
            .split(':')
            .filter(|part| !part.is_empty() && !part.contains(&folder))
            .collect();
        if kept.is_empty() {
            command.env_remove(name);
        } else {
            command.env(name, kept.join(":"));
        }
    }
    // Forcé à `x11` par le lanceur de l'AppImage.
    command.env_remove("GDK_BACKEND");
}

fn installed(program: &str) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?)
        .map(|folder| folder.join(program))
        .find(|path| path.is_file())
}

/// `program` dans son propre groupe systemd : il survit à little-box, même
/// quand celui-ci est un service de la session, qui emporte ses processus.
pub(crate) fn detached<S: AsRef<OsStr>>(
    program: impl AsRef<OsStr>,
    arguments: &[S],
    unit: Option<&str>,
) -> Command {
    let systemd = env::var_os("XDG_RUNTIME_DIR")
        .is_some_and(|folder| Path::new(&folder).join("systemd/private").exists());
    let mut command = match installed("systemd-run").filter(|_| systemd) {
        Some(run) => {
            let mut command = Command::new(run);
            command.args([
                "--user",
                "--scope",
                "--quiet",
                "--collect",
                "--slice=app.slice",
            ]);
            if let Some(unit) = unit {
                command.arg(format!("--unit={unit}"));
            }
            command.arg("--").arg(program);
            command
        }
        None => Command::new(program),
    };
    command.args(arguments);
    restore_environment(&mut command);
    command
}

/// Commande qui lance un autre little-box, avec ces arguments.
pub fn own_command<S: AsRef<OsStr>>(arguments: &[S]) -> io::Result<Command> {
    Ok(detached(own_program()?, arguments, None))
}

/// Lance et oublie ; un thread attend la fin pour ne pas laisser de zombie.
pub(crate) fn launch(mut command: Command) -> bool {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    match command.spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            true
        }
        Err(_) => false,
    }
}
