// The app items and the std/tokio names the test files use, which each gets with `use super::*`
use crate::activate::*;
use crate::config::*;
use crate::error::*;
use crate::run::*;
use crate::window::placement::*;
use crate::window::*;
use std::io::Cursor;
use std::process::Stdio;
use std::sync::Arc;
use tauri::ipc::Channel;
use tauri::{PhysicalPosition, PhysicalSize};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::watch;
use tokio::time::Duration;

mod commands;
mod config;
mod detached;
mod ipc;
mod ipc_contract;
mod run_program;
mod runs;
mod settings;
mod stop_running;
mod support;
mod tray_state;
mod unicode;
mod window;

#[cfg(target_os = "windows")]
mod windows_commands;
#[cfg(target_os = "windows")]
mod windows_platform;

#[cfg(target_os = "macos")]
mod macos_platform;
