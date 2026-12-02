//! Programs started by command actions (`spawn_detached`). Each test app has its own slots, so
//! these can run alongside the other tests.
#![cfg(any(target_os = "linux", target_os = "macos"))]

use super::*;
use tauri::Manager;
use tokio::time::{sleep, timeout};

fn test_app() -> tauri::App<tauri::test::MockRuntime> {
    let app = tauri::test::mock_app();
    app.manage(DetachedSlots::default());
    app
}

fn free_slots(app: &tauri::App<tauri::test::MockRuntime>) -> usize {
    app.state::<DetachedSlots>().0.available_permits()
}

async fn launch(
    app: &tauri::App<tauri::test::MockRuntime>,
    program: &str,
    arguments: &[&str],
) -> Result<(), String> {
    spawn_detached(
        program.to_string(),
        arguments
            .iter()
            .map(|argument| argument.to_string())
            .collect(),
        None,
        app.handle().clone(),
    )
    .await
}

#[test]
fn the_path_puts_where_cli_tools_are_installed_before_dynios_own() {
    let path = command_path("/usr/bin:/bin", "/Users/someone");

    assert_eq!(
        path,
        "/opt/homebrew/bin:/opt/homebrew/sbin:/usr/local/bin:/usr/local/sbin:/Users/someone/.local/bin:/Users/someone/bin:/usr/bin:/bin"
    );
}

#[tokio::test]
async fn refuses_when_every_slot_is_taken() {
    let app = test_app();
    let _taken = app
        .state::<DetachedSlots>()
        .0
        .clone()
        .try_acquire_many_owned(50)
        .unwrap();

    let result = launch(&app, "true", &[]).await;

    assert!(result
        .unwrap_err()
        .contains("Too many background processes"));
}

#[tokio::test]
async fn a_program_that_cant_be_started_gives_its_slot_back() {
    let app = test_app();

    let result = launch(&app, "/nonexistent/dynio-test-program", &[]).await;

    assert!(result.unwrap_err().contains("Failed to spawn"));
    assert_eq!(free_slots(&app), MAX_DETACHED);
}

#[tokio::test]
async fn a_program_gives_its_slot_back_when_it_exits() {
    let app = test_app();

    launch(&app, "sh", &["-c", "sleep 0.2"]).await.unwrap();
    assert_eq!(free_slots(&app), MAX_DETACHED - 1);

    timeout(Duration::from_secs(5), async {
        while free_slots(&app) < MAX_DETACHED {
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the slot wasn't given back after the program exited");
}

/// Taking a slot and checking the limit happen in one step, so programs started at the same
/// time can't go past it
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn programs_started_at_the_same_time_stay_within_the_limit() {
    let app = test_app();
    let _taken = app
        .state::<DetachedSlots>()
        .0
        .clone()
        .try_acquire_many_owned(48)
        .unwrap();

    let attempts = (0..5).map(|_| {
        let handle = app.handle().clone();
        tokio::spawn(async move {
            spawn_detached("sleep".to_string(), vec!["1".to_string()], None, handle).await
        })
    });
    let mut started = 0;
    for attempt in attempts {
        if attempt.await.unwrap().is_ok() {
            started += 1;
        }
    }

    assert_eq!(started, 2);
}
