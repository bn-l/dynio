//! dynio's config folder, the files in it, and the settings the backend reads from them

use crate::error::SerError;
use crate::general_settings::{self, GeneralSettings};
use serde::{Deserialize, Serialize};
#[cfg(desktop)]
use tauri_plugin_global_shortcut::Shortcut;

pub(crate) fn home_dir() -> std::path::PathBuf {
    dirs::home_dir().expect("Could not get home dir")
}

pub(crate) fn config_dir() -> std::path::PathBuf {
    config_dir_for(std::env::var_os("XDG_CONFIG_HOME"), &home_dir())
}

/// dynio's folder in `$XDG_CONFIG_HOME`, or in `~/.config` when that's not set. An empty
/// `XDG_CONFIG_HOME` counts as not set, as the XDG Base Directory spec says.
pub(crate) fn config_dir_for(
    xdg_config_home: Option<std::ffi::OsString>,
    home: &std::path::Path,
) -> std::path::PathBuf {
    match xdg_config_home.filter(|dir| !dir.is_empty()) {
        Some(dir) => std::path::PathBuf::from(dir).join("dynio"),
        None => home.join(".config").join("dynio"),
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct ConfigFiles {
    pub(crate) cmd_config: String,
    pub(crate) settings: String,
}

#[tauri::command]
pub async fn get_config_files() -> Result<ConfigFiles, SerError> {
    let cfg = config_dir();
    let settings_path = cfg.join("general-settings.yaml");
    let cmdconf_path = cfg.join("cmd-config.yaml");

    let settings_content = std::fs::read_to_string(settings_path)?;
    let cmdconf_content = std::fs::read_to_string(cmdconf_path)?;

    Ok(ConfigFiles {
        settings: settings_content,
        cmd_config: cmdconf_content,
    })
}

#[tauri::command]
pub async fn get_config_dir() -> Result<String, SerError> {
    let path_str = config_dir()
        .to_str()
        .expect("Could not convert path to string")
        .to_string();
    Ok(path_str)
}

/// Writes the example config and default settings into `dir` if they aren't there yet, with the
/// JSON schemas editors use to check them
pub(crate) fn setup_default_files(base_dir: &std::path::Path) {
    #[cfg(target_os = "windows")]
    let example_cmdconf = include_str!("./data/example-cmd-config-win.yaml");
    #[cfg(target_os = "macos")]
    let example_cmdconf = include_str!("./data/example-cmd-config-macos.yaml");
    #[cfg(target_os = "linux")]
    let example_cmdconf = include_str!("./data/example-cmd-config-linux.yaml");

    #[cfg(target_os = "windows")]
    let example_settings = include_str!("./data/default-general-settings-win.yaml");
    #[cfg(target_os = "macos")]
    let example_settings = include_str!("./data/default-general-settings-macos.yaml");
    #[cfg(target_os = "linux")]
    let example_settings = include_str!("./data/default-general-settings-linux.yaml");
    let schema_cmdconf = include_str!("./data/cmd-config-schema.json");
    let schema_settings = include_str!("./data/general-settings-schema.json");

    let settings_path = base_dir.join("general-settings.yaml");
    let cmdconf_path = base_dir.join("cmd-config.yaml");
    let schema_settings_path = base_dir.join("general-settings-schema.json");
    let schema_cmdconf_path = base_dir.join("cmd-config-schema.json");

    if !settings_path.exists() {
        std::fs::write(settings_path, example_settings).expect("Could not write settings");
    }
    if !cmdconf_path.exists() {
        std::fs::write(cmdconf_path, example_cmdconf).expect("Could not write cmdconf");
    }

    if !schema_settings_path.exists() {
        std::fs::write(schema_settings_path, schema_settings)
            .expect("Could not write schema settings");
    }
    if !schema_cmdconf_path.exists() {
        std::fs::write(schema_cmdconf_path, schema_cmdconf)
            .expect("Could not write schema cmdconf");
    }
}

/// The global shortcut when the settings don't name one, or name one that can't be read
#[cfg(target_os = "macos")]
pub(crate) const DEFAULT_SHORTCUT: &str = "Option+Space";
#[cfg(not(target_os = "macos"))]
pub(crate) const DEFAULT_SHORTCUT: &str = "Alt+Space";

/// The global shortcut from the settings, or the default if it isn't set or can't be read
/// (logged; a typo used to crash dynio at launch)
#[cfg(desktop)]
pub(crate) fn parse_shortcut(setting: Option<&str>) -> Shortcut {
    let default = || {
        DEFAULT_SHORTCUT
            .parse()
            .expect("the default shortcut is valid")
    };
    match setting {
        None => default(),
        Some(text) => text.parse().unwrap_or_else(|error| {
            log::error!(
                "globalShortcut \"{text}\" can't be read ({error}), so {DEFAULT_SHORTCUT} is used"
            );
            default()
        }),
    }
}

/// The settings in `dir`. If the file can't be read or parsed, the defaults (logged): the
/// frontend shows settings errors to the user, and the backend starts with what it has. A max
/// window width that wouldn't give a usable window is replaced.
pub(crate) fn load_general_settings(dir: &std::path::Path) -> GeneralSettings {
    let path = dir.join("general-settings.yaml");
    let loaded = std::fs::read_to_string(&path)
        .map_err(|error| error.to_string())
        .and_then(|text| {
            serde_yaml::from_str::<GeneralSettings>(&text).map_err(|error| error.to_string())
        });
    let mut settings = loaded.unwrap_or_else(|error| {
        log::error!(
            "Couldn't read {}: {error}. Using the default settings.",
            path.display()
        );
        GeneralSettings::default()
    });
    let width = general_settings::usable_window_width(settings.max_window_width);
    if width != settings.max_window_width {
        log::error!(
            "maxWindowWidth {} isn't usable, so {width} is used",
            settings.max_window_width
        );
        settings.max_window_width = width;
    }
    settings
}
