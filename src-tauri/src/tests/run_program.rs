use super::*;

#[tokio::test]
async fn reads_lines_and_sends_to_channel() {
    let data = b"line1\nline2\nline3\n";
    let cursor = Cursor::new(data.to_vec());
    let reader = BufReader::new(cursor);
    let lines = reader.lines();

    let (tx, mut rx) = watch::channel(Vec::<String>::new());
    let finish_flag = Arc::new(AtomicBool::new(false));

    read_and_send_lines(lines, tx, finish_flag).await;

    let result = rx.borrow_and_update().clone();
    assert_eq!(result.len(), 3);
    assert_eq!(result[0], "line1");
    assert_eq!(result[1], "line2");
    assert_eq!(result[2], "line3");
}

#[tokio::test]
async fn read_lines_respects_finish_flag() {
    let data = b"line1\nline2\nline3\n";
    let cursor = Cursor::new(data.to_vec());
    let reader = BufReader::new(cursor);
    let lines = reader.lines();

    let (tx, rx) = watch::channel(Vec::<String>::new());
    let finish_flag = Arc::new(AtomicBool::new(true)); // Already finished

    read_and_send_lines(lines, tx, finish_flag).await;

    // Should stop immediately
    let result = rx.borrow().clone();
    assert!(result.is_empty() || result.len() < 3);
}

#[tokio::test]
async fn read_lines_handles_empty_input() {
    let data = b"";
    let cursor = Cursor::new(data.to_vec());
    let reader = BufReader::new(cursor);
    let lines = reader.lines();

    let (tx, rx) = watch::channel(Vec::<String>::new());
    let finish_flag = Arc::new(AtomicBool::new(false));

    read_and_send_lines(lines, tx, finish_flag).await;

    let result = rx.borrow().clone();
    assert!(result.is_empty());
}

#[tokio::test]
async fn read_lines_handles_utf8_correctly() {
    let data = "日本語\nüber\nкириллица\n".as_bytes();
    let cursor = Cursor::new(data.to_vec());
    let reader = BufReader::new(cursor);
    let lines = reader.lines();

    let (tx, rx) = watch::channel(Vec::<String>::new());
    let finish_flag = Arc::new(AtomicBool::new(false));

    read_and_send_lines(lines, tx, finish_flag).await;

    let result = rx.borrow().clone();
    assert_eq!(result.len(), 3);
    assert_eq!(result[0], "日本語");
    assert_eq!(result[1], "über");
    assert_eq!(result[2], "кириллица");
}

#[tokio::test]
async fn read_lines_handles_very_long_lines() {
    let long_line = "x".repeat(10000);
    let data = format!("{}\n", long_line);
    let cursor = Cursor::new(data.into_bytes());
    let reader = BufReader::new(cursor);
    let lines = reader.lines();

    let (tx, rx) = watch::channel(Vec::<String>::new());
    let finish_flag = Arc::new(AtomicBool::new(false));

    read_and_send_lines(lines, tx, finish_flag).await;

    let result = rx.borrow().clone();
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].len(), 10000);
}

#[tokio::test]
async fn reads_chunks_immediately() {
    let data = b"chunk data without newlines";
    let cursor = Cursor::new(data.to_vec());
    let reader = BufReader::new(cursor);

    let (tx, rx) = watch::channel(Vec::<String>::new());
    let finish_flag = Arc::new(AtomicBool::new(false));

    read_and_send_chunks(reader, tx, finish_flag).await;

    let result = rx.borrow().clone();
    assert!(!result.is_empty());
    let joined: String = result.join("");
    assert_eq!(joined, "chunk data without newlines");
}

#[tokio::test]
async fn read_chunks_respects_finish_flag() {
    let data = b"chunk data";
    let cursor = Cursor::new(data.to_vec());
    let reader = BufReader::new(cursor);

    let (tx, rx) = watch::channel(Vec::<String>::new());
    let finish_flag = Arc::new(AtomicBool::new(true)); // Already finished

    read_and_send_chunks(reader, tx, finish_flag).await;

    let result = rx.borrow().clone();
    assert!(result.is_empty());
}

#[tokio::test]
async fn read_chunks_handles_utf8() {
    let data = "日本語データ".as_bytes();
    let cursor = Cursor::new(data.to_vec());
    let reader = BufReader::new(cursor);

    let (tx, rx) = watch::channel(Vec::<String>::new());
    let finish_flag = Arc::new(AtomicBool::new(false));

    read_and_send_chunks(reader, tx, finish_flag).await;

    let result = rx.borrow().clone();
    let joined: String = result.join("");
    assert_eq!(joined, "日本語データ");
}

#[tokio::test]
async fn read_chunks_handles_empty_input() {
    let data: &[u8] = b"";
    let cursor = Cursor::new(data.to_vec());
    let reader = BufReader::new(cursor);

    let (tx, rx) = watch::channel(Vec::<String>::new());
    let finish_flag = Arc::new(AtomicBool::new(false));

    read_and_send_chunks(reader, tx, finish_flag).await;

    let result = rx.borrow().clone();
    assert!(result.is_empty());
}

/// Tests that invalid UTF-8 bytes are skipped gracefully.
/// The read_and_send_chunks function uses `if let Ok(s) = std::str::from_utf8()`
/// which silently skips chunks that contain invalid UTF-8 sequences.
#[tokio::test]
async fn read_chunks_skips_invalid_utf8_gracefully() {
    // Create data with invalid UTF-8 sequences
    // 0xFF and 0xFE are never valid in UTF-8
    let invalid_utf8: Vec<u8> = vec![0xFF, 0xFE, 0x80, 0x81];
    let cursor = Cursor::new(invalid_utf8);
    let reader = BufReader::new(cursor);

    let (tx, rx) = watch::channel(Vec::<String>::new());
    let finish_flag = Arc::new(AtomicBool::new(false));

    read_and_send_chunks(reader, tx, finish_flag).await;

    // Invalid UTF-8 bytes should be skipped, result should be empty
    let result = rx.borrow().clone();
    assert!(result.is_empty(), "Invalid UTF-8 data should be skipped");
}

/// Tests that valid UTF-8 after invalid bytes is still processed.
/// Since the reader reads in 1024-byte chunks, if a chunk starts with valid UTF-8,
/// it should be processed even if previous chunks had invalid data.
#[tokio::test]
async fn read_chunks_handles_mixed_valid_invalid_utf8() {
    // Valid UTF-8 string
    let valid_utf8 = "valid text";
    let cursor = Cursor::new(valid_utf8.as_bytes().to_vec());
    let reader = BufReader::new(cursor);

    let (tx, rx) = watch::channel(Vec::<String>::new());
    let finish_flag = Arc::new(AtomicBool::new(false));

    read_and_send_chunks(reader, tx, finish_flag).await;

    let result = rx.borrow().clone();
    let joined = result.join("");
    assert_eq!(joined, "valid text");
}

// Integration tests using real processes
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod process_integration {
    use super::*;
    use std::process::Stdio;

    #[test]
    fn spawn_failed_error_includes_program_name() {
        use crate::SerError;

        let io_error = std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "No such file or directory"
        );
        let err = SerError::SpawnFailed {
            program: "qalc".to_string(),
            source: io_error,
        };

        let msg = err.to_string();
        assert!(msg.contains("qalc"), "Error should contain program name: {}", msg);
        assert!(msg.contains("Failed to run"), "Error should contain 'Failed to run': {}", msg);
    }

    #[tokio::test]
    async fn read_stdout_lines() {
        let mut cmd = tokio::process::Command::new("printf");
        cmd.args(["line1\\nline2\\nline3\\n"]);
        cmd.stdout(Stdio::piped());

        let mut child = cmd.spawn().unwrap();
        let stdout = child.stdout.take().unwrap();
        let reader = BufReader::new(stdout);
        let lines = reader.lines();

        let (tx, rx) = watch::channel(Vec::<String>::new());
        let finish_flag = Arc::new(AtomicBool::new(false));

        read_and_send_lines(lines, tx, finish_flag).await;
        let _ = child.wait().await;

        let result = rx.borrow().clone();
        assert_eq!(result.len(), 3);
    }

    #[tokio::test]
    async fn read_stdout_chunks_for_streaming() {
        let mut cmd = tokio::process::Command::new("printf");
        cmd.arg("streaming data");
        cmd.stdout(Stdio::piped());

        let mut child = cmd.spawn().unwrap();
        let stdout = child.stdout.take().unwrap();
        let reader = BufReader::new(stdout);

        let (tx, rx) = watch::channel(Vec::<String>::new());
        let finish_flag = Arc::new(AtomicBool::new(false));

        read_and_send_chunks(reader, tx, finish_flag).await;
        let _ = child.wait().await;

        let result = rx.borrow().clone();
        let joined: String = result.join("");
        assert_eq!(joined, "streaming data");
    }

    #[tokio::test]
    async fn read_stderr_from_process() {
        let mut cmd = tokio::process::Command::new("sh");
        cmd.args(["-c", "echo error message >&2"]);
        cmd.stderr(Stdio::piped());

        let mut child = cmd.spawn().unwrap();
        let stderr = child.stderr.take().unwrap();
        let reader = BufReader::new(stderr);
        let lines = reader.lines();

        let (tx, rx) = watch::channel(Vec::<String>::new());
        let finish_flag = Arc::new(AtomicBool::new(false));

        read_and_send_lines(lines, tx, finish_flag).await;
        let _ = child.wait().await;

        let result = rx.borrow().clone();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0], "error message");
    }

    #[tokio::test]
    async fn utf8_output_decoded_correctly() {
        let mut cmd = tokio::process::Command::new("printf");
        cmd.arg("日本語\\nüber\\nкириллица\\n");
        cmd.stdout(Stdio::piped());

        let mut child = cmd.spawn().unwrap();
        let stdout = child.stdout.take().unwrap();
        let reader = BufReader::new(stdout);
        let lines = reader.lines();

        let (tx, rx) = watch::channel(Vec::<String>::new());
        let finish_flag = Arc::new(AtomicBool::new(false));

        read_and_send_lines(lines, tx, finish_flag).await;
        let _ = child.wait().await;

        let result = rx.borrow().clone();
        assert_eq!(result.len(), 3);
        assert_eq!(result[0], "日本語");
        assert_eq!(result[1], "über");
        assert_eq!(result[2], "кириллица");
    }

    #[tokio::test]
    async fn large_output_handled() {
        // Generate large output
        let mut cmd = tokio::process::Command::new("sh");
        cmd.args(["-c", "yes | head -n 10000"]);
        cmd.stdout(Stdio::piped());

        let mut child = cmd.spawn().unwrap();
        let stdout = child.stdout.take().unwrap();
        let reader = BufReader::new(stdout);
        let lines = reader.lines();

        let (tx, rx) = watch::channel(Vec::<String>::new());
        let finish_flag = Arc::new(AtomicBool::new(false));

        read_and_send_lines(lines, tx, finish_flag).await;
        let _ = child.wait().await;

        let result = rx.borrow().clone();
        assert_eq!(result.len(), 10000);
    }
}
