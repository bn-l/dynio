//! Helpers for running commands the way the frontend does: `run_program` with a channel that
//! keeps every message sent on it

use super::*;
use std::sync::Mutex as StdMutex;
use tauri::ipc::InvokeResponseBody;
use tauri::Manager;
use tokio::time::{sleep, timeout};

pub(super) type Events = Arc<StdMutex<Vec<RunEvent>>>;

/// A channel like the one the frontend passes to `run_program`, and the messages sent on it
pub(super) fn capture() -> (Channel<RunEvent>, Events) {
    let events: Events = Arc::default();
    let sink = events.clone();
    let channel = Channel::new(move |body| {
        if let InvokeResponseBody::Json(json) = body {
            let event: RunEvent = serde_json::from_str(&json).expect("not a RunEvent");
            sink.lock().unwrap().push(event);
        }
        Ok(())
    });
    (channel, events)
}

pub(super) fn test_app() -> tauri::App<tauri::test::MockRuntime> {
    let app = tauri::test::mock_app();
    app.manage(KillChannel::default());
    app
}

/// Starts `program` with `arguments` (and an empty input) the way dynio runs a command
pub(super) fn start(
    app: &tauri::App<tauri::test::MockRuntime>,
    program: &str,
    arguments: &[&str],
) -> Events {
    let (channel, events) = capture();
    run_program(
        program.into(),
        None,
        arguments
            .iter()
            .map(|argument| argument.to_string())
            .collect(),
        String::new(),
        None,
        channel,
        app.handle().clone(),
    );
    events
}

/// Starts `program` with `arguments` and `input` as its last argument, as a typed query is
#[cfg(target_os = "windows")]
pub(super) fn start_with_input(
    app: &tauri::App<tauri::test::MockRuntime>,
    program: &str,
    arguments: &[&str],
    input: &str,
) -> Events {
    let (channel, events) = capture();
    run_program(
        program.into(),
        None,
        arguments.iter().map(|argument| argument.to_string()).collect(),
        input.into(),
        None,
        channel,
        app.handle().clone(),
    );
    events
}

/// Starts `sh -c script` in streaming (LLM) mode, where stdout is read as raw pieces
pub(super) fn start_streaming(app: &tauri::App<tauri::test::MockRuntime>, script: &str) -> Events {
    let (channel, events) = capture();
    run_program(
        "sh".into(),
        None,
        vec!["-c".into(), script.into()],
        String::new(),
        Some(true),
        channel,
        app.handle().clone(),
    );
    events
}

/// Starts `sh -c script`
pub(super) fn start_script(app: &tauri::App<tauri::test::MockRuntime>, script: &str) -> Events {
    start(app, "sh", &["-c", script])
}

/// Waits for the run to send `Exit` and returns everything it sent
pub(super) async fn finished(events: &Events) -> Vec<RunEvent> {
    // Generous, for slow CI runners: PowerShell can take 10 s to start on one
    timeout(Duration::from_secs(30), async {
        while !matches!(events.lock().unwrap().last(), Some(RunEvent::Exit(_))) {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the run never sent Exit");
    events.lock().unwrap().clone()
}

/// Waits for the run to end, with `Exit` or with `Error` (it couldn't start), and returns
/// everything it sent
#[cfg(target_os = "windows")]
pub(super) async fn ended(events: &Events) -> Vec<RunEvent> {
    timeout(Duration::from_secs(30), async {
        while !matches!(events.lock().unwrap().last(), Some(RunEvent::Exit(_) | RunEvent::Error(_))) {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the run never ended");
    events.lock().unwrap().clone()
}

/// The last stdout update a run sent
pub(super) fn last_stdout(events: &[RunEvent]) -> Vec<String> {
    events
        .iter()
        .rev()
        .find_map(|event| match event {
            RunEvent::Stdout(lines) => Some(lines.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

/// Waits for a test script to finish writing a line to `path` and returns it trimmed. The
/// scripts do this once they've started everything the test needs.
pub(super) async fn read_when_written(path: &std::path::Path) -> String {
    timeout(Duration::from_secs(5), async {
        loop {
            if let Ok(text) = std::fs::read_to_string(path) {
                if text.ends_with('\n') {
                    return text.trim().to_string();
                }
            }
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the script didn't write its file in time")
}

/// Waits up to `limit` for a process to be gone, and says whether it is
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(super) async fn gone_within(pid: nix::unistd::Pid, limit: Duration) -> bool {
    timeout(limit, async {
        while nix::sys::signal::kill(pid, None).is_ok() {
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .is_ok()
}
