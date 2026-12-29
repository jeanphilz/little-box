use std::collections::HashSet;

use lb_core::accents::{AccentMachine, KeyEvent, KeyKind, VariantTable};
use lb_core::calc;
use lb_core::config::{
    ACCENT_COLORS, CONFIG_VERSION, Config, DISPLAY_POSITIONS, MAX_AUTO_HIDE_SECS, MAX_DISPLAY_SECS,
    MAX_HOLD_MS, MAX_POPUP_SCALE, MAX_REMAP_KEYS, MAX_UI_SCALE, MIN_AUTO_HIDE_SECS,
    MIN_DISPLAY_SECS, MIN_HOLD_MS, MIN_POPUP_SCALE, MIN_UI_SCALE, PALETTES, RemapRule,
};
use lb_core::{keys, locale, picture, remap::Remapper, shortcut::Combo, sounds};
use proptest::prelude::*;

fn arb_key_kind() -> impl Strategy<Value = KeyKind> {
    prop_oneof![
        (1u8..=9u8).prop_map(KeyKind::Digit),
        Just(KeyKind::Left),
        Just(KeyKind::Right),
        Just(KeyKind::Enter),
        Just(KeyKind::Escape),
        Just(KeyKind::Shift),
        Just(KeyKind::Modifier),
        Just(KeyKind::Dead),
        Just(KeyKind::Other),
    ]
}

proptest! {
    #[test]
    fn calc_never_panics_on_arbitrary_or_deeply_nested_input(
        expr in "\\PC{0,128}",
        depth in 0usize..128usize,
    ) {
        let _ = calc::evaluate(&expr);
        let nested = format!("{}1+1{}", "(".repeat(depth), ")".repeat(depth));
        let out = calc::evaluate(&nested);
        if depth <= 62 {
            prop_assert_eq!(out.as_deref(), Some("2"));
        } else {
            prop_assert!(out.is_none() || out.as_deref() == Some("2"));
        }
    }

    #[test]
    fn config_sanitized_always_enforces_bounds_and_invariants(
        language in ".*",
        palette in ".*",
        accent in ".*",
        ui_scale in any::<u32>(),
        hold_ms in any::<u32>(),
        auto_hide_secs in any::<u32>(),
        popup_scale in any::<u32>(),
        volume in any::<u32>(),
        sound_name in ".*",
        max_items in any::<u32>(),
        position in ".*",
        display_scale in any::<u32>(),
        duration_secs in any::<u32>(),
        clipboard_hotkey in prop::collection::vec(any::<u32>(), 0..6),
        launcher_hotkey in prop::collection::vec(any::<u32>(), 0..6),
        rules in prop::collection::vec(
            (any::<u32>(), prop::collection::vec(any::<u32>(), 0..8)),
            0..12
        ),
        apps in prop::collection::vec(".*", 0..10),
    ) {
        let mut cfg = Config {
            version: 999,
            ..Config::default()
        };
        cfg.general.language = language;
        cfg.general.palette = palette;
        cfg.general.accent = accent;
        cfg.general.ui_scale = ui_scale;
        cfg.accents.hold_ms = hold_ms;
        cfg.accents.auto_hide_secs = auto_hide_secs;
        cfg.accents.popup_scale = popup_scale;
        cfg.accents.excluded_apps = apps.clone();
        cfg.sound.volume = volume;
        cfg.sound.sound = sound_name;
        cfg.sound.excluded_apps = apps;
        cfg.clipboard.max_items = max_items;
        cfg.clipboard.hotkey = clipboard_hotkey;
        cfg.launcher.hotkey = launcher_hotkey;
        cfg.key_display.position = position;
        cfg.key_display.scale = display_scale;
        cfg.key_display.duration_secs = duration_secs;
        cfg.remap.rules = rules
            .into_iter()
            .map(|(from, to)| RemapRule { from, to })
            .collect();

        let clean = cfg.sanitized();
        prop_assert_eq!(clean.version, CONFIG_VERSION);
        prop_assert!(
            clean.general.language == locale::AUTO
                || locale::SUPPORTED.contains(&clean.general.language.as_str())
        );
        prop_assert!(PALETTES.contains(&clean.general.palette.as_str()));
        prop_assert!(ACCENT_COLORS.contains(&clean.general.accent.as_str()));
        prop_assert!((MIN_UI_SCALE..=MAX_UI_SCALE).contains(&clean.general.ui_scale));
        prop_assert!((MIN_HOLD_MS..=MAX_HOLD_MS).contains(&clean.accents.hold_ms));
        prop_assert!((MIN_AUTO_HIDE_SECS..=MAX_AUTO_HIDE_SECS).contains(&clean.accents.auto_hide_secs));
        prop_assert!((MIN_POPUP_SCALE..=MAX_POPUP_SCALE).contains(&clean.accents.popup_scale));
        prop_assert!(clean.sound.volume <= 100);
        prop_assert!(sounds::exists(&clean.sound.sound));
        prop_assert!((5..=200).contains(&clean.clipboard.max_items));
        prop_assert!(keys::is_hotkey(&clean.clipboard.hotkey));
        prop_assert!(keys::is_hotkey(&clean.launcher.hotkey));
        prop_assert!(DISPLAY_POSITIONS.contains(&clean.key_display.position.as_str()));
        prop_assert!((MIN_POPUP_SCALE..=MAX_POPUP_SCALE).contains(&clean.key_display.scale));
        prop_assert!((MIN_DISPLAY_SECS..=MAX_DISPLAY_SECS).contains(&clean.key_display.duration_secs));

        let mut seen_from = HashSet::new();
        for rule in &clean.remap.rules {
            prop_assert_ne!(rule.from, 0);
            prop_assert_ne!(rule.to.as_slice(), &[rule.from]);
            prop_assert!(rule.to.len() <= MAX_REMAP_KEYS);
            prop_assert!(!rule.to.contains(&0));
            prop_assert!(seen_from.insert(rule.from));
        }

        let unique_apps: HashSet<_> = clean.accents.excluded_apps.iter().collect();
        prop_assert_eq!(unique_apps.len(), clean.accents.excluded_apps.len());
        for app in &clean.accents.excluded_apps {
            prop_assert!(!app.is_empty());
            prop_assert_eq!(app, &app.trim().to_lowercase());
        }
    }

    #[test]
    fn picture_decoders_never_panic_on_malformed_bytes(
        bytes in prop::collection::vec(any::<u8>(), 0..512),
    ) {
        let _ = picture::dib_to_png(&bytes);
        let _ = picture::png_to_rgba(&bytes);
        let _ = picture::png_to_dib(&bytes);
        let _ = picture::png_size(&bytes);
        let _ = picture::trim_png(&bytes);
    }

    #[test]
    fn accent_machine_stays_consistent_under_arbitrary_event_streams(
        ops in prop::collection::vec(
            (0u32..40u32, any::<bool>(), arb_key_kind(), prop::option::of(prop::sample::select(vec!['a', 'e', 'o', 'x', '1'])), any::<bool>(), 0u8..5u8),
            0..80
        ),
    ) {
        let table = VariantTable::new(&["fr", "ext"]);
        let mut machine = AccentMachine::new(table, 300).with_auto_hide(Some(1000));
        let mut last_gen = 0u64;

        for (code, pressed, kind, ch, shortcut, action) in ops {
            match action {
                0 => {
                    let out = machine.key(
                        KeyEvent {
                            code,
                            pressed,
                            kind,
                            ch,
                            shortcut,
                        },
                        || true,
                    );
                    for effect in out.effects {
                        if let lb_core::accents::Effect::StartTimer { generation, .. } = effect {
                            last_gen = generation;
                        }
                    }
                }
                1 => {
                    let _ = machine.timeout(last_gen);
                }
                2 => {
                    let _ = machine.touch();
                }
                3 => {
                    let _ = machine.click((code % 6) as usize);
                }
                _ => {
                    let _ = machine.cancel();
                    prop_assert!(!machine.is_active());
                }
            }
        }

        let _ = machine.cancel();
        prop_assert!(!machine.is_active());
    }

    #[test]
    fn remapper_never_panics_and_releases_cleanly(
        rules in prop::collection::vec(
            (1u32..64u32, prop::collection::vec(1u32..64u32, 0..4)),
            0..8
        ),
        events in prop::collection::vec((1u32..64u32, any::<bool>()), 0..64),
    ) {
        let remap_rules: Vec<RemapRule> = rules
            .into_iter()
            .map(|(from, to)| RemapRule { from, to })
            .collect();
        let mut remapper = Remapper::new(&remap_rules);

        for (key, pressed) in events {
            let _ = remapper.key(key, pressed);
        }

        let released = remapper.release_all();
        prop_assert!(released.iter().all(|stroke| !stroke.pressed));
        prop_assert!(remapper.release_all().is_empty());
    }

    #[test]
    fn combo_parse_agrees_with_is_hotkey(ids in prop::collection::vec(any::<u32>(), 0..8)) {
        let expected = keys::is_hotkey(&ids) || ids == keys::LONE_WIN;
        prop_assert_eq!(Combo::parse(&ids).is_some(), expected);
    }
}
