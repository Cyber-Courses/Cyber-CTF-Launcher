//! The lab and attack box commands: reads through the functions the lab page's commands call
//! (`runtime::reads`, `runtime::status`), operations through the run service, checked as the app checks them
//! (`run_service::checked::start_checked`), their events streamed until the operation ends.

use std::path::Path;

use isothrum_client::v1::OperationRow;
use serde::Serialize;
use serde_json::{Value, json};

use super::args::{AttackBox, LabArg, Labs, RuntimeArg, StartArgs};
use super::output::masked;
use super::{Answer, Context, Exit, Failure, Output, id_of, to_json};
use crate::labs::LaunchRequest;
use crate::labs::remove::remove_checked;
use crate::machine::system::docker::Engine;
use crate::run_service::checked::{local_request, start_checked};
use crate::run_service::{AttachPick, LocalRunService, Request, RunEvent, RunService};
use crate::runtime::attack_box::{AttackStatus, SignIn};
use crate::runtime::lab::Observer;
use crate::runtime::paths::{installed_lab_dir, lab_dir, labs_root};
use crate::runtime::placement;
use crate::runtime::providers::Provider;
use crate::runtime::reads::{self, box_sign_in, check, tools};
use crate::runtime::status::status_in;
use crate::runtime::{LabStatus, Park, Runtime, docker};

/// Runs a lab command.
pub(super) async fn labs(command: Labs, ctx: &Context, out: &mut Output<'_>) -> Exit {
    match command {
        Labs::List => {
            let answer = list(ctx).await;
            out.show(answer, |labs| list_text(labs))
        }
        Labs::Show { lab, show_secrets } => {
            let answer = show(ctx, &lab, show_secrets).await;
            out.show(answer, show_text)
        }
        Labs::Status { lab } => {
            let answer = status(ctx, &lab).await;
            out.show(answer, status_text)
        }
        Labs::Install { folder } => match local_request(folder) {
            Ok(request) => operate(ctx, out, request).await,
            Err(e) => out.fail(&e.into()),
        },
        Labs::Start(start) => start_lab(ctx, out, start).await,
        Labs::Stop { lab } => stop(ctx, out, lab).await,
        Labs::Park { lab, shutdown } => {
            let mode = if shutdown { Park::Shutdown } else { Park::Pause };
            on_lab(ctx, out, &lab, |lab_id, runtime| Request::Park { lab_id, runtime, mode }).await
        }
        Labs::Resume { lab } => on_lab(ctx, out, &lab, |lab_id, runtime| Request::Resume { lab_id, runtime }).await,
        Labs::Remove { id } => {
            let answer = remove(ctx, out, &id).await;
            out.finish(answer, |_| format!("Lab {id} removed."))
        }
        Labs::Logs { id, follow } => logs(ctx, out, &id, follow).await,
    }
}

/// Stops lab `lab`, confirmed.
async fn stop(ctx: &Context, out: &mut Output<'_>, lab: LabArg) -> Exit {
    let checked = with_runtime(ctx, &lab).and_then(|runtime| ctx.confirm(out, &format!("Stop lab {} and remove what it ran", lab.id)).map(|()| runtime));
    match checked {
        Ok(runtime) => operate(ctx, out, Request::Stop { lab_id: lab.id, runtime }).await,
        Err(e) => out.fail(&e),
    }
}

/// Runs an attack box command.
pub(super) async fn attack_box(command: AttackBox, ctx: &Context, out: &mut Output<'_>) -> Exit {
    match command {
        AttackBox::Start { lab, network, image, desktop } => {
            let pick = AttachPick { network, image, desktop };
            on_lab(ctx, out, &lab, |lab_id, runtime| Request::AttachBox { lab_id, runtime, pick }).await
        }
        AttackBox::Stop { lab } => on_lab(ctx, out, &lab, |lab_id, runtime| Request::DetachBox { lab_id, runtime }).await,
        AttackBox::Status { lab, show_secrets } => {
            let answer = box_status(ctx, &lab, show_secrets).await;
            out.show(answer, box_text)
        }
    }
}

/// The runtime a lab command acts in: `--runtime`, else what the installed lab declares.
fn with_runtime(ctx: &Context, lab: &LabArg) -> Result<Runtime, Failure> {
    if let Some(r) = lab.runtime {
        return Ok(match r {
            RuntimeArg::Docker => Runtime::Docker,
            RuntimeArg::Vm => Runtime::Vm,
            RuntimeArg::Cloud => Runtime::Cloud,
        });
    }
    Ok(declared_runtime(&lab_dir(&ctx.dirs, &lab.id)?))
}

/// How the lab installed in `dir` runs, by its spec: cloud services when it declares a cloud, VMs
/// when its machines are operating systems with no container among them, else containers. What
/// the catalogue says of it; the app has it from there, a command on an installed lab from here.
pub(crate) fn declared_runtime(dir: &Path) -> Runtime {
    let spec: Value = std::fs::read_to_string(dir.join("isoloom.yml")).ok().and_then(|text| serde_yaml_ng::from_str(&text).ok()).unwrap_or(Value::Null);
    if !spec["cloud"].is_null() {
        return Runtime::Cloud;
    }
    let machines: Vec<&Value> = spec["machines"].as_object().map(|m| m.values().collect()).unwrap_or_default();
    let vm = |m: &&Value| !m["os"].is_null() && m["app"].is_null();
    if !machines.is_empty() && machines.iter().all(vm) { Runtime::Vm } else { Runtime::Docker }
}

/// Runs `make(lab id, runtime)` on lab `lab`, as an operation.
async fn on_lab(ctx: &Context, out: &mut Output<'_>, lab: &LabArg, make: impl FnOnce(String, Runtime) -> Request) -> Exit {
    match with_runtime(ctx, lab) {
        Ok(runtime) => operate(ctx, out, make(lab.id.clone(), runtime)).await,
        Err(e) => out.fail(&e),
    }
}

/// Starts a catalogue lab as the command line's options say ([`launch_request`]).
async fn start_lab(ctx: &Context, out: &mut Output<'_>, start: StartArgs) -> Exit {
    match launch_request(ctx, start).await {
        Ok(request) => operate(ctx, out, request).await,
        Err(e) => out.fail(&e),
    }
}

/// A catalogue launch's request, from the command line's options: its placement the app's one
/// rule ([`placement::choose`]) gives for the flags, else the saved preference, among what the
/// lab's spec at the catalogue's commit allows and what is ready here. Sent explicit, as the
/// window sends it.
async fn launch_request(ctx: &Context, s: StartArgs) -> Result<Request, Failure> {
    let rt = &ctx.runtime;
    let choice = choice_of(&s)?;
    let listed = crate::labs::catalogue_source(&ctx.dirs, &ctx.account, &s.id, s.offline).await?;
    let placement = placement::for_lab((rt, &ctx.dirs), &s.id, listed.runtime, listed.source(&ctx.runtime.github), &choice).await?;
    Ok(Request::Launch(LaunchRequest { lab_id: s.id, placement, offline: s.offline }))
}

/// What the command line's flags pick; what they leave unset, the saved preference decides.
fn choice_of(s: &StartArgs) -> Result<placement::Choice, Failure> {
    let provider = match s.provider.as_deref() {
        Some(id) => Some(Provider::from_id(id).ok_or_else(|| Failure::usage(format!("unknown provider `{id}`")))?),
        None => None,
    };
    let engine = match s.docker_engine.as_deref() {
        Some(id) => Some(Engine::from_id(id).ok_or_else(|| Failure::usage(format!("unknown container engine `{id}`")))?),
        None => None,
    };
    Ok(placement::Choice {
        here: false,
        host: s.host.clone(),
        provider,
        per_machine_vm: s.form.per_machine_vm,
        container_service: s.form.container_service,
        engine,
        // Unset, the player's saved port mode decides, as in the window.
        default_ports: s.default_ports.then_some(true),
    })
}

/// Runs `request` on a run service of the app's folders, as the app's commands start it, its
/// events streamed until it ends. Ctrl+C stops following it: what it already asked of the lab's
/// run goes on in the runner service; the launcher's own steps it hadn't reached don't run.
async fn operate(ctx: &Context, out: &mut Output<'_>, request: Request) -> Exit {
    let service = LocalRunService::new(ctx.dirs.clone(), (ctx.runtime.clone(), ctx.account.clone()));
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    service.events().listen(Box::new(move |e| {
        let _ = tx.send(e.event.clone());
    }));
    let operation = match start_checked(&ctx.dirs, &service, request) {
        Ok(id) => id,
        Err(e) => return out.fail(&e.into()),
    };
    loop {
        let event = tokio::select! {
            event = rx.recv() => event,
            _ = tokio::signal::ctrl_c() => {
                let failure = Failure::of_operation(crate::error::Error::Invalid("interrupted: what the lab's run was asked goes on in the runner service (`cyberctf labs logs <lab> --follow`)".into()).to_wire(), Some(operation.to_string()));
                return out.fail(&failure);
            }
        };
        let Some(event) = event else { break };
        let text = match &event {
            RunEvent::Started { op, lab_id, .. } => Some(format!("{op:?} of {lab_id} (operation {operation})")),
            RunEvent::Log { line, .. } => Some(line.clone()),
            RunEvent::Step { .. } | RunEvent::Ended { .. } | RunEvent::Status { .. } | RunEvent::Running { .. } | RunEvent::Left { .. } => None,
        };
        out.event(&event, text.as_deref());
        if let RunEvent::Ended { operation: ended, lab_id, op, error } = event
            && ended == operation
        {
            let answer = match error {
                None => Ok(json!({ "operation": operation, "lab": lab_id, "op": op })),
                Some(error) => Err(Failure::of_operation(error, Some(operation.to_string()))),
            };
            return out.finish(answer, |_| format!("{op:?} of {lab_id}: done."));
        }
    }
    out.fail(&Failure::of_operation(crate::error::Error::Invalid("the operation ended without a verdict".into()).to_wire(), Some(operation.to_string())))
}

/// A lab installed here, as `labs list` lists it.
#[derive(Serialize)]
pub(super) struct InstalledLab {
    /// Its id.
    id: String,
    /// The name its spec gives it, if any.
    name: Option<String>,
    /// How it runs.
    runtime: Runtime,
    /// Imported from a folder rather than installed from the catalogue.
    imported: bool,
    /// The saved server or cloud account it runs on, when it runs on one.
    host: Option<String>,
    /// Whether it runs here.
    running: bool,
    /// Whether an operation acts on it.
    busy: bool,
}

/// The labs installed here, each with its name, runtime, the host it runs on, whether it runs and
/// whether an operation acts on it.
pub(super) async fn list(ctx: &Context) -> Result<Vec<InstalledLab>, Failure> {
    let root = labs_root(&ctx.dirs)?;
    let mut ids: Vec<String> = std::fs::read_dir(&root)
        .map(|entries| entries.flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|id| crate::runtime::validate_id(id).is_ok()).collect())
        .unwrap_or_default();
    ids.sort();
    let imported: Vec<String> = crate::labs::imported::list(&ctx.dirs).map(|l| l.into_iter().map(|l| l.id).collect()).unwrap_or_default();
    let running = crate::runtime::recorded::running_here(&ctx.dirs).await;
    let busy = crate::app::operations::busy_labs(ctx.dirs.clone()).await.unwrap_or_default();
    let mut labs = Vec::new();
    for id in ids {
        let Some(dir) = installed_lab_dir(&ctx.dirs, &id)? else { continue };
        labs.push(InstalledLab {
            name: spec_name(&dir),
            runtime: declared_runtime(&dir),
            imported: imported.contains(&id),
            host: crate::runtime::recorded::Recorded::of(&ctx.dirs, &id).await.ok().and_then(|r| r.host().map(str::to_owned)),
            running: running.contains(&id),
            busy: busy.contains(&id),
            id,
        });
    }
    Ok(labs)
}

/// The `name` the lab's spec gives it, if any.
fn spec_name(dir: &Path) -> Option<String> {
    let spec: Value = serde_yaml_ng::from_str(&std::fs::read_to_string(dir.join("isoloom.yml")).ok()?).ok()?;
    spec["name"].as_str().map(str::to_owned)
}

/// [`list`] as text: one lab a line.
fn list_text(labs: &[InstalledLab]) -> String {
    let rows: Vec<String> = labs
        .iter()
        .map(|l| {
            let state = if l.busy {
                "busy"
            } else if l.running {
                "running"
            } else {
                "stopped"
            };
            format!("{:<32} {:<8} {:<8} {}", l.id, l.runtime.tag(), state, l.name.as_deref().unwrap_or_default())
        })
        .collect();
    if rows.is_empty() { "No lab is installed.".into() } else { rows.join("\n") }
}

/// A lab as the lab page's details card shows it, as `labs show` answers it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LabShown {
    /// The lab.
    id: String,
    /// How it runs.
    runtime: Runtime,
    /// Its status: machines, ports, network, where it runs, what it exposes.
    status: LabStatus,
    /// Its observers.
    tools: Vec<Observer>,
    /// The attack box's sign-in, when it asks for one.
    attack_box: Option<SignIn>,
    /// Whether its last launch failed.
    last_launch_failed: bool,
}

/// What the lab page's details card shows of lab `lab`: its status (machines, ports, network,
/// where it runs, what it exposes), its observers, the attack box's sign-in; secrets masked
/// unless `show_secrets`.
async fn show(ctx: &Context, lab: &LabArg, show_secrets: bool) -> Result<LabShown, Failure> {
    let runtime = with_runtime(ctx, lab)?;
    let mut status = status_in(&ctx.dirs, &lab.id, runtime).await?;
    for output in status.outputs.iter_mut().filter(|o| o.sensitive) {
        output.value = masked(&output.value, show_secrets);
    }
    let tools = tools(&ctx.dirs, &lab.id, runtime).await?;
    let attack_box = box_sign_in(&ctx.dirs, &lab.id)?.map(|s| masked_sign_in(s, show_secrets));
    let last_launch_failed = crate::runtime::isothrum::last_run_failed(&ctx.dirs, &lab.id).await;
    Ok(LabShown { id: lab.id.clone(), runtime, status, tools, attack_box, last_launch_failed })
}

/// The sign-in `s`, its password masked unless `show`.
fn masked_sign_in(s: SignIn, show: bool) -> SignIn {
    SignIn { password: masked(&s.password, show), ..s }
}

/// [`show`] as the details card reads.
fn show_text(lab: &LabShown) -> String {
    let s = &lab.status;
    let mut lines = vec![format!("{} ({})", lab.id, lab.runtime.tag()), state_line(s)];
    if let Some(url) = &s.url {
        lines.push(format!("url: {url}"));
    }
    for m in s.machines.iter().filter(|m| !m.infra) {
        let ports: Vec<String> = m.ports.iter().map(|p| format!("{}->{}", p.published.map_or(0, isothrum_runner::HostPort::get), p.target)).collect();
        lines.push(format!("  {} {} {} {}", m.name, m.state, m.ip, ports.join(" ")));
    }
    for o in &s.outputs {
        lines.push(format!("{}: {}", o.name, o.value));
    }
    if let Some(b) = &lab.attack_box {
        lines.push(format!("attack box: {} / {}", b.user, b.password));
    }
    if lab.last_launch_failed {
        lines.push("its last launch failed: `cyberctf labs logs` shows why".into());
    }
    lines.join("\n")
}

/// Whether a status `s` runs, is parked, and where.
fn state_line(s: &LabStatus) -> String {
    let state = if s.running {
        "running".to_owned()
    } else if let Some(p) = s.parked {
        format!("parked ({})", id_of(&p))
    } else {
        "not running".to_owned()
    };
    let place = s.place.map(|p| id_of(&p));
    let place = [place.as_deref(), s.provider.as_deref(), s.host.as_deref()].into_iter().flatten().collect::<Vec<_>>().join(", ");
    if place.is_empty() { state } else { format!("{state} ({place})") }
}

/// A lab's status and its exploitability check, as `labs status` answers it.
#[derive(Serialize)]
struct LabState {
    /// The lab.
    id: String,
    /// How it runs.
    runtime: Runtime,
    /// Its status.
    status: LabStatus,
    /// Its exploitability check, when it runs.
    check: Option<docker::Check>,
}

/// Lab `lab`'s status, and its exploitability check where it runs.
async fn status(ctx: &Context, lab: &LabArg) -> Result<LabState, Failure> {
    let runtime = with_runtime(ctx, lab)?;
    let status = status_in(&ctx.dirs, &lab.id, runtime).await?;
    let check = if status.running { Some(check(&ctx.dirs, &lab.id, runtime).await?) } else { None };
    Ok(LabState { id: lab.id.clone(), runtime, status, check })
}

/// [`status`] as text.
fn status_text(lab: &LabState) -> String {
    let machines = lab.status.machines.iter().map(|m| format!("  {} {}", m.name, m.state));
    std::iter::once(format!("{}: {}", lab.id, state_line(&lab.status))).chain(machines).collect::<Vec<_>>().join("\n")
}

/// Removes lab `id`, confirmed.
async fn remove(ctx: &Context, out: &mut Output<'_>, id: &str) -> Answer {
    crate::runtime::validate_id(id)?;
    ctx.confirm(out, &format!("Remove lab {id} and everything the app keeps for it"))?;
    let held = crate::run_service::LocalRunService::of(&ctx.dirs)?.claim(id)?;
    to_json(&remove_checked(&ctx.dirs, id, held).await?)
}

/// Lab `id`'s run's operations, as the runner service journals them, and with `follow` those
/// under way followed to their end, their lines as they come.
async fn logs(ctx: &Context, out: &mut Output<'_>, id: &str, follow: bool) -> Exit {
    if let Err(e) = crate::runtime::validate_id(id) {
        return out.fail(&e.into());
    }
    let journal = match crate::runtime::isothrum::journal_of(&ctx.dirs, id).await {
        Ok(journal) => journal,
        Err(e) => return out.fail(&e.into()),
    };
    let running = journal.iter().any(|o| o.ended.is_none());
    if !(follow && running) {
        let journal = Journal { lab: id.to_owned(), running, operations: Some(journal) };
        return out.show(Ok(journal), |j| journal_text(j.operations.as_deref().unwrap_or_default()));
    }
    let mut lines = Vec::new();
    let followed = crate::runtime::isothrum::follow_under_way(&ctx.dirs, id, &mut |line| lines.push(line)).await;
    for line in &lines {
        out.event(&json!({ "kind": "log", "labId": id, "line": line }), Some(line));
    }
    match followed {
        Ok(()) => out.show(Ok(Journal { lab: id.to_owned(), running: false, operations: None }), |_| String::new()),
        Err(e) => out.fail(&e.into()),
    }
}

/// A lab's run's journal, as `labs logs` answers it.
#[derive(Serialize)]
struct Journal {
    /// The lab.
    lab: String,
    /// Whether an operation is under way.
    running: bool,
    /// Its operations, newest first; none once they were followed to their end.
    #[serde(skip_serializing_if = "Option::is_none")]
    operations: Option<Vec<OperationRow>>,
}

/// A run's journal as text: one line per operation, newest first.
fn journal_text(operations: &[OperationRow]) -> String {
    let lines: Vec<String> = operations
        .iter()
        .map(|o| {
            let ended = o.ended.as_ref().map_or_else(|| "under way".to_owned(), |e| format!("{} at {}", id_of(&e.outcome), e.at));
            format!("{} {} {ended}", o.queued_at, o.op)
        })
        .collect();
    if lines.is_empty() { "no operation recorded".to_owned() } else { lines.join("\n") }
}

/// The attack box of a lab, as `attack-box status` answers it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BoxShown {
    /// The lab.
    lab: String,
    /// The box's state, address and networks.
    status: AttackStatus,
    /// Its sign-in, when it asks for one.
    sign_in: Option<SignIn>,
}

/// The attack box of lab `lab`: its state, address, networks and sign-in.
async fn box_status(ctx: &Context, lab: &LabArg, show_secrets: bool) -> Result<BoxShown, Failure> {
    let runtime = with_runtime(ctx, lab)?;
    let status = reads::box_status(&ctx.dirs, &lab.id, runtime).await?;
    let sign_in = box_sign_in(&ctx.dirs, &lab.id)?.map(|s| masked_sign_in(s, show_secrets));
    Ok(BoxShown { lab: lab.id.clone(), status, sign_in })
}

/// [`box_status`] as text.
fn box_text(b: &BoxShown) -> String {
    let s = &b.status;
    let state = if s.running {
        "running"
    } else if s.reachable {
        "not running"
    } else {
        "unreachable"
    };
    let mut lines = vec![format!("attack box of {}: {state}", b.lab)];
    if !s.ip.is_empty() {
        lines.push(format!("ip: {} ({})", s.ip, s.lab_network));
    }
    if let Some(si) = &b.sign_in {
        lines.push(format!("sign in: {} / {}", si.user, si.password));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start(flags: &[&str]) -> StartArgs {
        use clap::Parser;
        let mut args = vec!["cyberctf", "labs", "start", "web"];
        args.extend_from_slice(flags);
        match super::super::args::Cli::try_parse_from(args).unwrap().command {
            super::super::args::Command::Labs(Labs::Start(s)) => s,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_flags_pick_what_they_say_and_leave_the_rest_to_the_saved_preference() {
        assert_eq!(choice_of(&start(&[])).unwrap(), placement::Choice::default());
        let all = start(&["--provider", "utm", "--host", "aws1", "--per-machine-vm", "--docker-engine", "colima", "--default-ports"]);
        let expected = placement::Choice {
            here: false,
            host: Some("aws1".into()),
            provider: Some(Provider::Utm),
            per_machine_vm: true,
            container_service: false,
            engine: Some(Engine::Colima),
            default_ports: Some(true),
        };
        assert_eq!(choice_of(&all).unwrap(), expected);
        let service = choice_of(&start(&["--host", "aws1", "--container-service"])).unwrap();
        assert_eq!(service, placement::Choice { host: Some("aws1".into()), container_service: true, ..placement::Choice::default() });
        assert!(choice_of(&start(&["--provider", "nope"])).is_err());
        assert!(choice_of(&start(&["--docker-engine", "nope"])).is_err());
    }

    fn installed(id: &str, running: bool, busy: bool) -> InstalledLab {
        InstalledLab { id: id.into(), name: Some(format!("The {id} lab")), runtime: Runtime::Docker, imported: false, host: None, running, busy }
    }

    /// `labs list` says each lab's state, an operation on it before whether it runs.
    #[test]
    fn the_list_says_each_lab_busy_running_or_stopped() {
        assert_eq!(list_text(&[]), "No lab is installed.");
        let text = list_text(&[installed("web", true, true), installed("sqli", true, false), installed("xss", false, false)]);
        let states: Vec<Vec<&str>> = text.lines().map(|l| l.split_whitespace().take(3).collect()).collect();
        assert_eq!(states, [["web", "DOCKER", "busy"], ["sqli", "DOCKER", "running"], ["xss", "DOCKER", "stopped"]]);
        assert!(text.lines().next().unwrap().ends_with("The web lab"), "{text}");
    }

    /// `labs show` reads as the details card: where it runs, its machines (not the runner's own),
    /// the attack box's sign-in and a launch that failed.
    #[test]
    fn a_lab_shown_reads_as_its_details_card() {
        use crate::runtime::{Machine, Place};
        let machine = |name: &str, infra: bool| Machine {
            name: name.into(),
            state: "running".into(),
            ip: "10.70.0.10".into(),
            ports: Vec::new(),
            interfaces: Vec::new(),
            services: Vec::new(),
            infra,
            console: None,
        };
        let status = LabStatus {
            running: true,
            place: Some(Place::Server),
            provider: Some("proxmox".into()),
            host: Some("pve".into()),
            url: Some("http://127.0.0.1:18080/".into()),
            machines: vec![machine("web", false), machine("router", true)],
            ..LabStatus::default()
        };
        let sign_in = SignIn { user: "player".into(), password: "a-b-c".into() };
        let lab = LabShown { id: "web".into(), runtime: Runtime::Vm, status, tools: Vec::new(), attack_box: Some(sign_in), last_launch_failed: true };
        let text = show_text(&lab);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[..3], ["web (VM)", "running (server, proxmox, pve)", "url: http://127.0.0.1:18080/"]);
        assert_eq!(lines[3].trim(), "web running 10.70.0.10");
        assert!(!text.contains("router"), "the runner's own machine isn't the lab's: {text}");
        assert_eq!(lines[4..], ["attack box: player / a-b-c", "its last launch failed: `cyberctf labs logs` shows why"]);
    }

    /// A lab's state line: running, parked by how, or not running; where only when known.
    #[test]
    fn a_labs_state_says_whether_it_runs_is_parked_and_where() {
        assert_eq!(state_line(&LabStatus::default()), "not running");
        assert_eq!(state_line(&LabStatus { parked: Some(Park::Pause), ..LabStatus::default() }), "parked (pause)");
        let local = LabStatus { running: true, provider: Some("virtualbox".into()), ..LabStatus::default() };
        assert_eq!(state_line(&local), "running (virtualbox)");
    }

    /// `labs box status` says whether the box runs, can't be reached, its address and sign-in.
    #[test]
    fn the_attack_box_reads_as_its_state_address_and_sign_in() {
        let shown = |status: AttackStatus, sign_in: Option<SignIn>| box_text(&BoxShown { lab: "web".into(), status, sign_in });
        assert_eq!(shown(AttackStatus::default(), None), "attack box of web: unreachable");
        assert_eq!(shown(AttackStatus { reachable: true, ..AttackStatus::default() }, None), "attack box of web: not running");
        let running = AttackStatus { reachable: true, running: true, ip: "10.70.0.99".into(), lab_network: "lan".into(), ..AttackStatus::default() };
        let sign_in = SignIn { user: "player".into(), password: masked("a-b-c", false) };
        assert_eq!(shown(running, Some(sign_in)), "attack box of web: running\nip: 10.70.0.99 (lan)\nsign in: player / ********");
    }
}
