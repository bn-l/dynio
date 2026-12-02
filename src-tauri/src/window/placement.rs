//! Where the window goes and how big it is: arithmetic on monitor and window sizes, and the
//! drag positions remembered per monitor

use std::collections::HashMap;
use tauri::PhysicalPosition;
#[cfg(target_os = "macos")]
use tauri::PhysicalSize;

// Window sizing constants (relative to screen dimensions)
pub(crate) const SCREEN_TO_WIDTH_RATIO: f64 = 0.42;
pub(crate) const HEIGHT_TO_WIDTH_RATIO: f64 = 0.16;
pub(crate) const TRAY_TO_BAR_RATIO: f64 = 3.05;
pub(crate) const Y_OFFSET_RATIO: f64 = 0.05; // 5% of screen height above center
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MonitorBounds {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: f64,
    pub(crate) height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct WindowDimensions {
    pub(crate) width: f64,
    pub(crate) height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RelativeWindowPlacement {
    pub(crate) x_ratio: f64,
    pub(crate) y_ratio: f64,
}

/// Where the window was last dragged to on each monitor. Kept in memory only, so every
/// launch starts centred and drags are remembered until the app quits.
#[derive(Debug, Default)]
pub(crate) struct WindowPlacementStore {
    pub(crate) monitors: HashMap<String, RelativeWindowPlacement>,
}

pub(crate) fn clamp_i32(value: i32, min: i32, max: i32) -> i32 {
    value.clamp(min, max.max(min))
}

pub(crate) fn centered_window_position(
    monitor: &MonitorBounds,
    window_size: WindowDimensions,
) -> PhysicalPosition<i32> {
    let x = monitor.x + ((monitor.width - window_size.width) / 2.0) as i32;
    let y = monitor.y
        + ((monitor.height - window_size.height) / 2.0 - (monitor.height * Y_OFFSET_RATIO)) as i32;
    PhysicalPosition { x, y }
}

pub(crate) fn clamp_position_to_monitor(
    monitor: &MonitorBounds,
    window_size: WindowDimensions,
    position: PhysicalPosition<i32>,
) -> PhysicalPosition<i32> {
    let max_x = monitor.x + (monitor.width - window_size.width).max(0.0) as i32;
    let max_y = monitor.y + (monitor.height - window_size.height).max(0.0) as i32;
    PhysicalPosition {
        x: clamp_i32(position.x, monitor.x, max_x),
        y: clamp_i32(position.y, monitor.y, max_y),
    }
}

pub(crate) fn position_from_saved_placement(
    monitor: &MonitorBounds,
    window_size: WindowDimensions,
    saved: RelativeWindowPlacement,
) -> PhysicalPosition<i32> {
    let position = PhysicalPosition {
        x: monitor.x + (monitor.width * saved.x_ratio) as i32,
        y: monitor.y + (monitor.height * saved.y_ratio) as i32,
    };
    clamp_position_to_monitor(monitor, window_size, position)
}

pub(crate) fn relative_placement_from_position(
    monitor: &MonitorBounds,
    window_size: WindowDimensions,
    position: PhysicalPosition<i32>,
) -> RelativeWindowPlacement {
    let clamped = clamp_position_to_monitor(monitor, window_size, position);

    RelativeWindowPlacement {
        x_ratio: if monitor.width > 0.0 {
            ((clamped.x - monitor.x) as f64 / monitor.width).clamp(0.0, 1.0)
        } else {
            0.0
        },
        y_ratio: if monitor.height > 0.0 {
            ((clamped.y - monitor.y) as f64 / monitor.height).clamp(0.0, 1.0)
        } else {
            0.0
        },
    }
}

/// Picks where to show the window: where it was last dragged to on this monitor, or
/// centred if it hasn't been dragged (or `reshow_in_center` is on).
///
/// The window can be two heights (closed bar, or bar plus open tray). Centring always uses
/// the closed bar, so the bar lands in the same spot whether or not the tray is open. The
/// window's real size (`window_size`) is only used to keep it on screen.
pub(crate) fn show_position_for_monitor(
    monitor: &MonitorBounds,
    bar_size: WindowDimensions,
    window_size: WindowDimensions,
    saved: Option<RelativeWindowPlacement>,
    reshow_in_center: bool,
) -> PhysicalPosition<i32> {
    match saved.filter(|_| !reshow_in_center) {
        Some(placement) => position_from_saved_placement(monitor, window_size, placement),
        None => clamp_position_to_monitor(
            monitor,
            window_size,
            centered_window_position(monitor, bar_size),
        ),
    }
}

pub(crate) fn monitor_bounds(monitor: &tauri::Monitor) -> MonitorBounds {
    MonitorBounds {
        x: monitor.position().x,
        y: monitor.position().y,
        width: monitor.size().width as f64,
        height: monitor.size().height as f64,
    }
}

pub(crate) fn monitor_key(monitor: &tauri::Monitor) -> String {
    let name = monitor.name().map(String::as_str).unwrap_or("unknown");
    format!(
        "{}:{}x{}:{:.3}",
        name,
        monitor.size().width,
        monitor.size().height,
        monitor.scale_factor()
    )
}

pub(crate) fn window_dimensions_from_monitor(
    screen_width: f64,
    max_window_width: f64,
) -> WindowDimensions {
    let width = (screen_width * SCREEN_TO_WIDTH_RATIO).min(max_window_width);
    WindowDimensions {
        width,
        height: width * HEIGHT_TO_WIDTH_RATIO,
    }
}

/// Whether a point (e.g. the cursor) is inside a window with the given top-left and size.
#[cfg(target_os = "macos")]
pub(crate) fn point_in_window(
    point: PhysicalPosition<f64>,
    position: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
) -> bool {
    let (left, top) = (f64::from(position.x), f64::from(position.y));
    (left..left + f64::from(size.width)).contains(&point.x)
        && (top..top + f64::from(size.height)).contains(&point.y)
}
