//! Small concurrency helpers: a task owned by whoever keeps it ([`OwnedTask`]), and the loop of
//! everything the app does again and again in the background ([`every_pass`], [`paced`]).

use std::time::Duration;

/// A background task owned by whoever keeps this: aborted when it is dropped, so the task lives
/// exactly as long as its owner (a loop beside another, ended and cancelled with it), never
/// detached for the life of the process.
#[derive(Debug)]
pub struct OwnedTask(tokio::task::JoinHandle<()>);

impl OwnedTask {
    /// Spawns `work` on the current runtime, owned by the value returned.
    pub fn spawn(work: impl std::future::Future<Output = ()> + Send + 'static) -> OwnedTask {
        OwnedTask(tokio::spawn(work))
    }
}

impl Drop for OwnedTask {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Runs `pass` now, then again `every` after each one ends: see [`paced`], whose loop this is.
pub async fn every_pass<F, Fut>(every: Duration, mut pass: F)
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = ()> + Send + 'static,
{
    paced(every, move || {
        let pass = pass();
        async move {
            pass.await;
            every
        }
    })
    .await;
}

/// Runs `pass` now, then again once the wait it returns is over, each pass on a task of its own:
/// a panic in one pass (the panic hook logs it) ends that pass, not the loop, which goes on
/// `after_panic` later. A bare loop ended for good on the first panic: expired cloud labs kept
/// billing, and the labs' statuses stopped being told, until a restart. A pass under way when
/// the loop is dropped runs to its end.
pub async fn paced<F, Fut>(after_panic: Duration, mut pass: F)
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Duration> + Send + 'static,
{
    loop {
        let wait = tokio::spawn(pass()).await.unwrap_or_else(|e| {
            log::error!("a background pass ended early: {e}");
            after_panic
        });
        tokio::time::sleep(wait).await;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    /// Waits, bounded, for `passes` to count `n`. Generously: a pass that panics goes through the
    /// panic hook, and the app's (another test installs it) takes a backtrace, a second or more on
    /// Windows while the other tests run.
    async fn counted(passes: &AtomicUsize, n: usize) -> bool {
        let waited = tokio::time::timeout(Duration::from_secs(60), async {
            while passes.load(Ordering::SeqCst) < n {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        });
        waited.await.is_ok()
    }

    #[tokio::test]
    async fn a_panicking_pass_never_ends_the_loop() {
        // Regression: the reaper was a bare loop, so one panic in a pass stopped cloud auto-stop
        // for the rest of the session.
        let passes = Arc::new(AtomicUsize::new(0));
        let counting = passes.clone();
        let looping = tokio::spawn(super::every_pass(Duration::from_millis(1), move || {
            let n = counting.fetch_add(1, Ordering::SeqCst);
            async move { assert!(n > 0, "the first pass panics") }
        }));
        let went_on = counted(&passes, 3).await;
        looping.abort();
        assert!(went_on, "passes ran after the one that panicked");
    }

    #[tokio::test]
    async fn a_paced_loop_waits_what_each_pass_says_and_goes_on_after_a_panic() {
        // Regression: the labs' status reconciler, the runner's follower and the website agent's
        // two loops were bare loops, ended for good by one panic.
        let passes = Arc::new(AtomicUsize::new(0));
        let counting = passes.clone();
        let looping = tokio::spawn(super::paced(Duration::from_millis(1), move || {
            let n = counting.fetch_add(1, Ordering::SeqCst);
            async move {
                assert!(n != 1, "the second pass panics");
                // The third pass asks for a wait no test outlasts: there is no fourth.
                if n == 2 { Duration::from_secs(3600) } else { Duration::from_millis(1) }
            }
        }));
        let went_on = counted(&passes, 3).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
        looping.abort();
        assert!(went_on, "a pass ran after the one that panicked");
        assert_eq!(passes.load(Ordering::SeqCst), 3, "the loop waits what the pass returned");
    }

    #[tokio::test(start_paused = true)]
    async fn an_owned_task_ends_with_its_owner() {
        let alive = Arc::new(());
        let task = {
            let alive = Arc::clone(&alive);
            super::OwnedTask::spawn(async move {
                std::future::pending::<()>().await;
                drop(alive);
            })
        };
        tokio::task::yield_now().await;
        assert_eq!(Arc::strong_count(&alive), 2, "running while owned");
        drop(task);
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
        assert_eq!(Arc::strong_count(&alive), 1, "aborted, what it held dropped, once its owner let go");
    }
}
