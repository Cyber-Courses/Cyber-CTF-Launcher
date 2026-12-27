//! Where and how a lab runs: one explicit placement, sent with every launch and taken as it is.
//!
//! What can be is Isoloom's to say ([`RunOptions`]: the forms the spec makes possible, on which
//! providers, with this computer's policy applied); what is ready is this machine's (the
//! hypervisors and container engines that answer); what is wanted is the player's: their choice
//! (the Start dialog, the command line's flags, the website's target), else their saved
//! preference. [`choose`] is that one rule, for every caller: the webview asks it through
//! `lab_placement` and sends what it answers, the command line and the website's launches apply
//! it before they ask for the start. A launch never fills anything in or reinterprets it.
//!
//! The rule, in order:
//!
//! 1. A host picked: a cloud account runs the lab in its cloud form there (one VM with its
//!    containers, one VM per machine, or its containers on the cloud's container service); a
//!    server (ESXi, Proxmox) runs a VM lab.
//! 2. A cloud-services lab runs only on a cloud account picked for it (it costs money).
//! 3. A hypervisor picked here: the lab's VMs on it (a container lab's one VM per machine).
//! 4. A VM lab, or a container lab asked as one VM per machine: the saved hypervisor when it is
//!    ready and Isoloom runs the lab on it, else the first ready one that does; a VM lab with
//!    none, the saved default server when the lab runs there (unless this machine was picked).
//! 5. Else a container lab's containers here: the engine picked, else the saved one while it
//!    answers (none: the current Docker context); its own host ports when picked, else as saved.
//!
//! Each refusal is the coded error a start says: no hypervisor, no cloud account, a form Isoloom
//! doesn't generate there.

use isothrum_machine::docker::Engine;

use crate::error::{Code, Error, Result};
use crate::platform::AppDirs;
use crate::settings::{PortMode, Settings};

use super::lab::{self, CloudForm, RunOptions, RunPath};
use super::providers::Provider;
use super::{Runtime, server};

/// Where and how a lab runs.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
#[ts(rename = "LabPlacement")]
pub enum Placement {
    /// A container lab's containers on this machine's Docker.
    Docker {
        /// The engine it runs on; none: the current Docker context.
        engine: Option<Engine>,
        /// Its services on their own host ports (`CTFd` on 8000) rather than free ones.
        default_ports: bool,
    },
    /// One VM per machine on this machine's hypervisor: a VM lab, or a container lab's VM form.
    Vms {
        /// The local hypervisor.
        provider: Provider,
    },
    /// A VM lab on a saved server (ESXi, Proxmox).
    Server {
        /// The saved server, by id.
        host: String,
    },
    /// In a saved cloud account.
    Cloud {
        /// The cloud account, by id.
        account: String,
        /// How it runs there: a container lab as one VM with its containers, as one VM per
        /// machine, or on the cloud's container service; a VM lab always as one VM per machine.
        form: CloudForm,
    },
}

impl Placement {
    /// The saved server or cloud account it runs on; none for this machine.
    pub(crate) fn host(&self) -> Option<&str> {
        match self {
            Placement::Server { host } => Some(host),
            Placement::Cloud { account, .. } => Some(account),
            Placement::Docker { .. } | Placement::Vms { .. } => None,
        }
    }

    /// Its kind, as it is serialized (`docker`, `vms`, `server`, `cloud`): where it runs, without
    /// the engine, hypervisor, server or account.
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Placement::Docker { .. } => "docker",
            Placement::Vms { .. } => "vms",
            Placement::Server { .. } => "server",
            Placement::Cloud { .. } => "cloud",
        }
    }

    /// Its services keep their own host ports.
    pub(crate) fn default_ports(&self) -> bool {
        matches!(self, Placement::Docker { default_ports: true, .. })
    }
}

/// What the player picked, each part optional: the rest comes from their saved preference.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize, ts_rs::TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(rename = "LabPlacementChoice")]
pub struct Choice {
    /// This machine, picked: never a saved server instead.
    pub here: bool,
    /// The saved server or cloud account, by id.
    pub host: Option<String>,
    /// The local hypervisor.
    pub provider: Option<Provider>,
    /// A container lab as one VM per machine (here, or on a cloud account).
    pub per_machine_vm: bool,
    /// A container lab on a cloud account's container service rather than on cloud VMs.
    pub container_service: bool,
    /// The container engine of a container lab here.
    pub engine: Option<Engine>,
    /// A container lab here on its own host ports (`Some(false)`: free ones).
    pub default_ports: Option<bool>,
}

/// What answers on this machine: the hypervisors ready for a lab's VMs (the machine check's), and
/// the container engines running.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ready {
    /// The local hypervisors ready, in the machine check's order.
    pub hypervisors: Vec<Provider>,
    /// The container engines that answer.
    pub engines: Vec<Engine>,
}

/// The player's saved preference: Settings' hypervisor, engine and ports, and the default server.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Saved {
    /// The hypervisor VM labs run on here.
    pub vm_provider: Option<Provider>,
    /// The container engine a lab here runs on.
    pub docker_engine: Option<Engine>,
    /// How a container lab here gets its host ports.
    pub port_mode: Option<PortMode>,
    /// The default server, and its kind (never a cloud account).
    pub default_server: Option<(String, Provider)>,
}

impl Saved {
    /// The preference in `settings`, with the default server `default_server`.
    pub(crate) fn of(settings: &Settings, default_server: Option<(String, Provider)>) -> Saved {
        Saved { vm_provider: settings.vm_provider, docker_engine: settings.docker_engine, port_mode: settings.port_mode, default_server }
    }
}

/// The lab's VMs run here, on a hypervisor the rule picks (rule 4).
fn picks_a_hypervisor(runtime: Runtime, choice: &Choice) -> bool {
    choice.host.is_none() && choice.provider.is_none() && (runtime == Runtime::Vm || (runtime == Runtime::Docker && choice.per_machine_vm))
}

/// The rule takes a saved engine while it answers (rule 5).
fn checks_the_saved_engine(runtime: Runtime, choice: &Choice, saved: &Saved) -> bool {
    runtime == Runtime::Docker
        && choice.host.is_none()
        && choice.provider.is_none()
        && !choice.per_machine_vm
        && !choice.container_service
        && choice.engine.is_none()
        && saved.docker_engine.is_some()
}

/// Where a `runtime` lab runs (see the module's rule): Isoloom's `options` for it, what is
/// `ready` here, the player's `choice` and `saved` preference; `host_kind` names a saved host's
/// kind (none: it isn't saved).
pub fn choose(
    (runtime, options): (Runtime, &RunOptions),
    ready: &Ready,
    choice: &Choice,
    saved: &Saved,
    host_kind: impl Fn(&str) -> Result<Option<Provider>>,
) -> Result<Placement> {
    if let Some(id) = &choice.host {
        let kind = host_kind(id)?.ok_or_else(|| Error::Invalid("that host is no longer set up in the launcher".into()))?;
        return on_host(runtime, options, id, kind, cloud_form(runtime, choice));
    }
    if runtime == Runtime::Cloud {
        return Err(Error::coded(Code::PickCloudAccount));
    }
    if let Some(provider) = choice.provider {
        return here_on(options, provider);
    }
    if picks_a_hypervisor(runtime, choice) {
        let runs: Vec<Provider> = ready.hypervisors.iter().copied().filter(|p| offers(&options.vms, *p)).collect();
        if let Some(provider) = super::providers::pick(saved.vm_provider, &runs) {
            return Ok(Placement::Vms { provider });
        }
        if runtime == Runtime::Vm
            && !choice.here
            && let Some((host, kind)) = &saved.default_server
            && offers(&options.servers, *kind)
        {
            return Ok(Placement::Server { host: host.clone() });
        }
        return Err(Error::coded(Code::NoHypervisor));
    }
    if options.docker.is_none() {
        return Err(refused(options, None, "as containers on this machine"));
    }
    let engine = choice.engine.or(saved.docker_engine.filter(|e| ready.engines.contains(e)));
    let default_ports = choice.default_ports.unwrap_or(saved.port_mode == Some(PortMode::Default));
    Ok(Placement::Docker { engine, default_ports })
}

/// The form a `runtime` lab takes in a cloud account for `choice`: a container lab's picked one
/// (the container service over one VM per machine, both over one VM), else its runtime's.
fn cloud_form(runtime: Runtime, choice: &Choice) -> CloudForm {
    match runtime {
        Runtime::Docker if choice.container_service => CloudForm::Service,
        Runtime::Docker if choice.per_machine_vm => CloudForm::VmPerMachine,
        runtime => CloudForm::of_runtime(runtime),
    }
}

/// A `runtime` lab on saved host `id` of `kind` in cloud `form` (rule 1); a server takes no
/// form of its own.
fn on_host(runtime: Runtime, options: &RunOptions, id: &str, kind: Provider, form: CloudForm) -> Result<Placement> {
    if kind.is_cloud() {
        // A VM lab and a cloud-services lab have one form there: a container lab's alone are picked.
        let form = if runtime == Runtime::Docker { form } else { CloudForm::of_runtime(runtime) };
        let (paths, named) = match (runtime, form) {
            (Runtime::Cloud, _) => (&options.cloud_services, "its cloud services"),
            (_, CloudForm::OneVm) => (&options.cloud_docker, "one VM"),
            (_, CloudForm::VmPerMachine) => (&options.cloud_vm, "one VM per machine"),
            (_, CloudForm::Service) => (&options.cloud_container, "containers on the cloud's container service"),
        };
        if !offers(paths, kind) {
            return Err(refused(options, Some(kind), &format!("as {named} on {}", kind.label())));
        }
        return Ok(Placement::Cloud { account: id.to_owned(), form });
    }
    match runtime {
        Runtime::Cloud => Err(Error::coded(Code::PickCloudAccount)),
        // A server runs a lab's VMs, one per machine: a container lab's VM form, whichever form
        // was asked for.
        Runtime::Docker | Runtime::Vm if offers(&options.servers, kind) => Ok(Placement::Server { host: id.to_owned() }),
        Runtime::Docker | Runtime::Vm => Err(refused(options, Some(kind), &format!("on {}", kind.label()))),
    }
}

/// The lab's VMs here on `provider`, picked (rule 3).
fn here_on(options: &RunOptions, provider: Provider) -> Result<Placement> {
    if provider.is_cloud() {
        return Err(Error::coded(Code::PickCloudAccount));
    }
    if provider.is_remote() {
        return Err(Error::Refused("pick a server host to run on ESXi or Proxmox".into()));
    }
    if !offers(&options.vms, provider) {
        return Err(refused(options, Some(provider), &format!("on {}", provider.label())));
    }
    Ok(Placement::Vms { provider })
}

/// Whether Isoloom's `options` for a `runtime` lab allow `placement`, as it is: the refusal
/// [`choose`] would make for the same pick, never another place. `host_kind` names a saved host's
/// kind (none: it isn't saved).
pub(crate) fn allowed(runtime: Runtime, options: &RunOptions, placement: &Placement, host_kind: impl Fn(&str) -> Result<Option<Provider>>) -> Result<()> {
    let kind_of = |id: &str| host_kind(id)?.ok_or_else(|| Error::Invalid("that host is no longer set up in the launcher".into()));
    match placement {
        _ if runtime == Runtime::Cloud && !matches!(placement, Placement::Cloud { .. }) => Err(Error::coded(Code::PickCloudAccount)),
        Placement::Docker { .. } if runtime == Runtime::Vm => Err(Error::coded(Code::NoHypervisor)),
        Placement::Docker { .. } if options.docker.is_none() => Err(refused(options, None, "as containers on this machine")),
        Placement::Docker { .. } => Ok(()),
        Placement::Vms { provider } => here_on(options, *provider).map(drop),
        Placement::Server { host } => match kind_of(host)? {
            kind if kind.is_cloud() => Err(Error::Refused("this host is a cloud account, not a server".into())),
            kind => on_host(runtime, options, host, kind, CloudForm::of_runtime(runtime)).map(drop),
        },
        Placement::Cloud { account, form } => match kind_of(account)? {
            kind if !kind.is_cloud() => Err(Error::Refused("this host is a server, not a cloud account".into())),
            kind => on_host(runtime, options, account, kind, *form).map(drop),
        },
    }
}

/// Whether `paths` has one on `provider`.
fn offers(paths: &[RunPath], provider: Provider) -> bool {
    paths.iter().any(|p| p.provider == Some(provider))
}

/// The lab refused `there` (on `provider`; none: containers here), a phrase that reads after "run"
/// ("on Proxmox", "as containers on this machine"): Isoloom's or the policy's own refusal when
/// `options` has one, else that the lab has no such form.
fn refused(options: &RunOptions, provider: Option<Provider>, there: &str) -> Error {
    match options.refused.iter().find(|r| r.provider == provider).map(|r| &r.cause) {
        Some(lab::RefusalCause::Policy { setting }) => Error::coded(Code::TurnedOffByPolicy { setting: setting.clone() }),
        Some(lab::RefusalCause::Isoloom { reason } | lab::RefusalCause::Launcher { reason }) => {
            Error::Refused(format!("This lab can't run {there}: {reason}."))
        }
        None => Error::Refused(format!("This lab doesn't run {there}.")),
    }
}

/// Where lab `lab_id`, declared `runtime`, runs for `choice` ([`choose`]): Isoloom's options from
/// its spec at `source`, what is ready here (probed only when the rule needs it), and the player's
/// saved settings and default server.
pub(crate) async fn for_lab(
    (rt, dirs): (&crate::runtime::Context, &AppDirs),
    lab_id: &str,
    runtime: Runtime,
    source: lab::Source<'_>,
    choice: &Choice,
) -> Result<Placement> {
    let options = options_at(dirs, lab_id, runtime, source).await?;
    among((rt, dirs), (runtime, &options), choice).await
}

/// [`for_lab`] among a lab's `options`, once read.
pub(crate) async fn among((rt, dirs): (&crate::runtime::Context, &AppDirs), (runtime, options): (Runtime, &RunOptions), choice: &Choice) -> Result<Placement> {
    let saved = Saved::of(&crate::settings::settings_get(dirs)?, server::default_server(dirs)?);
    let ready = Ready {
        hypervisors: if picks_a_hypervisor(runtime, choice) { super::providers::ready_here(rt).await } else { Vec::new() },
        engines: if checks_the_saved_engine(runtime, choice, &saved) { engines_running(rt).await } else { Vec::new() },
    };
    choose((runtime, options), &ready, choice, &saved, |id| server::host_provider(dirs, id))
}

/// Every way lab `lab_id`, declared `runtime`, can start, from its spec at `source`
/// ([`lab::run_options`]; a cloud-services lab's from its lab file).
pub(crate) async fn options_at(dirs: &AppDirs, lab_id: &str, runtime: Runtime, source: lab::Source<'_>) -> Result<RunOptions> {
    #[cfg(feature = "cloud-services")]
    if runtime == Runtime::Cloud {
        return super::cloud_services::run_options_at(dirs, lab_id, source).await;
    }
    let lab = lab::lab_at(dirs, lab_id, source).await?;
    Ok(lab::run_options(&lab, runtime))
}

/// The container engines that answer here.
async fn engines_running(rt: &crate::runtime::Context) -> Vec<Engine> {
    let cx = rt.machine();
    isothrum_machine::docker::running_of(&isothrum_machine::docker::engines(&cx).await)
}

#[cfg(test)]
mod tests;
