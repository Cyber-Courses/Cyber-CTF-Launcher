//! The machine commands: the machine check, the guided setup (its plan, then each step run by the
//! functions the setup window's commands call, `machine::setup::run`), the tools Cyber CTF
//! installs, the storage, and the doctor's report of the app's health screens.

use std::collections::VecDeque;

use serde::Serialize;
use serde_json::{Value, json};

use super::args::{Machine, SetupFor, Storage, Tools};
use super::labs::InstalledLab;
use super::{Context, Exit, Failure, Output, by_id, id_of};
use crate::account::auth::AuthStatus;
use crate::error::Error;
use crate::machine::setup::run::{Event, OnFailure, Outcome, left_alone, walk, would};
use crate::machine::setup::{Action, Plan, SetupPath, Wanted, plan};
use crate::machine::storage::Storage as Stored;
use crate::machine::system::{SystemReport, Tool, system_check};
use crate::machine::tools::install::{self, Dependency};
use crate::machine::tools::uninstall;
use crate::runtime::providers::Provider;
use crate::runtime::server::hosts::HostList;
use isothrum_machine::HostOs;

/// How many of a failed step's last lines its error repeats.
const TAIL: usize = 20;

/// Runs a machine command.
pub(super) async fn machine(command: Machine, ctx: &Context, out: &mut Output<'_>) -> Exit {
    let rt = &ctx.runtime;
    match command {
        Machine::Check => {
            let report = system_check(rt, ctx.dirs.clone()).await;
            out.show(Ok(report), check_text)
        }
        Machine::Setup { paths, providers, engine, dry_run } => match wanted(&paths, &providers, engine.as_deref()) {
            Ok(wanted) => setup(ctx, out, wanted, dry_run).await,
            Err(e) => out.fail(&e),
        },
        Machine::Tools(Tools::List) => {
            let tools = uninstall::installed_tools(rt, ctx.dirs.clone()).await;
            out.show(Ok(tools), |t| lines_of(t, |t| format!("{} ({})", t.name, id_of(&t.dependency)), "Cyber CTF installed no tool here."))
        }
        Machine::Tools(Tools::Install { tool }) => tool_change(ctx, out, &tool, Change::Install).await,
        Machine::Tools(Tools::Remove { tool }) => tool_change(ctx, out, &tool, Change::Remove).await,
    }
}

/// What the setup is for, from the command line: the lab types (default both), the hypervisors in
/// order, the engine.
fn wanted(paths: &[SetupFor], providers: &[String], engine: Option<&str>) -> Result<Wanted, Failure> {
    let paths = if paths.is_empty() {
        vec![SetupPath::Docker, SetupPath::Vm]
    } else {
        paths.iter().map(|p| if *p == SetupFor::Docker { SetupPath::Docker } else { SetupPath::Vm }).collect()
    };
    let hypervisors = providers
        .iter()
        .map(|p| Provider::from_id(p).and_then(Provider::vagrant).ok_or_else(|| Failure::usage(format!("unknown provider `{p}`"))))
        .collect::<Result<Vec<_>, _>>()?;
    let engine = engine.map(|e| by_id("Docker engine", e)).transpose()?;
    Ok(Wanted { paths, engine, hypervisors })
}

/// A setup's plan as the command line shows it: each step with its item, kind, action and what
/// it does.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PlanShown<'a> {
    /// What to do, in order.
    steps: Vec<StepShown<'a>>,
    /// The hypervisor set up, when VMs are wanted and one can be.
    hypervisor: Option<isothrum_machine::providers::Provider>,
    /// The wanted hypervisors not set up, each with why.
    passed_over: Vec<PassedOverShown>,
    /// Every item the setup covers.
    items: &'a [String],
}

/// A step of a [`PlanShown`].
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StepShown<'a> {
    /// The item it is about.
    item: &'a str,
    /// The kind of its action.
    kind: &'static str,
    /// Its action.
    action: &'a Action,
    /// What it does (`would …`), or why the setup leaves it alone.
    does: Option<String>,
    /// Whether it ends a pass (a restart, a new login).
    ends_pass: bool,
}

/// A hypervisor a [`PlanShown`] passes over, and why.
#[derive(Serialize)]
struct PassedOverShown {
    /// The hypervisor.
    provider: isothrum_machine::providers::Provider,
    /// Why, in the setup's words.
    why: String,
}

/// The plan `p` as the command line shows it.
fn plan_shown(p: &Plan) -> PlanShown<'_> {
    let steps = p
        .steps
        .iter()
        .map(|s| {
            let does = would(&s.action).or_else(|| {
                left_alone(&s.action).map(|o| match o {
                    Outcome::Done(n) | Outcome::Skipped(n) | Outcome::Failed(n) => n,
                })
            });
            StepShown { item: &s.item, kind: s.action.kind(), action: &s.action, does, ends_pass: s.action.ends_pass() }
        })
        .collect();
    let passed_over = p
        .passed_over
        .iter()
        .map(|(provider, why)| PassedOverShown { provider: *provider, why: crate::machine::setup::passed_over_said(*provider, why) })
        .collect();
    PlanShown { steps, hypervisor: p.hypervisor, passed_over, items: &p.items }
}

/// A setup's dry run: its plan, nothing run.
#[derive(Serialize)]
struct Planned<'a> {
    /// The plan.
    plan: PlanShown<'a>,
    /// Whether it ran: never in a dry run.
    ran: bool,
}

/// A plan as text: its steps in order, the hypervisors passed over.
fn plan_text(p: &PlanShown<'_>) -> String {
    let mut lines: Vec<String> = p.steps.iter().map(|s| format!("  {}: {}", s.item, s.does.as_deref().unwrap_or_default())).collect();
    if lines.is_empty() {
        lines.push("Nothing to do: this machine is set up.".into());
    }
    for o in &p.passed_over {
        lines.push(format!("  {} passed over: {}", id_of(&o.provider), o.why));
    }
    lines.join("\n")
}

/// The guided setup `wanted` on this machine: the plan (all of it, with `dry_run`), then, once
/// confirmed, each step run and told as it goes; stops at the first that fails, with its name, its
/// output's last lines and the setup's id. A step that ends a pass (a restart, a new login) is
/// never run: the setup stops before it ([`Exit::NotReady`]), and runs again after it.
async fn setup(ctx: &Context, out: &mut Output<'_>, wanted: Wanted, dry_run: bool) -> Exit {
    let rt = &ctx.runtime;
    let report = system_check(rt, ctx.dirs.clone()).await;
    let first = plan(rt, &report, &report.setup, &wanted);
    let shown = plan_shown(&first);
    if dry_run || first.steps.is_empty() {
        return out.show(Ok(Planned { plan: shown, ran: false }), |p| plan_text(&p.plan));
    }
    out.say(&plan_text(&shown));
    if let Err(e) = ctx.confirm(out, &format!("Set this machine up ({} steps)", first.steps.len())) {
        return out.fail(&e);
    }
    if let Err(e) = ctx.check_unattended().await {
        return out.fail(&e.into());
    }
    let operation = format!("setup-{}", crate::platform::random_hex(8));
    let wanted = Wanted { hypervisors: first.hypervisor.into_iter().collect(), ..wanted };
    let mut said = Said::default();
    let walked = walk((rt, &ctx.dirs), &wanted, report, OnFailure::Stop, |event| said.tell(out, &operation, &event)).await;
    if let Some(step) = walked.failed {
        let tail: Vec<String> = said.tail.into_iter().collect();
        let message = format!("step {} failed: {}\n{}", step.item, said.last_note, tail.join("\n"));
        return out.fail(&Failure::of_operation(Error::Invalid(message.trim_end().to_owned()).to_wire(), Some(operation)));
    }
    if let Some(end) = walked.ends {
        let what = would(&end.action).unwrap_or_default().replacen("would ", "", 1);
        let failure = Failure { operation: Some(operation), ..Failure::not_ready(format!("{}: {what}, then run the setup again to finish it", end.item)) };
        return out.fail(&failure);
    }
    out.finish(Ok(json!({ "operation": operation, "ran": true, "acted": walked.acted, "hypervisor": first.hypervisor })), |_| {
        "This machine is set up.".to_owned()
    })
}

/// What a setup told so far: the current step's last lines, and how the last step ended.
#[derive(Default)]
struct Said {
    /// The current step's last lines ([`TAIL`]).
    tail: VecDeque<String>,
    /// The last step's note.
    last_note: String,
}

impl Said {
    /// Tells `event` of setup `operation` on `out`, and keeps what a failure repeats.
    fn tell(&mut self, out: &mut Output<'_>, operation: &str, event: &Event) {
        let text = match event {
            Event::Started { item, action, kind } => {
                self.tail.clear();
                format!("==> {item}: {}", would(action).map_or_else(|| (*kind).to_owned(), |w| w.replacen("would ", "", 1)))
            }
            Event::Line { line, .. } => {
                if self.tail.len() == TAIL {
                    self.tail.pop_front();
                }
                self.tail.push_back(line.clone());
                format!("    {line}")
            }
            Event::Ended { item, outcome } => {
                let (word, note) = match outcome {
                    Outcome::Done(n) => ("done", n),
                    Outcome::Skipped(n) => ("skipped", n),
                    Outcome::Failed(n) => ("FAILED", n),
                };
                self.last_note.clone_from(note);
                format!("<== {item}: {word}: {note}")
            }
        };
        let mut shown = serde_json::to_value(event).unwrap_or(Value::Null);
        if let Some(fields) = shown.as_object_mut() {
            fields.insert("operation".into(), json!(operation));
        }
        out.event(&shown, Some(&text));
    }
}

/// A tool installed or removed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Change {
    /// Installed.
    Install,
    /// Removed.
    Remove,
}

/// What a tools command acts on.
#[derive(Clone, Copy)]
enum Target<'a> {
    /// A Vagrant plugin (`plugin:<name>`), installed only.
    Plugin(&'a str),
    /// A tool Cyber CTF installs and removes.
    Tool(Dependency),
}

/// Installs or removes `tool` (a Vagrant plugin as `plugin:<name>`, installed only), confirmed,
/// its output streamed. An unknown tool and a plugin's removal are refused before anything is
/// asked.
async fn tool_change(ctx: &Context, out: &mut Output<'_>, tool: &str, change: Change) -> Exit {
    let rt = &ctx.runtime;
    let verb = if change == Change::Install { "Install" } else { "Remove" };
    let target = match (tool.strip_prefix("plugin:"), change) {
        (Some(_), Change::Remove) => return out.fail(&Failure::usage("a Vagrant plugin is removed with Vagrant, not on its own")),
        (Some(name), Change::Install) => Target::Plugin(name),
        (None, _) => match by_id::<Dependency>("tool", tool) {
            Ok(d) => Target::Tool(d),
            Err(e) => return out.fail(&e),
        },
    };
    // What the install asks of the player (a password prompt, the agreement a vendor's app will
    // show them to accept there, a restart) is said in the question.
    let asks = match target {
        Target::Tool(d) if change == Change::Install => {
            install::asks(rt, d).await.iter().map(crate::machine::tools::steps::asks_said).collect::<Vec<_>>().join(" ")
        }
        _ => String::new(),
    };
    let question = if asks.is_empty() { format!("{verb} {tool}") } else { format!("{verb} {tool} ({asks})") };
    if let Err(e) = ctx.confirm(out, &question) {
        return out.fail(&e);
    }
    if matches!(target, Target::Tool(_))
        && let Err(e) = ctx.check_unattended().await
    {
        return out.fail(&e.into());
    }
    let mut on_line = |line: String| out.event(&json!({ "event": "line", "item": tool, "line": line }), Some(&format!("    {line}")));
    let done = match target {
        Target::Plugin(name) => install::install_vagrant_plugin(rt, name.to_owned(), &mut on_line).await,
        Target::Tool(d) if change == Change::Install => {
            install::install_dependency(rt, ctx.dirs.clone(), d, crate::machine::tools::steps::as_lines(&mut on_line)).await
        }
        Target::Tool(d) => uninstall::uninstall_dependency(rt, ctx.dirs.clone(), d, &mut on_line).await,
    };
    out.finish(done.map(|()| json!({ "tool": tool, "change": verb.to_ascii_lowercase() })).map_err(Failure::from), |_| format!("{tool}: done."))
}

/// Runs a storage command.
pub(super) async fn storage(command: Storage, ctx: &Context, out: &mut Output<'_>) -> Exit {
    match command {
        Storage::Show => {
            let answer = crate::machine::storage::machine_storage(ctx.dirs.clone(), Vec::new()).await.map_err(Failure::from);
            out.show(answer, storage_text)
        }
        Storage::Clean => {
            if let Err(e) = ctx.confirm(out, "Remove what Cyber CTF stored that no lab needs now") {
                return out.fail(&e);
            }
            let answer = crate::machine::storage::machine_storage_clean(ctx.dirs.clone(), Vec::new())
                .await
                .map(|freed| json!({ "freed": freed }))
                .map_err(Failure::from);
            out.finish(answer, |v| format!("Freed {} bytes.", v["freed"]))
        }
    }
}

/// The storage as text: each kind's items, with their sizes.
fn storage_text(s: &Stored) -> String {
    let kinds = [("images", &s.images), ("boxes", &s.boxes)];
    let lines: Vec<String> =
        kinds.iter().flat_map(|(kind, items)| items.iter().map(move |item| format!("{kind:<8} {:>14} {}", item.bytes, item.name))).collect();
    if lines.is_empty() { "Cyber CTF stores nothing here.".into() } else { lines.join("\n") }
}

/// The doctor: the app's health screens in one report (the machine check, the account, the
/// servers, the labs).
pub(super) async fn doctor(ctx: &Context, out: &mut Output<'_>) -> Exit {
    let report = report(ctx).await;
    out.show(Ok(report), doctor_text)
}

/// [`doctor`]'s report: each screen, or why it couldn't be read.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Report {
    /// The versions of the app and of the engines it embeds.
    version: Value,
    /// The app's data folder, when it is known.
    data_dir: Option<String>,
    /// The machine check.
    machine: SystemReport,
    /// The account.
    account: AuthStatus,
    /// The saved servers, when they could be read.
    servers: Option<HostList>,
    /// Why they couldn't.
    servers_error: Option<String>,
    /// The installed labs, when they could be listed.
    labs: Option<Vec<InstalledLab>>,
    /// Why they couldn't.
    labs_error: Option<String>,
}

/// [`doctor`]'s report.
async fn report(ctx: &Context) -> Report {
    let rt = &ctx.runtime;
    let servers = crate::runtime::server::hosts::host_list(&ctx.dirs).map_err(Failure::from);
    let labs = super::labs::list(ctx).await;
    let problem = |f: &Failure| f.error.message.clone();
    Report {
        version: super::version(),
        data_dir: ctx.dirs.data().ok().map(|d| d.display().to_string()),
        machine: system_check(rt, ctx.dirs.clone()).await,
        account: crate::account::auth::auth_status(&ctx.account).await,
        servers_error: servers.as_ref().err().map(problem),
        servers: servers.ok(),
        labs_error: labs.as_ref().err().map(problem),
        labs: labs.ok(),
    }
}

/// The doctor's report as text: one line a screen.
fn doctor_text(r: &Report) -> String {
    let who = r.account.signed_in_as().map_or_else(|| "signed out".to_owned(), |email| format!("signed in as {email}"));
    let servers = r.servers.as_ref().map_or(0, |l| l.hosts.len());
    let labs = r.labs.as_ref().map_or(0, Vec::len);
    [
        format!("cyberctf {}", env!("CARGO_PKG_VERSION")),
        format!("data: {}", r.data_dir.as_deref().unwrap_or("unknown")),
        check_text(&r.machine),
        format!("account: {who}"),
        format!("servers: {servers} saved"),
        format!("labs: {labs} installed"),
    ]
    .join("\n")
}

/// The machine check as text: the OS, Docker, the tools, the hypervisors ready.
fn check_text(r: &SystemReport) -> String {
    let tool = |name: &str, t: &Tool| format!("{name}: {}", if t.installed { t.version.as_deref().unwrap_or("installed") } else { "missing" });
    let os = match r.os {
        HostOs::Linux => "linux",
        HostOs::Macos => "macos",
        HostOs::Windows => "windows",
    };
    let ready: Vec<&str> = r.ready_hypervisors.iter().map(|p| p.id()).collect();
    [
        format!("machine: {os} {} ({})", r.arch, r.pkg_manager.name),
        format!("{} ({})", tool("docker", &r.docker), if r.docker_running { "running" } else { "not running" }),
        tool("compose", &r.docker_compose),
        tool("vagrant", &r.vagrant),
        tool("terraform", &r.terraform),
        format!("hypervisors ready: {}", if ready.is_empty() { "none".to_owned() } else { ready.join(", ") }),
    ]
    .join("\n")
}

/// The `items`, one a line by `line`, or `empty` when there are none.
fn lines_of<T>(items: &[T], line: impl Fn(&T) -> String, empty: &str) -> String {
    let lines: Vec<String> = items.iter().map(line).collect();
    if lines.is_empty() { empty.to_owned() } else { lines.join("\n") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::storage::StoredItem;

    #[test]
    fn the_storage_is_said_one_item_a_line_by_kind_with_its_size() {
        let item = |name: &str, bytes| StoredItem { name: name.into(), bytes };
        let stored = Stored { images: vec![item("nginx:1.27", 72_000_000)], boxes: vec![item("generic/alpine319 (libvirt, 4.3.12)", 1_200_000_000)] };
        assert_eq!(storage_text(&stored), "images         72000000 nginx:1.27\nboxes        1200000000 generic/alpine319 (libvirt, 4.3.12)");
        assert_eq!(storage_text(&Stored { images: Vec::new(), boxes: Vec::new() }), "Cyber CTF stores nothing here.");
    }
}
