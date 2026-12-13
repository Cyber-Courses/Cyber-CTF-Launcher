use std::sync::LazyLock;

use isothrum_machine::{Arch, LinuxPackages, Packages};

use super::*;
use crate::machine::tools::steps::as_lines;
use crate::runtime::providers::testing::host_on;

#[test]
fn docker_is_named_as_the_setup_installs_it_on_each_os() {
    assert_eq!(name_on(Dependency::Docker, HostOs::Linux), "Docker Engine");
    assert_eq!(name_on(Dependency::Docker, HostOs::Macos), "Docker Desktop");
    assert_eq!(name_on(Dependency::Docker, HostOs::Windows), "Docker Desktop");
    assert_eq!(name_on(Dependency::Awscli, HostOs::Linux), "AWS CLI");
}

#[test]
fn each_tool_runs_on_its_os_and_is_refused_elsewhere_in_one_message() {
    for (dep, oses) in [
        (Dependency::Utm, [HostOs::Macos].as_slice()),
        (Dependency::Libvirt, &[HostOs::Linux]),
        (Dependency::Wsl, &[HostOs::Windows]),
        (Dependency::Hyperv, &[HostOs::Windows]),
        (Dependency::Docker, &[HostOs::Macos, HostOs::Linux, HostOs::Windows]),
        (Dependency::Qemu, &[HostOs::Macos, HostOs::Linux]),
    ] {
        for os in isothrum_machine::host::ALL_OSES {
            assert_eq!(runs_on(dep, os), oses.contains(&os), "{dep:?} on {os:?}");
        }
    }
    // Every tool an OS doesn't have is refused there before any step, saying so, and its
    // removal the same way.
    for host in hosts() {
        for dep in Dependency::ALL.into_iter().filter(|d| !runs_on(*d, host.os)) {
            let said = plan_on(dep, &host, None).err().map(|e| e.to_string()).unwrap_or_default();
            assert_eq!(said, super::not_here(dep, host.os).to_string(), "{host:?}");
            assert!(said.starts_with(&format!("{} doesn't run on {}", name_on(dep, host.os), isothrum_machine::host::os_name(host.os))), "{said}");
            assert_eq!(uninstall::plan_on(dep, &host, &[], None).err().map(|e| e.to_string()), Some(said), "{host:?}");
        }
    }
}

/// Every computer the guided setup knows: each OS and CPU, with and without its package
/// manager (Linux's two).
fn hosts() -> Vec<Host> {
    let mut hosts = Vec::new();
    for arch in isothrum_machine::host::ALL_ARCHES {
        for (os, packages) in [
            (HostOs::Macos, Some(Packages::Homebrew(BREW))),
            (HostOs::Macos, None),
            (HostOs::Windows, Some(Packages::Winget)),
            (HostOs::Linux, Some(Packages::Linux(LinuxPackages::Apt))),
            (HostOs::Linux, Some(Packages::Linux(LinuxPackages::Dnf))),
            (HostOs::Linux, None),
        ] {
            hosts.push(host_on(os, arch, packages));
        }
    }
    hosts
}

const BREW: &str = "/opt/homebrew/bin/brew";
static MAC: LazyLock<Host> = LazyLock::new(|| host_on(HostOs::Macos, Arch::Arm64, Some(Packages::Homebrew(BREW))));
static WINDOWS: LazyLock<Host> = LazyLock::new(|| host_on(HostOs::Windows, Arch::Amd64, Some(Packages::Winget)));
static APT: LazyLock<Host> = LazyLock::new(|| host_on(HostOs::Linux, Arch::Amd64, Some(Packages::Linux(LinuxPackages::Apt))));
static DNF: LazyLock<Host> = LazyLock::new(|| host_on(HostOs::Linux, Arch::Amd64, Some(Packages::Linux(LinuxPackages::Dnf))));
static BARE_LINUX: LazyLock<Host> = LazyLock::new(|| host_on(HostOs::Linux, Arch::Amd64, None));

/// Everything `dep`'s install on `host` may add, as its record would list it: each of its items,
/// a package that stands for several by one of its names.
fn all_added(dep: Dependency, host: &Host) -> Vec<isothrum_machine::install::Item> {
    use isothrum_machine::install::Item;
    isothrum_machine::install::items(dep, host)
        .into_iter()
        .map(|item| match item {
            Item::Package(name) => Item::Package(name.trim_end_matches('*').to_owned()),
            other @ Item::Tool(_) => other,
        })
        .collect()
}

#[test]
fn every_tool_on_every_computer_installs_or_says_why_and_each_install_has_a_way_out() {
    for host in hosts() {
        for dep in Dependency::ALL {
            let install = plan_on(dep, &host, Some("ada"));
            let removal = uninstall::plan_on(dep, &host, &all_added(dep, &host), Some("/x/VirtualBox.dmg"));
            if let Ok(steps) = &install {
                assert!(!steps.is_empty(), "{dep:?} on {host:?}");
                // A Windows feature is turned off by the player in Windows Features.
                if !matches!(dep, Dependency::Wsl | Dependency::Hyperv) {
                    let why = removal.as_ref().err().map(ToString::to_string);
                    assert!(removal.as_ref().is_ok_and(|r| !r.is_empty()), "{dep:?} on {host:?} installs but has no removal: {why:?}");
                }
            }
            if let Err(e) = &install {
                assert!(!e.to_string().is_empty(), "{dep:?} on {host:?}");
            }
        }
    }
}

#[test]
fn every_local_hypervisor_is_installed_by_the_setup_or_linked_to_its_vendor() {
    for p in Provider::ALL.into_iter().filter(|p| !p.is_remote()) {
        assert!(p.vagrant().and_then(Dependency::of_hypervisor).is_some() || p.vendor().is_some(), "{p:?}: neither installed nor linked");
    }
}

#[test]
fn a_hypervisor_is_installed_exactly_where_it_runs_and_its_provider_names_the_tool() {
    // Regression (#314): QEMU was installed through winget on Windows, where no lab runs on it.
    for dep in Dependency::ALL {
        let Some(provider) = dep.hypervisor() else { continue };
        assert_eq!(Dependency::of_hypervisor(provider), Some(dep), "{provider:?}");
        for os in isothrum_machine::host::ALL_OSES {
            assert_eq!(runs_on(dep, os), Provider::from(provider).runs_on(os), "{dep:?} on {os:?}");
        }
    }
    assert!(plan_on(Dependency::Qemu, &WINDOWS, None).is_err());
    assert!(Dependency::Qemu.row().winget.is_none());
}

#[test]
fn windows_on_arm_is_refused_the_hypervisors_not_built_for_it_by_the_hypervisor_table() {
    let arm = {
        let mut host = WINDOWS.clone();
        host.arch = Arch::Arm64;
        host
    };
    let said = |dep| plan_on(dep, &arm, None).err().map(|e| e.to_string()).unwrap_or_default();
    assert_eq!(said(Dependency::Virtualbox), "VirtualBox doesn't run on Windows on Arm. Run VM labs with Hyper-V, on a server or in the cloud.");
    assert_eq!(said(Dependency::VmwareUtility), "VMware Workstation doesn't run on Windows on Arm. Run VM labs with Hyper-V, on a server or in the cloud.");
    assert!(plan_on(Dependency::Hyperv, &arm, None).is_ok() && plan_on(Dependency::Docker, &arm, None).is_ok());
}

#[test]
fn a_tool_its_vendor_ships_no_build_of_here_is_refused_saying_why() {
    let windows_arm = {
        let mut host = WINDOWS.clone();
        host.arch = Arch::Arm64;
        host
    };
    let said = plan_on(Dependency::Gcloud, &windows_arm, None).err().map(|e| e.to_string()).unwrap_or_default();
    assert!(said.starts_with("The guided setup doesn't offer Google Cloud CLI on this computer: Google ships no Windows on Arm build"), "{said}");
    let linux_arm = {
        let mut host = APT.clone();
        host.arch = Arch::Arm64;
        host
    };
    // HashiCorp ships no Vagrant for Linux arm64: the setup builds it from source there, so it is
    // planned as anywhere on Linux.
    assert!(plan_on(Dependency::Vagrant, &linux_arm, Some("ada")).is_ok());
    // AWS ships the Session Manager plugin for Linux as its own .deb or .rpm, outside any repository.
    let said = plan_on(Dependency::SessionManagerPlugin, &APT, None).err().map(|e| e.to_string()).unwrap_or_default();
    assert!(said.starts_with("The guided setup doesn't offer the AWS CLI's Session Manager plugin on this computer"), "{said}");
}

#[tokio::test]
async fn the_policy_refuses_every_one_click_install_before_anything_runs() {
    let _policy = policy::Override::with(&[Key::DisableToolInstalls]);
    let tools = fake(FakeProcesses::script().build());
    let t = crate::testing::test_app::TestApp::on(tools.context().clone());
    let mut lines = Vec::new();
    let err = install_dependency(tools.context(), t.dirs(), Dependency::Docker, as_lines(|l| lines.push(l))).await.unwrap_err();
    assert_eq!(err.code(), crate::error::Code::TurnedOffByPolicy { setting: "DisableToolInstalls".into() });
    assert_eq!(lines, [err.to_string()], "said on the install's log");
    let err = install_vagrant_plugin(tools.context(), "vagrant-vmware-esxi".into(), |_| {}).await.unwrap_err();
    assert!(err.to_string().contains("DisableToolInstalls"), "{err}");
    assert!(tools.calls().is_empty(), "{:?}", tools.calls());
}

/// The plan for every dependency on `host`: the ones that install there have steps, the
/// others say why not.
fn plans(host: &Host) -> Vec<(Dependency, Result<Plan>)> {
    Dependency::ALL.into_iter().map(|d| (d, plan_on(d, host, Some("ada")))).collect()
}

#[test]
fn macos_installs_through_isothrum_machine_and_says_why_not_in_the_players_words() {
    // isothrum-machine's Homebrew formulae and vendors' installers; every plan is tested there.
    let without = {
        let mut host = MAC.clone();
        host.packages = None;
        host
    };
    assert_eq!(
        plan_on(Dependency::Docker, &without, None).err().unwrap().to_string(),
        "A package manager is required: MacPorts on an Intel Mac (https://www.macports.org/install.php), Homebrew on Apple silicon (https://brew.sh). Install it, then try again."
    );
    assert!(plan_on(Dependency::VmwareUtility, &without, None).is_ok(), "HashiCorp's own package");
    for (dep, plan) in Dependency::ALL.into_iter().map(|d| (d, plan_on(d, &MAC, None))) {
        match dep {
            Dependency::Libvirt | Dependency::Wsl | Dependency::Hyperv => assert!(plan.is_err(), "{dep:?}"),
            _ => assert!(!plan.unwrap().is_empty(), "{dep:?}"),
        }
    }
    assert_eq!(
        uninstall::plan_on(Dependency::Terraform, &without, &all_added(Dependency::Terraform, &without), None).err().unwrap().to_string(),
        "Homebrew is needed to remove this tool."
    );
}

#[test]
fn windows_installs_through_winget_and_wsl_through_its_installer() {
    for (dep, p) in plans(&WINDOWS) {
        match dep {
            Dependency::Utm | Dependency::Libvirt | Dependency::Qemu => assert!(p.is_err(), "{dep:?}"),
            Dependency::Wsl | Dependency::VmwareUtility | Dependency::Hyperv => assert_eq!(p.unwrap()[0].program, "powershell"),
            _ => {
                let steps = p.unwrap();
                assert_eq!(steps[0].program, "winget");
                // Nothing accepted for the player: no winget agreement flag.
                assert!(steps[0].args.iter().all(|a| !a.contains("accept")), "{dep:?}: {:?}", steps[0].args);
                assert!(steps[0].args.windows(2).any(|w| w == ["--source", "winget"]), "{dep:?}: {:?}", steps[0].args);
            }
        }
    }
}

#[test]
fn a_distribution_without_apt_or_dnf_is_told_to_install_it_itself_before_anything_runs() {
    // Regression: Fedora, openSUSE and Arch got `apt-get: not found` from a pkexec prompt.
    for dep in [Dependency::Vagrant, Dependency::Virtualbox, Dependency::Libvirt, Dependency::Qemu, Dependency::Docker] {
        let err = plan_on(dep, &BARE_LINUX, None).err().unwrap_or_else(|| panic!("{dep:?} refused"));
        assert!(err.to_string().starts_with("This distribution isn't supported by the guided setup yet (it has neither apt nor dnf): install "), "{err}");
        assert!(plan_on(dep, &APT, None).is_ok(), "{dep:?}");
    }
    assert!(plan_on(Dependency::Utm, &BARE_LINUX, None).err().is_some_and(|e| e.to_string().starts_with("UTM doesn't run on Linux")));
}

#[test]
fn without_apt_or_dnf_the_install_says_the_distribution_isnt_supported_yet_and_what_to_install() {
    let err = plan_on(Dependency::Virtualbox, &BARE_LINUX, None).err().unwrap().to_string();
    assert_eq!(err, "This distribution isn't supported by the guided setup yet (it has neither apt nor dnf): install VirtualBox yourself, then re-check.");
}

#[test]
fn dependencies_use_lowercase_names() {
    assert_eq!(serde_json::to_string(&Dependency::Azurecli).unwrap(), "\"azurecli\"");
    assert_eq!(serde_json::from_str::<Dependency>("\"wsl\"").unwrap(), Dependency::Wsl);
    assert_eq!(serde_json::to_string(&Dependency::Hyperv).unwrap(), "\"hyperv\"");
    assert_eq!(serde_json::to_string(&Dependency::SessionManagerPlugin).unwrap(), "\"session-manager-plugin\"");
}

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use isothrum_runner::fake::{FakeProcesses, Reply};

use crate::runtime::providers::testing::fake;
use crate::testing::test_app::{Sink, TestApp};

/// A dependency this OS doesn't install (on macOS without Homebrew, none does).
fn not_here() -> Dependency {
    if isothrum_runner::this_host() == HostOs::Windows { Dependency::Utm } else { Dependency::Wsl }
}

/// What the package manager lists installed (Linux: dpkg's `dpkg-query`, rpm's `rpm -qa`):
/// `terraform` once `installed` is set, beside a package of no tool's.
fn listed(call: &isothrum_runner::fake::Call, installed: bool) -> Option<Reply> {
    let terraform = if installed { "terraform\n" } else { "" };
    match call.program.as_str() {
        "dpkg-query" => Some(Reply::ok(&format!("ii \tbash\n{}", if installed { "ii \tterraform\n" } else { "" }))),
        "rpm" => Some(Reply::ok(&format!("bash\n{terraform}"))),
        _ => None,
    }
}

/// Scripted tools for an install of Terraform: `terraform version` answers, and the package
/// manager lists it, once `installed` is set, and the install step (whichever package manager
/// runs it) sets it when `works`. The package manager's own `--version` (Linux's lookup of apt or
/// dnf) only answers.
fn terraform_tools(installed: Arc<AtomicBool>, works: bool) -> FakeProcesses {
    FakeProcesses::model(move |call| {
        if matches!(call.program.as_str(), "apt-get" | "dnf") && call.args == ["--version"] {
            return Reply::ok("apt 2.9.8 (amd64)");
        }
        if let Some(reply) = listed(call, installed.load(Ordering::Relaxed)) {
            return reply;
        }
        if call.program == "terraform" {
            return if installed.load(Ordering::Relaxed) { Reply::ok("Terraform v1.9.8") } else { Reply::fail(1, "terraform: not found") };
        }
        if !works {
            return Reply::fail(1, "E: Unable to locate package terraform");
        }
        installed.store(true, Ordering::Relaxed);
        Reply::ok("Setting up terraform (1.9.8-1) ...")
    })
}

#[tokio::test]
async fn a_dependency_this_os_does_not_install_is_refused_in_the_log_before_running_anything() {
    let t = TestApp::new();
    let tools = fake(FakeProcesses::script().build());
    let log = Sink::default();
    let err = install_dependency(tools.context(), t.dirs(), not_here(), as_lines(log.on_line())).await.unwrap_err();
    assert_eq!(log.lines(), [err.to_string()]);
    assert!(tools.calls().is_empty(), "{:?}", tools.calls());
    assert!(uninstall::installed_tools(tools.context(), t.dirs()).await.is_empty());
}

/// Regression: an install whose plan failed after it had installed the tool returned before
/// recording it, so Cleanup never listed the tool and its removal was refused as "not ours".
#[tokio::test]
async fn an_install_that_fails_after_adding_the_tool_still_records_it() {
    let installed = Arc::new(AtomicBool::new(false));
    let there = Arc::clone(&installed);
    let tools = fake(FakeProcesses::model(move |call| {
        if matches!(call.program.as_str(), "apt-get" | "dnf") && call.args == ["--version"] {
            return Reply::ok("apt 2.9.8 (amd64)");
        }
        if let Some(reply) = listed(call, there.load(Ordering::Relaxed)) {
            return reply;
        }
        if call.program == "terraform" {
            return if there.load(Ordering::Relaxed) { Reply::ok("Terraform v1.9.8") } else { Reply::fail(1, "terraform: not found") };
        }
        // The step installs it, then fails.
        there.store(true, Ordering::Relaxed);
        Reply::fail(1, "E: Sub-process /usr/bin/dpkg returned an error code (1)")
    }));
    let t = TestApp::on(tools.context().clone());
    if plan(tools.context(), Dependency::Terraform).await.is_err() {
        return; // nothing to install through on this host
    }
    install_dependency(tools.context(), t.dirs(), Dependency::Terraform, as_lines(Sink::default().on_line())).await.unwrap_err();
    let ours: Vec<_> = uninstall::installed_tools(tools.context(), t.dirs()).await.into_iter().map(|t| t.dependency).collect();
    assert_eq!(ours, [Dependency::Terraform], "what it added is Cyber CTF's to remove");
}

#[tokio::test]
async fn an_install_streams_its_steps_and_records_a_tool_it_added() {
    let tools = fake(terraform_tools(Arc::new(AtomicBool::new(false)), true));
    let t = TestApp::on(tools.context().clone());
    let log = Sink::default();
    let steps = match plan(tools.context(), Dependency::Terraform).await {
        Ok(steps) => steps,
        // A host with nothing to install through (macOS without Homebrew, Linux without apt or
        // dnf): the install is refused as its plan is, before anything runs.
        Err(refused) => {
            let err = install_dependency(tools.context(), t.dirs(), Dependency::Terraform, as_lines(log.on_line())).await.unwrap_err();
            assert_eq!(err.to_string(), refused.to_string());
            assert!(tools.calls().is_empty(), "{:?}", tools.calls());
            return;
        }
    };
    install_dependency(tools.context(), t.dirs(), Dependency::Terraform, as_lines(log.on_line())).await.unwrap();
    let lines = log.lines();
    // What the step asks of the player first (Linux's pkexec: the system's password window),
    // then its command.
    let mut first: Vec<String> = steps[0].interactions.iter().map(crate::machine::tools::steps::asks_said).collect();
    first.push(crate::machine::tools::steps::step_said(&steps[0]));
    assert!(lines.starts_with(&first), "{first:?} first: {lines:?}");
    assert!(lines.contains(&"Setting up terraform (1.9.8-1) ...".to_string()), "{lines:?}");
    assert_eq!(lines.last().map(String::as_str), Some("Done. Re-checking this machine…"));
    // The step ran as planned, its program and arguments compared as they are: a call's line
    // quotes an argument with a space (Linux's `pkexec env sh -c <script>`), so the plan's words
    // joined by spaces are no part of it.
    assert!(tools.calls().iter().any(|c| c.program == steps[0].program && c.args == steps[0].args), "{:?}", tools.calls());
    let ours: Vec<_> = uninstall::installed_tools(tools.context(), t.dirs()).await.into_iter().map(|t| t.dependency).collect();
    assert_eq!(ours, [Dependency::Terraform]);

    // Cleanup removes it, then forgets it: a second removal is refused.
    let log = Sink::default();
    uninstall::uninstall_dependency(tools.context(), t.dirs(), Dependency::Terraform, log.on_line()).await.unwrap();
    assert_eq!(log.lines().last().map(String::as_str), Some("Removed."));
    assert!(uninstall::installed_tools(tools.context(), t.dirs()).await.is_empty());
    let err = uninstall::uninstall_dependency(tools.context(), t.dirs(), Dependency::Terraform, Sink::default().on_line()).await.unwrap_err();
    assert_eq!(err.to_string(), "Cyber CTF didn't install this tool, so it won't remove it.");
}

/// A Terraform install on `tools`, where this machine has a way to install it: the app and its
/// tools; else none (the test has nothing to check here).
async fn terraform_on(tools: FakeProcesses) -> Option<(TestApp, crate::runtime::providers::testing::Faked)> {
    plan(&crate::testing::context(), Dependency::Terraform).await.ok()?;
    Some((TestApp::new(), fake(tools)))
}

#[tokio::test]
async fn a_tool_that_was_already_there_is_never_recorded() {
    let Some((t, tools)) = terraform_on(terraform_tools(Arc::new(AtomicBool::new(true)), true)).await else { return };
    install_dependency(tools.context(), t.dirs(), Dependency::Terraform, as_lines(Sink::default().on_line())).await.unwrap();
    assert!(uninstall::installed_tools(tools.context(), t.dirs()).await.is_empty());
}

#[tokio::test]
async fn a_tool_not_found_yet_counts_once_a_later_check_finds_it() {
    if plan(&crate::testing::context(), Dependency::Terraform).await.is_err() {
        return;
    }
    let t = TestApp::new();
    let present = Arc::new(AtomicBool::new(false));
    // The step "works" but the tool isn't on PATH yet (an installer left open).
    let probe = present.clone();
    let tools = fake(FakeProcesses::model(move |call| {
        let found = probe.load(Ordering::Relaxed);
        if let Some(reply) = listed(call, found) {
            return reply;
        }
        if call.program == "terraform" && !found { Reply::fail(1, "not found") } else { Reply::ok("") }
    }));
    install_dependency(tools.context(), t.dirs(), Dependency::Terraform, as_lines(Sink::default().on_line())).await.unwrap();
    assert!(uninstall::installed_tools(tools.context(), t.dirs()).await.is_empty(), "pending, not shown");
    present.store(true, Ordering::Relaxed);
    let ours: Vec<_> = uninstall::installed_tools(tools.context(), t.dirs()).await.into_iter().map(|t| t.dependency).collect();
    // Where the tool is a package (Linux), the package manager says right away what an install
    // added: one it doesn't list then was not added, and a later one is someone else's.
    let whole = isothrum_machine::install::items(Dependency::Terraform, &tools.context().host().await)
        .contains(&isothrum_machine::install::Item::Tool(Dependency::Terraform));
    assert_eq!(ours, if whole { vec![Dependency::Terraform] } else { vec![] });
}

#[tokio::test]
async fn a_failed_install_says_so_and_records_nothing() {
    let Some((t, tools)) = terraform_on(terraform_tools(Arc::new(AtomicBool::new(false)), false)).await else { return };
    let log = Sink::default();
    let err = install_dependency(tools.context(), t.dirs(), Dependency::Terraform, as_lines(log.on_line())).await.unwrap_err();
    assert!(err.to_string().contains("exited with"), "{err}");
    assert!(log.lines().contains(&"E: Unable to locate package terraform".to_string()));
    assert!(!log.lines().iter().any(|l| l.starts_with("Done.")));
    assert!(uninstall::installed_tools(tools.context(), t.dirs()).await.is_empty());
}

#[tokio::test]
async fn an_invalid_plugin_is_refused_before_running_anything() {
    let err = install_vagrant_plugin(&crate::testing::context(), "rails".into(), |_| {}).await.unwrap_err();
    assert_eq!(err.to_string(), "invalid plugin name `rails`");
}

#[test]
fn a_root_step_prompts_unless_unattended_where_it_runs_as_root_or_through_sudo_n() {
    use isothrum_machine::install::Elevation;
    assert_eq!(super::elevation(), Elevation::Prompt, "the app prompts whoever runs it");
    crate::platform::elevation::set_unattended(true);
    let unattended = super::elevation();
    crate::platform::elevation::set_unattended(false);
    assert_eq!(unattended, Elevation::Unattended { root: crate::platform::elevation::is_root() });
}

#[test]
fn linux_installs_and_removals_are_isothrum_machines_said_in_the_players_words() {
    // isothrum-machine's root scripts, through pkexec; every plan's steps and refusals are tested there.
    for (dep, plan) in Dependency::ALL.into_iter().map(|d| (d, plan_on(d, &APT, Some("ada")))) {
        match dep {
            Dependency::Utm | Dependency::Wsl | Dependency::Hyperv => assert!(plan.is_err(), "{dep:?}"),
            // AWS ships it for Linux outside any repository: the player installs it from AWS's page.
            Dependency::SessionManagerPlugin => {
                assert!(plan.err().is_some_and(|e| e.to_string().contains("install it from AWS's page")), "{dep:?}");
            }
            _ => assert_eq!(plan.unwrap()[0].program, "pkexec", "{dep:?}"),
        }
    }
    let apt_only = plan_on(Dependency::Gcloud, &DNF, None).err().unwrap().to_string();
    assert_eq!(apt_only, "The guided setup installs Google Cloud CLI through apt only for now: install it yourself, then re-check.");
    let removal = uninstall::plan_on(Dependency::Vagrant, &DNF, &all_added(Dependency::Vagrant, &DNF), None).unwrap();
    assert!(removal[0].args.last().unwrap().ends_with("dnf remove -y vagrant"), "{removal:?}");
}

#[test]
fn a_plan_says_what_each_step_asks_of_the_player() {
    use isothrum_machine::install::Interaction;
    let docker = plan_on(Dependency::Docker, &WINDOWS, None).unwrap();
    // Docker Desktop shows Docker's agreement at its first start, for the player to accept there:
    // the install says so, and accepts nothing.
    assert!(docker[0].interactions.iter().any(|i| matches!(i, Interaction::VendorAgreement { .. })), "{:?}", docker[0].interactions);
    assert!(docker[0].args.iter().all(|a| !a.contains("accept")), "{:?}", docker[0].args);
    let terraform = plan_on(Dependency::Terraform, &WINDOWS, None).unwrap();
    assert!(terraform[0].interactions.is_empty(), "a portable zip asks nothing");
}
