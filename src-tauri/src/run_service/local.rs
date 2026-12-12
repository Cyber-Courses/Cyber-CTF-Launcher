//! The launcher's own run service: each operation on a task of the app, its log lines and its end
//! told as events. What it asks of a lab's run (its `up`, `down`, `park`…) goes to the home's
//! runner service, which runs it to its end whatever becomes of the app; the launcher's own steps
//! around it (the download and install, the place, the attack box's edits) run here. The website
//! agent's launch and teardown, which run in the app on their own, are told the same way
//! ([`LocalRunService::observe`]).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use super::watch::{self, Watch};
use super::{BoxFuture, EventLog, OperationId, Request, RunEvent, RunService};
use crate::error::{Code, Error, Result, Wire};
use crate::platform::AppDirs;
use crate::runtime::deploy_log;
use crate::runtime::isothrum::Others;
use crate::runtime::{Context, Operation, Runtime};

mod execute;
mod under;

use execute::{Env, execute};
use under::{Under, cut_short};

/// Where an operation's log lines go.
pub(crate) type Log = Arc<dyn Fn(String) + Send + Sync>;

/// The launcher's own run service (see the module).
pub(crate) struct LocalRunService {
    /// The app's folders: its data folder holds the store and the labs.
    dirs: AppDirs,
    /// What its operations reach beyond the app's files through (the attack box's scripts).
    context: Context,
    /// What a launch reaches the account's backend through (the catalogue, `startLab`).
    account: crate::account::Context,
    /// Every operation's events.
    events: Arc<EventLog>,
    /// The operations under way.
    running: Arc<Under>,
    /// What is watched, and what was told of it.
    watch: Arc<Mutex<Watch>>,
}

/// The services of this process, one per data folder: the app's windows, the website agent and
/// a command line in this process all report through the same one.
fn services() -> &'static Mutex<HashMap<std::path::PathBuf, Arc<LocalRunService>>> {
    static SERVICES: std::sync::OnceLock<Mutex<HashMap<std::path::PathBuf, Arc<LocalRunService>>>> = std::sync::OnceLock::new();
    SERVICES.get_or_init(|| Mutex::new(HashMap::new()))
}

impl LocalRunService {
    /// The service of the app whose folders are `dirs`, its operations reaching out through
    /// `context` and `account` (the runtime's and the account's): no window or app handle needed,
    /// so the command line runs it as the app does.
    pub(crate) fn new(dirs: AppDirs, (context, account): (Context, crate::account::Context)) -> LocalRunService {
        LocalRunService {
            dirs,
            context,
            account,
            events: Arc::new(EventLog::default()),
            running: Arc::new(Under::default()),
            watch: Arc::new(Mutex::new(Watch::default())),
        }
    }

    /// This process's service for the data folder of `dirs`, made on first use with the player's
    /// contexts ([`Context::default`], the account's default; a test makes its own first with
    /// [`LocalRunService::of_with`]).
    ///
    /// # Errors
    ///
    /// No data folder.
    pub(crate) fn of(dirs: &AppDirs) -> Result<Arc<LocalRunService>> {
        Self::of_with(dirs, Default::default)
    }

    /// [`LocalRunService::of`], made with `contexts` (the runtime's, the account's) when it is
    /// made here.
    ///
    /// # Errors
    ///
    /// No data folder.
    pub(crate) fn of_with(dirs: &AppDirs, contexts: impl FnOnce() -> (Context, crate::account::Context)) -> Result<Arc<LocalRunService>> {
        let data = dirs.data()?.to_path_buf();
        let mut all = services().lock().unwrap_or_else(PoisonError::into_inner);
        Ok(Arc::clone(all.entry(data).or_insert_with(|| Arc::new(LocalRunService::new(dirs.clone(), contexts())))))
    }

    /// Whether an operation acts on lab `id` now.
    pub(crate) fn is_busy(&self, id: &str) -> bool {
        self.running.ops().values().any(|r| r.lab_id == id)
    }

    /// The labs with an operation of any kind under way in this process (a start, a resume, a
    /// provisioning run, a stop, a park, the attack box), each once: what a quit would cut off
    /// (the launcher's own steps; the run's operations go on in the runner service). Another
    /// process's operation, told here as it runs (the command line's), isn't one: this process
    /// can't cut it off, nor wait for it to end.
    pub(crate) fn busy_labs(&self) -> Vec<String> {
        let running = self.running.ops();
        let mut labs: Vec<String> = running.values().filter(|r| r.here).map(|r| r.lab_id.clone()).collect();
        labs.sort();
        labs.dedup();
        labs
    }

    /// Returns once no operation of this process is under way (another process's isn't waited
    /// for: [`LocalRunService::busy_labs`]).
    pub(crate) async fn idle(&self) {
        self.running.until(|ops| !ops.values().any(|r| r.here)).await;
    }

    /// Marks lab `id` as under operation `op` until the hold drops (a test's stand-in for an
    /// operation under way).
    #[cfg(test)]
    pub(crate) fn hold(self: &Arc<Self>, id: &str, op: Operation) -> Hold {
        let operation = OperationId::new();
        drop(Under::insert(&mut self.running.ops(), &operation, id, op, true));
        Hold(Arc::clone(self), operation)
    }

    /// Holds lab `id` for a step of the launcher's own that is told as no operation (a removal),
    /// as a stop would, until the hold drops: an operation asked meanwhile is refused, a stop or
    /// the agent's waits.
    ///
    /// # Errors
    ///
    /// [`Code::AlreadyInProgress`] while an operation acts on the lab.
    pub(crate) fn claim(self: &Arc<Self>, id: &str) -> Result<Hold> {
        let operation = OperationId::new();
        drop(self.admit(&operation, id, Operation::Stop, true)?);
        Ok(Hold(Arc::clone(self), operation))
    }

    /// Admits operation `operation`, `op` on `lab_id`, as under way: refused when `exclusive`
    /// and another acts on the lab. Checked and recorded as one step: two starts racing each
    /// other (a double click) never both pass. Returns what says when a stop cuts it short.
    fn admit(&self, operation: &OperationId, lab_id: &str, op: Operation, exclusive: bool) -> Result<tokio::sync::watch::Receiver<bool>> {
        let mut running = self.running.ops();
        if exclusive && running.values().any(|r| r.lab_id == lab_id) {
            return Err(Error::coded(Code::AlreadyInProgress));
        }
        Ok(Under::insert(&mut running, operation, lab_id, op, true))
    }

    /// The log of operation `operation` on `lab_id`: each line an event.
    fn log_of(&self, operation: &OperationId, lab_id: &str) -> Log {
        let (events, operation, lab_id) = (Arc::clone(&self.events), operation.clone(), lab_id.to_owned());
        Arc::new(move |line| events.emit(RunEvent::Log { operation: operation.clone(), lab_id: lab_id.clone(), line }))
    }

    /// `work`, operation `operation` on `lab_id`, the steps its runs say told as events
    /// ([`deploy_log::telling`]).
    fn telling_steps<F: Future>(&self, operation: &OperationId, lab_id: &str, work: F) -> impl Future<Output = F::Output> + use<F> {
        let (events, operation, lab_id) = (Arc::clone(&self.events), operation.clone(), lab_id.to_owned());
        let steps: deploy_log::Steps = Arc::new(move |step| events.emit(RunEvent::Step { operation: operation.clone(), lab_id: lab_id.clone(), step }));
        deploy_log::telling(steps, work)
    }

    /// Begins the operation `started` tells of (refused, nothing told, when `exclusive` and
    /// another acts on its lab), running `work` on a task with its log; its end is told when
    /// `work` returns, or panics.
    pub(super) fn begin(&self, started: RunEvent, exclusive: bool, work: impl FnOnce(Log) -> BoxFuture<'static, Result<()>>) -> Result<()> {
        let RunEvent::Started { operation, lab_id, op, .. } = &started else { return Ok(()) };
        let (operation, lab_id, op) = (operation.clone(), lab_id.clone(), *op);
        let cut = self.admit(&operation, &lab_id, op, exclusive)?;
        log::info!("operation {operation}: {op:?} of lab {lab_id} started");
        self.events.emit(started);
        let work = cut_short(self.telling_steps(&operation, &lab_id, work(self.log_of(&operation, &lab_id))), cut);
        let (events, running) = (Arc::clone(&self.events), Arc::clone(&self.running));
        crate::spawn(async move {
            let error = unpanicked(work).await.err().map(|e| e.to_wire());
            end(&events, &running, &operation, error);
        });
        Ok(())
    }

    /// Runs `work`, operation `op` on lab `id` started outside a request (the website agent's
    /// launch and teardown), here and now, told as an operation like the others: its start, its
    /// log lines, its end. Never refused: it waits for this process's operations on the lab
    /// admitted before it to end first, as a stop does.
    ///
    /// # Errors
    ///
    /// What `work` returns, or its panic as an error.
    pub(crate) async fn observe<T, F>(&self, id: &str, op: Operation, runtime: Option<Runtime>, work: impl FnOnce(Log) -> F) -> Result<T>
    where
        F: Future<Output = Result<T>>,
    {
        let operation = OperationId::new();
        drop(self.admit(&operation, id, op, false)?);
        log::info!("operation {operation}: {op:?} of lab {id} started");
        let deploying = op.deploying();
        self.events.emit(RunEvent::Started { operation: operation.clone(), lab_id: id.to_owned(), op, machine: None, runtime, deploying, at: now_ms() });
        self.running.earlier_ended(&operation).await;
        let out = unpanicked(self.telling_steps(&operation, id, work(self.log_of(&operation, id)))).await;
        end(&self.events, &self.running, &operation, out.as_ref().err().map(Error::to_wire));
        out
    }
}

/// A lab held by [`LocalRunService::claim`] (or a test's hold), until dropped.
pub(crate) struct Hold(Arc<LocalRunService>, OperationId);

impl Drop for Hold {
    fn drop(&mut self) {
        self.0.running.remove(&self.1);
    }
}

/// `work`'s result, a panic in it as an error: an operation that panics still ends (its lab no
/// longer busy, its page no longer waiting).
async fn unpanicked<T>(work: impl Future<Output = Result<T>>) -> Result<T> {
    crate::platform::unwind::CatchUnwind(Box::pin(work))
        .await
        .unwrap_or_else(|panic| Err(Error::Invalid(format!("the operation stopped on an internal error: {}", crate::platform::unwind::panic_message(&*panic)))))
}

/// Reads lab `id`, declared `runtime`, and tells its status when it says something new.
async fn tell_status(dirs: &AppDirs, events: &EventLog, watched: &Mutex<Watch>, id: String, runtime: Runtime) {
    let read = watch::read(dirs, &id, runtime).await;
    if !watched.lock().unwrap_or_else(PoisonError::into_inner).told(&id, &read) {
        return;
    }
    let (status, error) = match read {
        Ok(status) => (Some(Box::new(status)), None),
        Err(error) => (None, Some(error)),
    };
    events.emit(RunEvent::Status { lab_id: id, status, error });
}

/// Tells operation `id`'s end (failed with `error`, or done), once.
fn end(events: &EventLog, running: &Under, id: &OperationId, error: Option<Wire>) {
    let Some(r) = running.remove(id) else { return };
    match &error {
        None => log::info!("operation {id}: {:?} of lab {} done", r.op, r.lab_id),
        Some(e) => log::warn!("operation {id}: {:?} of lab {} failed: {}", r.op, r.lab_id, e.message),
    }
    events.emit(RunEvent::Ended { operation: id.clone(), lab_id: r.lab_id, op: r.op, error });
}

/// Now, in milliseconds since the Unix epoch.
fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

impl RunService for LocalRunService {
    fn start(&self, request: Request) -> Result<OperationId> {
        let lab_id = request.lab_id().to_owned();
        crate::runtime::validate_id(&lab_id)?;
        let operation = OperationId::new();
        let started = RunEvent::Started {
            operation: operation.clone(),
            lab_id,
            op: request.operation(),
            machine: request.machine(),
            runtime: request.runtime(),
            deploying: request.deploying(),
            at: now_ms(),
        };
        // A stop is never refused: it ends what runs on the lab first, then waits for this
        // process's operations on it asked before.
        let exclusive = !matches!(request, Request::Stop { .. });
        let (dirs, ctx, account, running, id) = (self.dirs.clone(), self.context.clone(), self.account.clone(), Arc::clone(&self.running), operation.clone());
        self.begin(started, exclusive, move |log| {
            if !exclusive {
                running.cut_earlier(&id);
            }
            Box::pin(async move { execute(Env { dirs: &dirs, ctx: &ctx, account: &account }, request, running.earlier_ended(&id), log).await })
        })?;
        Ok(operation)
    }

    fn events(&self) -> &EventLog {
        &self.events
    }

    fn watch(&self, labs: Vec<(String, Runtime)>, open: Vec<String>) {
        let fresh = self.watch.lock().unwrap_or_else(PoisonError::into_inner).set(labs, open);
        if fresh.is_empty() {
            return;
        }
        let (dirs, events, watched) = (self.dirs.clone(), Arc::clone(&self.events), Arc::clone(&self.watch));
        crate::spawn(async move {
            for (id, runtime) in fresh {
                tell_status(&dirs, &events, &watched, id, runtime).await;
            }
        });
    }

    fn reconcile_once(&self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            let seen = crate::runtime::recorded::running_anywhere(&self.dirs).await.into_iter().collect::<std::collections::BTreeSet<_>>();
            let lab_ids: Vec<String> = seen.iter().cloned().collect();
            if self.watch.lock().unwrap_or_else(PoisonError::into_inner).scanned(seen) {
                self.events.emit(RunEvent::Running { lab_ids });
            }
            let picked = self.watch.lock().unwrap_or_else(PoisonError::into_inner).next_reads(|id| self.is_busy(id));
            for (id, runtime) in picked {
                tell_status(&self.dirs, &self.events, &self.watch, id, runtime).await;
            }
        })
    }

    fn follow_runner(&self) -> BoxFuture<'static, ()> {
        let (dirs, events, running) = (self.dirs.clone(), Arc::clone(&self.events), Arc::clone(&self.running));
        Box::pin(async move {
            let mut told: HashMap<i64, (OperationId, String)> = HashMap::new();
            let followed = crate::runtime::isothrum::follow_others(&dirs, &mut |seen| tell(&events, &running, &mut told, seen)).await;
            if let Err(e) = followed {
                log::debug!("the runner service isn't followed now: {e}");
            }
            // Told begun and not ended: their end is the service's to tell, which the next follow
            // can't (it tells only what happens from then on).
            let lost = || Error::Invalid("the runner service's stream ended before the operation did: see `cyberctf labs logs`".into()).to_wire();
            for (id, _) in told.into_values() {
                end(&events, &running, &id, Some(lost()));
            }
        })
    }
}

/// Tells what the runner service did that this process didn't ask for (`seen`), as run events:
/// another process's operation (`told`: those begun, by the service's id), and a run that left
/// its standing state ([`RunEvent::Left`], whose lab's screens end on it).
fn tell(events: &EventLog, running: &Under, told: &mut HashMap<i64, (OperationId, String)>, seen: Others) {
    let lab_of = |run: &str| crate::runtime::lab_or_run(run).to_owned();
    match seen {
        Others::Began { operation, run, op } => {
            let Some(op) = ui_op(op) else { return };
            let (id, lab_id) = (OperationId(format!("runner-{operation}")), lab_of(&run));
            drop(Under::insert(&mut running.ops(), &id, &lab_id, op, false));
            let deploying = op.deploying();
            events.emit(RunEvent::Started { operation: id.clone(), lab_id: lab_id.clone(), op, machine: None, runtime: None, deploying, at: now_ms() });
            told.insert(operation, (id, lab_id));
        }
        Others::Line { operation, line } => {
            if let Some((id, lab_id)) = told.get(&operation) {
                events.emit(RunEvent::Log { operation: id.clone(), lab_id: lab_id.clone(), line });
            }
        }
        Others::Step { operation, step } => {
            if let Some((id, lab_id)) = told.get(&operation) {
                events.emit(RunEvent::Step { operation: id.clone(), lab_id: lab_id.clone(), step });
            }
        }
        Others::Ended { operation, error } => {
            if let Some((id, _)) = told.remove(&operation) {
                end(events, running, &id, error.map(|e| e.to_wire()));
            }
        }
        Others::Left { run } => events.emit(RunEvent::Left { lab_id: lab_of(&run) }),
    }
}

/// The UI's name of the runner's operation `op`; none for one the UI doesn't show (a check, an
/// update of the run's project).
fn ui_op(op: isothrum_runner::Op) -> Option<Operation> {
    use isothrum_runner::Op;
    Some(match op {
        Op::Up => Operation::Launch,
        Op::Down => Operation::Stop,
        Op::Park => Operation::Pause,
        Op::Resume => Operation::Resume,
        Op::Provision => Operation::Provision,
        Op::Attach => Operation::Attach,
        Op::Detach | Op::Retire => Operation::Detach,
        _ => return None,
    })
}

/// The service against the runner's own service on the scripted Compose engine.
#[cfg(test)]
mod served_tests {
    use super::execute::attach_box;
    use super::*;
    use crate::run_service::AttachPick;
    use crate::runtime::isothrum::compose_engine;
    use crate::testing::test_app::TestApp;

    const SPEC: &str = "version: 1\nname: web\nnetworks:\n  lab: { cidr: 10.30.0.0/24 }\nmachines:\n  web:\n    networks: { lab: 10 }\n    ports: { web: { port: 80, protocol: http } }\n    app: { image: nginx:1.27 }\n";

    #[tokio::test]
    async fn a_box_with_an_invalid_image_and_a_lab_busy_elsewhere_are_refused() {
        let t = TestApp::new();
        let _engine = compose_engine::serve_for(&t.dirs());
        t.lab("web", &[("isoloom.yml", SPEC)]);
        let log: Log = Arc::new(|_| {});
        let pick = AttachPick { network: None, image: Some("not an image!".into()), desktop: false };
        let (dirs, ctx, account) = (t.dirs(), crate::testing::context(), crate::testing::account());
        let env = Env { dirs: &dirs, ctx: &ctx, account: &account };
        let err = attach_box(env, "web", Runtime::Docker, pick, Arc::clone(&log)).await.unwrap_err();
        assert_eq!(err.to_string(), "invalid attack-box image `not an image!`");
        // A provision on a lab that never ran: the run says so, as an operation's failure.
        let provision = Request::Provision { lab_id: "web".into(), runtime: Runtime::Docker, machine: None };
        assert!(execute(env, provision, async {}, log).await.is_err());
    }
}

/// What another process asked of the runner service, as this app's run events.
#[cfg(test)]
mod others_tests {
    use super::*;
    use crate::runtime::deploy_log::{DeployStep, DeployStepState};
    use isothrum_runner::Op;

    /// The events emitted, as the webview gets them.
    fn emitted(events: &EventLog) -> Vec<serde_json::Value> {
        events.since(None).into_iter().map(|c| serde_json::to_value(&c.event).unwrap()).collect()
    }

    #[test]
    fn another_process_s_operation_is_told_begun_with_its_lines_and_steps_then_ended() {
        let (events, running, mut told) = (EventLog::default(), Under::default(), HashMap::new());
        tell(&events, &running, &mut told, Others::Began { operation: 7, run: "cyberctf-web".into(), op: Op::Up });
        assert_eq!(running.ops().get(&OperationId("runner-7".into())).map(|r| (r.lab_id.as_str(), r.op, r.here)), Some(("web", Operation::Launch, false)));
        tell(&events, &running, &mut told, Others::Line { operation: 7, line: "Pulling nginx".into() });
        let step = DeployStep { step: "up".into(), state: DeployStepState::Started, label: None, count: None };
        tell(&events, &running, &mut told, Others::Step { operation: 7, step });
        // One the app never saw begin: nothing to tell.
        tell(&events, &running, &mut told, Others::Line { operation: 8, line: "elsewhere".into() });
        tell(&events, &running, &mut told, Others::Ended { operation: 8, error: None });
        tell(&events, &running, &mut told, Others::Ended { operation: 7, error: Some(Error::Invalid("the port is taken".into())) });
        let kinds: Vec<(String, String)> =
            emitted(&events).iter().map(|e| (e["kind"].as_str().unwrap().to_owned(), e["operation"].as_str().unwrap().to_owned())).collect();
        let want = ["started", "log", "step", "ended"].map(|k| (k.to_owned(), "runner-7".to_owned()));
        assert_eq!(kinds, want);
        let all = emitted(&events);
        assert_eq!(
            (&all[0]["labId"], &all[0]["op"], &all[0]["deploying"]),
            (&serde_json::json!("web"), &serde_json::json!("launch"), &serde_json::json!(true))
        );
        assert_eq!(all[3]["error"]["message"], "the port is taken");
        assert!(running.ops().is_empty() && told.is_empty(), "ended");
    }

    #[test]
    fn a_stop_isnt_deploying_and_an_operation_the_ui_doesnt_show_isnt_told() {
        let (events, running, mut told) = (EventLog::default(), Under::default(), HashMap::new());
        tell(&events, &running, &mut told, Others::Began { operation: 1, run: "cyberctf-web".into(), op: Op::Down });
        assert_eq!(emitted(&events)[0]["deploying"], false);
        for (op, ui) in [
            (Op::Up, Some(Operation::Launch)),
            (Op::Down, Some(Operation::Stop)),
            (Op::Park, Some(Operation::Pause)),
            (Op::Resume, Some(Operation::Resume)),
            (Op::Provision, Some(Operation::Provision)),
            (Op::Attach, Some(Operation::Attach)),
            (Op::Detach, Some(Operation::Detach)),
            (Op::Retire, Some(Operation::Detach)),
            (Op::Check, None),
        ] {
            assert_eq!(ui_op(op), ui, "{op:?}");
        }
        tell(&events, &running, &mut told, Others::Began { operation: 2, run: "cyberctf-web".into(), op: Op::Check });
        assert_eq!(emitted(&events).len(), 1, "a check isn't told");
    }

    #[test]
    fn a_run_that_left_its_standing_state_is_told_as_its_lab_s() {
        let (events, running, mut told) = (EventLog::default(), Under::default(), HashMap::new());
        tell(&events, &running, &mut told, Others::Left { run: "cyberctf-web".into() });
        assert_eq!(emitted(&events), [serde_json::json!({ "kind": "left", "labId": "web" })]);
        assert!(running.ops().is_empty() && told.is_empty(), "no operation of it");
    }
}

#[cfg(test)]
mod idle_tests {
    use super::*;

    #[tokio::test]
    async fn idle_returns_once_every_operation_of_this_process_ended() {
        let t = crate::testing::test_app::TestApp::new();
        let service = LocalRunService::of_with(&t.dirs(), crate::testing::contexts).unwrap();
        service.idle().await;
        let (web, db) = (service.hold("web", Operation::Launch), service.hold("db", Operation::Stop));
        let waiting = tokio::spawn({
            let service = Arc::clone(&service);
            async move { service.idle().await }
        });
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
        drop(web);
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
        assert!(!waiting.is_finished(), "db's stop is still under way");
        drop(db);
        waiting.await.unwrap();
    }

    /// Regression: while the command line ran a lab's `up`, quitting the app said "a lab
    /// operation is still running", and a quit that finished in the background waited up to an
    /// hour for an operation it couldn't cut off. Another process's operation is told, not this
    /// process's: a second one on the lab is still refused.
    #[tokio::test]
    async fn another_processs_operation_neither_holds_a_quit_nor_is_waited_for() {
        let t = crate::testing::test_app::TestApp::new();
        let service = LocalRunService::of_with(&t.dirs(), crate::testing::contexts).unwrap();
        let mut told = HashMap::new();
        tell(&service.events, &service.running, &mut told, Others::Began { operation: 3, run: "cyberctf-web".into(), op: isothrum_runner::Op::Up });
        assert!(service.busy_labs().is_empty(), "the command line's up");
        tokio::time::timeout(std::time::Duration::from_secs(5), service.idle()).await.expect("idle: nothing of this process under way");
        assert!(service.is_busy("web"), "still read busy");
        assert_eq!(service.claim("web").err().map(|e| e.code()), Some(Code::AlreadyInProgress), "and a second operation refused");
        let mine = service.hold("db", Operation::Stop);
        assert_eq!(service.busy_labs(), ["db"]);
        drop(mine);
        tell(&service.events, &service.running, &mut told, Others::Ended { operation: 3, error: None });
    }
}
