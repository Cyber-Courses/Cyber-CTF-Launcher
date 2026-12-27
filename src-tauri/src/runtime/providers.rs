//! The hypervisors, servers and cloud accounts labs run on ([`Provider`]), and which local
//! hypervisors this machine can run a lab's VMs on. Detection is isothrum-machine's
//! ([`isothrum_machine::providers`]): what is installed, what Vagrant still needs, and why a
//! hypervisor can't run VMs yet (an [`Unavailable`] code, which the webview says as
//! `machine.unavailable.*`). The launcher keeps its places (Proxmox and the clouds beside the
//! Vagrant providers), the player's preferred hypervisor ([`pick`]), and the player's words for a
//! reason ([`said`]).

mod provider;

#[cfg(test)]
pub use isothrum_machine::providers::UtilityState;
pub use isothrum_machine::providers::{ProviderStatus, Unavailable};
pub use provider::Provider;

use isothrum_machine::HostOs;

impl super::Context {
    /// What isothrum-machine detects with: the context's machine (this one for the player, a
    /// test's own).
    pub(crate) fn machine(&self) -> isothrum_machine::Context {
        self.machine.context()
    }

    /// What the machine check reads with ([`crate::machine::system::system_check`]): [`Self::machine`]'s,
    /// and on this machine the version probes that rarely change (`vagrant --version`...) kept a
    /// while ([`crate::platform::remembered::Remembering`]). Its host has no package manager:
    /// [`Self::machine_setup`]'s has.
    pub(crate) fn machine_check(&self) -> isothrum_machine::Context {
        let mut cx = self.machine();
        if self.machine.tools.are_the_machines() {
            cx.runner = std::sync::Arc::new(crate::platform::remembered::Remembering::new(cx.runner, self.machine.tools));
        }
        cx
    }

    /// [`Self::machine_check`]'s, with the machine's package manager, looked up through its runner
    /// (isothrum-machine's [`Host::here`](isothrum_machine::Host::here)): what the machine check
    /// reports and the guided setup installs through.
    pub(crate) async fn machine_setup(&self) -> isothrum_machine::Context {
        let mut cx = self.machine_check();
        cx.host.packages = isothrum_machine::Host::here(cx.runner.as_ref()).await.packages;
        cx
    }

    /// The machine as the guided setup reads it: [`Self::machine_setup`]'s host.
    pub(crate) async fn host(&self) -> isothrum_machine::Host {
        self.machine_setup().await.host
    }

    /// The `PATH` a tool is looked up on by hand (the OVF Tool, which the machine check finds by
    /// its file: [`crate::machine::tools::ovftool::probe`]): this process's on this machine, read
    /// now (it changes when the setup refreshes it after an install), a test's none, so a unit
    /// test never finds a tool the computer running it has.
    pub(crate) fn search_path(&self) -> Option<std::ffi::OsString> {
        self.machine.search_path.read()
    }
}

/// The local hypervisors ready for a lab's VMs on this machine: Vagrant, the hypervisor and its
/// plugin (what the Machine page reports as ready), in [`Provider::ALL`]'s order.
pub async fn ready_here(rt: &super::Context) -> Vec<Provider> {
    let cx = rt.machine();
    if !isothrum_machine::tools::version(&cx, isothrum_machine::tools::probes::VAGRANT).await.installed {
        return Vec::new();
    }
    ready(&isothrum_machine::providers::detect(&cx, true).await, true)
}

/// Of `statuses` ([`detect`]'s), the local hypervisors ready for a lab's VMs: none without
/// Vagrant (`vagrant_installed`). The machine report carries them, so the webview never works
/// this out again.
pub fn ready(statuses: &[ProviderStatus], vagrant_installed: bool) -> Vec<Provider> {
    isothrum_machine::check::ready(statuses, vagrant_installed).into_iter().map(Provider::from).collect()
}

/// The hypervisor VM labs run on, of the `ready` ones ([`ready`]): `preferred` (the player's
/// Settings choice) when it is ready, else the first ready one. The one rule the VM self-test and
/// a lab's default place use.
pub fn pick(preferred: Option<Provider>, ready: &[Provider]) -> Option<Provider> {
    preferred.filter(|p| ready.contains(p)).or_else(|| ready.first().copied())
}

/// What the machine check finds for each Vagrant provider this machine can run (its OS and CPU),
/// the Vagrant plugins read only when Vagrant is installed (`vagrant_installed`).
pub async fn detect(rt: &super::Context, vagrant_installed: bool) -> Vec<ProviderStatus> {
    isothrum_machine::providers::detect(&rt.machine(), vagrant_installed).await
}

/// `provider`'s status as the machine report gives it ([`detect`]), checked alone: none when it
/// isn't offered on this machine, or isn't a Vagrant provider. What the server self-test reads
/// before it runs a lab on ESXi.
pub async fn status(rt: &super::Context, provider: Provider) -> Option<ProviderStatus> {
    isothrum_machine::providers::status(&rt.machine(), provider.vagrant()?).await
}

/// `reason` in the player's words, as the English UI says it (the catalogue's
/// `machine.unavailable.*`): for the log and the core's own messages; the webview says the code.
pub fn said(reason: &Unavailable) -> String {
    let section = &crate::english::MACHINE["unavailable"];
    match reason {
        Unavailable::NotInstalled { program: None } => crate::english::sentence(section, "notInstalledNoProgram", &serde_json::Value::Null),
        _ => crate::english::coded(section, reason),
    }
}

/// The group a player joins to open `/dev/kvm` on this machine: the one it belongs to, else
/// `kvm` (the setup's shapes name it).
#[cfg(test)]
pub fn kvm_group(rt: &super::Context) -> String {
    isothrum_machine::providers::kvm_group(&rt.machine.host)
}

/// UTM's command line tool, which ships inside its app bundle, on no PATH: in the bundle the
/// machine check finds (the app doesn't move while it runs). The integration tests read UTM's VMs
/// with it; the app itself never runs it, as it would open UTM with its window in front.
#[cfg(test)]
pub(crate) fn utmctl() -> &'static str {
    static UTMCTL: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        isothrum_machine::Devices::here(isothrum_runner::HostOs::Macos).utm_app.join("Contents/MacOS/utmctl").to_string_lossy().into_owned()
    });
    UTMCTL.as_str()
}

/// Whether this computer may share a folder with a VM on `provider`: refused up front for libvirt
/// or QEMU on Linux without the virtiofsd it shares the folder through (isothrum-machine's
/// [`virtiofsd`](isothrum_machine::providers::virtiofsd)), whose start would otherwise fail in
/// its Vagrant plugin.
pub(crate) fn can_share(rt: &super::Context, provider: Provider) -> crate::error::Result<()> {
    let cx = rt.machine();
    share_on(provider, isothrum_runner::this_host(), |p| isothrum_machine::providers::virtiofsd(p, &cx.host.devices).is_some())
}

/// [`can_share`] on `os`, `found` telling whether the provider finds a virtiofsd (asked only of
/// the providers that need one).
fn share_on(provider: Provider, os: HostOs, found: impl FnOnce(isothrum_runner::Provider) -> bool) -> crate::error::Result<()> {
    if let Some(vagrant) = provider.vagrant()
        && isothrum_machine::providers::needs_virtiofsd(vagrant, os)
        && !found(vagrant)
    {
        return Err(crate::error::Error::coded(crate::error::Code::VirtiofsdMissing { hypervisor: provider.label().to_owned() }));
    }
    Ok(())
}

/// A test's machine: its tools scripted (the runner's fake), its devices under a folder of the
/// test's, handed to the code under test in its runtime context.
#[cfg(test)]
pub(crate) mod testing {
    use std::sync::Arc;

    use isothrum_runner::ProcessRunner;
    use isothrum_runner::fake::{FakeProcesses, Reply};

    use crate::platform::exec::ToolSet;
    use crate::runtime::context::{Machine, SearchPath};

    /// A test's machine: `runner` runs its tools, `host` is the computer (its devices a test's own).
    pub(crate) fn machine(runner: Arc<dyn ProcessRunner>, host: isothrum_machine::Host) -> Machine {
        Machine { runner, host, tools: ToolSet::fresh(), search_path: SearchPath::Nowhere }
    }

    /// A unit test's runtime context ([`crate::testing::context`]) on `machine`.
    pub(crate) fn on(machine: Machine) -> crate::runtime::Context {
        crate::runtime::Context { machine, ..crate::testing::context() }
    }

    /// [`on`] a [`machine`] of `runner` and `host`.
    pub(crate) fn context_on(runner: Arc<dyn ProcessRunner>, host: isothrum_machine::Host) -> crate::runtime::Context {
        on(machine(runner, host))
    }

    /// A machine where every tool is missing and no device is there: a unit test's, unless it
    /// sets its own, so it never reads the computer running it.
    pub(crate) fn nothing() -> Machine {
        let nothing: Arc<dyn ProcessRunner> = Arc::new(FakeProcesses::model(|_| Reply::missing()));
        machine(nothing, host(std::path::Path::new("/nonexistent/cyberctf-test-machine")))
    }

    /// A test's scripted tools ([`FakeProcesses`]) on a machine with nothing else on it (no
    /// device, no package manager): every tool the code under test runs through the guard's
    /// context ([`Faked::context`]), the launcher's and isothrum-machine's, is answered by
    /// `fake`, which the guard reads as itself (`calls`, `made`, `last`). Dropped, the fake checks
    /// its script was run as written.
    pub(crate) fn fake(fake: FakeProcesses) -> Faked {
        let fake = Arc::new(fake);
        let machine = machine(Arc::<FakeProcesses>::clone(&fake) as Arc<dyn ProcessRunner>, host(std::path::Path::new("/nonexistent/cyberctf-test-machine")));
        Faked { context: on(machine), fake }
    }

    /// What `docker <line>` says where an engine runs.
    pub(crate) fn running_docker(line: &str) -> Reply {
        if line.starts_with("--version") || line.starts_with("version") {
            Reply::ok("Docker version 29.1.0, build 1\n")
        } else if line.starts_with("compose") {
            Reply::ok("Docker Compose version v2.40.0\n")
        } else if line.starts_with("context") {
            Reply::ok("{\"Name\":\"default\",\"Current\":true,\"DockerEndpoint\":\"unix:///var/run/docker.sock\"}\n")
        } else {
            Reply::ok("{\"ServerVersion\":\"29.1.0\",\"OperatingSystem\":\"Debian GNU/Linux 13 (trixie)\",\"Name\":\"host\"}\n")
        }
    }

    /// A machine with a Docker engine that answers, and no other tool ([`fake`]).
    pub(crate) fn docker_answers() -> Faked {
        fake(FakeProcesses::model(|call| if call.program == "docker" { running_docker(&call.args.join(" ")) } else { Reply::missing() }))
    }

    /// A machine on which no tool may run: any call the code under test makes fails the test
    /// ([`fake`] with an empty script).
    pub(crate) fn no_tools() -> Faked {
        fake(FakeProcesses::script().build())
    }

    /// [`fake`]'s guard. Its fields drop in order: the context's handle on the fake, then the
    /// guard's, so the fake's own check runs as the last handle goes.
    pub(crate) struct Faked {
        context: crate::runtime::Context,
        fake: Arc<FakeProcesses>,
    }

    impl Faked {
        /// Every call so far, each as one line (`docker compose ps`).
        pub(crate) fn lines(&self) -> Vec<String> {
            self.fake.calls().iter().map(isothrum_runner::ProcessSpec::line).collect()
        }

        /// The runtime context whose machine these tools are: what the code under test is given.
        pub(crate) fn context(&self) -> &crate::runtime::Context {
            &self.context
        }
    }

    impl std::ops::Deref for Faked {
        type Target = FakeProcesses;
        fn deref(&self) -> &FakeProcesses {
            &self.fake
        }
    }

    /// This OS and CPU, its devices under `root` (none there until a test makes them).
    pub(crate) fn host(root: &std::path::Path) -> isothrum_machine::Host {
        isothrum_machine::Host::new(isothrum_runner::this_host(), isothrum_runner::this_arch(), None, isothrum_machine::Devices::under(root))
    }

    /// A computer on `os` and `arch` going through `packages`, its devices nowhere: a rule's
    /// test host.
    pub(crate) fn host_on(os: isothrum_machine::HostOs, arch: isothrum_machine::Arch, packages: Option<isothrum_machine::Packages>) -> isothrum_machine::Host {
        isothrum_machine::Host::new(os, arch, packages, isothrum_machine::Devices::under(std::path::Path::new("/nonexistent/cyberctf-test-machine")))
    }
}

#[cfg(test)]
mod tests;
