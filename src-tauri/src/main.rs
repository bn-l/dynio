// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use flexi_logger::{Cleanup, Criterion, FileSpec, Logger, Naming};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::process::Stdio;
use std::time::Instant;
use tauri::{
    AppHandle, DragDropEvent, Emitter, Manager, PhysicalPosition, PhysicalSize, Runtime, Size,
    WebviewWindow, WindowEvent,
};
use tokio::io::{AsyncBufReadExt, AsyncReadExt};
use tokio::time::Duration;
#[cfg(target_os = "windows")]
use winapi::um::winbase::CREATE_NO_WINDOW;

use tauri::ipc::Channel;
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

mod general_settings;
use general_settings::GeneralSettings;

#[cfg(desktop)]
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

use tauri_plugin_autostart::ManagerExt as AutostartManagerExt;

#[cfg(target_os = "macos")]
use tauri_nspanel::{
    objc2::{msg_send, ClassType, Message},
    objc2_app_kit::NSWindowCollectionBehavior,
    objc2_foundation::NSObjectProtocol,
    panel, ManagerExt, StyleMask, WebviewWindowExt,
};

// Define a panel type that can become key window (to receive keyboard input)
// but doesn't activate the application
#[cfg(target_os = "macos")]
panel!(DynioPanel {
    config: {
        can_become_key_window: true,
        can_become_main_window: false,
    }
});

const POLL_DELAY_MS: u64 = 16;
/// How long a stopped command gets to exit by itself before it's killed (see `stop_child`).
/// Enough for ffmpeg to finish writing the file it was making.
const STOP_GRACE: Duration = Duration::from_secs(5);
type VecSender = tokio::sync::watch::Sender<Vec<String>>;

// Window sizing constants (relative to screen dimensions)
const SCREEN_TO_WIDTH_RATIO: f64 = 0.42;
const HEIGHT_TO_WIDTH_RATIO: f64 = 0.16;
const TRAY_TO_BAR_RATIO: f64 = 3.05;
const Y_OFFSET_RATIO: f64 = 0.05; // 5% of screen height above center
const DRAG_FALLBACK_FINISH_DELAY_MS: u64 = 10_000;

#[derive(Clone, Copy, Debug, PartialEq)]
struct MonitorBounds {
    x: i32,
    y: i32,
    width: f64,
    height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct WindowDimensions {
    width: f64,
    height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct RelativeWindowPlacement {
    x_ratio: f64,
    y_ratio: f64,
}

/// Where the window was last dragged to on each monitor. Kept in memory only, so every
/// launch starts centred and drags are remembered until the app quits.
#[derive(Debug, Default)]
struct WindowPlacementStore {
    monitors: HashMap<String, RelativeWindowPlacement>,
}

#[derive(Clone, Copy, Debug, Default)]
struct WindowDragState {
    active: bool,
    last_position: Option<PhysicalPosition<i32>>,
    last_move_at: Option<Instant>,
    settle_task_running: bool,
}

fn home_dir() -> std::path::PathBuf {
    dirs::home_dir().expect("Could not get home dir")
}

fn config_dir() -> std::path::PathBuf {
    config_dir_for(std::env::var_os("XDG_CONFIG_HOME"), &home_dir())
}

/// dynio's folder in `$XDG_CONFIG_HOME`, or in `~/.config` when that's not set. An empty
/// `XDG_CONFIG_HOME` counts as not set, as the XDG Base Directory spec says.
fn config_dir_for(xdg_config_home: Option<std::ffi::OsString>, home: &std::path::Path) -> std::path::PathBuf {
    match xdg_config_home.filter(|dir| !dir.is_empty()) {
        Some(dir) => std::path::PathBuf::from(dir).join("dynio"),
        None => home.join(".config").join("dynio"),
    }
}

#[cfg(target_os = "windows")]
fn build_windows_command(program: &str, arguments: &[String], input: &str) -> String {
    format!(
        r#""chcp 65001 >nul && {} {} {}""#,
        format!("\"{}\"", program),
        arguments.join(" "),
        format!("\"{}\"", input)
    )
}

#[derive(Debug, thiserror::Error)]
enum SerError {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("Failed to run '{program}': {source}")]
    SpawnFailed {
        program: String,
        source: std::io::Error,
    },
}
impl serde::Serialize for SerError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(self.to_string().as_ref())
    }
}

/// What a running command sends to the frontend, on the channel it was started with
#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(Deserialize, Debug, PartialEq))]
#[serde(rename_all = "camelCase", tag = "event", content = "data")]
enum RunEvent {
    /// All of stdout so far: lines, or raw chunks when streaming
    Stdout(Vec<String>),
    /// All of stderr so far
    Stderr(Vec<String>),
    /// The command couldn't be started
    Error(String),
    /// The command ended by itself, after all its output was sent. No code if a signal ended it.
    Exit(Option<i32>),
}

/// The way to stop the run that's going. `run_program` and `stop_running` are non-async
/// commands, which Tauri runs on the main thread in the order they arrive, so a stop can't
/// overtake the start it follows and a newer run always stops the one before it.
#[derive(Default)]
struct KillChannel {
    kill_sender: std::sync::Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
}

/// Reads output line by line. Used for stderr, and for stdout outside LLM mode. A line that
/// isn't valid UTF-8 (a Latin-1 file name, say) is shown with U+FFFD in place of the bad bytes,
/// and reading goes on.
async fn read_and_send_lines<R>(reader: R, sender: VecSender)
where
    R: tokio::io::AsyncBufRead + Unpin,
{
    let mut lines = reader.split(b'\n');
    while let Ok(Some(mut line)) = lines.next_segment().await {
        // Lines may end in CRLF, as tokio's `lines()` allows
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        let line = String::from_utf8_lossy(&line).into_owned();
        sender.send_modify(|vec| vec.push(line));
    }
}

/// Reads stdout as raw chunks, sending the text as soon as it arrives. Used for LLM streaming,
/// where tokens arrive without newlines between them. A read can end in the middle of a
/// character, so those bytes wait for the next read.
async fn read_and_send_chunks<R>(mut reader: tokio::io::BufReader<R>, sender: VecSender)
where
    R: tokio::io::AsyncRead + Unpin,
{
    let mut buf = [0u8; 1024];
    let mut pending = Vec::new();
    while let Ok(n @ 1..) = reader.read(&mut buf).await {
        pending.extend_from_slice(&buf[..n]);
        let text = take_complete_text(&mut pending);
        if !text.is_empty() {
            sender.send_modify(|vec| vec.push(text));
        }
    }
    if !pending.is_empty() {
        let rest = String::from_utf8_lossy(&pending).into_owned();
        sender.send_modify(|vec| vec.push(rest));
    }
}

/// Takes the text off the front of `bytes`, leaving behind the start of a character whose
/// other bytes haven't arrived yet. Bytes that can never be UTF-8 become U+FFFD.
fn take_complete_text(bytes: &mut Vec<u8>) -> String {
    let mut text = String::new();
    loop {
        let error = match std::str::from_utf8(bytes) {
            Ok(valid) => {
                text.push_str(valid);
                bytes.clear();
                return text;
            }
            Err(error) => error,
        };
        let valid_up_to = error.valid_up_to();
        text.push_str(&String::from_utf8_lossy(&bytes[..valid_up_to]));
        match error.error_len() {
            // The bytes end partway through a character
            None => {
                bytes.drain(..valid_up_to);
                return text;
            }
            Some(invalid) => {
                text.push(char::REPLACEMENT_CHARACTER);
                bytes.drain(..valid_up_to + invalid);
            }
        }
    }
}

/// Sends what a reader has collected so far on the run's channel, at most every
/// `POLL_DELAY_MS`. Ends once the reader has ended and its last update is sent.
async fn collect(
    mut collected: tokio::sync::watch::Receiver<Vec<String>>,
    on_event: Channel<RunEvent>,
    event: fn(Vec<String>) -> RunEvent,
    dedup: bool,
) {
    loop {
        let mut update = collected.borrow_and_update().clone();
        if dedup {
            update.dedup();
        }
        log::debug!("sending {} items of output", update.len());
        let _ = on_event.send(event(update));
        if collected.changed().await.is_err() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(POLL_DELAY_MS)).await;
    }
}

/// Stops a running command and everything it started, like the programs in a script's
/// pipeline. `run` makes each command the leader of its own process group, whose ID is the
/// command's (`group`), so the whole group can be signalled at once.
///
/// They're asked to stop first (SIGTERM), so a script can clean up with `trap`. If anything in
/// the group is still running after `grace`, the whole group is killed (SIGKILL). That includes
/// a program the command started that ignores SIGTERM after the command itself has exited.
/// Errors are ignored: they only mean the group has already gone (macOS says EPERM when
/// everything in it has exited but the command hasn't been waited for yet).
#[cfg(any(target_os = "linux", target_os = "macos"))]
async fn stop_child(child: &mut tokio::process::Child, group: u32, grace: Duration) {
    use nix::sys::signal::{killpg, Signal};
    use nix::unistd::Pid;

    let Ok(group) = i32::try_from(group).map(Pid::from_raw) else {
        return;
    };
    let _ = killpg(group, Signal::SIGTERM);
    let group_gone = async {
        let _ = child.wait().await;
        // The command is reaped, so the group ID can't be reused while anything is left in it
        while killpg(group, None).is_ok() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    if tokio::time::timeout(grace, group_gone).await.is_err() {
        let _ = killpg(group, Signal::SIGKILL);
        let _ = child.wait().await;
    }
}

/// Windows has no process groups, so only the command itself is killed, straight away
#[cfg(target_os = "windows")]
async fn stop_child(child: &mut tokio::process::Child, _group: u32, _grace: Duration) {
    let _ = child.kill().await;
}

/// A command for `program` with what every command dynio starts needs: the folders of a shell's
/// PATH (macOS/Linux), no console window (Windows), and no stdin. dynio's own stdin is the
/// terminal under `just dev`, and a command reading it would hang.
fn base_command(program: &str) -> tokio::process::Command {
    let mut command = tokio::process::Command::new(program);
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    command.env(
        "PATH",
        command_path(
            &std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin:/usr/sbin:/sbin".to_string()),
            &std::env::var("HOME").unwrap_or_default(),
        ),
    );
    #[cfg(target_os = "windows")]
    command.creation_flags(CREATE_NO_WINDOW);
    command.stdin(Stdio::null());
    command
}

/// The PATH commands get: where CLI tools are usually installed, then dynio's own PATH. GUI apps
/// on macOS don't get the user's shell PATH, so without these Homebrew's tools aren't found.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn command_path(path: &str, home: &str) -> String {
    let extra_paths = [
        "/opt/homebrew/bin", // Apple Silicon Homebrew
        "/opt/homebrew/sbin",
        "/usr/local/bin", // Intel Homebrew / manual installs
        "/usr/local/sbin",
        &format!("{home}/.local/bin"),
        &format!("{home}/bin"),
    ];
    format!("{}:{path}", extra_paths.join(":"))
}

/// Starts a run of a command, with `input` as its last argument. It stops the run before it and
/// returns at once; the output arrives on `on_event`.
#[tauri::command]
fn run_program<R: Runtime>(
    program: String,
    current_dir: Option<String>,
    arguments: Vec<String>,
    input: String,
    streaming: Option<bool>,
    on_event: Channel<RunEvent>,
    app_handle: AppHandle<R>,
) {
    let (stop, stopped) = tokio::sync::oneshot::channel();
    let previous = app_handle
        .state::<KillChannel>()
        .kill_sender
        .lock()
        .expect("kill channel lock poisoned")
        .replace(stop);
    if let Some(previous) = previous {
        let _ = previous.send(());
    }
    tauri::async_runtime::spawn(run(
        program,
        current_dir,
        arguments,
        input,
        streaming.unwrap_or(false),
        on_event,
        stopped,
    ));
}

/// Stops the run that's going, and everything its command started
#[tauri::command]
fn stop_running<R: Runtime>(app_handle: AppHandle<R>) {
    let sender = app_handle
        .state::<KillChannel>()
        .kill_sender
        .lock()
        .expect("kill channel lock poisoned")
        .take();
    if let Some(sender) = sender {
        let _ = sender.send(());
    }
}

/// One run of `run_program`. It starts nothing if it was stopped before it got going. Otherwise
/// it streams the command's output on `on_event` and sends `Exit` after all of it. A stop ends
/// the command and everything it started, and nothing more is sent.
async fn run(
    program: String,
    current_dir: Option<String>,
    arguments: Vec<String>,
    input: String,
    streaming: bool,
    on_event: Channel<RunEvent>,
    mut stopped: tokio::sync::oneshot::Receiver<()>,
) {
    use tokio::sync::oneshot::error::TryRecvError;
    if !matches!(stopped.try_recv(), Err(TryRecvError::Empty)) {
        log::debug!("run of {program} stopped before it started");
        return;
    }

    #[cfg(target_os = "windows")]
    let mut command = base_command("cmd");

    #[cfg(target_os = "windows")]
    {
        let cmd = build_windows_command(&program, &arguments, &input);
        log::debug!("|>{cmd}<|");
        command.arg("/C");
        command.raw_arg(&cmd);
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    let mut command = base_command(&program);

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        command.args(arguments);
        command.arg(input);
        // Its own process group, so stopping it stops everything it started too (`stop_child`)
        command.process_group(0);
    }

    if let Some(ref dir) = current_dir {
        command.current_dir(std::path::Path::new(dir));
    }

    command.stdout(Stdio::piped()).stderr(Stdio::piped());

    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(source) => {
            log::debug!("couldn't start {program}: {source:?}");
            let _ = on_event.send(RunEvent::Error(
                SerError::SpawnFailed { program, source }.to_string(),
            ));
            return;
        }
    };
    let Some(group) = child.id() else {
        return;
    };
    log::debug!("started {program} as {group}");
    let stdout_pipe = child.stdout.take().expect("stdout is piped");
    let stderr_pipe = child.stderr.take().expect("stderr is piped");

    let (stdout_sender, stdout_collected) = tokio::sync::watch::channel(Vec::new());
    let (stderr_sender, stderr_collected) = tokio::sync::watch::channel(Vec::new());
    // Streaming (LLM mode) reads stdout as raw chunks, which arrive without newlines between
    // tokens. Stderr is always read in lines.
    let stdout_reader = if streaming {
        tokio::spawn(read_and_send_chunks(
            tokio::io::BufReader::new(stdout_pipe),
            stdout_sender,
        ))
    } else {
        tokio::spawn(read_and_send_lines(
            tokio::io::BufReader::new(stdout_pipe),
            stdout_sender,
        ))
    };
    let stderr_reader = tokio::spawn(read_and_send_lines(
        tokio::io::BufReader::new(stderr_pipe),
        stderr_sender,
    ));
    let mut readers = [stdout_reader, stderr_reader];
    let collectors = [
        // Line output has repeated lines removed. Streamed pieces are cut wherever a read ends, and
        // two identical ones in a row ("\n", "\n") are both part of the reply.
        tokio::spawn(collect(stdout_collected, on_event.clone(), RunEvent::Stdout, !streaming)),
        tokio::spawn(collect(stderr_collected, on_event.clone(), RunEvent::Stderr, false)),
    ];

    tokio::select! {
        // The command ended. A program it started in the background can keep its output open,
        // and the run isn't over until that closes too.
        status = async {
            let status = child.wait().await;
            for reader in &mut readers {
                let _ = reader.await;
            }
            status
        } => {
            // The readers have ended, so the collectors send their last update and stop
            for collector in collectors {
                let _ = collector.await;
            }
            let code = match status {
                Ok(status) => status.code(),
                Err(error) => {
                    log::debug!("couldn't wait for {program}: {error:?}");
                    Some(-1)
                }
            };
            let _ = on_event.send(RunEvent::Exit(code));
        }
        _ = &mut stopped => {
            log::debug!("stopping {program}");
            stop_child(&mut child, group, STOP_GRACE).await;
            // A reader waiting for output that will never come only ends when it's aborted
            for task in readers.iter().chain(&collectors) {
                task.abort();
            }
        }
    }
}

/// The window's size with the tray closed (just the bar) and open, and which it should be.
///
/// Its lock is only held briefly and never while calling a window method. From any thread but
/// the main one, a window method waits for the main thread, and showing the window on the main
/// thread takes this lock: holding it across a window call could freeze both. The global shortcut
/// handler runs on its own thread on Linux, so it's this rule, not which thread runs what, that
/// prevents that.
#[derive(Clone, Copy)]
struct TrayState {
    width: f64,
    tray_closed_height: f64,
    tray_open_height: f64,
    currently_open: bool,
    max_window_width: f64,
}
impl Default for TrayState {
    fn default() -> Self {
        TrayState {
            width: 0.0,
            tray_closed_height: 0.0,
            tray_open_height: 0.0,
            currently_open: false,
            max_window_width: f64::INFINITY,
        }
    }
}

impl TrayState {
    /// The height the window should be now
    fn height(&self) -> f64 {
        if self.currently_open {
            self.tray_open_height
        } else {
            self.tray_closed_height
        }
    }
}

/// A copy of the tray state, taken with the lock held only for the copy
fn tray_state<R: Runtime>(app_handle: &AppHandle<R>) -> TrayState {
    *app_handle
        .state::<std::sync::Mutex<TrayState>>()
        .lock()
        .expect("tray state lock poisoned")
}

fn clamp_i32(value: i32, min: i32, max: i32) -> i32 {
    value.clamp(min, max.max(min))
}

fn centered_window_position(
    monitor: &MonitorBounds,
    window_size: WindowDimensions,
) -> PhysicalPosition<i32> {
    let x = monitor.x + ((monitor.width - window_size.width) / 2.0) as i32;
    let y = monitor.y
        + ((monitor.height - window_size.height) / 2.0 - (monitor.height * Y_OFFSET_RATIO)) as i32;
    PhysicalPosition { x, y }
}

fn clamp_position_to_monitor(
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

fn position_from_saved_placement(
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

fn relative_placement_from_position(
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
fn show_position_for_monitor(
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

fn drag_position_for_window_move(position: PhysicalPosition<i32>) -> PhysicalPosition<i32> {
    position
}

fn monitor_bounds(monitor: &tauri::Monitor) -> MonitorBounds {
    MonitorBounds {
        x: monitor.position().x,
        y: monitor.position().y,
        width: monitor.size().width as f64,
        height: monitor.size().height as f64,
    }
}

fn monitor_key(monitor: &tauri::Monitor) -> String {
    let name = monitor.name().map(String::as_str).unwrap_or("unknown");
    format!(
        "{}:{}x{}:{:.3}",
        name,
        monitor.size().width,
        monitor.size().height,
        monitor.scale_factor()
    )
}

fn point_for_monitor_lookup<R: Runtime>(window: &WebviewWindow<R>, x: f64, y: f64) -> (f64, f64) {
    #[cfg(target_os = "macos")]
    {
        let scale_factor = window.scale_factor().unwrap_or(1.0);
        (x / scale_factor, y / scale_factor)
    }

    #[cfg(not(target_os = "macos"))]
    {
        (x, y)
    }
}

fn monitor_at_cursor<R: Runtime>(window: &WebviewWindow<R>) -> Option<tauri::Monitor> {
    let cursor_pos = match window.cursor_position() {
        Ok(pos) => pos,
        Err(err) => {
            log::debug!(
                "Could not get cursor position: {:?}, skipping reposition",
                err
            );
            return None;
        }
    };

    let cursor_for_monitor = point_for_monitor_lookup(window, cursor_pos.x, cursor_pos.y);
    window
        .monitor_from_point(cursor_for_monitor.0, cursor_for_monitor.1)
        .ok()
        .flatten()
}

fn monitor_at_window_center<R: Runtime>(
    window: &WebviewWindow<R>,
    position: PhysicalPosition<i32>,
    window_size: WindowDimensions,
) -> Option<tauri::Monitor> {
    let center_x = position.x as f64 + (window_size.width / 2.0);
    let center_y = position.y as f64 + (window_size.height / 2.0);
    let point = point_for_monitor_lookup(window, center_x, center_y);
    window.monitor_from_point(point.0, point.1).ok().flatten()
}

fn window_dimensions_from_monitor(screen_width: f64, max_window_width: f64) -> WindowDimensions {
    let width = (screen_width * SCREEN_TO_WIDTH_RATIO).min(max_window_width);
    WindowDimensions {
        width,
        height: width * HEIGHT_TO_WIDTH_RATIO,
    }
}

fn reshow_in_center_setting() -> bool {
    load_general_settings(&config_dir()).reshow_in_center
}

/// Records that the tray is open or closed and, if the window is showing, resizes it. A hidden
/// window is resized when it's shown (`sync_tray_size`).
fn set_tray_open<R: Runtime>(app_handle: &AppHandle<R>, open: bool) {
    let window = app_handle
        .get_webview_window("main")
        .expect("Could not get main window");
    let tray = {
        let tray_lock = app_handle.state::<std::sync::Mutex<TrayState>>();
        let mut state = tray_lock.lock().expect("tray state lock poisoned");
        if state.currently_open == open {
            return;
        }
        state.currently_open = open;
        *state
    };
    // The lock is released before touching the window (see `TrayState`)
    if !window.is_visible().unwrap_or(false) {
        log::info!("tray open={open}: window hidden, deferring resize");
        return;
    }
    let position = window.outer_position().unwrap_or_default();
    let _ = window.set_size(Size::Physical(PhysicalSize {
        width: tray.width as u32,
        height: tray.height() as u32,
    }));
    let _ = window.set_position(position);
    log::info!(
        "tray open={open}: resized to {}x{} at ({}, {})",
        tray.width as u32,
        tray.height() as u32,
        position.x,
        position.y
    );
}

/// Non-async, so Tauri runs the tray commands on the main thread in the order they arrive
#[tauri::command]
fn open_tray<R: Runtime>(app_handle: AppHandle<R>) {
    set_tray_open(&app_handle, true);
}

#[tauri::command]
fn close_tray<R: Runtime>(app_handle: AppHandle<R>) {
    set_tray_open(&app_handle, false);
}

/// Ensures the window size matches the current tray state. Called before showing the window
/// so that any open/close that was deferred while the window was hidden gets applied.
fn sync_tray_size<R: Runtime>(app_handle: &AppHandle<R>) {
    let Some(window) = app_handle.get_webview_window("main") else {
        return;
    };
    let tray = tray_state(app_handle);
    let current_size = window.outer_size().unwrap_or_default();

    if (f64::from(current_size.height) - tray.height()).abs() > 1.0 {
        let current_pos = window.outer_position().unwrap_or_default();
        log::info!(
            "sync_tray_size: resizing from {}x{} to {}x{} at ({}, {})",
            current_size.width,
            current_size.height,
            tray.width as u32,
            tray.height() as u32,
            current_pos.x,
            current_pos.y
        );
        let _ = window.set_size(Size::Physical(PhysicalSize {
            width: tray.width as u32,
            height: tray.height() as u32,
        }));
        let _ = window.set_position(current_pos);
    }
}

/// Repositions and resizes the window on the monitor where the cursor is located.
fn reposition_to_cursor_monitor<R: Runtime>(app_handle: &AppHandle<R>) {
    let Some(window) = app_handle.get_webview_window("main") else {
        log::error!("Could not get main window for repositioning");
        return;
    };

    let Some(monitor) = monitor_at_cursor(&window) else {
        log::debug!("Could not find monitor at cursor position");
        return;
    };

    log::info!(
        "reposition_to_cursor_monitor: placing on monitor at pos=({}, {}), size={}x{}",
        monitor.position().x,
        monitor.position().y,
        monitor.size().width,
        monitor.size().height
    );

    let bounds = monitor_bounds(&monitor);

    // Size the window for this monitor. The lock is released before touching the window.
    let tray = {
        let tray_lock = app_handle.state::<std::sync::Mutex<TrayState>>();
        let mut state = tray_lock.lock().expect("tray state lock poisoned");
        let dimensions = window_dimensions_from_monitor(bounds.width, state.max_window_width);
        state.width = dimensions.width;
        state.tray_closed_height = dimensions.height;
        state.tray_open_height = dimensions.height * TRAY_TO_BAR_RATIO + dimensions.height;
        *state
    };
    let dimensions = WindowDimensions {
        width: tray.width,
        height: tray.tray_closed_height,
    };
    let height = tray.height();
    let window_size = WindowDimensions {
        width: dimensions.width,
        height,
    };
    let saved = app_handle
        .state::<std::sync::Mutex<WindowPlacementStore>>()
        .lock()
        .expect("window placement lock poisoned")
        .monitors
        .get(&monitor_key(&monitor))
        .copied();
    let target_position = show_position_for_monitor(
        &bounds,
        dimensions,
        window_size,
        saved,
        reshow_in_center_setting(),
    );

    let _ = window.set_size(Size::Physical(PhysicalSize {
        width: dimensions.width as u32,
        height: height as u32,
    }));
    let _ = window.set_position(target_position);

    log::info!(
        "reposition_to_cursor_monitor: repositioned to {}x{} at ({}, {})",
        dimensions.width as u32,
        height as u32,
        target_position.x,
        target_position.y
    );
}

fn toggle_main_window<R: Runtime>(app_handle: &AppHandle<R>) {
    log::debug!("toggling main window");

    // Get window for position logging (works on all platforms)
    let window = app_handle.get_webview_window("main");

    #[cfg(target_os = "macos")]
    {
        // On macOS, use the panel API to avoid focus stealing
        if let Ok(panel) = app_handle.get_webview_panel("main") {
            if panel.is_visible() {
                if let Some(ref w) = window {
                    let pos = w
                        .outer_position()
                        .unwrap_or(PhysicalPosition { x: 0, y: 0 });
                    let size = w.outer_size().unwrap_or(PhysicalSize {
                        width: 0,
                        height: 0,
                    });
                    log::info!(
                        "toggle_main_window HIDE: pos=({}, {}), size={}x{}",
                        pos.x,
                        pos.y,
                        size.width,
                        size.height
                    );
                }
                panel.hide();
                let _ = app_handle.emit("main_hide_unhide", "hide");
            } else {
                if let Some(ref w) = window {
                    let pos = w
                        .outer_position()
                        .unwrap_or(PhysicalPosition { x: 0, y: 0 });
                    let size = w.outer_size().unwrap_or(PhysicalSize {
                        width: 0,
                        height: 0,
                    });
                    log::info!(
                        "toggle_main_window SHOW (before reposition): pos=({}, {}), size={}x{}",
                        pos.x,
                        pos.y,
                        size.width,
                        size.height
                    );
                }
                // Reposition to cursor's monitor before showing
                reposition_to_cursor_monitor(app_handle);
                // Apply any tray open/close that was deferred while hidden
                sync_tray_size(app_handle);
                if let Some(ref w) = window {
                    let pos = w
                        .outer_position()
                        .unwrap_or(PhysicalPosition { x: 0, y: 0 });
                    let size = w.outer_size().unwrap_or(PhysicalSize {
                        width: 0,
                        height: 0,
                    });
                    log::info!(
                        "toggle_main_window SHOW (after reposition): pos=({}, {}), size={}x{}",
                        pos.x,
                        pos.y,
                        size.width,
                        size.height
                    );
                }
                // show_and_make_key shows the panel and makes it key window
                // (receives keyboard input) without activating the app
                panel.show_and_make_key();
                if let Some(ref w) = window {
                    let pos = w
                        .outer_position()
                        .unwrap_or(PhysicalPosition { x: 0, y: 0 });
                    log::info!(
                        "toggle_main_window SHOW (after show_and_make_key): pos=({}, {})",
                        pos.x,
                        pos.y
                    );
                }
                let _ = app_handle.emit("main_hide_unhide", "unhide");
            }
        } else {
            log::error!("Could not get main panel");
        }
    }

    #[cfg(not(target_os = "macos"))]
    {
        if let Some(window) = window {
            let visible = window.is_visible().unwrap_or(false);
            let focused = window.is_focused().unwrap_or(false);
            if !visible {
                let pos = window
                    .outer_position()
                    .unwrap_or(PhysicalPosition { x: 0, y: 0 });
                let size = window.outer_size().unwrap_or(PhysicalSize {
                    width: 0,
                    height: 0,
                });
                log::info!(
                    "toggle_main_window SHOW (before reposition): pos=({}, {}), size={}x{}",
                    pos.x,
                    pos.y,
                    size.width,
                    size.height
                );
                // Reposition to cursor's monitor before showing
                reposition_to_cursor_monitor(app_handle);
                // Apply any tray open/close that was deferred while hidden
                sync_tray_size(app_handle);
                let pos = window
                    .outer_position()
                    .unwrap_or(PhysicalPosition { x: 0, y: 0 });
                log::info!(
                    "toggle_main_window SHOW (after reposition): pos=({}, {})",
                    pos.x,
                    pos.y
                );
                let _ = window.show();
                let _ = window.set_focus();
                let pos = window
                    .outer_position()
                    .unwrap_or(PhysicalPosition { x: 0, y: 0 });
                log::info!(
                    "toggle_main_window SHOW (after show): pos=({}, {})",
                    pos.x,
                    pos.y
                );
                let _ = app_handle.emit("main_hide_unhide", "unhide");
            } else if !focused {
                log::debug!("Window was not focused, setting focus");
                let _ = window.set_focus();
            } else {
                let pos = window
                    .outer_position()
                    .unwrap_or(PhysicalPosition { x: 0, y: 0 });
                let size = window.outer_size().unwrap_or(PhysicalSize {
                    width: 0,
                    height: 0,
                });
                log::info!(
                    "toggle_main_window HIDE: pos=({}, {}), size={}x{}",
                    pos.x,
                    pos.y,
                    size.width,
                    size.height
                );
                let _ = window.hide();
                let _ = app_handle.emit("main_hide_unhide", "hide");
            }
        }
    }
}

#[tauri::command]
async fn hide_main<R: Runtime>(app_handle: AppHandle<R>) {
    if let Some(window) = app_handle.get_webview_window("main") {
        let pos = window
            .outer_position()
            .unwrap_or(PhysicalPosition { x: 0, y: 0 });
        let size = window.outer_size().unwrap_or(PhysicalSize {
            width: 0,
            height: 0,
        });
        log::info!(
            "hide_main: pos=({}, {}), size={}x{}",
            pos.x,
            pos.y,
            size.width,
            size.height
        );
        let _ = window.hide();
        let _ = app_handle.emit("main_hide_unhide", "hide");
    }
}

fn remember_window_placement<R: Runtime>(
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

fn finish_window_drag_if_current<R: Runtime>(app_handle: &AppHandle<R>, expected_active: bool) {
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

fn schedule_window_drag_finish<R: Runtime>(app_handle: AppHandle<R>) {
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

fn handle_window_moved<R: Runtime>(app_handle: &AppHandle<R>, position: PhysicalPosition<i32>) {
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

fn register_window_event_handlers<R: Runtime>(app_handle: AppHandle<R>) {
    let Some(window) = app_handle.get_webview_window("main") else {
        return;
    };
    let event_app_handle = app_handle.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::Moved(position) => handle_window_moved(&event_app_handle, *position),
        // A file dragged in from another app leaves that app focused. Take focus so Enter
        // reaches the input, which the frontend has just filled with the file's path.
        WindowEvent::DragDrop(DragDropEvent::Drop { .. }) => make_main_key(&event_app_handle),
        _ => {}
    });
}

/// Gives the main window keyboard focus. On macOS the panel becomes the key window without
/// activating the app, the same as when it's shown.
fn make_main_key<R: Runtime>(app_handle: &AppHandle<R>) {
    #[cfg(target_os = "macos")]
    if let Ok(panel) = app_handle.get_webview_panel("main") {
        panel.make_key_window();
    }
    #[cfg(not(target_os = "macos"))]
    if let Some(window) = app_handle.get_webview_window("main") {
        let _ = window.set_focus();
    }
}

/// How long to wait, after a mouse button is let go over the window, for a dropped file to give
/// the window focus back (see `hide_main_on_focus_lost`).
#[cfg(target_os = "macos")]
const DROP_FOCUS_GRACE_MS: u64 = 150;

/// Hides the window after it loses focus (the `hideOnLostFocus` setting).
///
/// Pressing on a file in another app to drag it here also takes focus away. So on macOS, while a
/// mouse button is held this waits. If the button is let go over the window, it gives the drop a
/// moment to take focus back (`make_main_key`) and only hides if it didn't. Elsewhere it hides
/// straight away.
#[tauri::command]
async fn hide_main_on_focus_lost<R: Runtime>(app_handle: AppHandle<R>) {
    #[cfg(target_os = "macos")]
    {
        use tauri_nspanel::objc2_app_kit::NSEvent;
        while NSEvent::pressedMouseButtons() != 0 {
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        if let Some(window) = app_handle.get_webview_window("main") {
            let over_window = match (
                app_handle.cursor_position(),
                window.outer_position(),
                window.outer_size(),
            ) {
                (Ok(cursor), Ok(position), Ok(size)) => point_in_window(cursor, position, size),
                _ => false,
            };
            if over_window {
                tokio::time::sleep(Duration::from_millis(DROP_FOCUS_GRACE_MS)).await;
                if window.is_focused().unwrap_or(false) {
                    return;
                }
            }
        }
    }
    hide_main(app_handle).await;
}

/// Whether a point (e.g. the cursor) is inside a window with the given top-left and size.
#[cfg(target_os = "macos")]
fn point_in_window(
    point: PhysicalPosition<f64>,
    position: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
) -> bool {
    let (left, top) = (f64::from(position.x), f64::from(position.y));
    (left..left + f64::from(size.width)).contains(&point.x)
        && (top..top + f64::from(size.height)).contains(&point.y)
}

#[tauri::command]
fn begin_window_drag<R: Runtime>(app_handle: AppHandle<R>) {
    let guard = app_handle.state::<std::sync::Mutex<WindowDragState>>();
    let mut state = guard.lock().expect("window drag state lock poisoned");
    state.active = true;
    state.last_position = None;
    state.last_move_at = None;
    state.settle_task_running = false;
}

#[tauri::command]
fn finish_window_drag<R: Runtime>(app_handle: AppHandle<R>) {
    finish_window_drag_if_current(&app_handle, false);
}

#[tauri::command]
async fn close_splashscreen<R: Runtime>(window: WebviewWindow<R>) {
    // Close splashscreen
    if let Some(splash) = window.get_webview_window("splashscreen") {
        let _ = splash.close();
    }

    // Show main window
    if let Some(main) = window.get_webview_window("main") {
        if !main.is_visible().unwrap() {
            let _ = main.show();
            let _ = main.set_focus();
        }
    }
}

#[tauri::command]
async fn trim_path(path: String) -> Result<String, SerError> {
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
const MAX_DETACHED: usize = 50;

/// Room for the programs command actions start (`spawn_detached`), one permit each
struct DetachedSlots(std::sync::Arc<tokio::sync::Semaphore>);

impl Default for DetachedSlots {
    fn default() -> Self {
        Self(std::sync::Arc::new(tokio::sync::Semaphore::new(MAX_DETACHED)))
    }
}

/// Starts a program for a command action and leaves it running, however long that is
#[tauri::command]
async fn spawn_detached<R: Runtime>(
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

#[derive(Serialize, Deserialize)]
struct ConfigFiles {
    cmd_config: String,
    settings: String,
}

#[tauri::command]
async fn get_config_files() -> Result<ConfigFiles, SerError> {
    let cfg = config_dir();
    let settings_path = cfg.join("general-settings.yaml");
    let cmdconf_path = cfg.join("cmd-config.yaml");

    let settings_content = std::fs::read_to_string(settings_path)?;
    let cmdconf_content = std::fs::read_to_string(cmdconf_path)?;

    Ok(ConfigFiles {
        settings: settings_content,
        cmd_config: cmdconf_content,
    })
}

#[tauri::command]
async fn get_config_dir() -> Result<String, SerError> {
    let path_str = config_dir()
        .to_str()
        .expect("Could not convert path to string")
        .to_string();
    Ok(path_str)
}

fn main() {
    // Load .env file - try project root first (for dev), then current dir (for release)
    let _ = dotenvy::from_filename(".env").or_else(|_| dotenvy::from_filename("../.env"));

    // Get log level from RUST_LOG_LEVEL env var, default to "info"
    let log_level = std::env::var("RUST_LOG_LEVEL").unwrap_or_else(|_| "info".to_string());

    let dynio_dir = config_dir();
    std::fs::create_dir_all(&dynio_dir).expect("Failed to create config directory");

    Logger::try_with_str(&log_level)
        .expect("Invalid log level in RUST_LOG_LEVEL")
        .log_to_file(
            FileSpec::default()
                .directory(&dynio_dir)
                .basename("dynio")
                .suffix("log")
                .suppress_timestamp(),
        )
        .rotate(
            Criterion::Size(5_000_000), // 5 MB
            Naming::Numbers,
            Cleanup::KeepLogFiles(3),
        )
        .append()
        .start()
        .expect("Failed to initialize flexi_logger");

    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_single_instance::init(|_app, _argv, _cwd| {}));

    #[cfg(target_os = "macos")]
    {
        builder = builder.plugin(tauri_nspanel::init());
    }

    builder
        .manage(KillChannel::default())
        .manage(DetachedSlots::default())
        .manage(std::sync::Mutex::new(TrayState::default()))
        .manage(std::sync::Mutex::new(WindowDragState::default()))
        .manage(std::sync::Mutex::new(WindowPlacementStore::default()))
        .invoke_handler(tauri::generate_handler![
            run_program,
            stop_running,
            open_tray,
            close_tray,
            begin_window_drag,
            finish_window_drag,
            close_splashscreen,
            get_config_files,
            hide_main,
            hide_main_on_focus_lost,
            get_config_dir,
            trim_path,
            spawn_detached
        ])
        .setup(|app| {
            app.handle()
                .plugin(tauri_plugin_updater::Builder::new().build())?;

            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            // Setup tray icon
            let quit = MenuItemBuilder::with_id("quit", "Quit").build(app)?;
            let toggle = MenuItemBuilder::with_id("togglevis", "Show").build(app)?;
            let menu = MenuBuilder::new(app)
                .item(&quit)
                .separator()
                .item(&toggle)
                .build()?;

            let tray_icon =
                tauri::image::Image::from_bytes(include_bytes!("../icons/peach-menu-bar.png"))
                    .expect("Failed to load tray icon");
            let _tray = TrayIconBuilder::new()
                .icon(tray_icon)
                .icon_as_template(true)
                .menu(&menu)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "quit" => {
                        app.exit(0);
                    }
                    "togglevis" => {
                        toggle_main_window(app);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        toggle_main_window(app);
                    }
                })
                .build(app)?;

            setup_default_files(&config_dir());

            let settings = load_general_settings(&config_dir());
            log::debug!("settings: {:?}", settings);

            // Sync autostart state with setting
            let autostart_manager = app.autolaunch();
            if settings.run_at_startup {
                let _ = autostart_manager.enable();
                log::debug!("Autostart enabled");
            } else {
                let _ = autostart_manager.disable();
                log::debug!("Autostart disabled");
            }

            // Global shortcut setup
            #[cfg(desktop)]
            {
                use tauri_plugin_global_shortcut::ShortcutState;

                let app_handle = app.handle().clone();
                app.handle().plugin(
                    tauri_plugin_global_shortcut::Builder::new()
                        .with_handler(move |_app, _shortcut, event| {
                            if event.state() == ShortcutState::Pressed {
                                toggle_main_window(&app_handle);
                            }
                        })
                        .build(),
                )?;

                // Another app may already hold the shortcut. The tray icon still shows the window.
                let shortcut = parse_shortcut(settings.global_shortcut.as_deref());
                if let Err(error) = app.global_shortcut().register(shortcut) {
                    log::error!("Couldn't register the global shortcut: {error}");
                }
            }

            setup_splash_window(app.handle().clone());

            setup_main_window(
                app.handle().clone(),
                settings.start_minimised,
                settings.always_on_top,
                settings.max_window_width,
            );
            register_window_event_handlers(app.handle().clone());

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

/// Writes the example config and default settings into `dir` if they aren't there yet, with the
/// JSON schemas editors use to check them
fn setup_default_files(base_dir: &std::path::Path) {
    #[cfg(target_os = "windows")]
    let example_cmdconf = include_str!("./data/example-cmd-config-win.yaml");
    #[cfg(target_os = "macos")]
    let example_cmdconf = include_str!("./data/example-cmd-config-macos.yaml");
    #[cfg(target_os = "linux")]
    let example_cmdconf = include_str!("./data/example-cmd-config-linux.yaml");

    #[cfg(target_os = "windows")]
    let example_settings = include_str!("./data/default-general-settings-win.yaml");
    #[cfg(target_os = "macos")]
    let example_settings = include_str!("./data/default-general-settings-macos.yaml");
    #[cfg(target_os = "linux")]
    let example_settings = include_str!("./data/default-general-settings-linux.yaml");
    let schema_cmdconf = include_str!("./data/cmd-config-schema.json");
    let schema_settings = include_str!("./data/general-settings-schema.json");

    let settings_path = base_dir.join("general-settings.yaml");
    let cmdconf_path = base_dir.join("cmd-config.yaml");
    let schema_settings_path = base_dir.join("general-settings-schema.json");
    let schema_cmdconf_path = base_dir.join("cmd-config-schema.json");

    if !settings_path.exists() {
        std::fs::write(settings_path, example_settings).expect("Could not write settings");
    }
    if !cmdconf_path.exists() {
        std::fs::write(cmdconf_path, example_cmdconf).expect("Could not write cmdconf");
    }

    if !schema_settings_path.exists() {
        std::fs::write(schema_settings_path, schema_settings)
            .expect("Could not write schema settings");
    }
    if !schema_cmdconf_path.exists() {
        std::fs::write(schema_cmdconf_path, schema_cmdconf)
            .expect("Could not write schema cmdconf");
    }
}

/// The global shortcut when the settings don't name one, or name one that can't be read
#[cfg(target_os = "macos")]
const DEFAULT_SHORTCUT: &str = "Option+Space";
#[cfg(not(target_os = "macos"))]
const DEFAULT_SHORTCUT: &str = "Alt+Space";

/// The global shortcut from the settings, or the default if it isn't set or can't be read
/// (logged; a typo used to crash dynio at launch)
#[cfg(desktop)]
fn parse_shortcut(setting: Option<&str>) -> Shortcut {
    let default = || {
        DEFAULT_SHORTCUT
            .parse()
            .expect("the default shortcut is valid")
    };
    match setting {
        None => default(),
        Some(text) => text.parse().unwrap_or_else(|error| {
            log::error!("globalShortcut \"{text}\" can't be read ({error}), so {DEFAULT_SHORTCUT} is used");
            default()
        }),
    }
}

/// The settings in `dir`. If the file can't be read or parsed, the defaults (logged): the
/// frontend shows settings errors to the user, and the backend starts with what it has. A max
/// window width that wouldn't give a usable window is replaced.
fn load_general_settings(dir: &std::path::Path) -> GeneralSettings {
    let path = dir.join("general-settings.yaml");
    let loaded = std::fs::read_to_string(&path)
        .map_err(|error| error.to_string())
        .and_then(|text| {
            serde_yaml::from_str::<GeneralSettings>(&text).map_err(|error| error.to_string())
        });
    let mut settings = loaded.unwrap_or_else(|error| {
        log::error!("Couldn't read {}: {error}. Using the default settings.", path.display());
        GeneralSettings::default()
    });
    let width = general_settings::usable_window_width(settings.max_window_width);
    if width != settings.max_window_width {
        log::error!("maxWindowWidth {} isn't usable, so {width} is used", settings.max_window_width);
        settings.max_window_width = width;
    }
    settings
}

fn setup_main_window(
    app_handle: AppHandle,
    start_hidden: bool,
    on_top: bool,
    max_window_width: f64,
) {
    let window = app_handle.get_webview_window("main").unwrap();
    let monitor = monitor_at_cursor(&window)
        .or_else(|| window.primary_monitor().ok().flatten())
        .or_else(|| window.current_monitor().ok().flatten())
        .expect("Couldn't get monitor");

    let bounds = monitor_bounds(&monitor);
    let dimensions = window_dimensions_from_monitor(bounds.width, max_window_width);
    let phys_tray_height = dimensions.height * TRAY_TO_BAR_RATIO;
    // Nothing has been dragged yet this run, so this matches the first reveal
    let target_position = show_position_for_monitor(&bounds, dimensions, dimensions, None, false);
    log::info!(
        "setup_main_window: placing {}x{} at ({}, {}) on monitor at pos=({}, {}), size={}x{}",
        dimensions.width as u32,
        dimensions.height as u32,
        target_position.x,
        target_position.y,
        bounds.x,
        bounds.y,
        bounds.width,
        bounds.height
    );

    *app_handle
        .state::<std::sync::Mutex<TrayState>>()
        .lock()
        .expect("tray state lock poisoned") = TrayState {
        width: dimensions.width,
        tray_closed_height: dimensions.height,
        tray_open_height: phys_tray_height + dimensions.height,
        currently_open: false,
        max_window_width,
    };

    let _ = window.set_size(Size::Physical(PhysicalSize {
        width: dimensions.width as u32,
        height: dimensions.height as u32,
    }));
    let _ = window.set_position(target_position);

    if on_top {
        let _ = window.set_always_on_top(on_top);
    }

    // On macOS, convert the window to an NSPanel with non-activating behavior
    // This prevents the app from stealing focus when the panel is shown
    #[cfg(target_os = "macos")]
    {
        // Use to_panel() instead of DynioPanel::from_window() to properly register
        // the panel with the WebviewPanelManager so get_webview_panel() works later
        match window.to_panel::<DynioPanel>() {
            Ok(panel) => {
                log::debug!("Successfully converted window to panel and registered it");

                // Set the style mask to include NonactivatingPanel
                // This is the key to preventing focus stealing
                let style_mask = StyleMask::empty()
                    .nonactivating_panel()
                    .full_size_content_view();
                panel.set_style_mask(style_mask.into());

                // Set collection behavior for proper workspace handling
                // - Transient: panel doesn't have its own space
                // - MoveToActiveSpace: follows user to active space
                // - FullScreenAuxiliary: works with fullscreen apps
                panel.set_collection_behavior(
                    NSWindowCollectionBehavior::Transient
                        | NSWindowCollectionBehavior::MoveToActiveSpace
                        | NSWindowCollectionBehavior::FullScreenAuxiliary,
                );

                // Set panel level above normal windows (like Spotlight)
                // NSMainMenuWindowLevel = 24, we go one above
                panel.set_level(25);

                // Don't hide when app deactivates (we want it to stay visible)
                panel.set_hides_on_deactivate(false);

                // Panel should float above other windows
                panel.set_floating_panel(true);

                // Disable window animation for instant show/hide
                // NSWindowAnimationBehaviorNone = 2
                unsafe {
                    let ns_panel = panel.as_panel();
                    let _: () = msg_send![ns_panel, setAnimationBehavior: 2_isize];
                }

                if start_hidden {
                    log::debug!("start_hidden was true, hiding panel");
                    panel.hide();
                    let _ = app_handle.emit("main_hide_unhide", "hide");
                } else {
                    log::debug!("showing panel");
                    panel.show_and_make_key();
                }
            }
            Err(e) => {
                log::error!("Failed to convert window to panel: {:?}", e);
                // Fall back to regular window behavior
                if start_hidden {
                    let _ = window.hide();
                    let _ = app_handle.emit("main_hide_unhide", "hide");
                } else {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
        }
    }

    #[cfg(not(target_os = "macos"))]
    {
        if start_hidden {
            log::debug!("start_hidden was true");
            let _ = window.hide();
            let _ = app_handle.emit("main_hide_unhide", "hide");
        } else {
            log::debug!("about to set main as focused");
            let _ = window.hide();
            let _ = window.show();
            let _ = window.set_focus();
        }
    }
}

fn setup_splash_window(app_handle: AppHandle) {
    const SCREEN_TO_HEIGHT_RATIO: f64 = 0.6;
    const WIDTH_TO_HEIGHT_RATIO: f64 = 0.7;

    let window = app_handle.get_webview_window("main").unwrap();
    let monitor = window
        .primary_monitor()
        .unwrap_or_else(|_err| {
            window
                .current_monitor()
                .expect("Couldn't get current monitor")
        })
        .expect("Couldn't get monitor");

    let phys_height = (monitor.size().height as f64) * SCREEN_TO_HEIGHT_RATIO;
    let phys_width = phys_height * WIDTH_TO_HEIGHT_RATIO;

    let _ = window.set_size(Size::Physical(PhysicalSize {
        width: (phys_width as u32),
        height: (phys_height as u32),
    }));

    let _ = window.center();
    let _ = window.set_focus();
}

#[cfg(test)]
mod tests;
