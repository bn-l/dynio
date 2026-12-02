//! Windows: how a typed query reaches the program, which programs can be found, what happens
//! to non-ASCII output, and whether stopping works. These assert what's wanted. They run on
//! GitHub Actions (windows-latest), and their results decide how dynio runs commands on Windows.
#![cfg(target_os = "windows")]

use super::support::*;
use super::*;
use tokio::time::sleep;

/// Writes the arguments it got (after the output file) to the output file as JSON
const ECHO_ARGS: &str =
    "import sys, json\nopen(sys.argv[1], 'w', encoding='utf-8').write(json.dumps(sys.argv[2:]))\n";

/// Inputs that are awkward for cmd.exe or for Windows' argument splitting
const AWKWARD_INPUTS: [&str; 13] = [
    "plain",
    "two words",
    "say \"hi\"",
    "a & b",
    "a | b",
    "<in> out",
    "x^y",
    "%PATH%",
    "!x!",
    "C:\\dir\\",
    "C:\\Program Files\\x",
    "é 中文 😀",
    "",
];

fn write(path: &std::path::Path, text: &str) {
    std::fs::write(path, text).unwrap();
}

/// Runs `program arguments… input` and returns what the echo script got after its output file
async fn received(
    program: &str,
    arguments: &[&str],
    input: &str,
    out: &std::path::Path,
) -> Result<Vec<String>, String> {
    let app = test_app();
    let events = start_with_input(&app, program, arguments, input);
    let events = finished(&events).await;
    let text = std::fs::read_to_string(out).map_err(|error| format!("no output file ({error}); events: {events:?}"))?;
    serde_json::from_str(&text).map_err(|error| format!("{error}: {text}"))
}

#[tokio::test]
async fn a_query_reaches_a_program_exactly_as_typed() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("echo_args.py");
    write(&script, ECHO_ARGS);
    let mut wrong = Vec::new();
    for input in AWKWARD_INPUTS {
        let out = dir.path().join("args.json");
        let _ = std::fs::remove_file(&out);
        let result = received(
            "python",
            &[script.to_str().unwrap(), out.to_str().unwrap()],
            input,
            &out,
        )
        .await;
        if result.as_deref() != Ok(&[input.to_string()][..]) {
            wrong.push(format!("{input:?} -> {result:?}"));
        }
    }
    assert!(wrong.is_empty(), "queries that didn't arrive as typed:\n{}", wrong.join("\n"));
}

#[tokio::test]
async fn a_query_can_never_run_another_command() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("echo_args.py");
    write(&script, ECHO_ARGS);
    let out = dir.path().join("args.json");
    let marker = dir.path().join("injected.txt");
    let marker = marker.to_str().unwrap();
    for input in [
        format!("a & echo x > \"{marker}\""),
        format!("a\" & echo x > \"{marker}\" & \""),
        format!("a | echo x > \"{marker}\""),
        format!("%COMSPEC% /c echo x > \"{marker}\""),
    ] {
        let _ = received("python", &[script.to_str().unwrap(), out.to_str().unwrap()], &input, &out).await;
    }
    assert!(!std::path::Path::new(marker).exists(), "a query ran a command");
}

/// npm is installed as npm.cmd, as many command-line tools are on Windows
#[tokio::test]
async fn a_cmd_shim_is_found_by_its_bare_name() {
    let app = test_app();
    let events = finished(&start(&app, "npm", &["--version"])).await;

    assert_eq!(events.last(), Some(&RunEvent::Exit(Some(0))), "{events:?}");
    let version = last_stdout(&events);
    assert!(
        version.first().is_some_and(|line| line.starts_with(|c: char| c.is_ascii_digit())),
        "{version:?}"
    );
}

/// A batch file either gets the query intact or the run refuses it. It never runs anything else.
#[tokio::test]
async fn a_batch_file_gets_the_query_or_refuses_it_but_never_runs_it() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("echo_args.py");
    write(&script, ECHO_ARGS);
    let out = dir.path().join("args.json");
    let bat = dir.path().join("echo_args.bat");
    write(&bat, &format!("@python \"{}\" \"{}\" %*\r\n", script.display(), out.display()));
    let marker = dir.path().join("injected.txt");
    let mut wrong = Vec::new();
    for input in AWKWARD_INPUTS
        .iter()
        .map(|input| input.to_string())
        .chain([format!("a & echo x > \"{}\"", marker.display())])
    {
        let _ = std::fs::remove_file(&out);
        let app = test_app();
        let events = start_with_input(&app, bat.to_str().unwrap(), &[], &input);
        sleep(Duration::from_secs(3)).await;
        let events = events.lock().unwrap().clone();
        let refused = events.iter().any(|event| matches!(event, RunEvent::Error(_)));
        let arrived = std::fs::read_to_string(&out)
            .ok()
            .and_then(|text| serde_json::from_str::<Vec<String>>(&text).ok());
        if !refused && arrived.as_deref() != Some(&[input.clone()][..]) {
            wrong.push(format!("{input:?} -> {arrived:?}, events {events:?}"));
        }
    }
    assert!(!marker.exists(), "a query ran a command through the batch file");
    assert!(wrong.is_empty(), "queries a batch file got wrong without refusing them:\n{}", wrong.join("\n"));
}

/// PowerShell and batch `echo` write in the console's code page. `chcp 65001` makes that UTF-8.
#[tokio::test]
async fn non_ascii_output_survives() {
    let dir = tempfile::tempdir().unwrap();
    let bat = dir.path().join("say.bat");
    write(&bat, "@echo é 中文\r\n");
    let mut wrong = Vec::new();
    for (name, program, arguments) in [
        ("PowerShell", "powershell", vec!["-NoProfile", "-Command", "Write-Output 'é 中文'"]),
        ("batch echo", bat.to_str().unwrap(), vec![]),
    ] {
        let app = test_app();
        let events = finished(&start(&app, program, &arguments)).await;
        let output = last_stdout(&events);
        if output.first().map(|line| line.trim()) != Some("é 中文") {
            wrong.push(format!("{name}: {output:?}"));
        }
    }
    assert!(wrong.is_empty(), "non-ASCII output that came out wrong:\n{}", wrong.join("\n"));
}

#[tokio::test]
async fn stopping_ends_the_program() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("late.py");
    write(&script, "import sys, time\ntime.sleep(3)\nopen(sys.argv[1], 'w').write('still ran')\n");
    let marker = dir.path().join("still-ran.txt");
    let app = test_app();
    start_with_input(&app, "python", &[script.to_str().unwrap(), marker.to_str().unwrap()], "");
    sleep(Duration::from_millis(1500)).await;

    stop_running(app.handle().clone());
    sleep(Duration::from_secs(4)).await;

    assert!(!marker.exists(), "the program kept running after the stop");
}

/// A .cmd or .bat program runs inside cmd.exe, so stopping has to end what it started too
#[tokio::test]
async fn stopping_ends_what_a_batch_file_started() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("late.py");
    write(&script, "import sys, time\ntime.sleep(3)\nopen(sys.argv[1], 'w').write('still ran')\n");
    let marker = dir.path().join("still-ran.txt");
    let bat = dir.path().join("late.bat");
    write(&bat, &format!("@python \"{}\" \"{}\"\r\n", script.display(), marker.display()));
    let app = test_app();
    start(&app, bat.to_str().unwrap(), &[]);
    sleep(Duration::from_millis(1500)).await;

    stop_running(app.handle().clone());
    sleep(Duration::from_secs(4)).await;

    assert!(!marker.exists(), "the program the batch file started kept running after the stop");
}

/// The default Windows example lists files with `where`. Its file names must come out intact.
#[tokio::test]
async fn where_lists_non_ascii_file_names_intact() {
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("café 中文.txt"), "");
    let app = test_app();
    // The pattern is the query, as in the example config
    let events = finished(&start_with_input(&app, "where", &["/R", dir.path().to_str().unwrap()], "*.txt")).await;

    let output = last_stdout(&events);
    assert!(
        output.iter().any(|line| line.ends_with("café 中文.txt")),
        "where sent {events:?}"
    );
}
