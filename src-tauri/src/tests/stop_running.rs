use super::*;

/// Stopping real commands. A run puts its command in its own process group, and stopping it
/// signals the whole group: SIGTERM first, then SIGKILL after a grace period.
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod process_group {
    use super::super::support::*;
    use super::*;
    use nix::sys::signal::{killpg, Signal};
    use nix::unistd::Pid;
    use std::os::unix::process::ExitStatusExt;
    use tokio::time::{sleep, Instant};

    fn pid(text: &str) -> Pid {
        Pid::from_raw(text.parse().unwrap())
    }

    /// A stop that comes straight after the start is never lost: the command either doesn't
    /// start at all, or is stopped. (A stop used to do nothing until the command had spawned.)
    #[tokio::test]
    async fn stop_right_after_starting_stops_the_command() {
        let app = test_app();
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid");
        let events = start_script(
            &app,
            &format!("echo $$ > '{}'; exec sleep 30", pid_file.display()),
        );

        stop_running(app.handle().clone());

        sleep(Duration::from_millis(500)).await;
        if let Ok(text) = std::fs::read_to_string(&pid_file) {
            assert!(
                gone_within(pid(text.trim()), Duration::from_secs(2)).await,
                "the command is still running after the stop"
            );
        }
        assert!(
            !events
                .lock()
                .unwrap()
                .iter()
                .any(|event| matches!(event, RunEvent::Exit(_))),
            "a stopped run sent Exit"
        );
    }

    #[tokio::test]
    async fn stop_running_also_stops_what_the_command_started() {
        let app = test_app();
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid");
        start_script(
            &app,
            &format!("sleep 30 & echo $! > '{}'; wait", pid_file.display()),
        );
        let sleep_pid = pid(&read_when_written(&pid_file).await);

        stop_running(app.handle().clone());

        // Once its parent is gone the dead sleep is cleared away by the system, so poll
        assert!(
            gone_within(sleep_pid, Duration::from_secs(2)).await,
            "the sleep the script started is still running"
        );
    }

    #[tokio::test]
    async fn stopped_command_can_clean_up_with_a_trap() {
        let app = test_app();
        let dir = tempfile::tempdir().unwrap();
        let (ready, cleaned) = (dir.path().join("ready"), dir.path().join("cleaned"));
        start_script(
            &app,
            &format!(
                "trap 'echo yes > \"{}\"; exit' TERM; echo > \"{}\"; sleep 30 & wait",
                cleaned.display(),
                ready.display()
            ),
        );
        read_when_written(&ready).await;

        stop_running(app.handle().clone());

        assert_eq!(read_when_written(&cleaned).await, "yes");
    }

    /// The shell exits straight away, but a job it started in the background ignores SIGTERM
    /// and keeps the output open. The run isn't over until that output closes, and a stop must
    /// still end the job (after the grace period).
    #[tokio::test]
    async fn a_stop_ends_a_run_whose_output_a_leftover_program_holds_open() {
        let app = test_app();
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid");
        let events = start_script(
            &app,
            &format!(
                "(trap '' TERM; sleep 30) & echo $! > '{}'",
                pid_file.display()
            ),
        );
        let job = pid(&read_when_written(&pid_file).await);
        sleep(Duration::from_millis(300)).await;
        let exited_early = events
            .lock()
            .unwrap()
            .iter()
            .any(|event| matches!(event, RunEvent::Exit(_)));

        stop_running(app.handle().clone());
        let job_gone = gone_within(job, STOP_GRACE + Duration::from_secs(2)).await;
        // Don't leave the job running if an assertion fails
        let _ = nix::sys::signal::kill(job, Signal::SIGKILL);

        assert!(
            !exited_early,
            "Exit was sent while the job still held the output open"
        );
        assert!(job_gone, "the job that ignores SIGTERM is still running");
    }

    #[tokio::test]
    async fn stop_kills_a_command_that_ignores_sigterm_after_the_grace_period() {
        let grace = Duration::from_millis(300);
        let mut child = tokio::process::Command::new("sh")
            .args(["-c", "trap '' TERM; echo ready; sleep 30"])
            .process_group(0)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let group = child.id().unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        assert_eq!(lines.next_line().await.unwrap().as_deref(), Some("ready"));

        let started = Instant::now();
        stop_child(&mut child, group, grace).await;

        assert!(
            started.elapsed() >= grace,
            "it was killed before the grace period was up"
        );
        let status = child.wait().await.unwrap();
        assert_eq!(status.signal(), Some(Signal::SIGKILL as i32));
    }

    #[tokio::test]
    async fn stop_kills_what_the_command_started_even_when_the_command_itself_exits_on_sigterm() {
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid");
        // The shell exits on SIGTERM, but the job it started in the background ignores it
        let mut child = tokio::process::Command::new("sh")
            .args([
                "-c",
                &format!(
                    "(trap '' TERM; sleep 30) & echo $! > '{}'; wait",
                    pid_file.display()
                ),
            ])
            .process_group(0)
            .spawn()
            .unwrap();
        let group = child.id().unwrap();
        let job = pid(&read_when_written(&pid_file).await);

        stop_child(&mut child, group, Duration::from_millis(300)).await;
        let job_gone = gone_within(job, Duration::from_secs(2)).await;
        // Don't leave the job running if the assertion fails
        let _ = killpg(
            Pid::from_raw(i32::try_from(group).unwrap()),
            Signal::SIGKILL,
        );

        assert!(
            job_gone,
            "the background job that ignores SIGTERM is still running"
        );
    }

    #[tokio::test]
    async fn stopping_a_command_that_already_exited_returns_at_once() {
        let mut child = tokio::process::Command::new("true")
            .process_group(0)
            .spawn()
            .unwrap();
        let group = child.id().unwrap();
        // Exited but not waited for yet: macOS refuses to signal its group then (EPERM)
        sleep(Duration::from_millis(200)).await;

        let started = Instant::now();
        stop_child(&mut child, group, Duration::from_secs(5)).await;

        assert!(
            started.elapsed() < Duration::from_secs(1),
            "it waited out the grace period"
        );
        assert!(child.wait().await.unwrap().success());
    }
}
