// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod activate;
mod config;
mod error;
mod general_settings;
mod run;
mod window;

use config::{config_dir, load_general_settings, setup_default_files};
use flexi_logger::{Cleanup, Criterion, FileSpec, Logger, Naming};
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri_plugin_autostart::ManagerExt as AutostartManagerExt;
#[cfg(desktop)]
use tauri_plugin_global_shortcut::GlobalShortcutExt;
use window::{register_window_event_handlers, setup_main_window, toggle_main_window};

fn main() {
    // Load .env file - try project root first (for dev), then current dir (for release)
    let _ = dotenvy::from_filename(".env").or_else(|_| dotenvy::from_filename("../.env"));

    // Get log level from RUST_LOG_LEVEL env var, default to "info"
    let log_level = std::env::var("RUST_LOG_LEVEL").unwrap_or_else(|_| "info".to_string());

    let dynio_dir = config_dir();
    std::fs::create_dir_all(&dynio_dir).expect("Failed to create config directory");

    Logger::try_with_str(&log_level)
        .expect("Invalid log level in RUST_LOG_LEVEL")
        .log_to_file(
            FileSpec::default()
                .directory(&dynio_dir)
                .basename("dynio")
                .suffix("log")
                .suppress_timestamp(),
        )
        .rotate(
            Criterion::Size(5_000_000), // 5 MB
            Naming::Numbers,
            Cleanup::KeepLogFiles(3),
        )
        .append()
        .start()
        .expect("Failed to initialize flexi_logger");

    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_single_instance::init(|_app, _argv, _cwd| {}));

    #[cfg(target_os = "macos")]
    {
        builder = builder.plugin(tauri_nspanel::init());
    }

    // The WebDriver server for the end-to-end tests, only in builds made for them
    #[cfg(feature = "e2e")]
    {
        builder = builder.plugin(tauri_plugin_wdio_webdriver::init());
    }

    builder
        .manage(run::KillChannel::default())
        .manage(activate::DetachedSlots::default())
        .manage(std::sync::Mutex::new(window::TrayState::default()))
        .manage(std::sync::Mutex::new(
            window::drag::WindowDragState::default(),
        ))
        .manage(std::sync::Mutex::new(
            window::placement::WindowPlacementStore::default(),
        ))
        .invoke_handler(tauri::generate_handler![
            run::run_program,
            run::stop_running,
            window::open_tray,
            window::close_tray,
            window::drag::begin_window_drag,
            window::drag::finish_window_drag,
            config::get_config_files,
            window::hide_main,
            window::hide_main_on_focus_lost,
            config::get_config_dir,
            activate::trim_path,
            activate::spawn_detached
        ])
        .setup(|app| {
            app.handle()
                .plugin(tauri_plugin_updater::Builder::new().build())?;

            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            // Setup tray icon
            let quit = MenuItemBuilder::with_id("quit", "Quit").build(app)?;
            let toggle = MenuItemBuilder::with_id("togglevis", "Show").build(app)?;
            let menu = MenuBuilder::new(app)
                .item(&quit)
                .separator()
                .item(&toggle)
                .build()?;

            let tray_icon =
                tauri::image::Image::from_bytes(include_bytes!("../icons/peach-menu-bar.png"))
                    .expect("Failed to load tray icon");
            let _tray = TrayIconBuilder::new()
                .icon(tray_icon)
                .icon_as_template(true)
                .menu(&menu)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "quit" => {
                        app.exit(0);
                    }
                    "togglevis" => {
                        toggle_main_window(app);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        toggle_main_window(app);
                    }
                })
                .build(app)?;

            setup_default_files(&config_dir());

            let settings = load_general_settings(&config_dir());
            log::debug!("settings: {:?}", settings);

            // Sync autostart state with setting
            let autostart_manager = app.autolaunch();
            if settings.run_at_startup {
                let _ = autostart_manager.enable();
                log::debug!("Autostart enabled");
            } else {
                let _ = autostart_manager.disable();
                log::debug!("Autostart disabled");
            }

            // Global shortcut setup
            #[cfg(desktop)]
            {
                use tauri_plugin_global_shortcut::ShortcutState;

                let app_handle = app.handle().clone();
                app.handle().plugin(
                    tauri_plugin_global_shortcut::Builder::new()
                        .with_handler(move |_app, _shortcut, event| {
                            if event.state() == ShortcutState::Pressed {
                                toggle_main_window(&app_handle);
                            }
                        })
                        .build(),
                )?;

                // Another app may already hold the shortcut. The tray icon still shows the window.
                let shortcut = config::parse_shortcut(settings.global_shortcut.as_deref());
                if let Err(error) = app.global_shortcut().register(shortcut) {
                    log::error!("Couldn't register the global shortcut: {error}");
                }
            }

            setup_main_window(
                app.handle().clone(),
                settings.start_minimised,
                settings.always_on_top,
                settings.max_window_width,
            );
            register_window_event_handlers(app.handle().clone());

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests;
