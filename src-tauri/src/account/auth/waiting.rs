//! The sign-in waiting for the browser: one at a time, and cancellable. A browser that accepts
//! the sign-in link and then shows nothing can't be detected, so the player can always cancel
//! instead of waiting out the timeout; a second sign-in (from another window) ends the first.

use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::oneshot;

use crate::error::{Code, Error, Result};

const LOGIN_TIMEOUT: Duration = Duration::from_secs(300);

/// The sign-in not finished within `timeout`.
fn login_timed_out(timeout: Duration) -> Error {
    Error::coded(Code::LoginTimeout { minutes: u64::try_from(timeout.as_millis().div_ceil(60_000)).unwrap_or(u64::MAX) })
}

/// The account's sign-ins: the one waiting now (its number, and the sender that cancels it), and
/// the one waiting for its `cyberctf://` link (`scheme`). Held by the account's context
/// (`account::Context`), so every clone of it sees the same sign-in.
#[derive(Default)]
pub(crate) struct SignIns {
    waiting: Mutex<Option<(u64, oneshot::Sender<()>)>>,
    next: AtomicU64,
    /// The sign-in waiting for its link: its `state`, and where to hand the link.
    pub(super) link: Mutex<Option<(String, oneshot::Sender<url::Url>)>>,
}

impl std::fmt::Debug for SignIns {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SignIns")
    }
}

impl SignIns {
    fn waiting(&self) -> std::sync::MutexGuard<'_, Option<(u64, oneshot::Sender<()>)>> {
        self.waiting.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Removes sign-in `id` from the waiting one, if it still is: nothing can cancel it any more.
    fn forget(&self, id: u64) {
        let mut current = self.waiting();
        if current.as_ref().is_some_and(|(waiting_id, _)| *waiting_id == id) {
            *current = None;
        }
    }
}

/// A sign-in that may wait for the browser. Dropped, it is no longer the one waiting.
pub(super) struct Waiting {
    id: u64,
    of: Arc<SignIns>,
    cancelled: oneshot::Receiver<()>,
}

impl Drop for Waiting {
    fn drop(&mut self) {
        self.of.forget(self.id);
    }
}

/// Ends a sign-in's cancellability once its code is being exchanged: a cancel then would drop
/// a session already on its way to the keychain, and report "cancelled" for a sign-in that went
/// through.
pub(super) struct Disarm(u64, Arc<SignIns>);

impl Disarm {
    pub(super) fn now(&self) {
        self.1.forget(self.0);
    }
}

/// Starts a sign-in's wait among `sign_ins`. One already waiting ends now, as cancelled.
pub(super) fn begin(sign_ins: &Arc<SignIns>) -> Waiting {
    let id = sign_ins.next.fetch_add(1, Ordering::Relaxed);
    let (tx, cancelled) = oneshot::channel();
    if let Some((_, earlier)) = sign_ins.waiting().replace((id, tx)) {
        let _ = earlier.send(());
    }
    Waiting { id, of: Arc::clone(sign_ins), cancelled }
}

/// Ends the sign-in waiting now, if any, as cancelled.
/// Whether a sign-in waits now (for its browser, a link or a code's approval).
#[cfg(test)]
pub(super) fn is_waiting(sign_ins: &SignIns) -> bool {
    sign_ins.waiting().is_some()
}

pub(super) fn cancel(sign_ins: &SignIns) {
    if let Some((_, waiting)) = sign_ins.waiting().take() {
        let _ = waiting.send(());
    }
}

impl Waiting {
    /// What ends this sign-in's cancellability (see [`Disarm`]).
    pub(super) fn disarm(&self) -> Disarm {
        Disarm(self.id, Arc::clone(&self.of))
    }

    /// `wait`'s outcome, unless the sign-in is cancelled (or a newer one starts) first, or it
    /// takes longer than the timeout.
    pub(super) async fn run<T>(self, wait: impl Future<Output = Result<T>>) -> Result<T> {
        self.run_within(LOGIN_TIMEOUT, wait).await
    }

    /// [`Waiting::run`] with its own timeout (a device code's lifetime).
    pub(super) async fn run_within<T>(mut self, timeout: Duration, wait: impl Future<Output = Result<T>>) -> Result<T> {
        // A sender dropped without a word (disarmed, or this sign-in is done) is no cancel.
        let cancelled = async {
            if (&mut self.cancelled).await.is_err() {
                std::future::pending::<()>().await;
            }
        };
        tokio::select! {
            done = tokio::time::timeout(timeout, wait) => done.unwrap_or_else(|_| Err(login_timed_out(timeout))),
            () = cancelled => Err(Error::Cancelled),
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// Tests that sign in through one app's account (its sign-ins shared, and its session) run one
    /// at a time; this module's own each have their sign-ins.
    pub(in crate::account::auth) static ONE_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    #[tokio::test]
    async fn a_cancelled_wait_ends_as_cancelled_and_a_finished_one_with_its_outcome() {
        let s = Arc::new(SignIns::default());
        let wait = begin(&s);
        let run = tokio::spawn(wait.run(std::future::pending::<Result<()>>()));
        cancel(&s);
        assert!(matches!(run.await.unwrap(), Err(Error::Cancelled)));
        assert_eq!(begin(&s).run(async { Ok(7) }).await.unwrap(), 7);
        // Done: nothing is left waiting, and a cancel then is a no-op.
        assert!(s.waiting().is_none());
        cancel(&s);
    }

    #[tokio::test]
    async fn a_disarmed_sign_in_is_no_longer_cancelled() {
        let s = Arc::new(SignIns::default());
        let wait = begin(&s);
        let disarm = wait.disarm();
        let (finish, finished) = oneshot::channel::<()>();
        let run = tokio::spawn(wait.run(async move {
            let _ = finished.await;
            Ok("kept")
        }));
        disarm.now();
        cancel(&s);
        finish.send(()).unwrap();
        assert_eq!(run.await.unwrap().unwrap(), "kept");
    }

    #[test]
    fn a_sign_in_that_fails_before_waiting_leaves_nothing_to_cancel() {
        let s = Arc::new(SignIns::default());
        drop(begin(&s));
        assert!(s.waiting().is_none());
    }

    #[tokio::test]
    async fn a_second_sign_in_ends_the_first() {
        let s = Arc::new(SignIns::default());
        let first = tokio::spawn(begin(&s).run(std::future::pending::<Result<()>>()));
        let (release, released) = oneshot::channel::<()>();
        let second = tokio::spawn(begin(&s).run(async move {
            let _ = released.await;
            Ok("second")
        }));
        assert!(matches!(first.await.unwrap(), Err(Error::Cancelled)));
        // The first one ending doesn't clear the second's registration.
        assert!(s.waiting().is_some());
        release.send(()).unwrap();
        assert_eq!(second.await.unwrap().unwrap(), "second");
        assert!(s.waiting().is_none());
    }

    #[tokio::test]
    async fn a_wait_past_the_timeout_says_so() {
        let s = Arc::new(SignIns::default());
        let err = begin(&s).run_within(Duration::from_millis(10), std::future::pending::<Result<()>>()).await.unwrap_err();
        // Rounded up: a wait of less than a minute isn't "0 minutes".
        assert_eq!(err.code(), Code::LoginTimeout { minutes: 1 });
        assert_eq!(login_timed_out(LOGIN_TIMEOUT).code(), Code::LoginTimeout { minutes: 5 });
    }
}
