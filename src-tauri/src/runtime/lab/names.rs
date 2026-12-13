//! Isoloom's path and naming conventions, in one place: where it writes a target's files
//! (`.isoloom[-<n>]/docker|vagrant|proxmox|cloud-docker/<cloud>|cloud-vm/<cloud>|cloud-container/<cloud>|cloud-services`,
//! the Compose file among them), the environment its Vagrantfiles read to reach an ESXi host (`ESXI_*`), and the output of its cloud modules the
//! launcher reads (`ip`). The rest of the launcher asks here instead of spelling them out.

use std::path::{Path, PathBuf};

use isoloom_spec::Target;

use super::instance;
use crate::runtime::Runtime;

/// Where the lab's generated files are: `.isoloom-<n>/` for an instance, else `.isoloom/`.
pub fn out(dir: &Path) -> PathBuf {
    dir.join(isoloom_spec::instance::output_dir(instance(dir)))
}

/// The lab's Compose file (local Docker), as the tests read it.
#[cfg(test)]
pub fn compose_file(dir: &Path) -> PathBuf {
    out(dir).join("docker/compose.yml")
}

/// The lab's Compose project on local Docker (the folder of its Compose file): what the Isothrum
/// runner opens.
pub fn docker_dir(dir: &Path) -> PathBuf {
    out(dir).join("docker")
}

/// Where the Vagrantfile of a local or ESXi run is: one VM per machine (`vagrant`), a container
/// lab's VM form included.
pub fn vagrant_dir(dir: &Path) -> PathBuf {
    out(dir).join("vagrant")
}

/// The folder of Isoloom's target `project` is generated in (`docker`, `vagrant`, `proxmox`,
/// `cloud-vm`, …): the one right under the lab's `.isoloom[-<n>]` folder. None for a
/// folder outside one.
pub fn target_folder(project: &Path) -> Option<&str> {
    let mut parts = project.iter().filter_map(|c| c.to_str());
    let out = crate::runtime::isothrum::OUTPUT_DIR;
    parts.by_ref().find(|c| c.strip_prefix(out).is_some_and(|n| n.is_empty() || n.starts_with('-')))?;
    parts.next()
}

/// How a lab runs in a cloud account: the Isoloom target its module there is generated for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "CloudForm")]
pub enum CloudForm {
    /// A container lab's containers on one cloud VM (`cloud-docker`).
    OneVm,
    /// One cloud VM per machine (`cloud-vm`): a VM lab, or a container lab's VM recipes.
    VmPerMachine,
    /// A container lab's containers on the cloud's managed container service
    /// (`cloud-container`: ECS on AWS), each pulled from its published image.
    Service,
}

impl CloudForm {
    /// Every form, in the order the launcher offers them.
    pub const ALL: [CloudForm; 3] = [CloudForm::OneVm, CloudForm::VmPerMachine, CloudForm::Service];

    /// The Isoloom target its module is generated for.
    pub fn target(self) -> Target {
        match self {
            CloudForm::OneVm => Target::CloudDocker,
            CloudForm::VmPerMachine => Target::CloudVm,
            CloudForm::Service => Target::CloudContainer,
        }
    }

    /// The form whose module is in Isoloom's `folder` (`cloud-docker`, `cloud-vm`,
    /// `cloud-container`); none for another folder.
    pub fn of_folder(folder: &str) -> Option<CloudForm> {
        CloudForm::ALL.into_iter().find(|f| f.target().id() == folder)
    }

    /// The form a `runtime` lab runs in by default: a container lab's containers on one VM, a
    /// VM lab's VMs (and a cloud-services lab, read as one VM per machine) one per machine.
    pub fn of_runtime(runtime: Runtime) -> CloudForm {
        if runtime == Runtime::Docker { CloudForm::OneVm } else { CloudForm::VmPerMachine }
    }

    /// Whether the lab's machines are VMs in this form.
    pub fn is_vms(self) -> bool {
        self == CloudForm::VmPerMachine
    }
}

/// The lab's module in `form` for `cloud` (`aws`, `azure`, …) and its Isoloom target. Isoloom
/// generates a module per cloud it can model the lab on; a cloud a lab doesn't support has no
/// module, and the run surfaces that when the directory is missing.
pub fn cloud_module(dir: &Path, form: CloudForm, cloud: &str) -> (PathBuf, Target) {
    let target = form.target();
    (out(dir).join(target.id()).join(cloud), target)
}

/// The Terraform module and its Isoloom target for a server or cloud (`tf` is the launcher's
/// Terraform target: `proxmox`, `aws`, `azure`, `gcp`, `digitalocean`, `linode`, `oci`). On
/// Proxmox, a lab runs as one VM per machine whatever its catalogue form.
pub fn terraform(dir: &Path, runtime: Runtime, tf: &str) -> (PathBuf, Target) {
    let out = out(dir);
    match (runtime, tf) {
        (Runtime::Docker | Runtime::Vm, "proxmox") => (out.join("proxmox"), Target::Proxmox),
        // A cloud-services lab has no Isoloom target: it runs its own module (`cloud_services`), and
        // is never asked for here; it reads as one VM per machine.
        (runtime, cloud) => cloud_module(dir, CloudForm::of_runtime(runtime), cloud),
    }
}

/// The variable Isoloom's Vagrantfiles read their copy's key from (unset, they make one from their
/// folder's path): the launcher hands the runner's key for the run on under it, so two copies of
/// one lab (the app's, a test's) never share a VM, network or libvirt domain name, and the
/// integration tests find this copy's VMs by it.
pub(crate) const ISOLOOM_KEY: &str = "ISOLOOM_KEY";

/// The environment Isoloom's Vagrantfiles read to reach an ESXi host (the `vagrant-vmware-esxi`
/// plugin's settings), also the run's values by the same names.
pub mod esxi {
    /// The ESXi host's address.
    pub const HOSTNAME: &str = crate::runtime::isothrum::ESXI_HOSTNAME;
    /// The host's SSH port.
    pub const HOSTPORT: &str = crate::runtime::isothrum::ESXI_HOSTPORT;
    /// The ESXi user Vagrant signs in as.
    pub const USERNAME: &str = "ESXI_USERNAME";
    /// That user's password.
    pub const PASSWORD: &str = "ESXI_PASSWORD";
    /// The datastore the lab's VM disks go on.
    pub const DATASTORE: &str = "ESXI_DATASTORE";
    /// The port group the lab's VMs are plugged into.
    pub const VIRTUAL_NETWORK: &str = "ESXI_VIRTUAL_NETWORK";
    /// The SHA-256 fingerprint of the host's self-signed certificate the learner confirmed: the
    /// runner's own requests to its API (a VM's screen) trust that certificate alone.
    pub const TLS_FINGERPRINT: &str = "ESXI_TLS_FINGERPRINT";
    /// The host's settings the run takes as values (its password is a connection secret).
    pub const PARAMS: [&str; 6] = [HOSTNAME, HOSTPORT, USERNAME, DATASTORE, VIRTUAL_NETWORK, TLS_FINGERPRINT];
}
