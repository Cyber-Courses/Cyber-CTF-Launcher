//! The learner's attack box as the lab page shows it: the machine the launcher adds to the lab,
//! read by its name from the run's status like any other machine: whether it runs and its address
//! on the lab network; beside it, the networks it can join.

use isothrum_runner::{MachineState, Status};
use serde::Serialize;

/// The attack box beside a lab, as the lab page shows it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::struct_excessive_bools, reason = "what the lab page reads of the box, each its own fact: not a state machine")]
pub struct AttackStatus {
    /// Whether the launcher reaches a run of the lab to put a box in (`attack_box::locate`):
    /// not on an ESXi host, nor beside a cloud-services lab.
    pub reachable: bool,
    /// Whether the box is in the lab (the launcher added it), up or not: a box the runner has
    /// stopped is started where it is, never added again.
    pub added: bool,
    /// Whether the box is up (the runner has it running).
    pub running: bool,
    /// Its address on the network it joined (what the targets see), once running.
    pub ip: String,
    /// The lab network it is on (the lab's name for it), once running.
    pub lab_network: String,
    /// The lab networks the learner may pick for the box (the only one is used without asking):
    /// none when the lab declares where the player sits, or once the box is in. Known before the
    /// box is up, so the page can offer the choice.
    pub networks: Vec<String>,
    /// The network the box joins when the learner picks none (`attack_box::Networks`).
    pub default_network: String,
    /// Whether the box is a VM: a Kali VM among a lab's VMs, wherever the lab runs.
    pub vm: bool,
    /// Its machine's name in the lab's run (what its screen window is opened by).
    pub machine: String,
    /// Its screen (graphical console), as the run offers it; none for a container box.
    pub console: Option<crate::runtime::Console>,
}

/// The box `name` from the run's status: up when it runs, then its address as the runner reads
/// it, else as the lab's spec places it (`declared`: a Compose run's listing gives no container an
/// address), the network the box joined (`network`, from the lab's spec: the only one it is on),
/// whether it is a VM (`vm`), and its screen as the run offers it.
pub(super) fn status_of(status: &Status, name: &str, network: Option<&str>, declared: Option<&str>, vm: bool) -> AttackStatus {
    let machine = status.machines.iter().find(|m| m.name == name);
    let running = machine.is_some_and(|m| matches!(m.state, MachineState::Running | MachineState::Unhealthy));
    let ip = machine.filter(|_| running).and_then(|m| m.address.clone().or_else(|| declared.map(str::to_owned))).unwrap_or_default();
    let lab_network = if ip.is_empty() { String::new() } else { network.unwrap_or_default().to_owned() };
    let native = crate::screen::native::installed_here(status.native.as_ref());
    let console = machine.and_then(|m| m.console.as_ref()).map(|c| crate::runtime::Console::of(c, native.as_deref()));
    AttackStatus { running, ip, lab_network, vm, machine: name.to_owned(), console, ..AttackStatus::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A VM lab's status as the runner reports it: its web VM, and the box `kali` in `state`
    /// (absent: not added yet).
    fn vm_lab(state: &str) -> Status {
        serde_json::from_value(serde_json::json!({
            "state": "ready",
            "provider": "qemu",
            "machines": [
                { "name": "web", "state": "running", "published": [], "address": "10.61.0.10" },
                { "name": "kali", "state": state, "published": [], "address": "10.61.0.252", "console": { "protocol": "vnc" } }
            ],
            "outputs": []
        }))
        .expect("a run status")
    }

    /// Regression: a container box read as having no address (Compose's listing gives a container
    /// none): it takes the one the lab's spec gives it, and the runner's wins where it reads one.
    #[test]
    fn a_box_the_runner_gives_no_address_takes_the_one_its_spec_gives() {
        let mut lab = vm_lab("running");
        lab.machines[1].address = None;
        let up = status_of(&lab, "kali", Some("lab"), Some("10.61.0.250"), false);
        assert_eq!((up.running, up.ip.as_str(), up.lab_network.as_str()), (true, "10.61.0.250", "lab"));
        assert_eq!(status_of(&vm_lab("running"), "kali", Some("lab"), Some("10.61.0.250"), true).ip, "10.61.0.252", "the runner's first");
        assert_eq!(status_of(&vm_lab("absent"), "kali", Some("lab"), Some("10.61.0.250"), true).ip, "", "none until it runs");
    }

    #[test]
    fn the_box_is_found_by_its_name_down_until_it_runs() {
        let down = status_of(&vm_lab("absent"), "kali", Some("lab"), None, true);
        assert_eq!((down.running, down.ip.as_str(), down.lab_network.as_str()), (false, "", ""), "no address nor network until it runs");
        let up = status_of(&vm_lab("running"), "kali", Some("lab"), None, true);
        assert_eq!((up.running, up.ip.as_str(), up.lab_network.as_str()), (true, "10.61.0.252", "lab"));
        assert!(!status_of(&vm_lab("running"), "nobody", None, None, false).running, "no such machine: no box");
    }

    /// Regression: the box's start, in another process, held `attackbox` in Vagrant, and the
    /// page's status poll failed with Vagrant's lock refusal. The runner now says the machine is
    /// busy: the box isn't up yet, and nothing of it is an error.
    #[test]
    fn a_box_another_process_is_setting_up_is_not_up_yet() {
        let busy = status_of(&vm_lab("busy"), "kali", Some("lab"), None, true);
        assert_eq!((busy.running, busy.ip.as_str()), (false, ""));
        assert!(busy.console.is_some(), "its screen is offered once it runs");
    }

    #[test]
    fn the_box_carries_its_machine_and_its_screen() {
        let up = status_of(&vm_lab("running"), "kali", Some("lab"), None, true);
        assert_eq!(up.machine, "kali");
        assert_eq!(up.console, Some(crate::runtime::Console { protocol: "vnc".into(), note: None, unavailable: None, native_app: None }));
        assert_eq!(status_of(&vm_lab("running"), "web", None, None, false).console, None, "a machine whose run says nothing of its screen");
    }
}
