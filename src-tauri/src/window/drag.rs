//! Remembering where the window was dragged to, per monitor

use super::placement::{
    monitor_bounds, monitor_key, relative_placement_from_position, WindowDimensions,
    WindowPlacementStore,
};
use super::{monitor_at_cursor, monitor_at_window_center};
use std::time::Instant;
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, Runtime, WebviewWindow};
use tokio::time::Duration;

pub(crate) const DRAG_FALLBACK_FINISH_DELAY_MS: u64 = 10_000;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct WindowDragState {
    pub(crate) active: bool,
    pub(crate) last_position: Option<PhysicalPosition<i32>>,
    pub(crate) last_move_at: Option<Instant>,
    pub(crate) settle_task_running: bool,
}

pub(crate) fn drag_position_for_window_move(
    position: PhysicalPosition<i32>,
) -> PhysicalPosition<i32> {
    position
}

pub(crate) fn remember_window_placement<R: Runtime>(
    window: &WebviewWindow<R>,
    position: PhysicalPosition<i32>,
) {
    let size = window.outer_size().unwrap_or(PhysicalSize {
        width: 0,
        height: 0,
    });
    let window_size = WindowDimensions {
        width: size.width as f64,
        height: size.height as f64,
    };

    let Some(monitor) = monitor_at_window_center(window, position, window_size)
        .or_else(|| monitor_at_cursor(window))
    else {
        return;
    };
    let bounds = monitor_bounds(&monitor);
    let placement = relative_placement_from_position(&bounds, window_size, position);
    window
        .state::<std::sync::Mutex<WindowPlacementStore>>()
        .lock()
        .expect("window placement lock poisoned")
        .monitors
        .insert(monitor_key(&monitor), placement);
}

pub(crate) fn finish_window_drag_if_current<R: Runtime>(
    app_handle: &AppHandle<R>,
    expected_active: bool,
) {
    let saved_position = {
        let guard = app_handle.state::<std::sync::Mutex<WindowDragState>>();
        let mut state = guard.lock().expect("window drag state lock poisoned");
        if expected_active && !state.active {
            return;
        }

        state.active = false;
        state.last_move_at = None;
        state.settle_task_running = false;
        let saved_position = state.last_position;
        state.last_position = None;
        saved_position
    };

    let Some(window) = app_handle.get_webview_window("main") else {
        return;
    };
    let position = match window.outer_position() {
        Ok(position) => position,
        Err(_) => {
            let Some(position) = saved_position else {
                return;
            };
            position
        }
    };
    remember_window_placement(&window, position);
}

pub(crate) fn schedule_window_drag_finish<R: Runtime>(app_handle: AppHandle<R>) {
    let should_spawn = {
        let guard = app_handle.state::<std::sync::Mutex<WindowDragState>>();
        let mut state = guard.lock().expect("window drag state lock poisoned");
        if state.settle_task_running {
            false
        } else {
            state.settle_task_running = true;
            true
        }
    };

    if !should_spawn {
        return;
    }

    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_millis(250)).await;

            let should_finish = {
                let guard = app_handle.state::<std::sync::Mutex<WindowDragState>>();
                let mut state = guard.lock().expect("window drag state lock poisoned");
                if !state.active {
                    state.settle_task_running = false;
                    return;
                }

                match state.last_move_at {
                    Some(last_move_at) => {
                        last_move_at.elapsed()
                            >= Duration::from_millis(DRAG_FALLBACK_FINISH_DELAY_MS)
                    }
                    None => false,
                }
            };

            if should_finish {
                finish_window_drag_if_current(&app_handle, true);
                return;
            }
        }
    });
}

pub(crate) fn handle_window_moved<R: Runtime>(
    app_handle: &AppHandle<R>,
    position: PhysicalPosition<i32>,
) {
    {
        let guard = app_handle.state::<std::sync::Mutex<WindowDragState>>();
        let mut state = guard.lock().expect("window drag state lock poisoned");
        if !state.active {
            return;
        }

        state.last_position = Some(drag_position_for_window_move(position));
        state.last_move_at = Some(Instant::now());
    }
    schedule_window_drag_finish(app_handle.clone());
}

#[tauri::command]
pub fn begin_window_drag<R: Runtime>(app_handle: AppHandle<R>) {
    let guard = app_handle.state::<std::sync::Mutex<WindowDragState>>();
    let mut state = guard.lock().expect("window drag state lock poisoned");
    state.active = true;
    state.last_position = None;
    state.last_move_at = None;
    state.settle_task_running = false;
}

#[tauri::command]
pub fn finish_window_drag<R: Runtime>(app_handle: AppHandle<R>) {
    finish_window_drag_if_current(&app_handle, false);
}
