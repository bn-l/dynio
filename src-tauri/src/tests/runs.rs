//! Runs of real commands through `run_program`, checking what arrives on the run's channel
#![cfg(any(target_os = "linux", target_os = "macos"))]

use super::support::*;
use super::*;
use tokio::time::sleep;

#[tokio::test]
async fn output_errors_and_the_exit_code_arrive_on_the_runs_channel() {
    let app = test_app();
    let events = start_script(&app, "echo one; echo two; echo oops >&2; exit 3");

    let events = finished(&events).await;

    assert_eq!(last_stdout(&events), ["one", "two"]);
    let last_stderr = events.iter().rev().find_map(|event| match event {
        RunEvent::Stderr(lines) => Some(lines.clone()),
        _ => None,
    });
    assert_eq!(last_stderr.unwrap(), ["oops"]);
    assert_eq!(events.last(), Some(&RunEvent::Exit(Some(3))));
}

/// Exit is the last message and comes after all the output, so the frontend never sees a
/// finished run with output still to come
#[tokio::test]
async fn exit_comes_after_all_the_output() {
    let app = test_app();
    let events = start_script(
        &app,
        "i=1; while [ $i -le 2000 ]; do echo $i; i=$((i+1)); done",
    );

    let events = finished(&events).await;

    assert_eq!(events.last(), Some(&RunEvent::Exit(Some(0))));
    let output = last_stdout(&events);
    assert_eq!(output.len(), 2000);
    assert_eq!(output.last().map(String::as_str), Some("2000"));
}

#[tokio::test]
async fn a_program_that_cant_be_started_sends_an_error_and_no_exit() {
    let app = test_app();
    let events = start(&app, "/nonexistent/dynio-test-program", &[]);

    sleep(Duration::from_millis(500)).await;

    let events = events.lock().unwrap().clone();
    assert_eq!(events.len(), 1, "expected only the error, got {events:?}");
    let RunEvent::Error(message) = &events[0] else {
        panic!("expected an error, got {events:?}");
    };
    assert!(message.contains("Failed to run '/nonexistent/dynio-test-program'"));
}

/// Starting a run stops the one before it, and each run's output only goes to its own channel
#[tokio::test]
async fn a_newer_run_stops_the_one_before_it() {
    let app = test_app();
    let dir = tempfile::tempdir().unwrap();
    let pid_file = dir.path().join("pid");
    let first = start_script(
        &app,
        &format!(
            "echo $$ > '{}'; echo first; exec sleep 30",
            pid_file.display()
        ),
    );
    let second = start_script(&app, "echo second");

    let second = finished(&second).await;
    sleep(Duration::from_millis(300)).await;

    assert_eq!(last_stdout(&second), ["second"]);
    // The first run may not have got going before it was stopped
    if let Ok(text) = std::fs::read_to_string(&pid_file) {
        let first_pid = nix::unistd::Pid::from_raw(text.trim().parse().unwrap());
        assert!(
            gone_within(first_pid, Duration::from_secs(2)).await,
            "the first run's command is still running"
        );
    }
    let first = first.lock().unwrap().clone();
    assert!(
        !first.iter().any(|event| matches!(event, RunEvent::Exit(_))),
        "the stopped first run sent Exit"
    );
    assert!(!first.iter().any(|event| matches!(event, RunEvent::Stdout(lines) if lines.iter().any(|line| line == "second"))));
}

/// LLM mode reads stdout as raw pieces, cut wherever each read ends. Two identical pieces in a
/// row are normal there ("\n" then "\n" is a paragraph break) and both must be kept.
#[tokio::test]
async fn a_streamed_reply_keeps_identical_pieces_that_arrive_in_a_row() {
    let app = test_app();
    // The pauses make each printf a separate read
    let events = start_streaming(
        &app,
        "printf 'Para one.'; sleep 0.1; printf '\\n'; sleep 0.1; printf '\\n'; sleep 0.1; printf 'Para two.'",
    );

    let events = finished(&events).await;

    assert_eq!(last_stdout(&events).concat(), "Para one.\n\nPara two.");
}

#[tokio::test]
async fn a_streamed_table_separator_arrives_whole() {
    let app = test_app();
    let events = start_streaming(
        &app,
        "printf '|---'; sleep 0.1; printf '|---'; sleep 0.1; printf '|---|'",
    );

    let events = finished(&events).await;

    assert_eq!(last_stdout(&events).concat(), "|---|---|---|");
}

/// Line output (list and single mode) has duplicate lines next to each other removed
#[tokio::test]
async fn line_output_still_has_repeated_lines_removed() {
    let app = test_app();
    let events = start_script(&app, "printf 'a\\na\\nb\\n'");

    let events = finished(&events).await;

    assert_eq!(last_stdout(&events), ["a", "b"]);
}

/// A command reading stdin gets end of input straight away instead of dynio's own stdin (the
/// terminal under `just dev`, where it would hang)
#[tokio::test]
async fn a_command_that_reads_stdin_gets_nothing_and_finishes() {
    let app = test_app();
    let events = start_script(&app, "cat; echo done");

    let events = finished(&events).await;

    assert_eq!(last_stdout(&events), ["done"]);
    assert_eq!(events.last(), Some(&RunEvent::Exit(Some(0))));
}
