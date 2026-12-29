//! Notification area icon.

use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use lb_core::config::Config;

use crate::i18n;
use crate::memory::{self, MemoryState};
use crate::settings::{self, AppState};
use crate::{gate, status};

/// Entries to retranslate or to check when the settings change.
struct Items {
    settings: MenuItem<Wry>,
    accents: CheckMenuItem<Wry>,
    /// Emergency switch if a rule gets in the way of typing.
    remap: CheckMenuItem<Wry>,
    /// Quick switch before typing something private.
    key_display: CheckMenuItem<Wry>,
    /// Emergency switch if an abbreviation gets in the way of typing.
    snippets: CheckMenuItem<Wry>,
    hot_coffee: CheckMenuItem<Wry>,
    profile: CheckMenuItem<Wry>,
    resume: MenuItem<Wry>,
    quit: MenuItem<Wry>,
}

/// From the menu, the profile spares the application in use. On Wayland, this
/// requires compositor IPC (Hyprland or Sway); otherwise the profile is
/// triggered from the window.
fn knows_foreground() -> bool {
    #[cfg(target_os = "linux")]
    return crate::desktop::knows_foreground();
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
    let key_display = CheckMenuItem::with_id(
        app,
        "keydisplay",
        text.key_display,
        true,
        config.key_display.enabled,
        None::<&str>,
    )?;
    let snippets = CheckMenuItem::with_id(
        app,
        "snippets",
        text.snippets,
        true,
        config.snippets.enabled,
        None::<&str>,
    )?;
    let hot_coffee = CheckMenuItem::with_id(
        app,
        "hotcoffee",
        text.hot_coffee,
        true,
        config.hot_coffee.enabled,
        None::<&str>,
    )?;
    let profile = CheckMenuItem::with_id(app, "profile", text.profile, false, false, None::<&str>)?;
    let resume = MenuItem::with_id(app, "resume", text.resume, false, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", text.quit, true, None::<&str>)?;
    let above = PredefinedMenuItem::separator(app)?;
    let below = PredefinedMenuItem::separator(app)?;
    let mut entries: Vec<&dyn IsMenuItem<Wry>> = vec![&open];
    // Show keyboard module toggles whenever the keyboard engine is active.
    if cfg!(windows) || app.state::<AppState>().has_keyboard() {
        entries.extend([
            &accents as &dyn IsMenuItem<Wry>,
            &remap,
            &key_display,
            &snippets,
        ]);
    }
    entries.push(&hot_coffee);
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
        key_display,
        snippets,
        hot_coffee,
        profile,
        resume,
        quit,
    });
    refresh(app, &config);

    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("little-box")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            // A menu opened before the suspension may still be clicked.
            id if gate::suspended() && id != "quit" => status::open(app),
            "settings" => settings::open(app),
            "accents" => settings::change(app, |c| c.accents.enabled = !c.accents.enabled),
            "remap" => settings::change(app, |c| c.remap.enabled = !c.remap.enabled),
            "keydisplay" => {
                settings::change(app, |c| c.key_display.enabled = !c.key_display.enabled)
            }
            "snippets" => settings::change(app, |c| c.snippets.enabled = !c.snippets.enabled),
            "hotcoffee" => settings::change(app, |c| c.hot_coffee.enabled = !c.hot_coffee.enabled),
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
    let _ = items.key_display.set_text(text.key_display);
    let _ = items.key_display.set_checked(config.key_display.enabled);
    let _ = items.snippets.set_text(text.snippets);
    let _ = items.snippets.set_checked(config.snippets.enabled);
    let _ = items.hot_coffee.set_text(text.hot_coffee);
    let _ = items.hot_coffee.set_checked(config.hot_coffee.enabled);
    let _ = items.quit.set_text(text.quit);
    let usable = !gate::suspended();
    let _ = items.settings.set_enabled(usable);
    for (item, module) in [
        (&items.accents, "accents"),
        (&items.remap, "remap"),
        (&items.key_display, "keydisplay"),
        (&items.snippets, "snippets"),
        (&items.hot_coffee, "hotcoffee"),
    ] {
        let hidden = gate::is_hidden(module);
        let _ = item.set_enabled(usable && !hidden);
        if hidden {
            let _ = item.set_checked(false);
        }
    }
    refresh_memory(app);
}

/// Profile usable only if it contains something.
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
    let usable = !gate::suspended() && !gate::is_hidden("memory");
    let _ = items.profile.set_enabled(usable && (active || chosen));
    let _ = items.resume.set_text(text.resume);
    let _ = items.resume.set_enabled(usable && changed);
}
