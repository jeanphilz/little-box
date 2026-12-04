//! Icône de la zone de notification.

use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use lb_core::config::Config;

use crate::i18n;
use crate::memory::{self, MemoryState};
use crate::settings::{self, AppState};

/// Entrées à retraduire ou à cocher quand les réglages changent.
struct Items {
    settings: MenuItem<Wry>,
    accents: CheckMenuItem<Wry>,
    /// Interrupteur de secours si une règle gêne la frappe.
    remap: CheckMenuItem<Wry>,
    profile: CheckMenuItem<Wry>,
    resume: MenuItem<Wry>,
    quit: MenuItem<Wry>,
}

/// Depuis le menu, le profil épargne l'application utilisée. Sous Wayland on
/// ne peut pas la connaître : il se déclenche alors depuis la fenêtre.
fn knows_foreground() -> bool {
    #[cfg(target_os = "linux")]
    return !crate::desktop::is_wayland();
    #[cfg(not(target_os = "linux"))]
    true
}

pub fn build(app: &AppHandle) -> tauri::Result<()> {
    let config = app.state::<AppState>().config();
    let text = i18n::strings(&config);
    let open = MenuItem::with_id(app, "settings", text.settings, true, None::<&str>)?;
    let accents = CheckMenuItem::with_id(
        app,
        "accents",
        text.accents,
        true,
        config.accents.enabled,
        None::<&str>,
    )?;
    let remap = CheckMenuItem::with_id(
        app,
        "remap",
        text.remap,
        true,
        config.remap.enabled,
        None::<&str>,
    )?;
    let profile = CheckMenuItem::with_id(app, "profile", text.profile, false, false, None::<&str>)?;
    let resume = MenuItem::with_id(app, "resume", text.resume, false, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", text.quit, true, None::<&str>)?;
    let above = PredefinedMenuItem::separator(app)?;
    let below = PredefinedMenuItem::separator(app)?;
    let mut entries: Vec<&dyn IsMenuItem<Wry>> = vec![&open];
    // Les modules clavier n'existent que sous Windows.
    if cfg!(windows) {
        entries.extend([&accents as &dyn IsMenuItem<Wry>, &remap]);
    }
    entries.push(&above);
    if knows_foreground() {
        entries.push(&profile);
    }
    entries.extend([&resume as &dyn IsMenuItem<Wry>, &below, &quit]);
    let menu = Menu::with_items(app, &entries)?;
    app.manage(Items {
        settings: open,
        accents,
        remap,
        profile,
        resume,
        quit,
    });
    refresh_memory(app);

    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("little-box")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "settings" => settings::open(app),
            "accents" => settings::change(app, |c| c.accents.enabled = !c.accents.enabled),
            "remap" => settings::change(app, |c| c.remap.enabled = !c.remap.enabled),
            "profile" => memory::toggle_profile(app),
            "resume" => memory::resume_from_menu(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                settings::open(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

pub fn refresh(app: &AppHandle, config: &Config) {
    let Some(items) = app.try_state::<Items>() else {
        return;
    };
    let text = i18n::strings(config);
    let _ = items.settings.set_text(text.settings);
    let _ = items.accents.set_text(text.accents);
    let _ = items.accents.set_checked(config.accents.enabled);
    let _ = items.remap.set_text(text.remap);
    let _ = items.remap.set_checked(config.remap.enabled);
    let _ = items.quit.set_text(text.quit);
    refresh_memory(app);
}

/// Profil utilisable seulement s'il contient quelque chose.
pub fn refresh_memory(app: &AppHandle) {
    let (Some(items), Some(state), Some(settings)) = (
        app.try_state::<Items>(),
        app.try_state::<MemoryState>(),
        app.try_state::<AppState>(),
    ) else {
        return;
    };
    let config = settings.config();
    let text = i18n::strings(&config);
    let (changed, active) = state.summary();
    let chosen = !config.memory.apps.is_empty() || !config.memory.services.is_empty();
    let _ = items.profile.set_text(text.profile);
    let _ = items.profile.set_checked(active);
    let _ = items.profile.set_enabled(active || chosen);
    let _ = items.resume.set_text(text.resume);
    let _ = items.resume.set_enabled(changed);
}
