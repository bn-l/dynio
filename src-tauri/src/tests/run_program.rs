use super::*;

#[tokio::test]
async fn reads_lines_and_sends_to_channel() {
    let data = b"line1\nline2\nline3\n";
    let cursor = Cursor::new(data.to_vec());
    let reader = BufReader::new(cursor);

    let (tx, mut rx) = watch::channel(Vec::<String>::new());

    read_and_send_lines(reader, tx).await;

    let result = rx.borrow_and_update().clone();
    assert_eq!(result.len(), 3);
    assert_eq!(result[0], "line1");
    assert_eq!(result[1], "line2");
    assert_eq!(result[2], "line3");
}

#[tokio::test]
async fn read_lines_handles_empty_input() {
    let data = b"";
    let cursor = Cursor::new(data.to_vec());
    let reader = BufReader::new(cursor);

    let (tx, rx) = watch::channel(Vec::<String>::new());

    read_and_send_lines(reader, tx).await;

    let result = rx.borrow().clone();
    assert!(result.is_empty());
}

#[tokio::test]
async fn read_lines_handles_utf8_correctly() {
    let data = "日本語\nüber\nкириллица\n".as_bytes();
    let cursor = Cursor::new(data.to_vec());
    let reader = BufReader::new(cursor);

    let (tx, rx) = watch::channel(Vec::<String>::new());

    read_and_send_lines(reader, tx).await;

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

    let (tx, rx) = watch::channel(Vec::<String>::new());

    read_and_send_lines(reader, tx).await;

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

    read_and_send_chunks(reader, tx).await;

    let result = rx.borrow().clone();
    assert!(!result.is_empty());
    let joined: String = result.join("");
    assert_eq!(joined, "chunk data without newlines");
}

#[tokio::test]
async fn read_chunks_handles_utf8() {
    let data = "日本語データ".as_bytes();
    let cursor = Cursor::new(data.to_vec());
    let reader = BufReader::new(cursor);

    let (tx, rx) = watch::channel(Vec::<String>::new());

    read_and_send_chunks(reader, tx).await;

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

    read_and_send_chunks(reader, tx).await;

    let result = rx.borrow().clone();
    assert!(result.is_empty());
}

#[tokio::test]
async fn read_chunks_shows_invalid_utf8_as_replacement_characters() {
    // 0xFF and 0xFE are never valid in UTF-8, and 0x80 and 0x81 can't start a character.
    // They used to be dropped without a trace.
    let invalid_utf8: Vec<u8> = vec![0xFF, 0xFE, 0x80, 0x81];
    let cursor = Cursor::new(invalid_utf8);
    let reader = BufReader::new(cursor);

    let (tx, rx) = watch::channel(Vec::<String>::new());

    read_and_send_chunks(reader, tx).await;

    assert_eq!(rx.borrow().concat(), "\u{FFFD}".repeat(4));
}

#[tokio::test]
async fn read_chunks_sends_valid_text_as_it_is() {
    // Valid UTF-8 string
    let valid_utf8 = "valid text";
    let cursor = Cursor::new(valid_utf8.as_bytes().to_vec());
    let reader = BufReader::new(cursor);

    let (tx, rx) = watch::channel(Vec::<String>::new());

    read_and_send_chunks(reader, tx).await;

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
        use crate::error::SerError;

        let io_error =
            std::io::Error::new(std::io::ErrorKind::NotFound, "No such file or directory");
        let err = SerError::SpawnFailed {
            program: "qalc".to_string(),
            source: io_error,
        };

        let msg = err.to_string();
        assert!(
            msg.contains("qalc"),
            "Error should contain program name: {}",
            msg
        );
        assert!(
            msg.contains("Failed to run"),
            "Error should contain 'Failed to run': {}",
            msg
        );
    }

    #[tokio::test]
    async fn read_stdout_lines() {
        let mut cmd = tokio::process::Command::new("printf");
        cmd.args(["line1\\nline2\\nline3\\n"]);
        cmd.stdout(Stdio::piped());

        let mut child = cmd.spawn().unwrap();
        let stdout = child.stdout.take().unwrap();
        let reader = BufReader::new(stdout);

        let (tx, rx) = watch::channel(Vec::<String>::new());

        read_and_send_lines(reader, tx).await;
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

        read_and_send_chunks(reader, tx).await;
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

        let (tx, rx) = watch::channel(Vec::<String>::new());

        read_and_send_lines(reader, tx).await;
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

        let (tx, rx) = watch::channel(Vec::<String>::new());

        read_and_send_lines(reader, tx).await;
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

        let (tx, rx) = watch::channel(Vec::<String>::new());

        read_and_send_lines(reader, tx).await;
        let _ = child.wait().await;

        let result = rx.borrow().clone();
        assert_eq!(result.len(), 10000);
    }
}

/// A read can end in the middle of a character. Its bytes must be kept for the next read, not
/// dropped with the whole chunk.
#[tokio::test]
async fn read_chunks_keeps_a_character_cut_by_the_1024_byte_read() {
    let text = format!("{}éend", "a".repeat(1023));
    let (tx, rx) = watch::channel(Vec::<String>::new());

    read_and_send_chunks(BufReader::new(Cursor::new(text.clone().into_bytes())), tx).await;

    assert_eq!(rx.borrow().concat(), text);
}

#[tokio::test]
async fn read_chunks_keeps_a_character_whose_bytes_arrive_in_separate_reads() {
    // "é" is 0xC3 0xA9
    let reads = tokio_test::io::Builder::new()
        .read(b"caf")
        .read(&[0xC3])
        .read(&[0xA9])
        .read(b"!")
        .build();
    let (tx, rx) = watch::channel(Vec::<String>::new());

    read_and_send_chunks(BufReader::new(reads), tx).await;

    assert_eq!(rx.borrow().concat(), "café!");
}

#[tokio::test]
async fn read_chunks_shows_invalid_bytes_as_replacement_characters_and_keeps_the_rest() {
    let mut bytes = b"before ".to_vec();
    bytes.extend([0xFF, 0xFE]);
    bytes.extend(b" after");
    let (tx, rx) = watch::channel(Vec::<String>::new());

    read_and_send_chunks(BufReader::new(Cursor::new(bytes)), tx).await;

    assert_eq!(rx.borrow().concat(), "before \u{FFFD}\u{FFFD} after");
}

/// A line that isn't valid UTF-8 (a Latin-1 file name, say) used to end the reading, losing
/// everything after it
#[tokio::test]
async fn read_lines_keeps_reading_after_a_line_that_is_not_valid_utf8() {
    let (tx, rx) = watch::channel(Vec::<String>::new());

    read_and_send_lines(
        BufReader::new(Cursor::new(b"ok\n\xffbad\nafter\n".to_vec())),
        tx,
    )
    .await;

    assert_eq!(*rx.borrow(), ["ok", "\u{FFFD}bad", "after"]);
}
