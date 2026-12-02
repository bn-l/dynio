//! Commands called the way the frontend calls them: the same JSON keys, sent through Tauri's
//! own argument handling. Tauri looks each argument up by its camelCase name, so a key the
//! frontend spells differently never arrives. The frontend used to send `current_dir`, and
//! commands ran in dynio's own folder instead of the configured one.
//!
//! The JSON here must match what `Input.svelte` and `activator.ts` send.
#![cfg(any(target_os = "linux", target_os = "macos"))]

use super::*;
use serde_json::json;
use std::path::{Path, PathBuf};
use tauri::ipc::{CallbackFn, InvokeBody, InvokeResponseBody};
use tauri::test::{get_ipc_response, mock_builder, mock_context, noop_assets, INVOKE_KEY};
use tauri::webview::InvokeRequest;

/// Invokes a command with the given JSON arguments, as `invoke(cmd, args)` in the frontend does,
/// and returns once the command has returned
fn invoke(cmd: &str, args: serde_json::Value) -> Result<InvokeResponseBody, serde_json::Value> {
    let app = mock_builder()
        .manage(KillChannel::default())
        .manage(DetachedSlots::default())
        .invoke_handler(tauri::generate_handler![run_program, spawn_detached])
        .build(mock_context(noop_assets()))
        .expect("failed to build the app");
    let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .expect("failed to build the window");
    get_ipc_response(
        &webview,
        InvokeRequest {
            cmd: cmd.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            // The app's own origin on macOS and Linux. Since Tauri 2.11.1, commands invoked from
            // any other origin are refused unless a capability allows them.
            url: "tauri://localhost".parse().unwrap(),
            body: InvokeBody::Json(args),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        },
    )
}

/// Waits for a command to finish writing a line to `path` and returns it without the newline
fn read_when_written(path: &Path) -> String {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        if let Ok(text) = std::fs::read_to_string(path) {
            if text.ends_with('\n') {
                return text.trim_end().to_string();
            }
        }
        assert!(
            std::time::Instant::now() < deadline,
            "nothing was written to {}",
            path.display()
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// The folder as `pwd -P` prints it (macOS temp folders are behind a symlink)
fn physical(dir: &Path) -> PathBuf {
    std::fs::canonicalize(dir).unwrap()
}

#[test]
fn run_program_runs_in_the_folder_sent_as_current_dir() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("pwd");
    // The input is passed last, so the script gets the output file as $0
    invoke(
        "run_program",
        json!({
            "program": "sh",
            "arguments": ["-c", "pwd -P > \"$0\""],
            "input": out,
            "currentDir": dir.path(),
            "streaming": false,
            "onEvent": "__CHANNEL__:1",
        }),
    )
    .expect("run_program failed");

    assert_eq!(PathBuf::from(read_when_written(&out)), physical(dir.path()));
}

#[test]
fn spawn_detached_runs_in_the_folder_sent_as_current_dir() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("pwd");
    invoke(
        "spawn_detached",
        json!({
            "program": "sh",
            "arguments": ["-c", "pwd -P > \"$0\"", out],
            "currentDir": dir.path(),
        }),
    )
    .expect("spawn_detached failed");

    assert_eq!(PathBuf::from(read_when_written(&out)), physical(dir.path()));
}

/// A command action gets the same PATH as a command, so a Homebrew program can be named
/// without its folder when dynio is opened from Finder (a GUI app's PATH has no Homebrew)
#[test]
fn spawn_detached_gives_the_program_the_folders_of_a_shell_path() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("path");
    invoke(
        "spawn_detached",
        json!({
            "program": "sh",
            "arguments": ["-c", "echo \"$PATH\" > \"$0\"", out],
        }),
    )
    .expect("spawn_detached failed");

    let path = read_when_written(&out);
    assert!(path.starts_with("/opt/homebrew/bin:"), "PATH was {path}");
}
