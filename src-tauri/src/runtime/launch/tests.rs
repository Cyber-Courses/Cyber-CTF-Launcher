use super::local::{UTM_NOT_ALLOWED, check_utm};
use super::{Destination, LabRef, Placement, Provider, Runtime, budget_verdict, cloud_form, containers_run_on, low_memory_warning, per_machine_runs_on};
use super::{mask_sensitive, server, warn_if_low_memory};
use crate::runtime::lab::emulated_arches;
use crate::runtime::providers::testing::{Faked, fake};
use crate::runtime::recorded::Recorded;
use crate::runtime::start;
use crate::testing::test_app::TestApp;
use isothrum_machine::Arch;

async fn start_on_this_machine(
    (rt, t): (&crate::runtime::Context, &TestApp),
    id: &str,
    runtime: Runtime,
    provider: Option<Provider>,
    env: &[(String, String)],
) -> (crate::error::Result<()>, Vec<String>) {
    start_at((rt, t), id, runtime, &here(provider), env).await
}

/// This machine: on `provider`'s VMs, else containers on Docker.
fn here(provider: Option<Provider>) -> Placement {
    provider.map_or(Placement::Docker { engine: None, default_ports: false }, |provider| Placement::Vms { provider })
}

/// Saved host `host`, of the kind it is saved as: a server, or a cloud account (one VM there).
fn on_host(t: &TestApp, host: &str) -> Placement {
    let cloud = server::host_provider(&t.dirs(), host).unwrap().is_some_and(Provider::is_cloud);
    if cloud { Placement::Cloud { account: host.into(), form: crate::runtime::lab::CloudForm::OneVm } } else { Placement::Server { host: host.into() } }
}

/// A start of installed lab `id` at `to`, with the lines it logged.
async fn start_at(
    (rt, t): (&crate::runtime::Context, &TestApp),
    id: &str,
    runtime: Runtime,
    to: &Placement,
    env: &[(String, String)],
) -> (crate::error::Result<()>, Vec<String>) {
    let dir = t.data().join("labs").join(id);
    let mut log = Vec::new();
    let r = start((rt, &t.dirs()), LabRef { dir: &dir, id, runtime }, Destination::at(to), env, |l| log.push(l)).await;
    (r, log)
}

/// Tools with no QEMU emulator, whichever CPU it would be for; nothing else may run.
fn no_emulator() -> Faked {
    use isothrum_runner::fake::{FakeProcesses, Reply};
    fake(FakeProcesses::script().allow("qemu-system-x86_64", Reply::missing()).allow("qemu-system-aarch64", Reply::missing()).build())
}

/// A start in one VM per machine here, on `provider`.
fn per_machine_on(provider: Provider) -> Placement {
    Placement::Vms { provider }
}

#[tokio::test]
async fn a_lab_on_qemu_is_checked_for_its_emulator() {
    let t = TestApp::new();
    t.lab("ad", &[("isoloom.yml", VM_LAB), ("setup.sh", "true\n")]);
    let tools = no_emulator();
    let (r, _) = start_on_this_machine((tools.context(), &t), "ad", Runtime::Vm, Some(Provider::Qemu), &[]).await;
    // One of its machines is built for the other CPU, and its emulator is missing (or its
    // networks don't fit QEMU's two-VM links): refused before any VM is created.
    let err = r.unwrap_err().to_string();
    assert!(err.contains("qemu-system") || err.contains("can't run on QEMU"), "{err}");
}

async fn start_on(rt: &crate::runtime::Context, t: &TestApp, id: &str, runtime: Runtime, host: &str) -> (crate::error::Result<()>, Vec<String>) {
    start_at((rt, t), id, runtime, &on_host(t, host), &[]).await
}

// Cloud VM labs (cloud-vm, cloud-docker) now launch through the Isothrum runner (`Deployment`),
// whose Terraform runs on the runner's own process port — not the launcher's faked `exec` — so
// their execution is covered by the runner crate and the opt-in `real_cloud_labs` harness, not
// here. The launcher's own cloud policy is unit-tested where it lives: the AWS budget verdict
// (`on_host::budget_verdict`), this machine's public IP said (`on_host::ip_unsure`), and the
// account-to-options mapping (`isothrum::cloud_runs` tests).

/// The resolvers' failures in the player's words; tests never reach the internet.
#[tokio::test]
async fn an_unsure_public_ip_is_said_as_the_launch_stops() {
    use isothrum_machine::net::PublicIpFailed;
    let ip = std::net::Ipv4Addr::new(93, 184, 216, 34);
    let err = super::ip_unsure(PublicIpFailed::Disagree(vec![("https://a".into(), ip), ("https://c".into(), std::net::Ipv4Addr::new(8, 8, 4, 4))])).to_string();
    assert!(err.starts_with("The services that tell Cyber CTF your public IP disagree (https://a: 93.184.216.34, https://c: 8.8.4.4)"), "{err}");
    let err = super::ip_unsure(PublicIpFailed::Unconfirmed(vec![("https://b".into(), "an unexpected answer".into())])).to_string();
    assert!(err.starts_with("Couldn't confirm your public IP") && err.ends_with("(https://b: an unexpected answer)"), "{err}");
    assert_eq!(super::public_ip(&crate::testing::context()).await.unwrap(), "203.0.113.7", "tests never reach the internet");
}

fn lab(spec: &str) -> crate::testing::TempDir {
    crate::runtime::test_support::write_lab(spec)
}

const CONTAINERS: &str = "version: 1\nname: t\nnetworks:\n  lab: { cidr: 10.30.0.0/24 }\nmachines:\n  web:\n    networks: { lab: 10 }\n    ports: { web: { port: 80, protocol: http } }\n    app: { image: nginx:1.27 }\nmessage: |\n  Open the web at {{ machines.web.addresses.lab }}.\n  Then look around.\n";

/// A VM lab that prepares: each machine installed by a script of the lab's (`setup.sh`).
const VM_LAB: &str = "version: 1\nname: t\nnetworks:\n  lab: { cidr: 10.30.0.0/24 }\nmachines:\n  a:\n    networks: { lab: 10 }\n    resources: { memory_mb: 1024 }\n    os: debian@12\n    app: { steps: [{ run: setup.sh }] }\n  b:\n    hardware: { arch: arm64 }\n    networks: { lab: 11 }\n    resources: { memory_mb: 2048 }\n    os: debian@12\n    app: { steps: [{ run: setup.sh }] }\n";

const VMS: &str = "version: 1\nname: t\nnetworks:\n  lab: { cidr: 10.30.0.0/24 }\nmachines:\n  a:\n    networks: { lab: 10 }\n    resources: { memory_mb: 1024 }\n    os: debian@12\n  b:\n    hardware: { arch: arm64 }\n    networks: { lab: 11 }\n    resources: { memory_mb: 2048 }\n    os: debian@12\n";

/// A lab with both forms: each machine has a container recipe (`app.image`) and the VM one
/// (`os`, `app.steps`), like `supplier-portal-api`. One machine is built for the other CPU
/// whatever this host is, so QEMU's emulator check always has something to check (as `VM_LAB`).
const BOTH_FORMS: &str = "version: 1\nname: t\nnetworks:\n  lab: { cidr: 10.30.0.0/24 }\nmachines:\n  web:\n    os: debian@12\n    networks: { lab: 10 }\n    ports: { web: { port: 80, protocol: http } }\n    resources: { memory_mb: 1024 }\n    app: { image: nginx:1.27, steps: [{ run: setup.sh }] }\n  db:\n    os: debian@12\n    hardware: { arch: arm64 }\n    networks: { lab: 11 }\n    resources: { memory_mb: 1024 }\n    app: { image: mysql:8.0, steps: [{ run: setup.sh }] }\n";

#[tokio::test]
async fn a_container_lab_started_as_vms_takes_the_vm_path_and_every_operation_follows() {
    use crate::runtime::lab::vagrant_dir;
    use crate::runtime::test_support::record_run;
    let t = TestApp::new();
    let dir = t.lab("both", &[("isoloom.yml", BOTH_FORMS), ("setup.sh", "true\n")]);
    // QEMU with no emulator for the other CPU: the start stops at the emulator check, after the
    // VM form's files are generated, before any VM is created.
    let tools = no_emulator();
    let (r, _) = start_at((tools.context(), &t), "both", Runtime::Docker, &per_machine_on(Provider::Qemu), &[]).await;
    let err = r.unwrap_err().to_string();
    assert!(err.contains("qemu-system"), "{err}");
    // The vagrant target's files (one VM per machine); nothing ran, so nothing is recorded: the
    // lab still reads as the container lab it is.
    assert!(vagrant_dir(&dir).join("Vagrantfile").is_file(), "the vagrant target was generated");
    assert_eq!(Recorded::of(&t.dirs(), "both").await.unwrap().form(Runtime::Docker), Runtime::Docker);
    // Once the runner records its run in the vagrant target's folder, the webview keeps calling
    // the lab a container lab: here it is a VM lab.
    record_run(t.data(), "both", None, "vagrant", "ready");
    assert_eq!(Recorded::of(&t.dirs(), "both").await.unwrap().form(Runtime::Docker), Runtime::Vm);
    assert_eq!(crate::runtime::runtime_here(&t.dirs(), "both", false).await, Some(Runtime::Vm));
    assert_eq!(crate::runtime::primary_url(&t.dirs(), &dir, "both", Runtime::Docker).await, None, "a VM lab has no loopback URL");
    // Taken down, it is a container lab again.
    record_run(t.data(), "both", None, "vagrant", "absent");
    assert_eq!(Recorded::of(&t.dirs(), "both").await.unwrap().form(Runtime::Docker), Runtime::Docker);
}

#[tokio::test]
async fn one_vm_per_machine_is_refused_on_a_server() {
    let (t, tools) = TestApp::running_nothing();
    let dir = t.lab("both", &[("isoloom.yml", BOTH_FORMS), ("setup.sh", "true\n")]);
    t.host("pve1", "proxmox", serde_json::json!({}));
    // A server's id sent as a cloud account's, one VM per machine there: refused, never run.
    let to = Placement::Cloud { account: "pve1".into(), form: crate::runtime::lab::CloudForm::VmPerMachine };
    let err = start((tools.context(), &t.dirs()), LabRef { dir: &dir, id: "both", runtime: Runtime::Docker }, Destination::at(&to), &[], |_| {})
        .await
        .unwrap_err()
        .to_string();
    assert_eq!(err, super::PER_MACHINE_NOT_ON_SERVERS);
    assert!(tools.calls().is_empty() && Recorded::of(&t.dirs(), "both").await.unwrap().record().is_none(), "{:?}", tools.calls());
}

/// One VM per machine on UTM: Isoloom takes the lab there (Debian 12 has a UTM box), and the
/// start opens UTM, hidden, before Vagrant drives it; a Mac without UTM stops there, saying so.
#[tokio::test]
async fn one_vm_per_machine_on_utm_opens_utm_first() {
    let t = TestApp::new();
    t.lab("both", &[("isoloom.yml", BOTH_FORMS), ("setup.sh", "true\n")]);
    let tools = std::sync::Arc::new(isothrum_runner::fake::FakeProcesses::model(|_| isothrum_runner::fake::Reply::missing()));
    let mac = crate::runtime::providers::testing::host_on(isothrum_machine::HostOs::Macos, Arch::Arm64, None);
    let machine = crate::runtime::providers::testing::context_on(std::sync::Arc::<isothrum_runner::fake::FakeProcesses>::clone(&tools), mac);
    let (r, _) = start_at((&machine, &t), "both", Runtime::Docker, &per_machine_on(Provider::Utm), &[]).await;
    let err = r.unwrap_err();
    assert!(matches!(err, crate::error::Error::ToolMissing { tool: "UTM" }), "{err}");
    let opened = tools.calls().iter().any(|c| c.program == "open" && c.args.starts_with(&["-g".to_owned(), "-j".to_owned(), "-a".to_owned()]));
    assert!(opened, "UTM opened hidden, in the background");
}

#[test]
fn a_container_labs_containers_run_on_every_cloud_and_on_no_server() {
    for cloud in Provider::CLOUDS {
        assert!(containers_run_on(Some(cloud)).is_ok(), "{cloud:?}");
    }
    for server in [Some(Provider::Proxmox), Some(Provider::VmwareEsxi), None] {
        assert_eq!(containers_run_on(server).unwrap_err().to_string(), super::CONTAINERS_NOT_ON_SERVERS, "{server:?}");
    }
}

#[test]
fn one_vm_per_machine_runs_on_every_cloud_and_on_no_server() {
    // One VM per machine is cloud-vm on any cloud account (which clouds a lab's module is written
    // for is its run options', `lab::run_options`, which the picker offers); never on a server.
    for cloud in [Provider::Aws, Provider::Azure, Provider::Gcp, Provider::DigitalOcean, Provider::Linode, Provider::Oci] {
        assert!(per_machine_runs_on(Some(cloud)).is_ok(), "{cloud:?}");
    }
    for server in [Some(Provider::Proxmox), Some(Provider::VmwareEsxi), None] {
        assert_eq!(per_machine_runs_on(server).unwrap_err().to_string(), super::PER_MACHINE_NOT_ON_SERVERS, "{server:?}");
    }
}

#[test]
fn the_cloud_form_sets_the_runtime() {
    // A container lab's module is the form picked: one VM per machine (cloud-vm), its containers
    // on one cloud VM (cloud-docker) or on the cloud's container service (cloud-container). A VM
    // lab is cloud-vm whatever the pick says.
    use crate::runtime::lab::CloudForm;
    for form in CloudForm::ALL {
        assert_eq!(cloud_form(Runtime::Docker, form), form);
        assert_eq!(cloud_form(Runtime::Vm, form), CloudForm::VmPerMachine);
    }
}

#[test]
fn an_aws_budget_blocks_only_when_it_is_known_to_be_over() {
    let mut lines = Vec::new();
    assert!(budget_verdict(server::BudgetCheck::Ok, &mut |l| lines.push(l)).is_ok());
    let err = budget_verdict(server::BudgetCheck::Over(51.5, 50.0), &mut |l| lines.push(l)).unwrap_err().to_string();
    assert!(err.contains("$51.50 of $50.00"), "{err}");
    assert_eq!(lines, Vec::<String>::new());
    assert!(budget_verdict(server::BudgetCheck::Unverifiable("Cost Explorer is off.".into()), &mut |l| lines.push(l)).is_ok());
    assert_eq!(lines, ["Monthly budget not checked: Cost Explorer is off. Launching anyway; the lab still auto-stops."]);
}

#[test]
fn memory_is_a_warning_only_when_the_lab_needs_more_than_is_free() {
    assert_eq!(low_memory_warning(4096, 0), None, "unknown free memory");
    assert_eq!(low_memory_warning(2048, 4096), None);
    assert!(low_memory_warning(8192, 4096).unwrap().contains("about 8192 MB, but only ~4096 MB"));
    // The real probe: it never fails, it only may warn.
    let dir = lab(VMS);
    let spec = crate::runtime::lab::load(&dir).unwrap();
    warn_if_low_memory(&spec, &mut |_l| {});
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn qemu_emulates_only_the_vms_built_for_another_cpu() {
    let dir = lab(VMS);
    let spec = crate::runtime::lab::load(&dir).unwrap();
    assert_eq!(emulated_arches(&spec, Arch::Amd64), [Arch::Arm64]);
    assert_eq!(emulated_arches(&spec, Arch::Arm64), [Arch::Amd64]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_lab_without_vms_needs_no_emulator() {
    let dir = lab(CONTAINERS);
    let spec = crate::runtime::lab::load(&dir).unwrap();
    for host in isothrum_machine::host::ALL_ARCHES {
        assert!(emulated_arches(&spec, host).is_empty(), "{host:?}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn a_start_refused_for_a_lab_still_up_elsewhere_changes_nothing() {
    // Regression: starting a lab here (or on another host) dropped the marker naming the host
    // its run was still up on, so Stop, the expiry reaper and removing that host all lost it,
    // and a cloud lab kept billing. Only the launcher's own Terraform states were asked, never
    // the runner's record. Refused before anything ran: the record (the way to stop it there)
    // stays, no tool is touched, and the error is a refusal, not a failed deploy.
    let (t, tools) = TestApp::running_nothing();
    t.lab("web", &[("isoloom.yml", CONTAINERS)]);
    t.host("aws1", "aws", serde_json::json!({ "useCliCreds": true }));
    crate::runtime::test_support::record_run(t.data(), "web", Some("aws1"), "cloud-docker", "ready");
    let (r, log) = start_on_this_machine((tools.context(), &t), "web", Runtime::Docker, None, &[]).await;
    let err = r.unwrap_err();
    assert!(err.is_refusal(), "{err}");
    assert_eq!(err.to_string(), "This lab is still running on Host aws1. Stop it there, then try again.");
    assert_eq!(Recorded::of(&t.dirs(), "web").await.unwrap().host(), Some("aws1"));
    assert!(tools.calls().is_empty() && log.is_empty(), "{:?} {log:?}", tools.calls());
    // The same for another host; its own host again is not "elsewhere".
    let (r, _) = start_on(tools.context(), &t, "web", Runtime::Docker, "pve1").await;
    assert!(r.unwrap_err().is_refusal());
    // Up here (VMs the runner started on this machine): a start on a server is refused too.
    crate::runtime::test_support::record_run(t.data(), "web", None, "vagrant", "ready");
    let (r, _) = start_on(tools.context(), &t, "web", Runtime::Docker, "aws1").await;
    assert_eq!(r.unwrap_err().code(), crate::error::Code::LabRunningHere);
    assert!(tools.calls().is_empty(), "{:?}", tools.calls());
}

/// UTM on a Mac whose tools answer `osascript`'s ask for UTM's machines with `answers`, one
/// after the other (the last one kept): what `check_utm` says, and what it logged.
async fn utm_answering(answers: Vec<isothrum_runner::fake::Reply>) -> (crate::error::Result<()>, Vec<String>) {
    use isothrum_runner::fake::{FakeProcesses, Reply};
    let asked = std::sync::atomic::AtomicUsize::new(0);
    let tools = FakeProcesses::model(move |call| match call.program.as_str() {
        "osascript" => {
            let n = asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            answers[n.min(answers.len() - 1)].clone()
        }
        _ => Reply::ok(""),
    });
    let mac = crate::runtime::providers::testing::host_on(isothrum_machine::HostOs::Macos, Arch::Arm64, None);
    let machine = crate::runtime::providers::testing::context_on(std::sync::Arc::new(tools), mac);
    let mut lines = Vec::new();
    let r = check_utm(&machine, &mut |l| lines.push(l)).await;
    (r, lines)
}

/// macOS refusing this app Apple events to UTM (no wait fixes it) is said with its way out, at
/// once.
#[tokio::test]
async fn an_automation_refusal_is_told_apart_from_a_utm_still_opening() {
    use isothrum_runner::fake::Reply;
    let (r, lines) = utm_answering(vec![Reply::fail(1, "54:63: execution error: Not authorized to send Apple events to UTM. (-1743)")]).await;
    assert_eq!(r.unwrap_err().to_string(), UTM_NOT_ALLOWED);
    assert!(lines.is_empty(), "{lines:?}");
    assert!(UTM_NOT_ALLOWED.contains("Automation"));
}

/// A UTM that answers but isn't ready for commands yet (-2700, as it refused a VM import after
/// answering its name) is waited for like one still opening: the start goes on once it is.
#[tokio::test]
async fn a_utm_not_ready_for_commands_is_waited_for() {
    use isothrum_runner::fake::Reply;
    let not_ready = Reply::fail(1, "execution error: UTM got an error: UTM is not ready to accept commands. (-2700)");
    let (r, lines) = utm_answering(vec![not_ready, Reply::ok("")]).await;
    r.unwrap();
    assert_eq!(lines, [crate::runtime::deploy_log::OPENING_UTM]);
}

/// The real UTM, opened cold: run by hand before a release with UTM quit (`osascript -e 'tell
/// application "UTM" to quit'`), so the wait covers its launch.
#[tokio::test]
#[ignore = "opens the real UTM (macOS, UTM installed)"]
async fn utm_is_opened_and_answers_before_a_vm_starts() {
    let mut lines = Vec::new();
    check_utm(&crate::testing::context(), &mut |l| lines.push(l)).await.unwrap();
    println!("said: {lines:?}");
}

#[tokio::test]
async fn the_policy_refuses_a_start_it_turns_off_before_anything_runs() {
    use crate::error::Code;
    use crate::platform::policy::{Key, Override};
    let (t, tools) = TestApp::running_nothing();
    t.lab("priv", &[("isoloom.yml", crate::runtime::test_support::PRIVILEGED_LAB)]);
    let aws = t.host("aws1", "aws", serde_json::json!({ "useCliCreds": true }));
    let refused = |r: crate::error::Result<()>, setting: &str| {
        let err = r.unwrap_err();
        assert_eq!(err.code(), Code::TurnedOffByPolicy { setting: setting.into() }, "{err}");
    };
    {
        let _policy = Override::with(&[Key::RefusePrivilegedLabs]);
        refused(start_on_this_machine((tools.context(), &t), "priv", Runtime::Docker, None, &[]).await.0, "RefusePrivilegedLabs");
    }
    {
        let _policy = Override::with(&[Key::DisableCloudLaunches]);
        refused(start_on(tools.context(), &t, "priv", Runtime::Docker, &aws).await.0, "DisableCloudLaunches");
        // A cloud-services lab always runs on a cloud account.
        refused(start_on_this_machine((tools.context(), &t), "priv", Runtime::Cloud, None, &[]).await.0, "DisableCloudLaunches");
    }
    assert!(tools.calls().is_empty(), "{:?}", tools.calls());
}

/// An app with a Proxmox server `pve` and an AWS account `aws1` saved.
fn with_a_server_and_an_account() -> TestApp {
    let t = TestApp::new();
    t.host("aws1", "aws", serde_json::json!({ "useCliCreds": true }));
    t.host("pve", "proxmox", serde_json::json!({}));
    t
}

/// A start here, on the current Docker context and free ports.
fn docker() -> Placement {
    Placement::Docker { engine: None, default_ports: false }
}

/// A start on saved server `host`.
fn server(host: &str) -> Placement {
    Placement::Server { host: host.into() }
}

/// A start on cloud account `account`, in `form`.
fn cloud(account: &str, form: crate::runtime::lab::CloudForm) -> Placement {
    Placement::Cloud { account: account.into(), form }
}

#[test]
fn a_start_with_nowhere_to_run_is_refused_by_its_code_before_anything_is_downloaded() {
    use crate::runtime::lab::CloudForm::{OneVm, Service, VmPerMachine};
    let t = with_a_server_and_an_account();
    let dirs = t.dirs();
    let check = |runtime, to: Placement| super::check_destination(&dirs, runtime, &Destination::at(&to));
    let vms = |provider| Placement::Vms { provider };
    // Taken as it is: each kind runs the lab it fits.
    assert!(check(Runtime::Docker, docker()).is_ok());
    assert!(check(Runtime::Docker, vms(Provider::Virtualbox)).is_ok());
    assert!(check(Runtime::Vm, vms(Provider::Qemu)).is_ok());
    assert!(check(Runtime::Vm, server("pve")).is_ok());
    assert!(check(Runtime::Cloud, cloud("aws1", OneVm)).is_ok());
    assert!(check(Runtime::Docker, cloud("aws1", VmPerMachine)).is_ok());
    assert!(check(Runtime::Docker, cloud("aws1", OneVm)).is_ok());
    assert!(check(Runtime::Docker, cloud("aws1", Service)).is_ok());
}

#[test]
fn a_placement_the_lab_has_no_form_for_is_refused_by_its_code_as_it_is() {
    use crate::error::Code;
    use crate::platform::policy::{Key, Override};
    use crate::runtime::lab::CloudForm::{OneVm, VmPerMachine};
    let t = with_a_server_and_an_account();
    let dirs = t.dirs();
    let check = |runtime, to: Placement| super::check_destination(&dirs, runtime, &Destination::at(&to));
    // A cloud-services lab anywhere but a cloud account; a VM lab as containers.
    assert_eq!(check(Runtime::Cloud, docker()).unwrap_err().code(), Code::PickCloudAccount);
    assert_eq!(check(Runtime::Cloud, server("pve")).unwrap_err().code(), Code::PickCloudAccount);
    assert_eq!(check(Runtime::Vm, docker()).unwrap_err().code(), Code::NoHypervisor);
    // ESXi or Proxmox sent as a hypervisor here.
    assert!(check(Runtime::Vm, Placement::Vms { provider: Provider::Proxmox }).unwrap_err().to_string().contains("pick a server host"));
    // A server sent as a cloud account, for one VM per machine or containers on one VM; a
    // container lab on a server is its VM form there.
    assert_eq!(check(Runtime::Docker, cloud("pve", VmPerMachine)).unwrap_err().to_string(), super::PER_MACHINE_NOT_ON_SERVERS);
    assert_eq!(check(Runtime::Docker, cloud("pve", OneVm)).unwrap_err().to_string(), super::CONTAINERS_NOT_ON_SERVERS);
    assert!(check(Runtime::Docker, server("pve")).is_ok());
    // A cloud account sent as a server.
    assert_eq!(check(Runtime::Vm, server("aws1")).unwrap_err().to_string(), "this host is a cloud account, not a server");
    // A start on a cloud account under DisableCloudLaunches, which needs no spec.
    let _policy = Override::with(&[Key::DisableCloudLaunches]);
    assert_eq!(check(Runtime::Docker, cloud("aws1", OneVm)).unwrap_err().code(), Code::TurnedOffByPolicy { setting: "DisableCloudLaunches".into() });
    assert!(check(Runtime::Vm, server("pve")).is_ok());
}

#[test]
fn only_the_values_the_spec_marks_sensitive_are_masked_in_the_logs() {
    use crate::platform::redact::redact;
    let env = [("CTF_LAUNCH_TOKEN", "t0ken-masked-7f3a"), ("CTF_API_URL", "https://api.shown-7f3a.example"), ("CTF_FLAG_MAIN", "flag{masked-7f3a}")]
        .map(|(n, v)| (n.to_owned(), v.to_owned()));
    mask_sensitive(&env, &["CTF_API_URL".to_owned()]);
    let line = redact("token t0ken-masked-7f3a, flag flag{masked-7f3a}, api https://api.shown-7f3a.example");
    assert!(!line.contains("t0ken-masked-7f3a") && !line.contains("flag{masked-7f3a}"), "{line}");
    assert!(line.contains("https://api.shown-7f3a.example"), "a plain value stays readable: {line}");
}

/// A start of lab `id` (installed from `spec`) on saved host `host`, its runner home served on
/// tools that answer with nothing but the runner's key, which `ssh-keygen` writes: the
/// launcher's side runs to the end, whatever the runner then makes of the silent tools. The
/// lines it logged.
async fn start_served(
    (rt, t): (&crate::runtime::Context, &TestApp),
    id: &str,
    spec: &str,
    runtime: Runtime,
    host: &str,
) -> (crate::error::Result<()>, Vec<String>) {
    use isothrum_runner::fake::{FakeProcesses, Reply};
    t.lab(id, &[("isoloom.yml", spec), ("setup.sh", "true\n")]);
    let mut config = isothrum_runner::RunnerConfig::new(crate::runtime::paths::runner_home(&t.dirs()).unwrap());
    config.processes = std::sync::Arc::new(FakeProcesses::model(|call| {
        if call.program == "ssh-keygen"
            && let Some(at) = call.args.iter().position(|a| a == "-f")
        {
            let key = &call.args[at + 1];
            std::fs::write(key, "private").unwrap();
            std::fs::write(format!("{key}.pub"), "ssh-ed25519 AAAA runner").unwrap();
        }
        Reply::ok("")
    }));
    crate::testing::service::serve_home(config);
    start_on(rt, t, id, runtime, host).await
}

#[tokio::test]
async fn a_lab_on_a_cloud_account_says_where_it_is_billed_and_goes_to_the_runner() {
    let t = TestApp::new();
    t.host("aws1", "aws", serde_json::json!({ "useCliCreds": true }));
    let (_, log) = start_served((&t.context(), &t), "cl", CONTAINERS, Runtime::Docker, "aws1").await;
    assert!(log.iter().any(|l| l.contains("This lab runs in your AWS account and is billed there until you stop it.")), "{log:?}");
    assert!(t.data().join("labs/cl/.isoloom/cloud-docker/aws").is_dir(), "the account's module was generated");
}

#[tokio::test]
async fn a_lab_on_another_cloud_is_not_budget_checked() {
    let t = TestApp::new();
    t.host("az1", "azure", serde_json::json!({ "useCliCreds": true }));
    let (_, log) = start_served((&t.context(), &t), "az", CONTAINERS, Runtime::Docker, "az1").await;
    assert!(log.iter().any(|l| l.contains("This lab runs in your Azure account")), "{log:?}");
    assert!(!log.iter().any(|l| l.contains("budget")), "{log:?}");
}

#[tokio::test]
async fn a_lab_on_a_proxmox_server_goes_to_the_runner_with_its_node() {
    let t = TestApp::new();
    // At a closed local port: the bridge check (Proxmox's API) fails at once, never on the network.
    t.host("pve1", "proxmox", serde_json::json!({ "node": "pve", "host": "127.0.0.1", "port": 1 }));
    crate::runtime::server::secrets::set_secret("pve1", "pw").unwrap();
    // The launcher's own key, made before (its token setup's snippet upload signs in with it).
    let key = t.data().join("ssh").join("id_ed25519");
    std::fs::create_dir_all(key.parent().unwrap()).unwrap();
    std::fs::write(&key, "private").unwrap();
    std::fs::write(key.with_extension("pub"), "ssh-ed25519 AAAA launcher").unwrap();
    let (r, log) = start_served((&t.context(), &t), "pv", VM_LAB, Runtime::Vm, "pve1").await;
    assert!(log.iter().any(|l| l.contains("Host pve1")), "the run names its host from the start: {log:?}");
    let err = r.unwrap_err().to_string();
    assert!(err.starts_with("Couldn't check how this machine reaches the Proxmox lab network"), "{err}");
}

#[tokio::test]
async fn a_lab_on_an_esxi_server_goes_to_the_runner_through_vagrant() {
    let t = TestApp::new();
    t.host("esx1", "vmware_esxi", serde_json::json!({}));
    crate::runtime::server::secrets::set_secret("esx1", "pw").unwrap();
    let (_, log) = start_served((&t.context(), &t), "es", VM_LAB, Runtime::Vm, "esx1").await;
    assert!(log.iter().any(|l| l.contains("Host esx1")), "{log:?}");
    assert!(crate::runtime::lab::vagrant_dir(&t.data().join("labs/es")).join("Vagrantfile").is_file());
}
