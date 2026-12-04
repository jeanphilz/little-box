//! Essai de bout en bout sur un serveur X : voir `docker/essais-x11.sh`. Ignoré
//! par défaut, car il prend le presse-papiers et les raccourcis de la session.
#![cfg(target_os = "linux")]

use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use arboard::SetExtLinux;
use lb_linux::{Content, Desktop, DesktopEvent, DesktopSettings, Shortcut};
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{ConnectionExt, CreateWindowAux, EventMask, KeyButMask, WindowClass};
use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT};

const PATIENCE: Duration = Duration::from_secs(5);

fn run(program: &str, arguments: &[&str]) -> Vec<u8> {
    let output = Command::new(program).args(arguments).output().unwrap();
    assert!(output.status.success(), "{program} {arguments:?}");
    output.stdout
}

/// `xclip` reste propriétaire du presse-papiers tant qu'un autre ne le prend pas.
fn offer(kind: &str, data: &[u8]) {
    let mut child = Command::new("xclip")
        .args(["-selection", "clipboard", "-t", kind, "-i"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(data).unwrap();
    std::thread::spawn(move || child.wait());
}

fn clipboard(kind: &str) -> Vec<u8> {
    run("xclip", &["-selection", "clipboard", "-t", kind, "-o"])
}

fn next(events: &Receiver<DesktopEvent>) -> DesktopEvent {
    events.recv_timeout(PATIENCE).expect("aucun événement")
}

fn silence(events: &Receiver<DesktopEvent>) {
    std::thread::sleep(Duration::from_millis(600));
    let seen = events.try_recv();
    assert!(seen.is_err(), "événement inattendu : {seen:?}");
}

#[test]
#[ignore = "demande un serveur X"]
fn the_desktop_functions_work_on_an_x_server() {
    let (sender, events) = channel();
    let desktop = Desktop::start(Box::new(move |event| {
        let _ = sender.send(event);
    }))
    .unwrap();
    let settings = DesktopSettings {
        // Alt+Maj+V et Super+Espace.
        clipboard: Some(vec![0x38, 0x2A, 0x2F]),
        launcher: Some(vec![0x15B, 0x39]),
        images: true,
    };
    assert_eq!(desktop.configure(&settings), []);

    // Raccourcis, aussi avec le verrouillage des majuscules.
    run("xdotool", &["key", "alt+shift+v"]);
    assert!(matches!(
        next(&events),
        DesktopEvent::Shortcut {
            shortcut: Shortcut::Clipboard,
            ..
        }
    ));
    run("xdotool", &["key", "Caps_Lock", "super+space", "Caps_Lock"]);
    assert!(matches!(
        next(&events),
        DesktopEvent::Shortcut {
            shortcut: Shortcut::Launcher,
            ..
        }
    ));
    run("xdotool", &["key", "alt+v"]);
    silence(&events);
    // Reprendre les réglages ne perd pas les raccourcis.
    assert_eq!(desktop.configure(&settings), []);
    run("xdotool", &["key", "alt+shift+v"]);
    assert!(matches!(next(&events), DesktopEvent::Shortcut { .. }));

    // Copies faites par un autre programme.
    offer("UTF8_STRING", "bonjour é".as_bytes());
    match next(&events) {
        DesktopEvent::Copied { text, files, .. } => {
            assert_eq!(text, "bonjour é");
            assert!(files.is_empty());
        }
        other => panic!("{other:?}"),
    }
    let points = [255, 0, 0, 255, 0, 255, 0, 128];
    let png = lb_core::picture::rgba_to_png(2, 1, &points).unwrap().data;
    offer("image/png", &png);
    match next(&events) {
        DesktopEvent::Copied {
            picture: Some(lb_linux::Picture::Png(found)),
            ..
        } => assert_eq!(
            lb_core::picture::png_to_rgba(&found).unwrap().2,
            points.to_vec()
        ),
        other => panic!("{other:?}"),
    }
    offer("text/uri-list", b"file:///etc/hostname\r\n");
    match next(&events) {
        DesktopEvent::Copied { files, .. } => assert_eq!(files, ["/etc/hostname"]),
        other => panic!("{other:?}"),
    }

    // Un mot de passe marqué par son gestionnaire n'est pas retenu.
    let mut secrets = arboard::Clipboard::new().unwrap();
    secrets
        .set()
        .exclude_from_history()
        .text("mot de passe")
        .unwrap();
    silence(&events);

    // Nos copies, relues par un autre programme.
    assert!(desktop.copy(Content::Text("recollé")));
    assert_eq!(clipboard("UTF8_STRING"), "recollé".as_bytes());
    assert!(desktop.copy(Content::Image {
        png: &png,
        dib: &[]
    }));
    let copied = clipboard("image/png");
    assert_eq!(
        lb_core::picture::png_to_rgba(&copied).unwrap().2,
        points.to_vec()
    );
    assert!(desktop.copy(Content::Files(&["/etc/hostname".into()])));
    let list = String::from_utf8(clipboard("text/uri-list")).unwrap();
    assert!(list.contains("file:///etc/hostname"), "{list}");

    // Plus de surveillance une fois la fonction coupée. On écarte d'abord ce
    // que nos propres copies ont signalé.
    std::thread::sleep(Duration::from_millis(600));
    while events.try_recv().is_ok() {}
    desktop.configure(&DesktopSettings::default());
    offer("UTF8_STRING", b"apres");
    silence(&events);
    run("xdotool", &["key", "alt+shift+v"]);
    silence(&events);

    pasting_goes_to_the_given_window();

    // Écran, disposition et Corbeille.
    let (_, _, left, top, right, bottom) = lb_linux::cursor_area();
    assert!(right - left > 600 && bottom - top > 400, "{right} {bottom}");
    assert_eq!(lb_linux::key_chars(&[0x2F]), [(0x2F, 'v')]);
    let file = std::path::PathBuf::from(std::env::var("HOME").unwrap())
        .join(format!("lb-essai-{}.txt", std::process::id()));
    std::fs::write(&file, "x").unwrap();
    assert_eq!(lb_linux::recycle(&file), Ok(()));
    assert!(!file.exists());
    assert!(lb_linux::recycle(&file).is_err());
}

/// Une fenêtre à nous reçoit-elle Ctrl+V ?
fn pasting_goes_to_the_given_window() {
    let (connection, screen) = x11rb::connect(None).unwrap();
    let root = connection.setup().roots[screen].root;
    let window = connection.generate_id().unwrap();
    connection
        .create_window(
            COPY_DEPTH_FROM_PARENT,
            window,
            root,
            0,
            0,
            200,
            100,
            0,
            WindowClass::INPUT_OUTPUT,
            COPY_FROM_PARENT,
            &CreateWindowAux::new().event_mask(EventMask::KEY_PRESS),
        )
        .unwrap();
    connection.map_window(window).unwrap();
    connection.flush().unwrap();
    std::thread::sleep(Duration::from_millis(500));

    lb_linux::paste_into(window as isize);
    let deadline = Instant::now() + PATIENCE;
    while Instant::now() < deadline {
        match connection.poll_for_event().unwrap() {
            Some(Event::KeyPress(key)) if u16::from(key.state & KeyButMask::CONTROL) != 0 => {
                return;
            }
            Some(_) => {}
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    }
    panic!("Ctrl+V jamais reçu");
}
