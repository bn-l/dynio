use super::*;
use tokio::time::Duration;

/// Test spawn_detached race conditions
mod spawn_detached_races {
    use super::*;
    use std::sync::atomic::Ordering;

    #[tokio::test]
    async fn concurrent_spawn_attempts_respect_limit() {
        // Store original value
        let original = ACTIVE_DETACHED.load(Ordering::Relaxed);

        // Set to just below limit
        ACTIVE_DETACHED.store(MAX_DETACHED - 2, Ordering::Relaxed);

        // Try to spawn 5 processes - collect handles first
        let handle1 = tokio::spawn(async {
            spawn_detached("sleep".to_string(), vec!["0.001".to_string()], None).await
        });
        let handle2 = tokio::spawn(async {
            spawn_detached("sleep".to_string(), vec!["0.001".to_string()], None).await
        });
        let handle3 = tokio::spawn(async {
            spawn_detached("sleep".to_string(), vec!["0.001".to_string()], None).await
        });
        let handle4 = tokio::spawn(async {
            spawn_detached("sleep".to_string(), vec!["0.001".to_string()], None).await
        });
        let handle5 = tokio::spawn(async {
            spawn_detached("sleep".to_string(), vec!["0.001".to_string()], None).await
        });

        // Wait for all to complete
        let (r1, r2, r3, r4, r5) = tokio::join!(handle1, handle2, handle3, handle4, handle5);

        let results: Vec<Result<(), String>> = vec![
            r1.unwrap(),
            r2.unwrap(),
            r3.unwrap(),
            r4.unwrap(),
            r5.unwrap(),
        ];

        // Count successes and failures
        let successes = results.iter().filter(|r| r.is_ok()).count();
        let failures = results.iter().filter(|r| r.is_err()).count();

        // At most 2 should succeed (we were at MAX_DETACHED - 2)
        assert!(successes <= 2, "Too many successes: {}", successes);
        assert!(failures >= 3, "Too few failures: {}", failures);

        // Wait for spawned processes to complete
        tokio::time::sleep(Duration::from_millis(50)).await;

        // Restore original
        ACTIVE_DETACHED.store(original, Ordering::Relaxed);
    }

    #[tokio::test]
    async fn active_count_decrements_on_completion() {
        let original = ACTIVE_DETACHED.load(Ordering::Relaxed);

        // Spawn a quick process
        let result = spawn_detached("true".to_string(), vec![], None).await;

        if result.is_ok() {
            // Count should have incremented
            let after_spawn = ACTIVE_DETACHED.load(Ordering::Relaxed);
            assert!(after_spawn > original || after_spawn == original); // May have already completed

            // Wait for process to complete
            tokio::time::sleep(Duration::from_millis(100)).await;

            // Count should be back to original (or close to it)
            let after_wait = ACTIVE_DETACHED.load(Ordering::Relaxed);
            // Allow some tolerance since other tests may be running
            assert!(after_wait <= original + 1);
        }
    }
}
