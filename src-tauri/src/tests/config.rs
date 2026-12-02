use super::*;

// SerError tests

#[test]
fn ser_error_from_io_error() {
    let io_err = std::io::Error::new(std::io::ErrorKind::NotFound, "file not found");
    let ser_err: SerError = io_err.into();
    let msg = format!("{}", ser_err);
    assert!(msg.contains("file not found"));
}

#[test]
fn ser_error_serializes_to_string() {
    let io_err = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "access denied");
    let ser_err: SerError = io_err.into();
    let serialized = serde_json::to_string(&ser_err).unwrap();
    assert!(serialized.contains("access denied"));
}

// ConfigFiles tests

#[test]
fn config_files_struct_serializes() {
    let cf = ConfigFiles {
        cmd_config: "test: value".to_string(),
        settings: "setting: true".to_string(),
    };
    let serialized = serde_json::to_string(&cf).unwrap();
    assert!(serialized.contains("cmd_config"));
    assert!(serialized.contains("settings"));
}

// Test that include_str! pattern works (compile-time check)
#[test]
fn schema_files_can_be_parsed_as_json() {
    let schema_cmdconf = include_str!("../data/cmd-config-schema.json");
    let schema_settings = include_str!("../data/general-settings-schema.json");

    // Schemas should be valid JSON
    let parsed_cmdconf: Result<serde_json::Value, _> = serde_json::from_str(schema_cmdconf);
    let parsed_settings: Result<serde_json::Value, _> = serde_json::from_str(schema_settings);

    assert!(
        parsed_cmdconf.is_ok(),
        "cmd-config-schema.json should be valid JSON"
    );
    assert!(
        parsed_settings.is_ok(),
        "general-settings-schema.json should be valid JSON"
    );
}

// These call config_dir_for with values instead of changing XDG_CONFIG_HOME, which other tests
// running at the same time would see

#[test]
fn config_dir_is_in_xdg_config_home_when_its_set() {
    let dir = config_dir_for(
        Some("/custom/config".into()),
        std::path::Path::new("/home/someone"),
    );

    assert_eq!(dir, std::path::Path::new("/custom/config/dynio"));
}

#[test]
fn config_dir_is_in_dot_config_when_xdg_config_home_isnt_set() {
    let dir = config_dir_for(None, std::path::Path::new("/home/someone"));

    assert_eq!(dir, std::path::Path::new("/home/someone/.config/dynio"));
}

#[test]
fn an_empty_xdg_config_home_counts_as_not_set() {
    let dir = config_dir_for(Some("".into()), std::path::Path::new("/home/someone"));

    assert_eq!(dir, std::path::Path::new("/home/someone/.config/dynio"));
}
