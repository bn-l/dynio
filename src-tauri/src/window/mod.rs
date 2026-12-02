//! The main window: showing and hiding it, sizing it for the tray, and the macOS panel

pub(crate) mod drag;
pub(crate) mod placement;

use crate::config::{config_dir, load_general_settings};
use drag::handle_window_moved;
#[cfg(target_os = "macos")]
use placement::point_in_window;
use placement::{
    monitor_bounds, monitor_key, show_position_for_monitor, window_dimensions_from_monitor,
    WindowDimensions, WindowPlacementStore, TRAY_TO_BAR_RATIO,
};
use tauri::{
    AppHandle, DragDropEvent, Emitter, Manager, PhysicalPosition, PhysicalSize, Runtime, Size,
    WebviewWindow, WindowEvent,
};
#[cfg(target_os = "macos")]
use tokio::time::Duration;

#[cfg(target_os = "macos")]
use tauri_nspanel::{
    objc2::{msg_send, ClassType, Message},
    objc2_app_kit::NSWindowCollectionBehavior,
    objc2_foundation::NSObjectProtocol,
    panel, ManagerExt, StyleMask, WebviewWindowExt,
};

// Define a panel type that can become key window (to receive keyboard input)
// but doesn't activate the application
#[cfg(target_os = "macos")]
panel!(DynioPanel {
    config: {
        can_become_key_window: true,
        can_become_main_window: false,
    }
});

/// The window's size with the tray closed (just the bar) and open, and which it should be.
///
/// Its lock is only held briefly and never while calling a window method. From any thread but
/// the main one, a window method waits for the main thread, and showing the window on the main
/// thread takes this lock: holding it across a window call could freeze both. The global shortcut
/// handler runs on its own thread on Linux, so it's this rule, not which thread runs what, that
/// prevents that.
#[derive(Clone, Copy)]
pub(crate) struct TrayState {
    pub(crate) width: f64,
    pub(crate) tray_closed_height: f64,
    pub(crate) tray_open_height: f64,
    pub(crate) currently_open: bool,
    pub(crate) max_window_width: f64,
}
impl Default for TrayState {
    fn default() -> Self {
        TrayState {
            width: 0.0,
            tray_closed_height: 0.0,
            tray_open_height: 0.0,
            currently_open: false,
            max_window_width: f64::INFINITY,
        }
    }
}

impl TrayState {
    /// The height the window should be now
    pub(crate) fn height(&self) -> f64 {
        if self.currently_open {
            self.tray_open_height
        } else {
            self.tray_closed_height
        }
    }
}

/// A copy of the tray state, taken with the lock held only for the copy
pub(crate) fn tray_state<R: Runtime>(app_handle: &AppHandle<R>) -> TrayState {
    *app_handle
        .state::<std::sync::Mutex<TrayState>>()
        .lock()
        .expect("tray state lock poisoned")
}

pub(crate) fn point_for_monitor_lookup<R: Runtime>(
    window: &WebviewWindow<R>,
    x: f64,
    y: f64,
) -> (f64, f64) {
    #[cfg(target_os = "macos")]
    {
        let scale_factor = window.scale_factor().unwrap_or(1.0);
        (x / scale_factor, y / scale_factor)
    }

    #[cfg(not(target_os = "macos"))]
    {
        (x, y)
    }
}

pub(crate) fn monitor_at_cursor<R: Runtime>(window: &WebviewWindow<R>) -> Option<tauri::Monitor> {
    let cursor_pos = match window.cursor_position() {
        Ok(pos) => pos,
        Err(err) => {
            log::debug!(
                "Could not get cursor position: {:?}, skipping reposition",
                err
            );
            return None;
        }
    };

    let cursor_for_monitor = point_for_monitor_lookup(window, cursor_pos.x, cursor_pos.y);
    window
        .monitor_from_point(cursor_for_monitor.0, cursor_for_monitor.1)
        .ok()
        .flatten()
}

pub(crate) fn monitor_at_window_center<R: Runtime>(
    window: &WebviewWindow<R>,
    position: PhysicalPosition<i32>,
    window_size: WindowDimensions,
) -> Option<tauri::Monitor> {
    let center_x = position.x as f64 + (window_size.width / 2.0);
    let center_y = position.y as f64 + (window_size.height / 2.0);
    let point = point_for_monitor_lookup(window, center_x, center_y);
    window.monitor_from_point(point.0, point.1).ok().flatten()
}

pub(crate) fn reshow_in_center_setting() -> bool {
    load_general_settings(&config_dir()).reshow_in_center
}

/// Records that the tray is open or closed and, if the window is showing, resizes it. A hidden
/// window is resized when it's shown (`sync_tray_size`).
pub(crate) fn set_tray_open<R: Runtime>(app_handle: &AppHandle<R>, open: bool) {
    let window = app_handle
        .get_webview_window("main")
        .expect("Could not get main window");
    let tray = {
        let tray_lock = app_handle.state::<std::sync::Mutex<TrayState>>();
        let mut state = tray_lock.lock().expect("tray state lock poisoned");
        if state.currently_open == open {
            return;
        }
        state.currently_open = open;
        *state
    };
    // The lock is released before touching the window (see `TrayState`)
    if !window.is_visible().unwrap_or(false) {
        log::info!("tray open={open}: window hidden, deferring resize");
        return;
    }
    let position = window.outer_position().unwrap_or_default();
    let _ = window.set_size(Size::Physical(PhysicalSize {
        width: tray.width as u32,
        height: tray.height() as u32,
    }));
    let _ = window.set_position(position);
    log::info!(
        "tray open={open}: resized to {}x{} at ({}, {})",
        tray.width as u32,
        tray.height() as u32,
        position.x,
        position.y
    );
}

/// Non-async, so Tauri runs the tray commands on the main thread in the order they arrive
#[tauri::command]
pub fn open_tray<R: Runtime>(app_handle: AppHandle<R>) {
    set_tray_open(&app_handle, true);
}

#[tauri::command]
pub fn close_tray<R: Runtime>(app_handle: AppHandle<R>) {
    set_tray_open(&app_handle, false);
}

/// Ensures the window size matches the current tray state. Called before showing the window
/// so that any open/close that was deferred while the window was hidden gets applied.
pub(crate) fn sync_tray_size<R: Runtime>(app_handle: &AppHandle<R>) {
    let Some(window) = app_handle.get_webview_window("main") else {
        return;
    };
    let tray = tray_state(app_handle);
    let current_size = window.outer_size().unwrap_or_default();

    if (f64::from(current_size.height) - tray.height()).abs() > 1.0 {
        let current_pos = window.outer_position().unwrap_or_default();
        log::info!(
            "sync_tray_size: resizing from {}x{} to {}x{} at ({}, {})",
            current_size.width,
            current_size.height,
            tray.width as u32,
            tray.height() as u32,
            current_pos.x,
            current_pos.y
        );
        let _ = window.set_size(Size::Physical(PhysicalSize {
            width: tray.width as u32,
            height: tray.height() as u32,
        }));
        let _ = window.set_position(current_pos);
    }
}

/// Repositions and resizes the window on the monitor where the cursor is located.
pub(crate) fn reposition_to_cursor_monitor<R: Runtime>(app_handle: &AppHandle<R>) {
    let Some(window) = app_handle.get_webview_window("main") else {
        log::error!("Could not get main window for repositioning");
        return;
    };

    let Some(monitor) = monitor_at_cursor(&window) else {
        log::debug!("Could not find monitor at cursor position");
        return;
    };

    log::info!(
        "reposition_to_cursor_monitor: placing on monitor at pos=({}, {}), size={}x{}",
        monitor.position().x,
        monitor.position().y,
        monitor.size().width,
        monitor.size().height
    );

    let bounds = monitor_bounds(&monitor);

    // Size the window for this monitor. The lock is released before touching the window.
    let tray = {
        let tray_lock = app_handle.state::<std::sync::Mutex<TrayState>>();
        let mut state = tray_lock.lock().expect("tray state lock poisoned");
        let dimensions = window_dimensions_from_monitor(bounds.width, state.max_window_width);
        state.width = dimensions.width;
        state.tray_closed_height = dimensions.height;
        state.tray_open_height = dimensions.height * TRAY_TO_BAR_RATIO + dimensions.height;
        *state
    };
    let dimensions = WindowDimensions {
        width: tray.width,
        height: tray.tray_closed_height,
    };
    let height = tray.height();
    let window_size = WindowDimensions {
        width: dimensions.width,
        height,
    };
    let saved = app_handle
        .state::<std::sync::Mutex<WindowPlacementStore>>()
        .lock()
        .expect("window placement lock poisoned")
        .monitors
        .get(&monitor_key(&monitor))
        .copied();
    let target_position = show_position_for_monitor(
        &bounds,
        dimensions,
        window_size,
        saved,
        reshow_in_center_setting(),
    );

    let _ = window.set_size(Size::Physical(PhysicalSize {
        width: dimensions.width as u32,
        height: height as u32,
    }));
    let _ = window.set_position(target_position);

    log::info!(
        "reposition_to_cursor_monitor: repositioned to {}x{} at ({}, {})",
        dimensions.width as u32,
        height as u32,
        target_position.x,
        target_position.y
    );
}

/// Logs where the window is and how big, with what's being done
fn log_frame<R: Runtime>(label: &str, window: &WebviewWindow<R>) {
    let position = window.outer_position().unwrap_or_default();
    let size = window.outer_size().unwrap_or_default();
    log::info!(
        "{label}: pos=({}, {}), size={}x{}",
        position.x,
        position.y,
        size.width,
        size.height
    );
}

/// Puts the window on the monitor the cursor is on, sized for the tray, and shows it with the
/// keyboard focus. On macOS the panel becomes the key window without activating the app, so the
/// app the user was in stays active. Runs on the main thread (shortcut and tray menu handlers).
fn show_main<R: Runtime>(app_handle: &AppHandle<R>) {
    let Some(window) = app_handle.get_webview_window("main") else {
        return;
    };
    log_frame("show, before reposition", &window);
    reposition_to_cursor_monitor(app_handle);
    // Apply any tray open/close that was deferred while hidden
    sync_tray_size(app_handle);
    log_frame("show, after reposition", &window);

    #[cfg(target_os = "macos")]
    match app_handle.get_webview_panel("main") {
        Ok(panel) => panel.show_and_make_key(),
        Err(_) => log::error!("Could not get main panel"),
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window.show();
        let _ = window.set_focus();
    }
    let _ = app_handle.emit("main_hide_unhide", "unhide");
}

/// Hides the window. Tauri's `hide` goes through the main thread, so this works from any thread.
fn hide_main_window<R: Runtime>(app_handle: &AppHandle<R>) {
    let Some(window) = app_handle.get_webview_window("main") else {
        return;
    };
    log_frame("hide", &window);
    let _ = window.hide();
    let _ = app_handle.emit("main_hide_unhide", "hide");
}

/// The global shortcut and the tray menu's Show: shows the window, or hides it. On Windows and
/// Linux a window that's showing but not focused gets the focus back instead of hiding.
pub(crate) fn toggle_main_window<R: Runtime>(app_handle: &AppHandle<R>) {
    #[cfg(target_os = "macos")]
    {
        let Ok(panel) = app_handle.get_webview_panel("main") else {
            log::error!("Could not get main panel");
            return;
        };
        if panel.is_visible() {
            if let Some(window) = app_handle.get_webview_window("main") {
                log_frame("hide", &window);
            }
            // The panel's own hide talks to AppKit directly, which this (main) thread may
            panel.hide();
            let _ = app_handle.emit("main_hide_unhide", "hide");
        } else {
            show_main(app_handle);
        }
    }

    #[cfg(not(target_os = "macos"))]
    {
        let Some(window) = app_handle.get_webview_window("main") else {
            return;
        };
        if !window.is_visible().unwrap_or(false) {
            show_main(app_handle);
        } else if !window.is_focused().unwrap_or(false) {
            log::debug!("Window was not focused, setting focus");
            let _ = window.set_focus();
        } else {
            hide_main_window(app_handle);
        }
    }
}

#[tauri::command]
pub async fn hide_main<R: Runtime>(app_handle: AppHandle<R>) {
    hide_main_window(&app_handle);
}

pub(crate) fn register_window_event_handlers<R: Runtime>(app_handle: AppHandle<R>) {
    let Some(window) = app_handle.get_webview_window("main") else {
        return;
    };
    let event_app_handle = app_handle.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::Moved(position) => handle_window_moved(&event_app_handle, *position),
        // A file dragged in from another app leaves that app focused. Take focus so Enter
        // reaches the input, which the frontend has just filled with the file's path.
        WindowEvent::DragDrop(DragDropEvent::Drop { .. }) => make_main_key(&event_app_handle),
        _ => {}
    });
}

/// Gives the main window keyboard focus. On macOS the panel becomes the key window without
/// activating the app, the same as when it's shown.
pub(crate) fn make_main_key<R: Runtime>(app_handle: &AppHandle<R>) {
    #[cfg(target_os = "macos")]
    if let Ok(panel) = app_handle.get_webview_panel("main") {
        panel.make_key_window();
    }
    #[cfg(not(target_os = "macos"))]
    if let Some(window) = app_handle.get_webview_window("main") {
        let _ = window.set_focus();
    }
}

/// How long to wait, after a mouse button is let go over the window, for a dropped file to give
/// the window focus back (see `hide_main_on_focus_lost`).
#[cfg(target_os = "macos")]
pub(crate) const DROP_FOCUS_GRACE_MS: u64 = 150;

/// Hides the window after it loses focus (the `hideOnLostFocus` setting).
///
/// Pressing on a file in another app to drag it here also takes focus away. So on macOS, while a
/// mouse button is held this waits. If the button is let go over the window, it gives the drop a
/// moment to take focus back (`make_main_key`) and only hides if it didn't. Elsewhere it hides
/// straight away.
#[tauri::command]
pub async fn hide_main_on_focus_lost<R: Runtime>(app_handle: AppHandle<R>) {
    #[cfg(target_os = "macos")]
    {
        use tauri_nspanel::objc2_app_kit::NSEvent;
        while NSEvent::pressedMouseButtons() != 0 {
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        if let Some(window) = app_handle.get_webview_window("main") {
            let over_window = match (
                app_handle.cursor_position(),
                window.outer_position(),
                window.outer_size(),
            ) {
                (Ok(cursor), Ok(position), Ok(size)) => point_in_window(cursor, position, size),
                _ => false,
            };
            if over_window {
                tokio::time::sleep(Duration::from_millis(DROP_FOCUS_GRACE_MS)).await;
                if window.is_focused().unwrap_or(false) {
                    return;
                }
            }
        }
    }
    hide_main(app_handle).await;
}

pub(crate) fn setup_main_window(
    app_handle: AppHandle,
    start_hidden: bool,
    on_top: bool,
    max_window_width: f64,
) {
    let window = app_handle.get_webview_window("main").unwrap();
    let monitor = monitor_at_cursor(&window)
        .or_else(|| window.primary_monitor().ok().flatten())
        .or_else(|| window.current_monitor().ok().flatten())
        .expect("Couldn't get monitor");

    let bounds = monitor_bounds(&monitor);
    let dimensions = window_dimensions_from_monitor(bounds.width, max_window_width);
    let phys_tray_height = dimensions.height * TRAY_TO_BAR_RATIO;
    // Nothing has been dragged yet this run, so this matches the first reveal
    let target_position = show_position_for_monitor(&bounds, dimensions, dimensions, None, false);
    log::info!(
        "setup_main_window: placing {}x{} at ({}, {}) on monitor at pos=({}, {}), size={}x{}",
        dimensions.width as u32,
        dimensions.height as u32,
        target_position.x,
        target_position.y,
        bounds.x,
        bounds.y,
        bounds.width,
        bounds.height
    );

    *app_handle
        .state::<std::sync::Mutex<TrayState>>()
        .lock()
        .expect("tray state lock poisoned") = TrayState {
        width: dimensions.width,
        tray_closed_height: dimensions.height,
        tray_open_height: phys_tray_height + dimensions.height,
        currently_open: false,
        max_window_width,
    };

    let _ = window.set_size(Size::Physical(PhysicalSize {
        width: dimensions.width as u32,
        height: dimensions.height as u32,
    }));
    let _ = window.set_position(target_position);

    if on_top {
        let _ = window.set_always_on_top(on_top);
    }

    // On macOS, convert the window to an NSPanel with non-activating behavior
    // This prevents the app from stealing focus when the panel is shown
    #[cfg(target_os = "macos")]
    {
        // Use to_panel() instead of DynioPanel::from_window() to properly register
        // the panel with the WebviewPanelManager so get_webview_panel() works later
        match window.to_panel::<DynioPanel>() {
            Ok(panel) => {
                log::debug!("Successfully converted window to panel and registered it");

                // Set the style mask to include NonactivatingPanel
                // This is the key to preventing focus stealing
                let style_mask = StyleMask::empty()
                    .nonactivating_panel()
                    .full_size_content_view();
                if let Err(error) = panel.set_style_mask(style_mask.into()) {
                    log::error!("The panel will take focus from other apps: {error}");
                }

                // Set collection behavior for proper workspace handling
                // - Transient: panel doesn't have its own space
                // - MoveToActiveSpace: follows user to active space
                // - FullScreenAuxiliary: works with fullscreen apps
                panel.set_collection_behavior(
                    NSWindowCollectionBehavior::Transient
                        | NSWindowCollectionBehavior::MoveToActiveSpace
                        | NSWindowCollectionBehavior::FullScreenAuxiliary,
                );

                // Set panel level above normal windows (like Spotlight)
                // NSMainMenuWindowLevel = 24, we go one above
                panel.set_level(25);

                // Don't hide when app deactivates (we want it to stay visible)
                panel.set_hides_on_deactivate(false);

                // Panel should float above other windows
                panel.set_floating_panel(true);

                // Disable window animation for instant show/hide
                // NSWindowAnimationBehaviorNone = 2
                unsafe {
                    let ns_panel = panel.as_panel();
                    let _: () = msg_send![ns_panel, setAnimationBehavior: 2_isize];
                }

                if start_hidden {
                    log::debug!("start_hidden was true, hiding panel");
                    panel.hide();
                    let _ = app_handle.emit("main_hide_unhide", "hide");
                } else {
                    log::debug!("showing panel");
                    panel.show_and_make_key();
                }
            }
            Err(e) => {
                log::error!("Failed to convert window to panel: {:?}", e);
                // Fall back to regular window behavior
                if start_hidden {
                    let _ = window.hide();
                    let _ = app_handle.emit("main_hide_unhide", "hide");
                } else {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
        }
    }

    #[cfg(not(target_os = "macos"))]
    {
        if start_hidden {
            log::debug!("start_hidden was true");
            let _ = window.hide();
            let _ = app_handle.emit("main_hide_unhide", "hide");
        } else {
            log::debug!("about to set main as focused");
            let _ = window.hide();
            let _ = window.show();
            let _ = window.set_focus();
        }
    }
}
