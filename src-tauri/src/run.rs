//! Running a command for the frontend: starting and stopping runs, reading the command's
//! output and sending it on the run's channel

use crate::error::SerError;
use serde::Serialize;
use std::process::Stdio;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, Runtime};
use tokio::io::{AsyncBufReadExt, AsyncReadExt};
use tokio::time::Duration;
#[cfg(target_os = "windows")]
use winapi::um::winbase::CREATE_NO_WINDOW;

pub(crate) const POLL_DELAY_MS: u64 = 16;
/// How long a stopped command gets to exit by itself before it's killed (see `stop_child`).
/// Enough for ffmpeg to finish writing the file it was making.
pub(crate) const STOP_GRACE: Duration = Duration::from_secs(5);
pub(crate) type VecSender = tokio::sync::watch::Sender<Vec<String>>;

/// What a running command sends to the frontend, on the channel it was started with
#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(serde::Deserialize, Debug, PartialEq))]
#[serde(rename_all = "camelCase", tag = "event", content = "data")]
pub(crate) enum RunEvent {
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
pub(crate) struct KillChannel {
    pub(crate) kill_sender: std::sync::Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
}

/// Reads output line by line. Used for stderr, and for stdout outside LLM mode. A line that
/// isn't valid UTF-8 (a Latin-1 file name, say) is shown with U+FFFD in place of the bad bytes,
/// and reading goes on.
pub(crate) async fn read_and_send_lines<R>(reader: R, sender: VecSender)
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
pub(crate) async fn read_and_send_chunks<R>(mut reader: tokio::io::BufReader<R>, sender: VecSender)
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
pub(crate) fn take_complete_text(bytes: &mut Vec<u8>) -> String {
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
pub(crate) async fn collect(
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
pub(crate) async fn stop_child(child: &mut tokio::process::Child, group: u32, grace: Duration) {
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

/// Windows has no process groups or SIGTERM. taskkill /T ends the command and every program it
/// started, straight away.
#[cfg(target_os = "windows")]
pub(crate) async fn stop_child(child: &mut tokio::process::Child, group: u32, _grace: Duration) {
    let _ = base_command("taskkill")
        .args(["/T", "/F", "/PID", &group.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await;
    let _ = child.wait().await;
}

/// A command for `program` with what every command dynio starts needs: the folders of a shell's
/// PATH (macOS/Linux), no console window (Windows), and no stdin. dynio's own stdin is the
/// terminal under `just dev`, and a command reading it would hang.
///
/// On Windows a bare name is looked up with PATHEXT as cmd does, so `.cmd` and `.bat` programs
/// (npm's shims, say) are found too. Rust's std only looks for `name.exe`. Given the full path,
/// std runs a `.bat`/`.cmd` with arguments escaped for cmd, or refuses ones it can't escape.
pub(crate) fn base_command(program: &str) -> tokio::process::Command {
    #[cfg(target_os = "windows")]
    let mut command = tokio::process::Command::new(windows_program(program));
    #[cfg(not(target_os = "windows"))]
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

/// `program` found as cmd would find it: a bare name is looked up on PATH with PATHEXT, so
/// `.cmd` and `.bat` programs are found too (Rust's std only looks for `name.exe`)
#[cfg(target_os = "windows")]
fn windows_program(program: &str) -> std::ffi::OsString {
    which::which(program)
        .map(std::path::PathBuf::into_os_string)
        .unwrap_or_else(|_| program.into())
}

/// A batch file that switches the console to UTF-8 (`chcp 65001`) and then runs the command
/// line it was given. Programs that write in the console's code page (`where`, PowerShell and
/// other .NET programs, batch `echo`) then print non-ASCII text intact. Because it's a batch
/// file, Rust's std escapes every argument for cmd, or refuses one it can't escape, so a query
/// can't run anything.
#[cfg(target_os = "windows")]
const UTF8_HELPER: &str = "@chcp 65001 >nul\r\n@%*\r\n";

/// The UTF-8 helper's path, written into the user's temp folder the first time it's needed
#[cfg(target_os = "windows")]
fn utf8_helper() -> &'static std::path::Path {
    static HELPER: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    HELPER.get_or_init(|| {
        let path = std::env::temp_dir().join("dynio-utf8.cmd");
        if std::fs::read_to_string(&path).ok().as_deref() != Some(UTF8_HELPER) {
            let _ = std::fs::write(&path, UTF8_HELPER);
        }
        path
    })
}

/// The PATH commands get: where CLI tools are usually installed, then dynio's own PATH. GUI apps
/// on macOS don't get the user's shell PATH, so without these Homebrew's tools aren't found.
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) fn command_path(path: &str, home: &str) -> String {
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
pub fn run_program<R: Runtime>(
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
pub fn stop_running<R: Runtime>(app_handle: AppHandle<R>) {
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
pub(crate) async fn run(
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

    // The arguments go to the program as they are, the query last. On Windows the program runs
    // through the UTF-8 helper, which std escapes everything for.
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = base_command(&utf8_helper().to_string_lossy());
        command.arg(windows_program(&program));
        command
    };
    #[cfg(not(target_os = "windows"))]
    let mut command = base_command(&program);
    command.args(arguments);
    command.arg(input);
    // Its own process group, so stopping it stops everything it started too (`stop_child`)
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    command.process_group(0);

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
        tokio::spawn(collect(
            stdout_collected,
            on_event.clone(),
            RunEvent::Stdout,
            !streaming,
        )),
        tokio::spawn(collect(
            stderr_collected,
            on_event.clone(),
            RunEvent::Stderr,
            false,
        )),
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
