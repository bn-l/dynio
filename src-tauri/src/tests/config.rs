use super::*;
use tempfile::tempdir;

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

    assert!(parsed_cmdconf.is_ok(), "cmd-config-schema.json should be valid JSON");
    assert!(parsed_settings.is_ok(), "general-settings-schema.json should be valid JSON");
}

// Test config_dir() with XDG_CONFIG_HOME override
#[test]
fn config_dir_respects_xdg_config_home() {
    // Save original
    let original = std::env::var("XDG_CONFIG_HOME").ok();

    // Set XDG_CONFIG_HOME
    let temp = tempdir().unwrap();
    let custom_config = temp.path().to_str().unwrap();
    std::env::set_var("XDG_CONFIG_HOME", custom_config);

    let result = config_dir();
    assert!(result.to_str().unwrap().contains(custom_config));
    assert!(result.ends_with("dynio"));

    // Restore original
    match original {
        Some(val) => std::env::set_var("XDG_CONFIG_HOME", val),
        None => std::env::remove_var("XDG_CONFIG_HOME"),
    }
}

#[test]
fn config_dir_falls_back_to_home_config() {
    // Save original
    let original = std::env::var("XDG_CONFIG_HOME").ok();

    // Remove XDG_CONFIG_HOME
    std::env::remove_var("XDG_CONFIG_HOME");

    let result = config_dir();
    // Should contain .config/dynio
    let path_str = result.to_str().unwrap();
    assert!(path_str.contains(".config"));
    assert!(path_str.ends_with("dynio"));

    // Restore original
    if let Some(val) = original {
        std::env::set_var("XDG_CONFIG_HOME", val);
    }
}
