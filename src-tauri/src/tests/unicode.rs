use super::*;
use std::io::Cursor;
use tempfile::tempdir;

// Section 29: Unicode/International Character Handling Tests

// Test unicode path handling via trim_path command
mod path_operations {
    use super::*;

    #[tokio::test]
    async fn trim_path_handles_german_umlauts() {
        let path = "/home/user/über Voßstraße/file.txt".to_string();
        let result = trim_path(path).await;
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), "/home/user/über Voßstraße");
    }

    #[tokio::test]
    async fn trim_path_handles_french_accents() {
        let path = "/documents/l'hôpital/patient.txt".to_string();
        let result = trim_path(path).await;
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), "/documents/l'hôpital");
    }

    #[tokio::test]
    async fn trim_path_handles_cyrillic() {
        let path = "/данные/соответствующий/файл.txt".to_string();
        let result = trim_path(path).await;
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), "/данные/соответствующий");
    }

    #[tokio::test]
    async fn trim_path_handles_chinese() {
        let path = "/文档/--沃斯大街上---/文件.txt".to_string();
        let result = trim_path(path).await;
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), "/文档/--沃斯大街上---");
    }

    #[tokio::test]
    async fn trim_path_handles_mixed_scripts() {
        let path = "/home/über/日本語/кириллица/中文.txt".to_string();
        let result = trim_path(path).await;
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), "/home/über/日本語/кириллица");
    }

    #[tokio::test]
    async fn trim_path_handles_emoji_in_path() {
        let path = "/home/user/📁documents/🎉celebration.txt".to_string();
        let result = trim_path(path).await;
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), "/home/user/📁documents");
    }

    #[tokio::test]
    async fn trim_path_handles_combining_characters() {
        // Combining diacritical marks (e.g., é as e + combining acute accent)
        let path = "/home/café/naïve.txt".to_string();
        let result = trim_path(path).await;
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), "/home/café");
    }
}

// Test stdout/stderr reading with various unicode scripts
mod stdout_unicode {
    use super::*;
    use tokio::io::BufReader;

    #[tokio::test]
    async fn read_lines_handles_arabic() {
        let data = "مرحبا بالعالم\nالسلام عليكم\n".as_bytes();
        let cursor = Cursor::new(data.to_vec());
        let reader = BufReader::new(cursor);
        let lines = reader.lines();

        let (tx, rx) = watch::channel(Vec::<String>::new());
        let finish_flag = Arc::new(AtomicBool::new(false));

        read_and_send_lines(lines, tx, finish_flag).await;

        let result = rx.borrow().clone();
        assert_eq!(result.len(), 2);
        assert_eq!(result[0], "مرحبا بالعالم");
        assert_eq!(result[1], "السلام عليكم");
    }

    #[tokio::test]
    async fn read_lines_handles_hebrew() {
        let data = "שלום עולם\nמה שלומך\n".as_bytes();
        let cursor = Cursor::new(data.to_vec());
        let reader = BufReader::new(cursor);
        let lines = reader.lines();

        let (tx, rx) = watch::channel(Vec::<String>::new());
        let finish_flag = Arc::new(AtomicBool::new(false));

        read_and_send_lines(lines, tx, finish_flag).await;

        let result = rx.borrow().clone();
        assert_eq!(result.len(), 2);
        assert_eq!(result[0], "שלום עולם");
        assert_eq!(result[1], "מה שלומך");
    }

    #[tokio::test]
    async fn read_lines_handles_korean() {
        let data = "안녕하세요\n세계\n".as_bytes();
        let cursor = Cursor::new(data.to_vec());
        let reader = BufReader::new(cursor);
        let lines = reader.lines();

        let (tx, rx) = watch::channel(Vec::<String>::new());
        let finish_flag = Arc::new(AtomicBool::new(false));

        read_and_send_lines(lines, tx, finish_flag).await;

        let result = rx.borrow().clone();
        assert_eq!(result.len(), 2);
        assert_eq!(result[0], "안녕하세요");
        assert_eq!(result[1], "세계");
    }

    #[tokio::test]
    async fn read_lines_handles_thai() {
        let data = "สวัสดีโลก\nภาษาไทย\n".as_bytes();
        let cursor = Cursor::new(data.to_vec());
        let reader = BufReader::new(cursor);
        let lines = reader.lines();

        let (tx, rx) = watch::channel(Vec::<String>::new());
        let finish_flag = Arc::new(AtomicBool::new(false));

        read_and_send_lines(lines, tx, finish_flag).await;

        let result = rx.borrow().clone();
        assert_eq!(result.len(), 2);
        assert_eq!(result[0], "สวัสดีโลก");
        assert_eq!(result[1], "ภาษาไทย");
    }

    #[tokio::test]
    async fn read_chunks_handles_mixed_scripts_in_single_chunk() {
        // Single chunk with multiple scripts
        let data = "über-кириллица-中文-日本語".as_bytes();
        let cursor = Cursor::new(data.to_vec());
        let reader = BufReader::new(cursor);

        let (tx, rx) = watch::channel(Vec::<String>::new());
        let finish_flag = Arc::new(AtomicBool::new(false));

        read_and_send_chunks(reader, tx, finish_flag).await;

        let result = rx.borrow().clone();
        let joined: String = result.join("");
        assert_eq!(joined, "über-кириллица-中文-日本語");
    }

    #[tokio::test]
    async fn read_lines_handles_zero_width_characters() {
        // Zero-width joiner and non-joiner
        let data = "a\u{200D}b\u{200C}c\n".as_bytes();
        let cursor = Cursor::new(data.to_vec());
        let reader = BufReader::new(cursor);
        let lines = reader.lines();

        let (tx, rx) = watch::channel(Vec::<String>::new());
        let finish_flag = Arc::new(AtomicBool::new(false));

        read_and_send_lines(lines, tx, finish_flag).await;

        let result = rx.borrow().clone();
        assert_eq!(result.len(), 1);
        // The string should contain the zero-width characters
        assert!(result[0].len() > 3); // More than just "abc" due to zero-width chars
    }
}

// Test filesystem operations with unicode filenames (using tempfile)
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod filesystem_unicode {
    use super::*;
    use std::fs;

    #[tokio::test]
    async fn trim_path_on_real_unicode_file() {
        let temp = tempdir().unwrap();
        let dir_path = temp.path().join("über Voßstraße");
        fs::create_dir(&dir_path).unwrap();

        let file_path = dir_path.join("file.txt");
        fs::write(&file_path, "content").unwrap();

        let result = trim_path(file_path.to_string_lossy().to_string()).await;
        assert!(result.is_ok());
        assert!(result.unwrap().contains("über Voßstraße"));
    }
}

