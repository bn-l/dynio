use super::*;

// Section 33: Windows-Specific Platform Tests

#[test]
fn build_windows_command_basic() {
    let cmd = build_windows_command("echo", &[], "hello");
    assert!(cmd.contains("chcp 65001"));
    assert!(cmd.contains("echo"));
    assert!(cmd.contains("hello"));
}

#[test]
fn build_windows_command_with_arguments() {
    let cmd = build_windows_command(
        "program",
        &["--flag".to_string(), "-v".to_string()],
        "input",
    );
    assert!(cmd.contains("--flag"));
    assert!(cmd.contains("-v"));
    assert!(cmd.contains("input"));
}

// Test that chcp 65001 is before the actual command
#[test]
fn chcp_comes_before_program() {
    let cmd = build_windows_command("myprogram", &[], "input");
    let chcp_pos = cmd.find("chcp").expect("chcp not found");
    let program_pos = cmd.find("myprogram").expect("program not found");
    assert!(
        chcp_pos < program_pos,
        "chcp 65001 should come before the program"
    );
}

// Test output suppression with >nul
#[test]
fn chcp_output_suppressed() {
    let cmd = build_windows_command("echo", &[], "test");
    // chcp output should be redirected to nul
    assert!(
        cmd.contains(">nul"),
        "chcp output should be suppressed with >nul"
    );
}

// Test command wrapper format
#[test]
fn command_wrapped_in_quotes() {
    let cmd = build_windows_command("C:\\Program Files\\app.exe", &[], "arg");
    // The entire command should be wrapped for cmd /C
    assert!(cmd.starts_with('"'));
    assert!(cmd.ends_with('"'));
}

// Test that program path is quoted
#[test]
fn program_path_is_quoted() {
    let cmd = build_windows_command("program", &[], "input");
    // Program should be wrapped in quotes to handle paths with spaces
    assert!(cmd.contains("\"program\""));
}

// Test empty arguments handled correctly
#[test]
fn empty_arguments_handled() {
    let cmd = build_windows_command("echo", &[], "hello");
    // Should not have double spaces from empty args
    assert!(!cmd.contains("  "));
}

// Test special characters in input
#[test]
fn special_characters_in_input_quoted() {
    let cmd = build_windows_command("echo", &[], "hello world");
    assert!(cmd.contains("\"hello world\""));
}

// Test multiple arguments joined correctly
#[test]
fn multiple_arguments_space_separated() {
    let cmd = build_windows_command(
        "prog",
        &["arg1".to_string(), "arg2".to_string(), "arg3".to_string()],
        "input",
    );
    assert!(cmd.contains("arg1 arg2 arg3"));
}
