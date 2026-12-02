//! The settings the backend reads from general-settings.yaml, and what happens when the file
//! has mistakes in it

use crate::general_settings::{GeneralSettings, DEFAULT_MAX_WINDOW_WIDTH, MIN_WINDOW_WIDTH};

fn parse(yaml: &str) -> GeneralSettings {
    serde_yaml::from_str(yaml).unwrap()
}

mod parsing {
    use super::*;

    #[test]
    fn reads_every_setting_the_backend_uses() {
        let settings = parse(
            r#"
startMinimised: true
alwaysOnTop: true
globalShortcut: "Ctrl+Space"
runAtStartup: true
maxWindowWidth: 900
reshowInCenter: true
"#,
        );

        assert_eq!(
            settings,
            GeneralSettings {
                start_minimised: true,
                always_on_top: true,
                global_shortcut: Some("Ctrl+Space".to_string()),
                run_at_startup: true,
                max_window_width: 900.0,
                reshow_in_center: true,
            }
        );
    }

    /// The settings file a new install starts with must load on every platform
    #[test]
    fn every_platforms_default_settings_file_loads() {
        for (yaml, shortcut) in [
            (
                include_str!("../data/default-general-settings-macos.yaml"),
                "Option+Space",
            ),
            (
                include_str!("../data/default-general-settings-win.yaml"),
                "Alt+Space",
            ),
            (
                include_str!("../data/default-general-settings-linux.yaml"),
                "Alt+Space",
            ),
        ] {
            let settings = parse(yaml);
            assert_eq!(settings.global_shortcut.as_deref(), Some(shortcut));
            assert!(!settings.start_minimised);
            assert!(!settings.reshow_in_center);
            assert_eq!(settings.max_window_width, DEFAULT_MAX_WINDOW_WIDTH);
        }
    }

    #[test]
    fn settings_that_arent_in_the_file_get_their_defaults() {
        assert_eq!(
            parse("alwaysOnTop: true"),
            GeneralSettings {
                always_on_top: true,
                ..GeneralSettings::default()
            }
        );
        assert_eq!(parse("{}"), GeneralSettings::default());
    }

    #[test]
    fn an_empty_file_gives_the_defaults() {
        assert_eq!(parse(""), GeneralSettings::default());
    }

    #[test]
    fn keys_are_camel_case_so_snake_case_ones_are_ignored() {
        assert!(!parse("start_minimised: true").start_minimised);
        assert!(parse("startMinimised: true").start_minimised);
    }

    #[test]
    fn global_shortcut_is_read_with_or_without_quotes_and_can_be_null() {
        let shortcut = |yaml: &str| parse(yaml).global_shortcut;
        assert_eq!(
            shortcut(r#"globalShortcut: "Alt+Space""#).as_deref(),
            Some("Alt+Space")
        );
        assert_eq!(
            shortcut("globalShortcut: Alt+Space").as_deref(),
            Some("Alt+Space")
        );
        assert_eq!(
            shortcut(r#"globalShortcut: "Ctrl+Shift+#""#).as_deref(),
            Some("Ctrl+Shift+#")
        );
        assert_eq!(shortcut("globalShortcut: null"), None);
        assert_eq!(shortcut("globalShortcut: ~"), None);
    }
}

/// The backend only uses a few settings. A bad value in a key only the frontend uses used to
/// stop it reading the file, which crashed dynio at launch.
mod frontend_only_keys {
    use super::*;

    #[test]
    fn a_bad_value_in_a_frontend_only_key_doesnt_stop_the_backend_reading_its_own() {
        let yaml = "darkMode: yes\ninputFontSize: big\nlightTheme: [1, 2]\nmaxWindowWidth: 900\nalwaysOnTop: true";

        let settings = parse(yaml);

        assert_eq!(settings.max_window_width, 900.0);
        assert!(settings.always_on_top);
    }

    /// These used to be tests that a bad darkMode or inputFontSize made the whole file fail
    #[test]
    fn dark_mode_and_font_size_of_any_shape_are_ignored() {
        for yaml in [
            "darkMode: yes",
            "darkMode: no",
            "darkMode: [1, 2, 3]",
            "inputFontSize: \"not a number\"",
        ] {
            assert_eq!(parse(yaml), GeneralSettings::default(), "{yaml}");
        }
    }

    #[test]
    fn a_full_frontend_settings_file_loads() {
        let settings = parse(
            r#"
darkMode: auto
lightTheme: dusty-peach-inverted
darkTheme: dark-peach
inputFontSize: 1.3
defaultCommand: find
firstLaunch: true
hideOnLostFocus: false
reshowInCenter: true
"#,
        );

        assert!(settings.reshow_in_center);
    }
}

/// Loading the file at startup, where nothing may stop dynio from starting
mod loading {
    use super::super::*;
    use crate::general_settings::{GeneralSettings, DEFAULT_MAX_WINDOW_WIDTH, MIN_WINDOW_WIDTH};

    fn load(yaml: &str) -> GeneralSettings {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("general-settings.yaml"), yaml).unwrap();
        load_general_settings(dir.path())
    }

    #[test]
    fn a_file_that_isnt_yaml_gives_the_defaults() {
        assert_eq!(load("maxWindowWidth: [\n  : :"), GeneralSettings::default());
    }

    #[test]
    fn a_wrong_type_in_a_backend_setting_gives_the_defaults() {
        assert_eq!(
            load("startMinimised: [1]\nalwaysOnTop: true"),
            GeneralSettings::default()
        );
    }

    #[test]
    fn a_missing_file_gives_the_defaults() {
        let dir = tempfile::tempdir().unwrap();

        assert_eq!(
            load_general_settings(dir.path()),
            GeneralSettings::default()
        );
    }

    #[test]
    fn a_good_file_is_read() {
        assert_eq!(load("maxWindowWidth: 900").max_window_width, 900.0);
    }

    /// 0 or a negative width used to reach the window sizing and make a window with no size
    #[test]
    fn a_width_that_wouldnt_give_a_usable_window_is_replaced() {
        assert_eq!(load("maxWindowWidth: 0").max_window_width, MIN_WINDOW_WIDTH);
        assert_eq!(
            load("maxWindowWidth: -5").max_window_width,
            MIN_WINDOW_WIDTH
        );
        assert_eq!(
            load("maxWindowWidth: 120").max_window_width,
            MIN_WINDOW_WIDTH
        );
        assert_eq!(
            load("maxWindowWidth: .nan").max_window_width,
            DEFAULT_MAX_WINDOW_WIDTH
        );
        assert_eq!(
            load("maxWindowWidth: .inf").max_window_width,
            DEFAULT_MAX_WINDOW_WIDTH
        );
    }

    #[test]
    fn the_defaults_are_written_once_and_load() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("cmd-config.yaml"), "kept: as it is\n").unwrap();

        setup_default_files(dir.path());
        let settings = load_general_settings(dir.path());

        assert!(settings.global_shortcut.is_some());
        // An existing file isn't replaced
        assert_eq!(
            std::fs::read_to_string(dir.path().join("cmd-config.yaml")).unwrap(),
            "kept: as it is\n"
        );
        assert!(dir.path().join("general-settings-schema.json").exists());
    }
}

#[cfg(desktop)]
mod shortcut {
    use super::super::*;

    #[test]
    fn a_shortcut_that_cant_be_read_gives_the_platforms_default() {
        assert_eq!(parse_shortcut(Some("Option+Spce")), parse_shortcut(None));
    }

    #[test]
    fn the_setting_is_used_when_it_can_be_read() {
        assert_eq!(
            parse_shortcut(Some("Ctrl+Shift+K")),
            "Ctrl+Shift+K".parse().unwrap()
        );
    }

    #[test]
    fn every_platforms_default_shortcut_can_be_read() {
        for shortcut in ["Option+Space", "Alt+Space"] {
            assert!(
                shortcut
                    .parse::<tauri_plugin_global_shortcut::Shortcut>()
                    .is_ok(),
                "{shortcut}"
            );
        }
    }
}

#[test]
fn usable_width_keeps_a_sensible_one() {
    assert_eq!(crate::general_settings::usable_window_width(900.0), 900.0);
    assert_eq!(
        crate::general_settings::usable_window_width(MIN_WINDOW_WIDTH),
        MIN_WINDOW_WIDTH
    );
}
