//! The launcher's own run service: each operation on a task of the app, its log lines and its end
//! told as events. What it asks of a lab's run (its `up`, `down`, `park`…) goes to the home's
//! runner service, which runs it to its end whatever becomes of the app; the launcher's own steps
//! around it (the download and install, the place, the attack box's edits) run here. The website
//! agent's launch and teardown, which run in the app on their own, are told the same way
//! ([`LocalRunService::observe`]).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use super::watch::{self, Watch};
use super::{AttachPick, BoxFuture, EventLog, OperationId, Request, RunEvent, RunService};
use crate::error::{Code, Error, Result, Wire};
use crate::platform::AppDirs;
use crate::runtime::deploy_log;
use crate::runtime::isothrum::Others;
use crate::runtime::paths::lab_dir;
use crate::runtime::{Context, Operation, Runtime, attack_box};

/// Where an operation's log lines go.
pub(crate) type Log = Arc<dyn Fn(String) + Send + Sync>;

/// An operation under way.
struct Running {
    /// The lab it acts on.
    lab_id: String,
    /// What it is.
    op: Operation,
    /// When it was admitted, among this process's operations: the order a stop waits in.
    turn: u64,
    /// Whether this process runs it (else another process's, told as the runner service runs it).
    here: bool,
}

/// This process's operations under way, by id, and a signal each time one ends. They are the one
/// account of what the launcher itself does to a lab: what refuses a second operation on a lab
/// ([`LocalRunService::admit`]) and what a stop waits for ([`Under::earlier_ended`]). The lab's
/// run takes no lock of the launcher's: the runner service runs one operation per run and refuses
/// another (`locked`, the launcher's `AlreadyInProgress`).
#[derive(Default)]
struct Under {
    ops: Mutex<HashMap<OperationId, Running>>,
    ended: tokio::sync::Notify,
}

impl Under {
    fn ops(&self) -> std::sync::MutexGuard<'_, HashMap<OperationId, Running>> {
        self.ops.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Records `operation`, `op` on `lab_id`, as under way, run `here` or not.
    fn insert(ops: &mut HashMap<OperationId, Running>, operation: &OperationId, lab_id: &str, op: Operation, here: bool) {
        static TURNS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let turn = TURNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        ops.insert(operation.clone(), Running { lab_id: lab_id.to_owned(), op, turn, here });
    }

    /// Takes operation `id` out, once it ended: what waited for it goes on.
    fn remove(&self, id: &OperationId) -> Option<Running> {
        let removed = self.ops().remove(id);
        self.ended.notify_waiters();
        removed
    }

    /// Returns once no operation of this process admitted before `operation` acts on its lab:
    /// a stop runs after what the player asked before it, never alongside (a launch still
    /// downloading would otherwise start the lab once the stop is done).
    async fn earlier_ended(&self, operation: &OperationId) {
        self.until(|ops| ops.get(operation).is_none_or(|mine| !ops.values().any(|r| r.here && r.lab_id == mine.lab_id && r.turn < mine.turn))).await;
    }

    /// Returns once `done` holds of the operations under way, read again each time one ends.
    async fn until(&self, done: impl Fn(&HashMap<OperationId, Running>) -> bool) {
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
        Under::insert(&mut self.running.ops(), &operation, id, op, true);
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
        self.admit(&operation, id, Operation::Stop, true)?;
        Ok(Hold(Arc::clone(self), operation))
    }

    /// Admits operation `operation`, `op` on `lab_id`, as under way: refused when `exclusive`
    /// and another acts on the lab. Checked and recorded as one step: two starts racing each
    /// other (a double click) never both pass.
    fn admit(&self, operation: &OperationId, lab_id: &str, op: Operation, exclusive: bool) -> Result<()> {
        let mut running = self.running.ops();
        if exclusive && running.values().any(|r| r.lab_id == lab_id) {
            return Err(Error::coded(Code::AlreadyInProgress));
        }
        Under::insert(&mut running, operation, lab_id, op, true);
        Ok(())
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
        self.admit(&operation, &lab_id, op, exclusive)?;
        log::info!("operation {operation}: {op:?} of lab {lab_id} started");
        self.events.emit(started);
        let work = self.telling_steps(&operation, &lab_id, work(self.log_of(&operation, &lab_id)));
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
        self.admit(&operation, id, op, false)?;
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
    let lab_of = |run: &str| crate::runtime::lab_of_project(run).unwrap_or(run).to_owned();
    match seen {
        Others::Began { operation, run, op } => {
            let Some(op) = ui_op(op) else { return };
            let (id, lab_id) = (OperationId(format!("runner-{operation}")), lab_of(&run));
            Under::insert(&mut running.ops(), &id, &lab_id, op, false);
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

/// The app an operation runs in: its folders, and what it reaches beyond them through.
#[derive(Clone, Copy)]
struct Env<'a> {
    dirs: &'a AppDirs,
    ctx: &'a Context,
    account: &'a crate::account::Context,
}

/// Runs `request` in the app `env`, its log lines to `log`; a stop once what
/// runs on its lab was ended: the run's operations cancelled in the runner service, then
/// `earlier_ended`, this process's own operations on it.
async fn execute(env: Env<'_>, request: Request, earlier_ended: impl Future<Output = ()>, log: Log) -> Result<()> {
    let dirs = env.dirs;
    // Another process's operation on the lab's run (the command line, the app beside it):
    // refused before the launcher's own steps (a download, the attack box's spec), as the
    // runner service would refuse the run's.
    if !matches!(request, Request::Stop { .. }) && crate::runtime::isothrum::run_busy(dirs, request.lab_id()).await {
        return Err(Error::coded(Code::AlreadyInProgress));
    }
    match request {
        Request::Launch(launch) => {
            let line = |l: String| log(l);
            let crate::labs::PreparedLaunch { launch, place, .. } = crate::labs::prepare_launch(dirs, &env.ctx.github, env.account, launch, &line).await?;
            let (id, runtime) = (launch.lab_id.clone(), launch.runtime);
            // Not where the lab is reachable (a read of the run the website alone asks for).
            let up = crate::labs::start(dirs, &env.ctx.github, launch, place.destination(), line);
            Box::pin(up_with_box(env, &id, runtime, up, Arc::clone(&log))).await
        }
        Request::LaunchLocal { lab_id, src } => {
            let line = Arc::clone(&log);
            let up = crate::labs::run_local(dirs, &lab_id, &src, move |l| line(l));
            Box::pin(up_with_box(env, &lab_id, Runtime::Docker, up, log)).await
        }
        Request::Resume { lab_id, runtime } => {
            let line = Arc::clone(&log);
            let up = crate::runtime::resume_lab(dirs, &lab_id, runtime, move |l| line(l));
            Box::pin(up_with_box(env, &lab_id, runtime, up, log)).await
        }
        Request::Park { lab_id, runtime, mode } => Box::pin(crate::runtime::park_lab(dirs, &lab_id, runtime, mode, move |l| log(l))).await,
        Request::Provision { lab_id, runtime, machine } => {
            Box::pin(crate::runtime::provision_lab(dirs, &lab_id, runtime, machine.as_deref(), move |l| log(l))).await
        }
        Request::Stop { lab_id, runtime } => {
            let ended = async {
                crate::runtime::isothrum::end_operations(dirs, &lab_id).await;
                earlier_ended.await;
            };
            crate::labs::stop_lab_retiring_colocation(dirs, &lab_id, runtime, ended, move |l| log(l)).await
        }
        Request::AttachBox { lab_id, runtime, pick } => Box::pin(attach_box(env, &lab_id, runtime, pick, log)).await,
        Request::DetachBox { lab_id, runtime } => Box::pin(detach_box(dirs, &lab_id, runtime, log)).await,
    }
}

/// Brings lab `id` up with `up` (a launch, an imported lab's too, or a resume), then adds its
/// attack box as the player's setting says ([`with_attack_box`]): the lab's failure is the
/// operation's, the box's never is.
async fn up_with_box<T>(env: Env<'_>, id: &str, runtime: Runtime, up: impl Future<Output = Result<T>>, log: Log) -> Result<()> {
    Box::pin(up).await?;
    with_attack_box(env, id, runtime, log).await;
    Ok(())
}

/// Once lab `id` is up (a launch, an imported lab's too, or a resume, from the app, the command
/// line or the website), its attack box is added in the same operation when the player's setting
/// says so ("start it with each lab"), wherever the launcher reaches a run to put it in
/// ([`auto_attack_box`]).
async fn with_attack_box(env: Env<'_>, id: &str, runtime: Runtime, log: Log) {
    let dirs = env.dirs;
    let settings = match crate::settings::settings_get(dirs) {
        Ok(settings) => settings,
        Err(e) => {
            log::warn!("the settings can't be read, so {id}'s attack box isn't added: {e}");
            return;
        }
    };
    // Whether the box can go in and isn't in already: the run's record and the lab's files say,
    // not a read of the run (a minute and more on Hyper-V, every VM asked), so the box's step
    // shows as soon as the lab is up instead of after a silent read under green steps.
    let status = async || {
        let dir = lab_dir(dirs, id)?;
        Ok(match attack_box::locate(dirs, &dir, id, runtime).await? {
            Some(_) => attack_box::AttackStatus { reachable: true, added: attack_box::added(&dir)?, ..attack_box::AttackStatus::default() },
            None => attack_box::AttackStatus::default(),
        })
    };
    let attach = async |pick: AttachPick| Box::pin(attach_box(env, id, runtime, pick, Arc::clone(&log))).await;
    auto_attack_box(&settings, status, attach, &|l| log(l)).await;
}

/// The attack box added to a lab just up, as `settings` say: only with "start it with each lab"
/// on, only where the launcher reaches a run to put it in (`status`: never beside a
/// cloud-services lab) and the box isn't in the lab already (one that is came up with
/// the lab's own start; added again, it would be a second box), from the saved image and with the
/// saved desktop choice (`attach`). The lab stays up and usable whatever happens to its box:
/// a box that can't be added is said in the log, never a failed launch.
async fn auto_attack_box(
    settings: &crate::settings::Settings,
    status: impl AsyncFnOnce() -> Result<attack_box::AttackStatus>,
    attach: impl AsyncFnOnce(AttachPick) -> Result<()>,
    log: &(dyn Fn(String) + Sync),
) {
    if !settings.attack_auto {
        return;
    }
    let added = match status().await {
        Ok(s) if !s.reachable || s.added => return,
        Ok(_) => {
            log(crate::runtime::deploy_log::ADDING_ATTACK_BOX.to_owned());
            attach(AttachPick { network: None, image: settings.attack_image.clone(), desktop: settings.attack_desktop }).await
        }
        Err(e) => Err(e),
    };
    if let Err(e) = added {
        log(crate::runtime::deploy_log::attack_box_not_added(&e.to_string()));
    }
}

/// Adds the attack box to running lab `id` as a machine of it, on the network the learner picked
/// (else the seat the lab declares, else its first network), then brings the run up to date; a
/// container box pulls its image on the first add.
async fn attach_box(env: Env<'_>, id: &str, runtime: Runtime, pick: AttachPick, log: Log) -> Result<()> {
    let dirs = env.dirs;
    let AttachPick { network, image, desktop } = crate::labs::tutorial::box_pick(id, pick);
    let dir = lab_dir(dirs, id)?;
    if let Some(image) = &image
        && !crate::platform::exec::valid_image(image)
    {
        return Err(Error::Invalid(format!("invalid attack-box image `{image}`")));
    }
    let run = crate::runtime::attack_box::reachable(dirs, &dir, id, runtime).await?;
    let mut line = move |l: String| log(l);
    let image = image.unwrap_or_else(|| attack_box::default_image().to_owned());
    // The size the learner gave the box in Settings (unreadable: the box's own).
    let size = crate::settings::settings_get(dirs).map(|s| s.attack_size).unwrap_or_default();
    // The runner records the image its attach pulls (Storage cleans it).
    Box::pin(run.add(env.ctx, dirs, attack_box::Pick { image: &image, desktop, network: network.as_deref(), size }, &mut line)).await
}

/// Takes the attack box back out of running lab `id`, leaving the rest of the lab up.
async fn detach_box(dirs: &AppDirs, id: &str, runtime: Runtime, log: Log) -> Result<()> {
    let dir = lab_dir(dirs, id)?;
    let run = crate::runtime::attack_box::reachable(dirs, &dir, id, runtime).await?;
    let mut line = move |l: String| log(l);
    Box::pin(run.remove(dirs, &mut line)).await
}

#[cfg(test)]
mod attack_box_tests {
    use std::sync::Mutex;

    use super::*;
    use crate::settings::Settings;

    /// The box a launch adds with `settings`, the run reading as `status`, the add answering
    /// `added`: the pick it was asked for (none: not asked) and what the log said.
    async fn after_launch(settings: Settings, status: Result<attack_box::AttackStatus>, added: Result<()>) -> (Option<AttachPick>, Vec<String>) {
        let asked = Mutex::new(None);
        let said = Mutex::new(Vec::new());
        let attach = async |pick: AttachPick| {
            *asked.lock().unwrap() = Some(pick);
            added
        };
        auto_attack_box(&settings, async || status, attach, &|l| said.lock().unwrap().push(l)).await;
        (asked.into_inner().unwrap(), said.into_inner().unwrap())
    }

    fn reachable() -> attack_box::AttackStatus {
        attack_box::AttackStatus { reachable: true, ..attack_box::AttackStatus::default() }
    }

    fn on() -> Settings {
        Settings { attack_auto: true, attack_image: Some("kalilinux/kali-rolling:2026.3".into()), attack_desktop: true, ..Settings::default() }
    }

    #[tokio::test]
    async fn a_start_with_the_setting_on_adds_the_box_as_the_settings_say() {
        let (asked, said) = after_launch(on(), Ok(reachable()), Ok(())).await;
        let pick = asked.expect("the box is added in the launch");
        assert_eq!((pick.network, pick.image.as_deref(), pick.desktop), (None, Some("kalilinux/kali-rolling:2026.3"), true));
        assert_eq!(said, ["Adding the attack box…"], "the lab page's own step for it");
    }

    #[tokio::test]
    async fn a_box_that_cant_be_added_leaves_the_lab_up_and_says_so() {
        let (asked, said) = after_launch(on(), Ok(reachable()), Err(Error::Invalid("no space left on the device".into()))).await;
        assert!(asked.is_some());
        assert_eq!(
            said,
            ["Adding the attack box…", "The lab is up, but its attack box couldn't be added (no space left on the device). Add it from the lab's page."]
        );
        // Its place unreadable: the same, and nothing asked.
        let (asked, said) = after_launch(on(), Err(Error::Invalid("the run's status can't be read".into())), Ok(())).await;
        assert!(asked.is_none());
        assert!(said[0].contains("the run's status can't be read"), "{said:?}");
    }

    #[tokio::test]
    async fn no_box_is_added_with_the_setting_off_where_none_is_reached_or_one_runs() {
        let off = Settings { attack_auto: false, ..on() };
        assert_eq!(after_launch(off, Ok(reachable()), Ok(())).await, (None, Vec::new()));
        // On an ESXi host or beside cloud services: no run the launcher reaches.
        assert_eq!(after_launch(on(), Ok(attack_box::AttackStatus::default()), Ok(())).await, (None, Vec::new()));
        let running = attack_box::AttackStatus { added: true, running: true, ..reachable() };
        assert_eq!(after_launch(on(), Ok(running), Ok(())).await, (None, Vec::new()));
    }

    /// Regression: a box in the lab but stopped read as no box (`running` false), and the start
    /// added a second one, at the next address down with a new password.
    #[tokio::test]
    async fn a_box_in_the_lab_but_stopped_is_never_added_again() {
        let stopped = attack_box::AttackStatus { added: true, running: false, ..reachable() };
        assert_eq!(after_launch(on(), Ok(stopped), Ok(())).await, (None, Vec::new()));
    }
}

/// The service against the runner's own service on the scripted Compose engine.
#[cfg(test)]
mod served_tests {
    use super::*;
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
