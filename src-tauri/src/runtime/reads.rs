//! What a lab's page and the command line read of an installed lab, in the app whose folders are
//! `dirs`: the observers beside it, its exploitability check, its attack box (status, sign-in,
//! shell). Each through the runner, wherever the lab runs.

use super::attack_box::{self, AttackStatus};
use super::paths::lab_dir;
use super::placement::Placement;
use super::{Runtime, docker, lab};
use crate::error::Result;
use crate::platform::{AppDirs, off_runtime};

/// The observers lab `id`, declared `runtime`, puts beside itself (`tools:` in its spec), at their
/// addresses in the form its run was started in (`Recorded::form`).
pub(crate) async fn tools(dirs: &AppDirs, id: &str, runtime: Runtime) -> Result<Vec<lab::Observer>> {
    let dir = lab_dir(dirs, id)?;
    lab::tools(&dir, super::recorded::Recorded::of(dirs, id).await?.form(runtime))
}

/// Lab `id`'s exploitability check, through the runner wherever it runs (none where nothing runs).
pub(crate) async fn check(dirs: &AppDirs, id: &str, runtime: Runtime) -> Result<docker::Check> {
    let dir = lab_dir(dirs, id)?;
    match super::host::locate(dirs, &dir, id, runtime).await? {
        Some(host) => host.check().await,
        None => Ok(docker::Check::default()),
    }
}

/// The command the runner builds to open a shell into lab `id`'s attack box (the in-app terminal
/// and the system terminal both run it).
pub(crate) async fn box_shell_command(dirs: &AppDirs, id: &str, runtime: Runtime) -> Result<isothrum_runner::ShellCommand> {
    let dir = lab_dir(dirs, id)?;
    attack_box::reachable(dirs, &dir, id, runtime).await?.shell_command().await
}

/// Lab `id`'s attack box status: read from its run, else the box the lab would get where it was
/// last started. Boxed: the runner's status future is large.
pub(crate) async fn box_status(dirs: &AppDirs, id: &str, runtime: Runtime) -> Result<AttackStatus> {
    Box::pin(async move {
        let dir = lab_dir(dirs, id)?;
        if let Some(placed) = attack_box::locate(dirs, &dir, id, runtime).await? {
            return placed.status().await;
        }
        // No run to read it from (none yet, or a start that failed): the box the lab would get
        // where it was last started.
        let at = dirs.clone();
        let last = off_runtime(move || crate::settings::settings_get(&at)).await.ok().and_then(|s| s.last_places.get(id).cloned());
        Ok(AttackStatus { vm: box_is_vm(runtime, last.as_ref()), ..AttackStatus::default() })
    })
    .await
}

/// Whether a lab (declared `runtime`) started at `last` gets a Kali VM as its box rather than a
/// container: wherever its machines are VMs. A VM lab's always are; a container lab's are on a
/// local hypervisor, on a server (Proxmox runs every lab's machines as VMs) and in a cloud
/// account's one-VM-per-machine form.
pub(crate) fn box_is_vm(runtime: Runtime, last: Option<&Placement>) -> bool {
    runtime == Runtime::Vm
        || match last {
            None | Some(Placement::Docker { .. }) => false,
            Some(Placement::Vms { .. } | Placement::Server { .. }) => true,
            Some(Placement::Cloud { per_machine, .. }) => *per_machine,
        }
}

/// How the player signs in to lab `id`'s attack box (its account and kept password), if any.
pub(crate) fn box_sign_in(dirs: &AppDirs, id: &str) -> Result<Option<attack_box::SignIn>> {
    attack_box::sign_in(&lab_dir(dirs, id)?, None)
}
