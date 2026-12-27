//! A lab's checks through the runner: a Compose lab's check runners as one-off services, a VM
//! lab's through Isoloom's `checks` provisioner (in its controller, booted for them, or in the VM
//! a check stands on), and a Terraform module's VMs' (a server's) through the runner's `exec`
//! into each machine the module's `checks` output names.

use std::path::Path;

use isothrum_runner::RunOptions;

use super::super::docker::Check;
use super::super::lab;
use super::deployment::Deployment;
use super::{Result, described, remote, view};
use crate::error::Error;

impl Deployment {
    /// Runs the lab's checks here or on ESXi: each check runner its spec declares; not available
    /// when it declares none (nothing runs then).
    pub(super) async fn lab_check(&self) -> Result<Check> {
        let runners = self.described()?.check_runners;
        if runners.is_empty() {
            return Ok(Check::default());
        }
        let (mut lines, mut all_ok) = (Vec::new(), true);
        for runner in &runners {
            let (said, ok) = if self.target() == Some(lab::Target::Docker) { self.service_checks(runner).await? } else { self.vm_checks(runner).await? };
            lines.extend(said.into_iter().map(|l| (runner.clone(), l)));
            all_ok &= ok;
        }
        Ok(view::check(&lines, all_ok))
    }

    /// The checks of Compose service `runner` (`isoloom-check[-<position>]`), run as a one-off:
    /// what it printed, and whether it passed.
    async fn service_checks(&self, runner: &str) -> Result<(Vec<String>, bool)> {
        let mut said = Vec::new();
        let ok = self.run(remote::Act::Exec(runner, &[]), &self.placed(RunOptions::new()), &mut |l| said.push(l)).await.map_err(remote::Failure::into_error)?;
        Ok((said, ok))
    }

    /// The checks of VM `vm`, through Isoloom's `checks` provisioner, which reads the check
    /// scripts from the host again before it runs them: what it printed (the operation's log),
    /// and whether it passed. A provisioner that fails is a check that failed when it printed any
    /// check's line; one that printed none never ran them, and its error is the answer.
    async fn vm_checks(&self, vm: &str) -> Result<(Vec<String>, bool)> {
        let mut said = Vec::new();
        // Halted once it set the lab up: booted (not set up again) for its checks, then halted
        // again as its set-up ends, by the same provisioner. One the spec keeps running, or that
        // can't be read, is left as it is.
        let halted = vm == lab::CONTROLLER && self.controller_halted().await;
        if vm == lab::CONTROLLER {
            self.run(remote::Act::Attach(vm), &self.placed(RunOptions::new()), &mut |l| said.push(l)).await.map_err(remote::Failure::into_error)?;
        }
        let act = remote::Act::Provision(Some(vm), Some(described::VAGRANT_CHECKS));
        let checked = match self.run(act, &self.placed(RunOptions::new()), &mut |l| said.push(l)).await {
            Ok(ok) => Ok((said, ok)),
            Err(_) if said.iter().any(|l| described::check_line(l).is_some()) => Ok((said, false)),
            Err(e) => Err(e.into_error()),
        };
        if halted {
            self.halt_controller().await;
        }
        checked
    }

    /// Whether Isoloom's controller is stopped: halted at the end of the lab's set-up.
    async fn controller_halted(&self) -> bool {
        match self.served.status(&self.placed(RunOptions::new())).await {
            Ok(status) => status.machines.iter().any(|m| m.name == lab::CONTROLLER && m.state == isothrum_runner::MachineState::Stopped),
            Err(e) => {
                log::warn!("the lab's controller wasn't read before its checks, and stays up after them: {}", e.into_error());
                false
            }
        }
    }

    /// Isoloom's controller halted again after its checks, by its Vagrantfile's own provisioner.
    /// Best effort: the checks' answer stands whatever happens, and a controller left up only
    /// holds its memory until the lab stops.
    async fn halt_controller(&self) {
        let act = remote::Act::Provision(Some(lab::CONTROLLER), Some(described::VAGRANT_HALT));
        if let Err(e) = self.run(act, &self.placed(RunOptions::new()), &mut |_| {}).await {
            log::warn!("the lab's controller stays up after its checks: {}", e.into_error());
        }
    }
}

/// One runner of a Terraform module's `checks` output: the position it runs from, the machine it
/// runs in (a VM's name, or on a cloud's container service its service and the container in it),
/// and what it runs there: its script (a path from the project folder, read here and handed
/// over: a server's, a container service's), or its command (from the project copy in the
/// machine: a cloud's).
#[derive(Debug, serde::Deserialize)]
struct ModuleCheck {
    position: String,
    #[serde(default)]
    machine: Option<String>,
    #[serde(default)]
    service: Option<String>,
    #[serde(default)]
    container: Option<String>,
    #[serde(default)]
    script: Option<String>,
    #[serde(default)]
    command: Option<String>,
}

impl ModuleCheck {
    /// The machine it runs in, as the runner names it: the VM, or on a container service its
    /// container in its service (`service/container`, the runner's ECS machine and container).
    fn machine(&self) -> Result<String> {
        match (&self.machine, &self.service, &self.container) {
            (Some(machine), ..) => Ok(machine.clone()),
            (None, Some(service), Some(container)) => Ok(format!("{service}/{container}")),
            (None, Some(service), None) => Ok(service.clone()),
            (None, None, _) => Err(Error::Invalid(format!("the lab's check runner at {} names no machine to run in", self.position))),
        }
    }
}

impl Deployment {
    /// Runs the lab's checks: each runner the module's `checks` output names, in its machine, by
    /// the runner (`exec`, an SSH along the module's route: through its router, and through the
    /// server's node first when only it reaches the lab), with `opts`. Not available when the
    /// module names none. A runner that couldn't run is a check that failed when it printed any
    /// check's line; one that printed none never ran them, and its error is the answer.
    pub(crate) async fn module_check(&self, opts: &RunOptions) -> Result<Check> {
        let status = self.read_with(opts).await?;
        let listed = status.outputs.iter().find(|o| o.name == "checks").and_then(|o| o.revealed());
        let checks: Vec<ModuleCheck> = listed.and_then(|v| serde_json::from_str(v).ok()).unwrap_or_default();
        if checks.is_empty() {
            return Ok(Check::default());
        }
        let (mut lines, mut all_ok) = (Vec::new(), true);
        for check in &checks {
            let argv = ["sh".to_owned(), "-c".to_owned(), self.runner_code(check)?];
            let machine = check.machine()?;
            let mut said = Vec::new();
            let ok = match self.run(remote::Act::Exec(&machine, &argv), opts, &mut |l| said.push(l)).await {
                Ok(ok) => ok,
                Err(_) if said.iter().any(|l| described::check_line(l).is_some()) => false,
                Err(e) => return Err(e.into_error()),
            };
            lines.extend(said.into_iter().map(|l| (check.position.clone(), l)));
            all_ok &= ok;
        }
        Ok(view::check(&lines, all_ok))
    }

    /// What runner `check` runs: its script, from the module's own `checks/` folder, or the one
    /// beside it for a module per cloud (`cloud-container/checks/`; the output names it from the
    /// project's root, which an instance's folder moves), else its command.
    fn runner_code(&self, check: &ModuleCheck) -> Result<String> {
        if let Some(script) = &check.script {
            let name = Path::new(script).file_name().ok_or_else(|| Error::Invalid(format!("the lab's check runner {script} names no file")))?;
            let project = self.project();
            let beside = project.parent().map(|p| p.join("checks").join(name));
            let path =
                std::iter::once(project.join("checks").join(name)).chain(beside).find(|p| p.is_file()).unwrap_or_else(|| project.join("checks").join(name));
            return std::fs::read_to_string(&path).map_err(|e| Error::Invalid(format!("the lab's check runner {} couldn't be read: {e}", path.display())));
        }
        check.command.clone().ok_or_else(|| Error::Invalid(format!("the lab's check runner at {} says nothing to run", check.position)))
    }
}
