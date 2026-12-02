//! What activating a line of output can do besides copying and opening: start a program for a
//! command action, or find the folder to reveal

use crate::error::SerError;
use crate::run::base_command;
use std::process::Stdio;
use tauri::{AppHandle, Manager, Runtime};

#[tauri::command]
pub async fn trim_path(path: String) -> Result<String, SerError> {
    let path = std::path::Path::new(&path);
    let parent_path = path.parent().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Path has no parent directory",
        )
    })?;
    let parent_str = parent_path.to_str().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Path contains invalid UTF-8",
        )
    })?;
    Ok(parent_str.to_string())
}

/// The most programs command actions can have running at once
pub(crate) const MAX_DETACHED: usize = 50;

/// Room for the programs command actions start (`spawn_detached`), one permit each
pub(crate) struct DetachedSlots(pub(crate) std::sync::Arc<tokio::sync::Semaphore>);

impl Default for DetachedSlots {
    fn default() -> Self {
        Self(std::sync::Arc::new(tokio::sync::Semaphore::new(
            MAX_DETACHED,
        )))
    }
}

/// Starts a program for a command action and leaves it running, however long that is
#[tauri::command]
pub async fn spawn_detached<R: Runtime>(
    program: String,
    arguments: Vec<String>,
    current_dir: Option<String>,
    app_handle: AppHandle<R>,
) -> Result<(), String> {
    // The permit is given back when it's dropped: when the program exits, or straight away if
    // it can't be started
    let slot = app_handle
        .state::<DetachedSlots>()
        .0
        .clone()
        .try_acquire_owned()
        .map_err(|_| format!("Too many background processes ({MAX_DETACHED}/{MAX_DETACHED})"))?;

    let mut command = base_command(&program);
    command
        .args(&arguments)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(dir) = current_dir {
        command.current_dir(dir);
    }
    let mut child = command
        .spawn()
        .map_err(|e| format!("Failed to spawn {}: {}", program, e))?;

    // Waiting reaps the program when it exits
    tokio::spawn(async move {
        let _ = child.wait().await;
        drop(slot);
    });
    Ok(())
}
