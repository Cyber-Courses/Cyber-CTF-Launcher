//! The run events the webview is driven by: each operation's start, its log lines, its steps and its end,
//! numbered by a cursor. The log keeps what was emitted (up to [`KEPT`] events), so a window that
//! (re)loads replays what it missed ([`EventLog::since`]) and then follows the live ones, the
//! same Tauri event ([`RUN_EVENT`]) for every window.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

use serde::Serialize;

use super::OperationId;
use crate::error::Wire;
use crate::runtime::deploy_log::DeployStep;
use crate::runtime::{LabStatus, Operation, Runtime};

/// The event a lab operation's start, log line, step or end reaches the webview by (the app
/// shell emits it, `crate::app::events`); its payload is the event with its cursor ([`Cursored`]).
pub const RUN_EVENT: &str = "run-event";

/// How many events are kept for a window that (re)loads: a VM start's log is some thousands of
/// lines, and a window wants the ones of the operations still running and the last ones ended.
const KEPT: usize = 50_000;

/// What happened to a lab operation.
#[derive(Serialize, Clone, Debug, PartialEq, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum RunEvent {
    /// The operation began (or this app found it running, started by an earlier run of the app).
    Started {
        /// The operation.
        operation: OperationId,
        /// The lab it acts on.
        lab_id: String,
        /// What it is.
        op: Operation,
        /// The machine it targets, when one.
        machine: Option<String>,
        /// The runtime the lab is operated in, when the operation says.
        runtime: Option<Runtime>,
        /// Whether the UI shows the lab as deploying meanwhile.
        deploying: bool,
        /// When it began, in milliseconds since the Unix epoch.
        at: u64,
    },
    /// One line of the operation's log.
    Log {
        /// The operation.
        operation: OperationId,
        /// The lab it acts on.
        lab_id: String,
        /// The line.
        line: String,
    },
    /// One of the operation's steps started, moved on or ended, as the runner said it: the lab
    /// page's steps are built from them.
    Step {
        /// The operation.
        operation: OperationId,
        /// The lab it acts on.
        lab_id: String,
        /// The step.
        step: DeployStep,
    },
    /// The operation ended: done, or failed with `error`.
    Ended {
        /// The operation.
        operation: OperationId,
        /// The lab it acted on.
        lab_id: String,
        /// What it was.
        op: Operation,
        /// Why it failed; none when it went through.
        error: Option<Wire>,
    },
    /// What a lab watched looks like now, as the service read it (told when it changed, and when
    /// the lab is first watched).
    Status {
        /// The lab.
        lab_id: String,
        /// Its status; none when it couldn't be read (boxed: the largest of the events by far).
        status: Option<Box<LabStatus>>,
        /// Why it couldn't be read.
        error: Option<Wire>,
    },
    /// The labs the runner records up, on this machine, a server or a cloud, told when that
    /// changed: which labs started or went down outside the app, never whether one runs (its
    /// status says).
    Running {
        /// The labs seen up.
        lab_ids: Vec<String>,
    },
    /// A lab's run left its standing state (taken down, a machine retired, failed), as the runner
    /// service told it of another process's operation: what holds onto the run lets go (its
    /// screens' sessions end, [`crate::screen::Screens::on_run_event`]).
    Left {
        /// The lab.
        lab_id: String,
    },
}

/// An event with its place among every event: a window reloading asks for the ones after the last
/// place it saw.
#[derive(Serialize, Clone, Debug, PartialEq, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct Cursored {
    /// Its place, from 1.
    pub cursor: u64,
    /// The event.
    pub event: RunEvent,
}

/// What a listener does with each event as it is emitted (the app: emit it to the webview).
pub type Listener = Box<dyn Fn(&Cursored) + Send + Sync>;

/// The events emitted so far, and who hears the next ones.
#[derive(Default)]
pub struct EventLog {
    /// The kept events and the next cursor.
    inner: Mutex<Kept>,
    /// Told of every event as it is emitted, in order.
    listeners: Mutex<Vec<Listener>>,
    /// Woken at every event, for [`EventLog::ended`].
    emitted: tokio::sync::Notify,
}

/// The kept events, oldest first, the last cursor given, and the latest operations' outcomes.
#[derive(Default)]
struct Kept {
    /// The last cursor given (0: none yet).
    last: u64,
    /// The kept events.
    events: VecDeque<Cursored>,
    /// The outcome of each operation that ended lately, for [`EventLog::ended`] (the oldest
    /// forgotten past [`ENDS_KEPT`]).
    ends: HashMap<OperationId, Result<(), Wire>>,
    /// The operations of `ends`, oldest first.
    ended_order: VecDeque<OperationId>,
    /// The redaction of each running operation's log, line after line (a private key spans
    /// several), until it ends.
    redactors: HashMap<OperationId, crate::platform::redact::Redactor>,
}

/// How many operations' outcomes are kept for a waiter.
const ENDS_KEPT: usize = 4096;

impl EventLog {
    /// Emits `event`: kept, then told to every listener, under one lock, so the listeners hear
    /// the events in the order of their cursors whatever thread emits them (a window drops an
    /// event at or below the last cursor it took in).
    /// A log line is redacted first: the log is shown in the app and sent on in bug reports, and
    /// the tools it records (the runner, Vagrant, Docker, Terraform) may print a credential, a
    /// flag or a private key.
    pub fn emit(&self, mut event: RunEvent) {
        {
            let mut kept = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            kept.last += 1;
            if let RunEvent::Log { operation, line, .. } = &mut event {
                *line = kept.redactors.entry(operation.clone()).or_default().line(line);
            }
            if let RunEvent::Ended { operation, error, .. } = &event {
                kept.redactors.remove(operation);
                kept.ends.insert(operation.clone(), error.clone().map_or(Ok(()), Err));
                kept.ended_order.push_back(operation.clone());
                while kept.ended_order.len() > ENDS_KEPT {
                    if let Some(old) = kept.ended_order.pop_front() {
                        kept.ends.remove(&old);
                    }
                }
            }
            let cursored = Cursored { cursor: kept.last, event };
            for listener in self.listeners.lock().unwrap_or_else(std::sync::PoisonError::into_inner).iter() {
                listener(&cursored);
            }
            kept.events.push_back(cursored);
            while kept.events.len() > KEPT {
                kept.events.pop_front();
            }
        }
        self.emitted.notify_waiters();
    }

    /// Waits for operation `operation`'s end: `Ok` when it went through, its error when it failed.
    ///
    /// # Errors
    ///
    /// The operation's failure.
    pub async fn ended(&self, operation: &OperationId) -> Result<(), Wire> {
        loop {
            let emitted = self.emitted.notified();
            tokio::pin!(emitted);
            emitted.as_mut().enable();
            if let Some(outcome) = self.end_of(operation) {
                return outcome;
            }
            emitted.await;
        }
    }

    /// Operation `operation`'s outcome, once it ended.
    fn end_of(&self, operation: &OperationId) -> Option<Result<(), Wire>> {
        self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner).ends.get(operation).cloned()
    }

    /// Adds `listener`, told of every event from now on.
    pub fn listen(&self, listener: Listener) {
        self.listeners.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(listener);
    }

    /// The kept events after cursor `after` (all of them for none).
    pub fn since(&self, after: Option<u64>) -> Vec<Cursored> {
        let kept = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        kept.events.iter().filter(|e| after.is_none_or(|a| e.cursor > a)).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn log(operation: &str, line: &str) -> RunEvent {
        RunEvent::Log { operation: OperationId(operation.into()), lab_id: "web".into(), line: line.into() }
    }

    #[test]
    fn the_deploy_log_keeps_no_secret_the_tools_print() {
        use crate::platform::redact::samples;
        // A launch's flag and a server's password of no recognisable shape, registered as the
        // launcher reads them.
        let flag = "Zq8-unshaped-flag-7731";
        let server_password = "correct horse battery staple 9";
        crate::platform::redact::register(flag);
        crate::platform::redact::register(server_password);
        let [begin, body, more, end] = samples::private_key_lines();
        let secrets = [
            flag.to_owned(),
            server_password.to_owned(),
            "flag{s33d_fl4g_v4lue}".to_owned(),
            samples::github_classic(),
            samples::github_fine_grained(),
            "AKIAIOSFODNN7EXAMPLE".to_owned(),
            samples::aws_secret(),
            samples::digitalocean(),
            samples::azure_secret(),
            samples::google_api_key(),
            body.clone(),
            more.clone(),
        ];
        let events = EventLog::default();
        for line in [
            format!("==> web: CTF_FLAG_MAIN={flag}"),
            format!("terraform: proxmox password {server_password} rejected"),
            "web_1 | the flag is flag{s33d_fl4g_v4lue}".to_owned(),
            format!("git: using {} for the clone", secrets[3]),
            format!("token {}", secrets[4]),
            format!("aws: key {} secret {}", secrets[5], secrets[6]),
            format!("export DIGITALOCEAN_TOKEN {}", secrets[7]),
            format!("az: client secret {} set", secrets[8]),
            format!("gcloud: key {}", secrets[9]),
            begin,
            body,
            more,
            end,
            "Machine booted and ready!".to_owned(),
        ] {
            events.emit(log("op-1", &line));
        }
        let written: Vec<String> =
            events.since(None).into_iter().filter_map(|c| if let RunEvent::Log { line, .. } = c.event { Some(line) } else { None }).collect();
        for secret in &secrets {
            assert!(!written.iter().any(|l| l.contains(secret.as_str())), "{secret} survived in:\n{written:#?}");
        }
        assert_eq!(written.last().map(String::as_str), Some("Machine booted and ready!"), "the rest is kept");
    }

    #[test]
    fn a_window_replays_what_it_missed_and_listeners_hear_each_event_in_order() {
        let events = EventLog::default();
        let heard = std::sync::Arc::new(Mutex::new(Vec::new()));
        let h = heard.clone();
        events.listen(Box::new(move |e| h.lock().unwrap().push(e.cursor)));
        for i in 0..3 {
            events.emit(log("op-1", &format!("line {i}")));
        }
        assert_eq!(*heard.lock().unwrap(), [1, 2, 3]);
        assert_eq!(events.since(Some(1)).iter().map(|e| e.cursor).collect::<Vec<_>>(), [2, 3]);
        assert_eq!(events.since(None).len(), 3);
        assert_eq!(events.since(Some(3)), []);
    }

    #[tokio::test]
    async fn a_waiter_hears_an_operations_end_and_how_it_ended() {
        let events = std::sync::Arc::new(EventLog::default());
        let op = OperationId("op-1".into());
        let waiter = {
            let (events, op) = (std::sync::Arc::clone(&events), op.clone());
            tokio::spawn(async move { events.ended(&op).await })
        };
        tokio::task::yield_now().await;
        let error = Wire { code: crate::error::Code::Other, message: "no".into() };
        events.emit(RunEvent::Ended { operation: op.clone(), lab_id: "web".into(), op: Operation::Launch, error: Some(error.clone()) });
        assert_eq!(waiter.await.unwrap(), Err(error));
        // Already ended: answered at once.
        assert!(events.ended(&op).await.is_err());
    }

    #[test]
    fn events_emitted_from_many_threads_reach_a_listener_in_cursor_order() {
        let events = std::sync::Arc::new(EventLog::default());
        let heard = std::sync::Arc::new(Mutex::new(Vec::new()));
        let h = heard.clone();
        events.listen(Box::new(move |e| h.lock().unwrap().push(e.cursor)));
        std::thread::scope(|s| {
            for t in 0..8 {
                let events = &events;
                s.spawn(move || {
                    for i in 0..200 {
                        events.emit(log(&format!("op-{t}"), &format!("{i}")));
                    }
                });
            }
        });
        let heard = heard.lock().unwrap();
        assert_eq!(heard.len(), 1600);
        assert!(heard.windows(2).all(|w| w[0] < w[1]), "out of order");
    }

    #[test]
    fn the_events_go_to_the_webview_in_its_shape() {
        let e = Cursored { cursor: 7, event: log("op-1", "==> Starting") };
        assert_eq!(
            serde_json::to_value(&e).unwrap(),
            serde_json::json!({ "cursor": 7, "event": { "kind": "log", "operation": "op-1", "labId": "web", "line": "==> Starting" } })
        );
    }
}
