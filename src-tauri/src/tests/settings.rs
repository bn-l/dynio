//! Tests for settings loading functionality.
//!
//! Tests the `GeneralSettings` struct parsing, default values, and error handling
//! for YAML configuration files.

use crate::general_settings::{DarkMode, GeneralSettings};

/// Tests for GeneralSettings YAML parsing.
mod general_settings_parsing {
    use super::*;

    #[test]
    fn parses_complete_yaml() {
        let yaml = r#"
darkMode: true
defaultCommand: "myCommand"
firstLaunch: true
startMinimised: true
inputFontSize: 2.5
alwaysOnTop: true
globalShortcut: "Ctrl+Space"
"#;
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(settings.dark_mode, DarkMode::On);
        assert_eq!(settings.default_command, Some("myCommand".to_string()));
        assert_eq!(settings.first_launch, Some(true));
        assert!(settings.start_minimised);
        assert_eq!(settings.input_font_size, 2.5);
        assert!(settings.always_on_top);
        assert_eq!(settings.global_shortcut, Some("Ctrl+Space".to_string()));
    }

    #[test]
    fn parses_reshow_in_center_camel_case_yaml() {
        let yaml = r#"
reshowInCenter: true
"#;
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert!(settings.reshow_in_center);
    }

    /// Only the frontend reads the theme settings. The backend must still load a settings file
    /// that has them, and keep the settings it does read.
    #[test]
    fn theme_settings_do_not_stop_the_backend_reading_settings() {
        let yaml = r#"
darkMode: true
lightTheme: dusty-peach-inverted
darkTheme: dark-peach
inputFontSize: 1.3
"#;
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(settings.dark_mode, DarkMode::On);
        assert_eq!(settings.input_font_size, 1.3);
    }

    /// The settings file a new install starts with must load on every platform.
    #[test]
    fn every_platforms_default_settings_file_parses() {
        for yaml in [
            include_str!("../data/default-general-settings-macos.yaml"),
            include_str!("../data/default-general-settings-win.yaml"),
            include_str!("../data/default-general-settings-linux.yaml"),
        ] {
            let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
            assert_eq!(settings.dark_mode, DarkMode::Off);
            assert_eq!(settings.input_font_size, 1.5);
        }
    }

    #[test]
    fn parses_minimal_yaml() {
        let yaml = "{}";
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        // All fields should use defaults
        assert_eq!(settings.dark_mode, DarkMode::Off);
        assert!(settings.default_command.is_none());
        assert!(settings.first_launch.is_none());
        assert!(!settings.start_minimised);
        assert_eq!(settings.input_font_size, 1.5); // default
        assert!(!settings.always_on_top);
        assert!(settings.global_shortcut.is_none());
        assert!(!settings.reshow_in_center);
    }

    #[test]
    fn parses_empty_string_yaml() {
        let yaml = "";
        // Empty string in serde_yaml is treated as an empty document
        // which gets deserialized using defaults for all fields
        let result: Result<GeneralSettings, _> = serde_yaml::from_str(yaml);
        // serde_yaml actually allows this by using defaults
        assert!(result.is_ok());
        let settings = result.unwrap();
        // All fields should have their default values
        assert_eq!(settings.dark_mode, DarkMode::Off);
    }

    #[test]
    fn parses_partial_yaml_with_defaults() {
        let yaml = r#"
darkMode: true
alwaysOnTop: true
"#;
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(settings.dark_mode, DarkMode::On);
        assert!(settings.always_on_top);
        // Other fields use defaults
        assert!(!settings.start_minimised);
        assert_eq!(settings.input_font_size, 1.5);
        assert!(settings.global_shortcut.is_none());
    }
}

/// Tests for default values.
mod default_values {
    use super::*;

    #[test]
    fn dark_mode_defaults_to_false() {
        let yaml = "{}";
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(settings.dark_mode, DarkMode::Off);
    }

    #[test]
    fn start_minimised_defaults_to_false() {
        let yaml = "{}";
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert!(!settings.start_minimised);
    }

    #[test]
    fn input_font_size_defaults_to_1_5() {
        let yaml = "{}";
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(settings.input_font_size, 1.5);
    }

    #[test]
    fn always_on_top_defaults_to_false() {
        let yaml = "{}";
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert!(!settings.always_on_top);
    }

    #[test]
    fn default_command_defaults_to_none() {
        let yaml = "{}";
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert!(settings.default_command.is_none());
    }

    #[test]
    fn first_launch_defaults_to_none() {
        let yaml = "{}";
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert!(settings.first_launch.is_none());
    }

    #[test]
    fn global_shortcut_defaults_to_none() {
        let yaml = "{}";
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert!(settings.global_shortcut.is_none());
    }
}

/// Tests for invalid YAML handling.
mod invalid_yaml_handling {
    use super::*;

    #[test]
    fn wrong_type_for_boolean_returns_error() {
        let yaml = r#"darkMode: "yes""#;
        let _result: Result<GeneralSettings, _> = serde_yaml::from_str(yaml);
        // YAML "yes" actually parses as boolean true in serde_yaml
        // But a string "yes" in quotes should fail
        // Actually, serde_yaml might coerce this. Let's test with a clear non-boolean
        let yaml2 = r#"darkMode: [1, 2, 3]"#;
        let result2: Result<GeneralSettings, _> = serde_yaml::from_str(yaml2);
        assert!(result2.is_err());
    }

    #[test]
    fn wrong_type_for_float_returns_error() {
        let yaml = r#"inputFontSize: "not a number""#;
        let result: Result<GeneralSettings, _> = serde_yaml::from_str(yaml);
        assert!(result.is_err());
    }

}

/// Tests for YAML camelCase field naming.
mod camel_case_fields {
    use super::*;

    #[test]
    fn dark_mode_is_camel_case() {
        // The struct uses #[serde(rename_all = "camelCase")]
        // So field names in YAML should be camelCase
        let yaml = r#"darkMode: true"#;
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(settings.dark_mode, DarkMode::On);
    }

    #[test]
    fn snake_case_field_name_ignored() {
        // snake_case field names should be ignored (or cause extra field warning)
        let yaml = r#"dark_mode: true"#;
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        // snake_case is ignored, so dark_mode uses default (false)
        assert_eq!(settings.dark_mode, DarkMode::Off);
    }

    #[test]
    fn start_minimised_camel_case() {
        let yaml = r#"startMinimised: true"#;
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert!(settings.start_minimised);
    }

    #[test]
    fn input_font_size_camel_case() {
        let yaml = r#"inputFontSize: 3.0"#;
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(settings.input_font_size, 3.0);
    }

    #[test]
    fn always_on_top_camel_case() {
        let yaml = r#"alwaysOnTop: true"#;
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert!(settings.always_on_top);
    }

    #[test]
    fn global_shortcut_camel_case() {
        let yaml = r#"globalShortcut: "Alt+Space""#;
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(settings.global_shortcut, Some("Alt+Space".to_string()));
    }

    #[test]
    fn default_command_camel_case() {
        let yaml = r#"defaultCommand: "myCmd""#;
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(settings.default_command, Some("myCmd".to_string()));
    }

    #[test]
    fn first_launch_camel_case() {
        let yaml = r#"firstLaunch: true"#;
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(settings.first_launch, Some(true));
    }
}

/// Tests for various YAML value representations.
mod yaml_value_variants {
    use super::*;

    #[test]
    fn boolean_true_variants() {
        // YAML accepts various representations for true (unquoted only)
        // Note: serde_yaml with strict typing only accepts true/True/TRUE/yes/Yes/on/On
        // as unquoted boolean values
        let variants = vec!["darkMode: true", "darkMode: True", "darkMode: TRUE"];

        for yaml in variants {
            let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
            assert_eq!(settings.dark_mode, DarkMode::On, "Failed for: {}", yaml);
        }
    }

    #[test]
    fn dark_mode_string_variants() {
        let variants = vec![
            ("darkMode: off", DarkMode::Off),
            ("darkMode: on", DarkMode::On),
            ("darkMode: auto", DarkMode::Auto),
        ];

        for (yaml, expected) in variants {
            let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
            assert_eq!(settings.dark_mode, expected, "Failed for: {}", yaml);
        }
    }

    #[test]
    fn yaml_yes_is_not_boolean_with_serde_yaml() {
        // In serde_yaml with strict typing, "yes"/"no"/"on"/"off" are not
        // automatically converted to booleans when the target type is bool
        // This is different from some other YAML parsers
        let yaml = "darkMode: yes";
        let result: Result<GeneralSettings, _> = serde_yaml::from_str(yaml);
        assert!(result.is_err(), "serde_yaml doesn't convert 'yes' to bool");
    }

    #[test]
    fn boolean_false_variants() {
        // YAML accepts various representations for false (unquoted only)
        // Note: serde_yaml with strict typing only accepts false/False/FALSE
        // as unquoted boolean values
        let variants = vec!["darkMode: false", "darkMode: False", "darkMode: FALSE"];

        for yaml in variants {
            let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
            assert_eq!(settings.dark_mode, DarkMode::Off, "Failed for: {}", yaml);
        }
    }

    #[test]
    fn yaml_no_is_not_boolean_with_serde_yaml() {
        // In serde_yaml with strict typing, "no"/"off" are not
        // automatically converted to booleans when the target type is bool
        let yaml = "darkMode: no";
        let result: Result<GeneralSettings, _> = serde_yaml::from_str(yaml);
        assert!(result.is_err(), "serde_yaml doesn't convert 'no' to bool");
    }

    #[test]
    fn float_integer_representation() {
        // Integer should be accepted for float field
        let yaml = "inputFontSize: 2";
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(settings.input_font_size, 2.0);
    }

    #[test]
    fn float_with_decimal() {
        let yaml = "inputFontSize: 2.5";
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(settings.input_font_size, 2.5);
    }

    #[test]
    fn string_with_quotes() {
        let yaml = r#"globalShortcut: "Alt+Space""#;
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(settings.global_shortcut, Some("Alt+Space".to_string()));
    }

    #[test]
    fn string_without_quotes() {
        let yaml = r#"globalShortcut: Alt+Space"#;
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(settings.global_shortcut, Some("Alt+Space".to_string()));
    }

    #[test]
    fn null_for_optional_field() {
        let yaml = "globalShortcut: null";
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert!(settings.global_shortcut.is_none());
    }

    #[test]
    fn tilde_for_null() {
        // ~ is YAML shorthand for null
        let yaml = "globalShortcut: ~";
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert!(settings.global_shortcut.is_none());
    }
}

/// Tests for edge cases in settings values.
mod settings_edge_cases {
    use super::*;

    #[test]
    fn very_small_font_size() {
        let yaml = "inputFontSize: 0.1";
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(settings.input_font_size, 0.1);
    }

    #[test]
    fn very_large_font_size() {
        let yaml = "inputFontSize: 100.0";
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(settings.input_font_size, 100.0);
    }

    #[test]
    fn negative_font_size_allowed_by_parser() {
        // The parser allows negative values - validation would need to be separate
        let yaml = "inputFontSize: -1.0";
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(settings.input_font_size, -1.0);
    }

    #[test]
    fn zero_font_size() {
        let yaml = "inputFontSize: 0";
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(settings.input_font_size, 0.0);
    }

    #[test]
    fn empty_string_for_optional_string() {
        let yaml = r#"globalShortcut: """#;
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(settings.global_shortcut, Some("".to_string()));
    }

    #[test]
    fn whitespace_string_for_optional_string() {
        let yaml = r#"globalShortcut: "   ""#;
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(settings.global_shortcut, Some("   ".to_string()));
    }

    #[test]
    fn unicode_in_command_name() {
        let yaml = r#"defaultCommand: "命令""#;
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(settings.default_command, Some("命令".to_string()));
    }

    #[test]
    fn special_characters_in_shortcut() {
        let yaml = r#"globalShortcut: "Ctrl+Shift+#""#;
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(settings.global_shortcut, Some("Ctrl+Shift+#".to_string()));
    }

    #[test]
    fn extra_fields_ignored() {
        // Unknown fields should be silently ignored
        let yaml = r#"
darkMode: true
unknownField: "ignored"
anotherUnknown: 123
"#;
        let settings: GeneralSettings = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(settings.dark_mode, DarkMode::On);
        // No error for unknown fields - they're just ignored
    }
}
