//! Small concurrency helpers: a task owned by whoever keeps it ([`OwnedTask`]).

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

#[cfg(test)]
mod tests {
    use std::sync::Arc;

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
