use super::*;
use tauri::Manager;

/// Helper to create a mock app with managed state
fn create_test_app() -> tauri::App<tauri::test::MockRuntime> {
    let app = tauri::test::mock_app();
    app.manage(KillChannel::default());
    app.manage(Mutex::new(TrayState::default()));
    app
}

// Section 20: stop_running command with managed state

#[tokio::test]
async fn stop_running_with_no_active_process() {
    let app = create_test_app();
    let state = app.state::<KillChannel>();

    // Verify no sender initially
    assert!(state.kill_sender.lock().await.is_none());

    // Call stop_running directly with managed state - should be no-op
    stop_running(app.handle().clone()).await;

    // Still no sender (was None, remains None)
    assert!(state.kill_sender.lock().await.is_none());
}

#[tokio::test]
async fn stop_running_sends_kill_signal() {
    let app = create_test_app();
    let state = app.state::<KillChannel>();

    // Set up a kill channel
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    state.kill_sender.lock().await.replace(tx);

    // Call stop_running
    stop_running(app.handle().clone()).await;

    // Sender should have been taken
    assert!(state.kill_sender.lock().await.is_none());

    // Receiver should have received the signal
    assert!(rx.await.is_ok());
}

#[tokio::test]
async fn stop_running_clears_sender_after_use() {
    let app = create_test_app();
    let state = app.state::<KillChannel>();

    // Set up a kill channel
    let (tx, _rx) = tokio::sync::oneshot::channel::<()>();
    state.kill_sender.lock().await.replace(tx);

    // Call stop_running twice
    stop_running(app.handle().clone()).await;
    stop_running(app.handle().clone()).await; // Should be no-op

    // Sender should remain None
    assert!(state.kill_sender.lock().await.is_none());
}

// Section 21: open_tray/close_tray with managed state

// Section 19: run_program with managed state

// Testing commands that don't require window/runtime features

#[tokio::test]
async fn trim_path_command_works() {
    // trim_path doesn't need AppHandle, test it directly
    let result = trim_path("/home/user/file.txt".to_string()).await;
    assert!(result.is_ok());
    assert_eq!(result.unwrap(), "/home/user");
}

#[tokio::test]
async fn get_config_dir_command_works() {
    // get_config_dir doesn't need AppHandle, test it directly
    let result = get_config_dir().await;
    assert!(result.is_ok());
    assert!(result.unwrap().contains("dynio"));
}

// Spawn detached tests with state

#[tokio::test]
async fn spawn_detached_respects_max_limit() {
    use std::sync::atomic::Ordering;

    // Get current count
    let initial = ACTIVE_DETACHED.load(Ordering::Relaxed);

    // Temporarily set count to max
    ACTIVE_DETACHED.store(MAX_DETACHED, Ordering::Relaxed);

    // Try to spawn - should fail
    let result = spawn_detached(
        "echo".to_string(),
        vec!["test".to_string()],
        None,
    ).await;

    assert!(result.is_err());
    assert!(result.unwrap_err().contains("Too many background processes"));

    // Restore
    ACTIVE_DETACHED.store(initial, Ordering::Relaxed);
}
