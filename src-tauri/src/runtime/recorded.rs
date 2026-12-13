//! Where a started lab runs, in what form, and whether it is parked, as the runner's record of its
//! run (`cyberctf-<id>`) says: the place it was started on (`host_label`, a saved server's or
//! cloud account's id), the project it runs from (Isoloom's folder for its target), and its state
//! and park mode. The one place the launcher reads them from: it keeps no note of its own beside
//! the lab.
//!
//! A run never started, or taken down (`absent`), says nothing: the lab is then read as its
//! catalogue declares it, on this machine.

use isothrum_runner::store::RunRow;
use isothrum_runner::{RunRecord, RunState};

use super::lab::CloudForm;
use super::{Park, Runtime, isothrum, lab};
use crate::error::Result;
use crate::platform::AppDirs;

/// The form a run was started in, as the runner records it: its project's format and folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RunForm {
    /// A Compose project: containers on Docker.
    Docker,
    /// A Vagrant project: VMs.
    Vagrant,
    /// A Terraform module: a server's or a cloud account's.
    Terraform,
}

impl RunForm {
    /// The form of `record`'s run, by its format.
    pub(crate) fn of(record: &isothrum_runner::RunRecord) -> RunForm {
        match record.format {
            isothrum_runner::Format::Compose => RunForm::Docker,
            isothrum_runner::Format::Vagrant => RunForm::Vagrant,
            _ => RunForm::Terraform,
        }
    }
}

/// What the runner records of lab `id`'s run, while something of it stands (any state but
/// absent).
#[derive(Debug, Clone, Default)]
pub(crate) struct Recorded(Option<RunRecord>);

impl Recorded {
    /// Lab `id`'s run as the runner records it. A record that can't be read is an error, never
    /// "nothing recorded": the lab would be read on this machine while it runs on a server.
    pub(crate) async fn of(dirs: &AppDirs, id: &str) -> Result<Recorded> {
        Ok(Recorded::from(isothrum::record_of(dirs, id).await?))
    }

    /// The saved server or cloud account the run is on, by id; none: this machine.
    pub(crate) fn host(&self) -> Option<&str> {
        self.0.as_ref()?.host_label.as_deref()
    }

    /// The form a lab declared `runtime` runs in: `Vm` for a container lab started as one VM per
    /// machine (here, a cloud account's cloud-vm, or on Proxmox), else its own `runtime`. Every operation
    /// on a started lab follows it, so the webview keeps naming the lab by its catalogue runtime.
    pub(crate) fn form(&self, runtime: Runtime) -> Runtime {
        if runtime == Runtime::Docker && self.per_machine() { Runtime::Vm } else { runtime }
    }

    /// Whether the run is one VM per machine (Isoloom's `vagrant`, `cloud-vm` or `proxmox`
    /// folder: Proxmox runs every lab's machines as VMs, a container lab's included).
    pub(crate) fn per_machine(&self) -> bool {
        self.0.as_ref().is_some_and(|r| matches!(lab::target_folder(&r.project), Some("vagrant" | "cloud-vm" | "proxmox")))
    }

    /// The form a `runtime` lab's run takes in a cloud account, as its module's folder says
    /// (`cloud-docker`, `cloud-vm`, `cloud-container`); for no record, or a run elsewhere, the
    /// runtime's own.
    pub(crate) fn cloud_form(&self, runtime: Runtime) -> CloudForm {
        self.0.as_ref().and_then(|r| lab::target_folder(&r.project)).and_then(CloudForm::of_folder).unwrap_or_else(|| CloudForm::of_runtime(runtime))
    }

    /// How the run was parked, while it stands parked by a park (not one whose machines were
    /// only found stopped).
    pub(crate) fn parked(&self) -> Option<Park> {
        self.0.as_ref().and_then(parked)
    }

    /// Whether the run's last operation left it failed: a launch or resume that failed, or one
    /// a dead process left moving, which the next status read settles so.
    pub(crate) fn failed(&self) -> bool {
        self.0.as_ref().is_some_and(|r| r.state == RunState::Failed)
    }

    /// The record itself.
    #[cfg(test)]
    pub(crate) fn record(&self) -> Option<&RunRecord> {
        self.0.as_ref()
    }
}

impl From<Option<RunRecord>> for Recorded {
    fn from(record: Option<RunRecord>) -> Self {
        Recorded(record.filter(|r| r.state != RunState::Absent))
    }
}

/// How `record`'s run was parked, while it stands parked by a park: as that park parked it. None
/// for a run the runner only found stopped (its machines stopped outside the app), which no park
/// put there.
pub(crate) fn parked(record: &RunRecord) -> Option<Park> {
    if record.state != RunState::Parked {
        return None;
    }
    record.parked.map(Park::from)
}

/// The labs whose runs run on this machine, as the runner records them ([`runs_here`]); none
/// when the runner's runs can't be listed.
pub(crate) async fn running_here(dirs: &AppDirs) -> Vec<String> {
    ids(runs_here(dirs).await)
}

/// The labs whose runs run anywhere, this machine, a server or a cloud ([`running_runs`]): the
/// sidebar's running entries. None when the runner's runs can't be listed.
pub(crate) async fn running_anywhere(dirs: &AppDirs) -> Vec<String> {
    ids(running_runs(dirs, false).await)
}

/// The labs of `listed`, runs by lab id; none, said in the log, when they couldn't be listed.
fn ids<T>(listed: Result<Vec<(String, T)>>) -> Vec<String> {
    match listed {
        Ok(runs) => runs.into_iter().map(|(id, _)| id).collect(),
        Err(e) => {
            log::warn!("the runner's runs can't be listed: {e}");
            Vec::new()
        }
    }
}

/// Each lab whose run runs on this machine, by id, with its run as the home's service last saw
/// it ([`running_runs`]).
///
/// # Errors
///
/// The runner's runs can't be listed.
pub(crate) async fn runs_here(dirs: &AppDirs) -> Result<Vec<(String, RunRow)>> {
    running_runs(dirs, true).await
}

/// Each lab whose run runs, on this machine alone when `here`, by id, with its run as the home's
/// service last saw it: any state but parked or absent, but a failed run only while a machine of
/// it was last seen running. What changed outside the app shows once a status read has seen it.
///
/// # Errors
///
/// The runner's runs can't be listed.
async fn running_runs(dirs: &AppDirs, here: bool) -> Result<Vec<(String, RunRow)>> {
    let rows = isothrum::rows(&super::paths::runner_home(dirs)?).await?;
    let mut found: Vec<(String, RunRow)> = rows
        .into_iter()
        .filter(|r| (!here || r.record.host_label.is_none()) && up(r.record.state, running_machines(r) > 0))
        .filter_map(|r| {
            let id = super::docker::lab_of_project(r.record.name.as_str()).filter(|id| super::is_lab_id(id))?.to_owned();
            Some((id, r))
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(found)
}

/// How many machines of `row`'s run were last seen running.
pub(crate) fn running_machines(row: &RunRow) -> usize {
    row.observed.as_ref().map_or(0, |o| o.machines.iter().filter(|m| runs(&m.state)).count())
}

/// Whether a run in `state` runs: up or moving, or failed with a machine `seen_running`.
fn up(state: RunState, seen_running: bool) -> bool {
    match state {
        RunState::Parked | RunState::Absent => false,
        RunState::Failed => seen_running,
        _ => true,
    }
}

/// Whether a machine in `state` runs (an unhealthy one runs too).
fn runs(state: &isothrum_runner::MachineState) -> bool {
    matches!(state, isothrum_runner::MachineState::Running | isothrum_runner::MachineState::Unhealthy)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(target: &str, state: &str, parked: Option<&str>) -> RunRecord {
        serde_json::from_value(serde_json::json!({
            "version": 1, "name": "cyberctf-t", "project": format!("/home/vagrant/labs/t/.isoloom-2/{target}"),
            "format": if target == "docker" { "compose" } else { "vagrant" }, "state": state, "parked": parked,
        }))
        .unwrap()
    }

    #[test]
    fn the_form_and_park_mode_are_the_records_and_a_run_gone_says_nothing() {
        let docker = Recorded::from(Some(record("docker", "ready", None)));
        assert_eq!((docker.form(Runtime::Docker), docker.parked()), (Runtime::Docker, None));
        // A home folder named after Vagrant's user is no VM form: only Isoloom's own folder counts.
        let vms = Recorded::from(Some(record("vagrant", "parked", Some("pause"))));
        assert_eq!((vms.form(Runtime::Docker), vms.form(Runtime::Cloud), vms.parked()), (Runtime::Vm, Runtime::Cloud, Some(Park::Pause)));
        assert_eq!(Recorded::from(Some(record("vagrant", "parked", None))).parked(), None, "found stopped, not parked by a park");
        assert_eq!(Recorded::from(Some(record("vagrant", "failed", Some("pause")))).parked(), None, "parked no more");
        // On Proxmox a container lab's machines are VMs too.
        let proxmox = Recorded::from(Some(record("proxmox", "ready", None)));
        assert!(proxmox.per_machine() && proxmox.form(Runtime::Docker) == Runtime::Vm);
        let gone = Recorded::from(Some(record("vagrant", "absent", Some("pause"))));
        assert!(gone.record().is_none() && gone.form(Runtime::Docker) == Runtime::Docker && gone.host().is_none());
    }

    #[test]
    fn a_run_runs_while_up_or_moving_and_a_failed_one_while_a_machine_was_seen_running() {
        use super::up;
        for state in [RunState::Ready, RunState::Creating, RunState::Resuming, RunState::Updating, RunState::Parking, RunState::Destroying] {
            assert!(up(state, false), "{state:?}");
        }
        for state in [RunState::Parked, RunState::Absent] {
            assert!(!up(state, true), "{state:?}");
        }
        assert!(up(RunState::Failed, true) && !up(RunState::Failed, false));
    }

    #[tokio::test]
    async fn the_labs_running_here_are_those_the_runner_records_running_on_this_machine() {
        use crate::runtime::test_support::record_run;
        let t = crate::testing::test_app::TestApp::new();
        assert_eq!(super::running_here(&t.dirs()).await, [] as [String; 0]);
        for (lab, host, state) in [
            ("web", None, "ready"),
            ("vms", None, "creating"),
            ("parked", None, "parked"),
            ("gone", None, "absent"),
            ("failed", None, "failed"),
            ("cloud", Some("aws1"), "ready"),
        ] {
            record_run(t.data(), lab, host, "docker", state);
        }
        // No service runs here: the records, a failed run not taken for running.
        assert_eq!(super::running_here(&t.dirs()).await, ["vms", "web"]);
        // The sidebar's: a lab running on a server or a cloud is running too.
        assert_eq!(super::running_anywhere(&t.dirs()).await, ["cloud", "vms", "web"]);
    }
}
