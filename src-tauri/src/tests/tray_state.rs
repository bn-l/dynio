use super::*;

#[test]
fn tray_state_default_values() {
    let state = TrayState::default();
    assert_eq!(state.width, 0.0);
    assert_eq!(state.tray_closed_height, 0.0);
    assert_eq!(state.tray_open_height, 0.0);
    assert!(!state.currently_open);
}

