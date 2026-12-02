use super::*;

#[test]
fn window_is_a_fixed_share_of_the_monitor_width() {
    let full_hd = window_dimensions_from_monitor(1920.0, f64::INFINITY);
    assert!((full_hd.width - 806.4).abs() < 0.01);
    assert!((full_hd.height - 129.024).abs() < 0.01);

    let qhd = window_dimensions_from_monitor(2560.0, f64::INFINITY);
    assert!((qhd.width - 1075.2).abs() < 0.01);
    assert!((qhd.height - 172.032).abs() < 0.01);
}

#[test]
fn window_width_is_capped_by_max_window_width_on_a_wide_monitor() {
    // 42% of a 4K monitor would be 1612.8 px, wider than the default cap of 1300
    let dimensions = window_dimensions_from_monitor(3840.0, 1300.0);

    assert_eq!(dimensions.width, 1300.0);
    assert!((dimensions.height - 1300.0 * HEIGHT_TO_WIDTH_RATIO).abs() < 0.01);
}

#[test]
fn show_position_uses_saved_monitor_relative_placement_when_reshow_in_center_is_false() {
    let monitor = MonitorBounds {
        x: 1920,
        y: 0,
        width: 1920.0,
        height: 1080.0,
    };
    let window_size = WindowDimensions {
        width: 800.0,
        height: 120.0,
    };
    let saved = RelativeWindowPlacement {
        x_ratio: 0.25,
        y_ratio: 0.40,
    };

    let position =
        show_position_for_monitor(&monitor, window_size, window_size, Some(saved), false);
    let centered = centered_window_position(&monitor, window_size);

    assert_eq!(position.x, 2400);
    assert_eq!(position.y, 432);
    assert_ne!(position.x, centered.x);
    assert_ne!(position.y, centered.y);
}

#[test]
fn centred_bar_lands_in_same_place_whether_tray_is_open_or_closed() {
    let monitor = MonitorBounds {
        x: 0,
        y: 0,
        width: 1920.0,
        height: 1080.0,
    };
    let bar_size = WindowDimensions {
        width: 800.0,
        height: 120.0,
    };
    let open_tray_size = WindowDimensions {
        width: 800.0,
        height: 120.0 * (1.0 + TRAY_TO_BAR_RATIO),
    };

    let closed = show_position_for_monitor(&monitor, bar_size, bar_size, None, false);
    let open = show_position_for_monitor(&monitor, bar_size, open_tray_size, None, false);

    assert_eq!(closed, centered_window_position(&monitor, bar_size));
    assert_eq!(open, closed);
}

#[test]
fn reshow_in_center_centres_the_bar_not_the_open_tray() {
    let monitor = MonitorBounds {
        x: 1920,
        y: 0,
        width: 1920.0,
        height: 1080.0,
    };
    let bar_size = WindowDimensions {
        width: 800.0,
        height: 120.0,
    };
    let open_tray_size = WindowDimensions {
        width: 800.0,
        height: 120.0 * (1.0 + TRAY_TO_BAR_RATIO),
    };
    let saved = RelativeWindowPlacement {
        x_ratio: 0.10,
        y_ratio: 0.80,
    };

    let position = show_position_for_monitor(&monitor, bar_size, open_tray_size, Some(saved), true);

    assert_eq!(position, centered_window_position(&monitor, bar_size));
    assert_ne!(position, centered_window_position(&monitor, open_tray_size));
}

#[test]
fn centred_open_tray_is_moved_up_to_stay_on_a_short_monitor() {
    let monitor = MonitorBounds {
        x: 0,
        y: 0,
        width: 1920.0,
        height: 600.0,
    };
    let bar_size = WindowDimensions {
        width: 800.0,
        height: 120.0,
    };
    let open_tray_size = WindowDimensions {
        width: 800.0,
        height: 486.0,
    };
    let centered = centered_window_position(&monitor, bar_size);

    let position = show_position_for_monitor(&monitor, bar_size, open_tray_size, None, false);

    // Centring the bar puts the tray's bottom at 696, past the monitor's 600
    assert!(centered.y + 486 > 600);
    assert_eq!(position.x, centered.x);
    assert_eq!(position.y, 600 - 486);
}

#[test]
fn show_position_uses_center_without_saved_placement_even_after_hidden_position_drift() {
    let monitor = MonitorBounds {
        x: 0,
        y: 0,
        width: 1920.0,
        height: 1080.0,
    };
    let window_size = WindowDimensions {
        width: 800.0,
        height: 120.0,
    };
    let drifted_hidden_position = PhysicalPosition { x: 420, y: 720 };
    let centered = centered_window_position(&monitor, window_size);

    let position = show_position_for_monitor(&monitor, window_size, window_size, None, false);

    assert_ne!(drifted_hidden_position, centered);
    assert_ne!(position, drifted_hidden_position);
    assert_eq!(position, centered);
}

#[test]
fn show_position_uses_center_when_reshow_in_center_is_true_even_with_saved_placement() {
    let monitor = MonitorBounds {
        x: 1920,
        y: 0,
        width: 1920.0,
        height: 1080.0,
    };
    let window_size = WindowDimensions {
        width: 800.0,
        height: 120.0,
    };
    let saved = RelativeWindowPlacement {
        x_ratio: 0.10,
        y_ratio: 0.80,
    };

    let position = show_position_for_monitor(&monitor, window_size, window_size, Some(saved), true);
    let centered = centered_window_position(&monitor, window_size);

    assert_eq!(position, centered);
}

#[test]
fn saved_monitor_relative_placement_is_clamped_inside_monitor() {
    let monitor = MonitorBounds {
        x: 0,
        y: 0,
        width: 1920.0,
        height: 1080.0,
    };
    let window_size = WindowDimensions {
        width: 800.0,
        height: 120.0,
    };
    let saved = RelativeWindowPlacement {
        x_ratio: 1.50,
        y_ratio: -0.25,
    };

    let position = position_from_saved_placement(&monitor, window_size, saved);

    assert_eq!(position.x, 1120);
    assert_eq!(position.y, 0);
}

#[test]
fn saved_placement_restores_same_bar_top_when_tray_height_changes() {
    let monitor = MonitorBounds {
        x: 0,
        y: 0,
        width: 1920.0,
        height: 1080.0,
    };
    let dragged_position = PhysicalPosition { x: 500, y: 220 };
    let open_tray_size = WindowDimensions {
        width: 800.0,
        height: 520.0,
    };
    let closed_bar_size = WindowDimensions {
        width: 800.0,
        height: 120.0,
    };

    let saved = relative_placement_from_position(&monitor, open_tray_size, dragged_position);
    let restored = position_from_saved_placement(&monitor, closed_bar_size, saved);

    assert_eq!(restored.y, dragged_position.y);
}

#[test]
fn drag_position_near_center_stays_under_pointer_without_snap_adjustment() {
    let monitor = MonitorBounds {
        x: 0,
        y: 0,
        width: 1920.0,
        height: 1080.0,
    };
    let window_size = WindowDimensions {
        width: 800.0,
        height: 120.0,
    };
    let centered = centered_window_position(&monitor, window_size);
    let near_center = PhysicalPosition {
        x: centered.x + 10,
        y: centered.y + 10,
    };

    let drag_position = drag_position_for_window_move(near_center);

    assert_eq!(drag_position, near_center);
}

#[test]
fn drag_position_outside_monitor_is_not_adjusted_during_drag_move() {
    let monitor = MonitorBounds {
        x: 0,
        y: 0,
        width: 1920.0,
        height: 1080.0,
    };
    let window_size = WindowDimensions {
        width: 800.0,
        height: 120.0,
    };
    let outside_monitor = PhysicalPosition { x: -40, y: -20 };

    let drag_position = drag_position_for_window_move(outside_monitor);
    let persisted_position = clamp_position_to_monitor(&monitor, window_size, drag_position);

    assert_eq!(drag_position, outside_monitor);
    assert_eq!(persisted_position, PhysicalPosition { x: 0, y: 0 });
}
