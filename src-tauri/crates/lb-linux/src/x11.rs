//! Le peu de X11 dont little-box a besoin : fenêtres d'applications, demandes au
//! gestionnaire de fenêtres et disposition du clavier.

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ClientMessageEvent, ConnectionExt, EventMask, Window,
};
use x11rb::rust_connection::RustConnection;

pub(crate) struct Display {
    pub connection: RustConnection,
    pub root: Window,
}

impl Display {
    /// `None` sans serveur X (ni XWayland).
    pub fn open() -> Option<Self> {
        let (connection, screen) = x11rb::connect(None).ok()?;
        let root = connection.setup().roots.get(screen)?.root;
        Some(Self { connection, root })
    }

    pub fn atom(&self, name: &str) -> Option<Atom> {
        let cookie = self.connection.intern_atom(false, name.as_bytes()).ok()?;
        Some(cookie.reply().ok()?.atom)
    }

    pub fn atom_name(&self, atom: Atom) -> Option<String> {
        let reply = self.connection.get_atom_name(atom).ok()?.reply().ok()?;
        Some(String::from_utf8_lossy(&reply.name).into_owned())
    }

    /// Valeurs sur 32 bits d'une propriété de fenêtre.
    pub fn values(&self, window: Window, property: &str) -> Vec<u32> {
        let Some(property) = self.atom(property) else {
            return Vec::new();
        };
        self.connection
            .get_property(false, window, property, AtomEnum::ANY, 0, 4096)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .and_then(|reply| reply.value32().map(Iterator::collect))
            .unwrap_or_default()
    }

    pub fn active_window(&self) -> Window {
        self.values(self.root, "_NET_ACTIVE_WINDOW")
            .first()
            .copied()
            .unwrap_or(0)
    }

    /// Fenêtres d'applications, de la plus basse à la plus haute, sans les
    /// barres ni le fond du bureau.
    pub fn windows(&self) -> Vec<Window> {
        let mut windows = self.values(self.root, "_NET_CLIENT_LIST_STACKING");
        if windows.is_empty() {
            windows = self.values(self.root, "_NET_CLIENT_LIST");
        }
        let parts: Vec<Atom> = ["_NET_WM_WINDOW_TYPE_DOCK", "_NET_WM_WINDOW_TYPE_DESKTOP"]
            .iter()
            .filter_map(|name| self.atom(name))
            .collect();
        windows.retain(|&window| {
            self.values(window, "_NET_WM_WINDOW_TYPE")
                .iter()
                .all(|kind| !parts.contains(kind))
        });
        windows
    }

    pub fn title(&self, window: Window) -> String {
        let Some(property) = self.atom("_NET_WM_NAME") else {
            return String::new();
        };
        self.connection
            .get_property(false, window, property, AtomEnum::ANY, 0, 256)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .map(|reply| String::from_utf8_lossy(&reply.value).into_owned())
            .unwrap_or_default()
    }

    pub fn window_pid(&self, window: Window) -> u32 {
        self.values(window, "_NET_WM_PID")
            .first()
            .copied()
            .unwrap_or(0)
    }

    /// Demande au gestionnaire de fenêtres d'agir (activer, fermer).
    pub fn ask(&self, window: Window, message: &str, data: [u32; 5]) -> bool {
        let Some(kind) = self.atom(message) else {
            return false;
        };
        let event = ClientMessageEvent::new(32, window, kind, data);
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        self.connection
            .send_event(false, self.root, mask, event)
            .is_ok()
            && self.connection.flush().is_ok()
    }

    /// Symboles de chaque code de touche, selon la disposition active.
    pub fn keys(&self) -> Vec<(u8, Vec<u32>)> {
        let setup = self.connection.setup();
        let (first, last) = (setup.min_keycode, setup.max_keycode);
        let Some(reply) = self
            .connection
            .get_keyboard_mapping(first, last - first + 1)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
        else {
            return Vec::new();
        };
        let step = usize::from(reply.keysyms_per_keycode).max(1);
        reply
            .keysyms
            .chunks(step)
            .zip(first..=last)
            .map(|(symbols, code)| (code, symbols.to_vec()))
            .collect()
    }

    /// Première touche qui donne ce symbole.
    pub fn keycode_of(&self, symbol: u32) -> Option<u8> {
        self.keys()
            .into_iter()
            .find(|(_, symbols)| symbols.first() == Some(&symbol))
            .map(|(code, _)| code)
    }
}
