//! This process's operations under way ([`Under`]), and how a stop cuts the earlier ones short
//! ([`cut_short`]).

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use super::OperationId;
use crate::error::{Error, Result};
use crate::runtime::Operation;

/// An operation under way.
pub(super) struct Running {
    /// The lab it acts on.
    pub(super) lab_id: String,
    /// What it is.
    pub(super) op: Operation,
    /// When it was admitted, among this process's operations: the order a stop waits in.
    pub(super) turn: u64,
    /// Whether this process runs it (else another process's, told as the runner service runs it).
    pub(super) here: bool,
    /// Set by a stop of its lab asked after it: the operation is cut short at its next step
    /// ([`cut_short`]).
    cut: tokio::sync::watch::Sender<bool>,
}

/// This process's operations under way, by id, and a signal each time one ends. They are the one
/// account of what the launcher itself does to a lab: what refuses a second operation on a lab
/// ([`super::LocalRunService::admit`]) and what a stop waits for ([`Under::earlier_ended`]). The lab's
/// run takes no lock of the launcher's: the runner service runs one operation per run and refuses
/// another (`locked`, the launcher's `AlreadyInProgress`).
#[derive(Default)]
pub(super) struct Under {
    ops: Mutex<HashMap<OperationId, Running>>,
    ended: tokio::sync::Notify,
}

impl Under {
    pub(super) fn ops(&self) -> std::sync::MutexGuard<'_, HashMap<OperationId, Running>> {
        self.ops.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Records `operation`, `op` on `lab_id`, as under way, run `here` or not. Returns what says
    /// when a stop cuts it short.
    pub(super) fn insert(
        ops: &mut HashMap<OperationId, Running>,
        operation: &OperationId,
        lab_id: &str,
        op: Operation,
        here: bool,
    ) -> tokio::sync::watch::Receiver<bool> {
        static TURNS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let turn = TURNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let (cut, cut_when) = tokio::sync::watch::channel(false);
        ops.insert(operation.clone(), Running { lab_id: lab_id.to_owned(), op, turn, here, cut });
        cut_when
    }

    /// Cuts short every operation of this process admitted before stop `operation` on its lab:
    /// each ends at its next step ([`cut_short`]), so the stop never waits for a whole launch (a
    /// lab downloaded, created and billed in a cloud account, an image pulled) to tear it down.
    /// An earlier stop (or a removal's hold) isn't cut: a teardown is never left half done.
    pub(super) fn cut_earlier(&self, operation: &OperationId) {
        let ops = self.ops();
        let Some(stop) = ops.get(operation) else { return };
        for r in ops.values().filter(|r| r.here && r.op != Operation::Stop && r.lab_id == stop.lab_id && r.turn < stop.turn) {
            r.cut.send_replace(true);
        }
    }

    /// Takes operation `id` out, once it ended: what waited for it goes on.
    pub(super) fn remove(&self, id: &OperationId) -> Option<Running> {
        let removed = self.ops().remove(id);
        self.ended.notify_waiters();
        removed
    }

    /// Returns once no operation of this process admitted before `operation` acts on its lab:
    /// a stop runs after what the player asked before it, never alongside (a launch still
    /// downloading would otherwise start the lab once the stop is done).
    pub(super) async fn earlier_ended(&self, operation: &OperationId) {
        self.until(|ops| ops.get(operation).is_none_or(|mine| !ops.values().any(|r| r.here && r.lab_id == mine.lab_id && r.turn < mine.turn))).await;
    }

    /// Returns once `done` holds of the operations under way, read again each time one ends.
    pub(super) async fn until(&self, done: impl Fn(&HashMap<OperationId, Running>) -> bool) {
        loop {
            let ended = self.ended.notified();
            tokio::pin!(ended);
            ended.as_mut().enable();
            if done(&self.ops()) {
                return;
            }
            ended.await;
        }
    }
}

/// `work`, ended at its next step once `cut` says a stop of its lab cut it short: what it began
/// in the runner service, the stop cancels there.
pub(super) async fn cut_short<T>(work: impl Future<Output = Result<T>>, mut cut: tokio::sync::watch::Receiver<bool>) -> Result<T> {
    tokio::select! {
        out = work => out,
        Ok(_) = cut.wait_for(|cut| *cut) => Err(Error::Invalid("Cut short: the lab is being stopped.".into())),
    }
}
