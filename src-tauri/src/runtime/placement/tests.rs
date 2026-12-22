use super::*;
use crate::runtime::lab::{Refusal, RefusalCause};

use CloudForm::{OneVm, Service, VmPerMachine};
use Provider::{Aws, Gcp, Parallels, Proxmox, Qemu, Utm, Virtualbox, VmwareEsxi};

/// One way to start on `provider` (Isoloom's target isn't the rule's).
fn path(provider: Provider) -> RunPath {
    RunPath { provider: Some(provider), target: String::new(), variant: None }
}

/// The paths on each of `providers`.
fn paths(providers: &[Provider]) -> Vec<RunPath> {
    providers.iter().copied().map(path).collect()
}

/// A container lab with VM recipes too: containers here, its VMs on VirtualBox, UTM and QEMU,
/// one VM or one VM per machine on AWS (one VM only on GCP).
fn dual() -> RunOptions {
    RunOptions {
        docker: Some(RunPath { provider: None, target: String::new(), variant: None }),
        vms: paths(&[Virtualbox, Utm, Qemu]),
        cloud_docker: paths(&[Aws, Gcp]),
        cloud_vm: paths(&[Aws]),
        cloud_container: paths(&[Aws]),
        ..RunOptions::default()
    }
}

/// A VM lab: on VirtualBox and UTM here, on Proxmox (not ESXi), one VM per machine on AWS.
fn vms() -> RunOptions {
    RunOptions { vms: paths(&[Virtualbox, Utm]), servers: paths(&[Proxmox]), cloud_vm: paths(&[Aws]), ..RunOptions::default() }
}

/// A cloud-services lab on AWS.
fn cloud() -> RunOptions {
    RunOptions { cloud_services: paths(&[Aws]), ..RunOptions::default() }
}

/// Every saved host: a Proxmox server, an ESXi one, AWS and GCP accounts.
fn kind(id: &str) -> Option<Provider> {
    match id {
        "pve" => Some(Proxmox),
        "esx" => Some(VmwareEsxi),
        "aws1" => Some(Aws),
        "gcp1" => Some(Gcp),
        _ => None,
    }
}

/// Parallels (which runs neither lab's VMs), QEMU and UTM ready; OrbStack answering.
fn ready() -> Ready {
    Ready { hypervisors: vec![Parallels, Qemu, Utm], engines: vec![Engine::Orbstack] }
}

/// The rule's answer.
fn placed(runtime: Runtime, options: &RunOptions, ready: &Ready, choice: &Choice, saved: &Saved) -> Result<Placement> {
    choose((runtime, options), ready, choice, saved, |id| Ok(kind(id)))
}

fn docker(engine: Option<Engine>, default_ports: bool) -> Placement {
    Placement::Docker { engine, default_ports }
}

fn on(provider: Provider) -> Placement {
    Placement::Vms { provider }
}

fn server(host: &str) -> Placement {
    Placement::Server { host: host.into() }
}

fn account(account: &str, form: CloudForm) -> Placement {
    Placement::Cloud { account: account.into(), form }
}

fn choice() -> Choice {
    Choice::default()
}

fn host(id: &str) -> Choice {
    Choice { host: Some(id.into()), ..Choice::default() }
}

fn provider(p: Provider) -> Choice {
    Choice { provider: Some(p), ..Choice::default() }
}

/// Possibilities × readiness × choice × preference → placement: what the player picks always
/// wins, a saved preference fills what they didn't pick, and the rest is the first that Isoloom
/// allows and is ready here.
#[test]
fn the_choice_then_the_saved_preference_then_what_isoloom_allows_and_is_ready_decide() {
    let none = Saved::default();
    let likes = Saved {
        vm_provider: Some(Utm),
        docker_engine: Some(Engine::Orbstack),
        port_mode: Some(PortMode::Default),
        default_server: Some(("pve".into(), Proxmox)),
    };
    let per_machine = Choice { per_machine_vm: true, ..Choice::default() };
    let here = Choice { here: true, ..Choice::default() };
    let colima_random = Choice { engine: Some(Engine::Colima), default_ports: Some(false), ..Choice::default() };
    let nothing_ready = Ready::default();
    let parallels = Saved { vm_provider: Some(Parallels), ..Saved::default() };
    #[rustfmt::skip]
    let table: Vec<(&str, Runtime, RunOptions, Ready, Choice, &Saved, Placement)> = vec![
        // A container lab: containers here, on the current context, on free ports…
        ("container lab, nothing picked or saved", Runtime::Docker, dual(), ready(), choice(), &none, docker(None, false)),
        // …or on the saved engine (while it answers) and ports.
        ("container lab, saved engine and ports", Runtime::Docker, dual(), ready(), choice(), &likes, docker(Some(Engine::Orbstack), true)),
        ("container lab, saved engine not answering", Runtime::Docker, dual(), nothing_ready.clone(), choice(), &likes, docker(None, true)),
        ("container lab, engine and ports picked", Runtime::Docker, dual(), ready(), colima_random.clone(), &likes, docker(Some(Engine::Colima), false)),
        // Its VM form: the hypervisor picked, else the saved one, else the first ready that runs it.
        ("one VM per machine, hypervisor picked", Runtime::Docker, dual(), ready(), Choice { provider: Some(Virtualbox), per_machine_vm: true, ..Choice::default() }, &likes, on(Virtualbox)),
        ("one VM per machine, saved hypervisor", Runtime::Docker, dual(), ready(), per_machine.clone(), &likes, on(Utm)),
        ("one VM per machine, first ready", Runtime::Docker, dual(), ready(), per_machine.clone(), &none, on(Qemu)),
        // Never containers on a server; cloud forms on an account.
        ("container lab on an account", Runtime::Docker, dual(), ready(), host("aws1"), &likes, account("aws1", OneVm)),
        ("container lab per machine on an account", Runtime::Docker, dual(), ready(), Choice { host: Some("aws1".into()), per_machine_vm: true, ..Choice::default() }, &none, account("aws1", VmPerMachine)),
        // A VM lab: the saved hypervisor when ready and it runs the lab, else the first that does.
        ("VM lab, saved hypervisor ready", Runtime::Vm, vms(), ready(), choice(), &likes, on(Utm)),
        ("VM lab, saved hypervisor doesn't run it", Runtime::Vm, vms(), ready(), choice(), &parallels, on(Utm)),
        ("VM lab, picked hypervisor", Runtime::Vm, vms(), nothing_ready.clone(), provider(Virtualbox), &likes, on(Virtualbox)),
        // None ready here: the default server, unless this machine was picked.
        ("VM lab, nothing ready, default server", Runtime::Vm, vms(), nothing_ready.clone(), choice(), &likes, server("pve")),
        ("VM lab, server picked", Runtime::Vm, vms(), ready(), host("pve"), &likes, server("pve")),
        ("VM lab on an account", Runtime::Vm, vms(), ready(), host("aws1"), &likes, account("aws1", VmPerMachine)),
        ("container lab on an account's container service", Runtime::Docker, dual(), ready(), Choice { host: Some("aws1".into()), container_service: true, ..Choice::default() }, &none, account("aws1", Service)),
        // A VM lab and a cloud-services lab have one form there, whatever is picked.
        ("VM lab on an account's container service", Runtime::Vm, vms(), ready(), Choice { host: Some("aws1".into()), container_service: true, ..Choice::default() }, &none, account("aws1", VmPerMachine)),
        ("cloud lab on its account", Runtime::Cloud, cloud(), ready(), host("aws1"), &likes, account("aws1", VmPerMachine)),
        ("VM lab, this machine picked, saved hypervisor", Runtime::Vm, vms(), ready(), here.clone(), &likes, on(Utm)),
    ];
    for (case, runtime, options, ready, choice, saved, expected) in table {
        assert_eq!(placed(runtime, &options, &ready, &choice, saved).unwrap(), expected, "{case}");
    }
}

/// What Isoloom says the spec can't do, what isn't ready, and what the policy turns off are
/// refused with the codes a start says; nothing is ever picked in their place.
#[test]
fn what_the_spec_cant_do_or_isnt_ready_is_refused_never_replaced() {
    let none = Saved::default();
    let likes = Saved { default_server: Some(("pve".into(), Proxmox)), ..Saved::default() };
    let code = |r: Result<Placement>| r.unwrap_err().code();
    let said = |r: Result<Placement>| r.unwrap_err().to_string();
    // No hypervisor ready that runs a VM lab, and this machine picked (or no default server).
    let here = Choice { here: true, ..Choice::default() };
    assert_eq!(code(placed(Runtime::Vm, &vms(), &Ready::default(), &here, &likes)), Code::NoHypervisor);
    assert_eq!(code(placed(Runtime::Vm, &vms(), &Ready { hypervisors: vec![Parallels], ..Ready::default() }, &choice(), &none)), Code::NoHypervisor);
    let per_machine = Choice { per_machine_vm: true, ..Choice::default() };
    assert_eq!(code(placed(Runtime::Docker, &dual(), &Ready::default(), &per_machine, &none)), Code::NoHypervisor);
    // A cloud-services lab with no account picked; a cloud picked as a hypervisor.
    assert_eq!(code(placed(Runtime::Cloud, &cloud(), &ready(), &choice(), &likes)), Code::PickCloudAccount);
    assert_eq!(code(placed(Runtime::Vm, &vms(), &ready(), &provider(Aws), &none)), Code::PickCloudAccount);
    // A server picked as a hypervisor here.
    assert!(said(placed(Runtime::Vm, &vms(), &ready(), &provider(Proxmox), &none)).contains("pick a server host"));
    // A container lab on a server Isoloom doesn't generate it for: refused, in its words.
    assert_eq!(said(placed(Runtime::Docker, &dual(), &ready(), &host("pve"), &none)), "This lab doesn't run as Proxmox.");
}

/// A container lab Isoloom generates for a server runs there as its VM form, one VM per machine,
/// whether containers or one VM per machine was asked for; never there unless picked.
#[test]
fn a_container_lab_runs_on_a_server_as_one_vm_per_machine() {
    let on_servers = RunOptions { servers: paths(&[Proxmox, VmwareEsxi]), ..dual() };
    let none = Saved::default();
    let on_pve = Placement::Server { host: "pve".into() };
    assert_eq!(placed(Runtime::Docker, &on_servers, &ready(), &host("pve"), &none).unwrap(), on_pve);
    let pve_per_machine = Choice { host: Some("pve".into()), per_machine_vm: true, ..Choice::default() };
    assert_eq!(placed(Runtime::Docker, &on_servers, &ready(), &pve_per_machine, &none).unwrap(), on_pve);
    let likes = Saved { default_server: Some(("pve".into(), Proxmox)), ..Saved::default() };
    assert!(matches!(placed(Runtime::Docker, &on_servers, &ready(), &Choice::default(), &likes).unwrap(), Placement::Docker { .. }));
}

/// What Isoloom doesn't generate, or the policy turns off, is refused in its words.
#[test]
fn a_form_isoloom_doesnt_generate_there_is_refused_in_its_words() {
    let none = Saved::default();
    let code = |r: Result<Placement>| r.unwrap_err().code();
    let said = |r: Result<Placement>| r.unwrap_err().to_string();
    // Forms Isoloom doesn't generate there: ESXi, a hypervisor or a cloud form it lacks.
    assert_eq!(said(placed(Runtime::Vm, &vms(), &ready(), &host("esx"), &none)), "This lab doesn't run as VMware ESXi.");
    assert_eq!(said(placed(Runtime::Vm, &vms(), &ready(), &provider(Qemu), &none)), "This lab doesn't run as QEMU.");
    let gcp_per_machine = Choice { host: Some("gcp1".into()), per_machine_vm: true, ..Choice::default() };
    assert!(said(placed(Runtime::Docker, &dual(), &ready(), &gcp_per_machine, &none)).starts_with("This lab doesn't run as one VM per machine on"));
    // Isoloom runs the container service on AWS alone so far.
    let gcp_service = Choice { host: Some("gcp1".into()), container_service: true, ..Choice::default() };
    assert!(
        said(placed(Runtime::Docker, &dual(), &ready(), &gcp_service, &none))
            .starts_with("This lab doesn't run as containers on the cloud's container service on")
    );
    // Isoloom's own reason, and the policy's code, when they refuse it.
    let refusing = RunOptions {
        refused: vec![
            Refusal { provider: Some(Qemu), target: String::new(), cause: RefusalCause::Isoloom { reason: "QEMU links a VM on one network only".into() } },
            Refusal { provider: Some(Aws), target: String::new(), cause: RefusalCause::Policy { setting: "DisableCloudLaunches".into() } },
        ],
        ..vms()
    };
    assert_eq!(said(placed(Runtime::Vm, &refusing, &ready(), &provider(Qemu), &none)), "This lab can't run as QEMU: QEMU links a VM on one network only.");
    // The launcher's own reason, as Isoloom's: a Windows lab on Proxmox.
    let on_pve = RunOptions {
        servers: Vec::new(),
        refused: vec![Refusal { provider: Some(Proxmox), target: "proxmox".into(), cause: RefusalCause::Launcher { reason: "no Windows template".into() } }],
        ..vms()
    };
    assert_eq!(said(placed(Runtime::Vm, &on_pve, &ready(), &host("pve"), &none)), "This lab can't run as Proxmox: no Windows template.");
    let no_clouds = RunOptions { cloud_vm: Vec::new(), ..refusing };
    assert_eq!(code(placed(Runtime::Vm, &no_clouds, &ready(), &host("aws1"), &none)), Code::TurnedOffByPolicy { setting: "DisableCloudLaunches".into() });
    // A container lab whose containers Isoloom doesn't generate.
    let vm_recipes_only = RunOptions { docker: None, ..dual() };
    assert_eq!(said(placed(Runtime::Docker, &vm_recipes_only, &ready(), &choice(), &none)), "This lab doesn't run as containers on this machine.");
    // A host that isn't saved.
    assert_eq!(said(placed(Runtime::Vm, &vms(), &ready(), &host("gone"), &none)), "that host is no longer set up in the launcher");
}

/// The webview reads the placement as it is sent: its kind, then its fields in camelCase.
#[test]
fn a_placement_reads_as_the_webview_writes_it() {
    let read = |json: serde_json::Value| serde_json::from_value::<Placement>(json).unwrap();
    assert_eq!(read(serde_json::json!({ "kind": "docker", "engine": "orbstack", "defaultPorts": true })), docker(Some(Engine::Orbstack), true));
    assert_eq!(read(serde_json::json!({ "kind": "vms", "provider": "utm" })), on(Utm));
    assert_eq!(read(serde_json::json!({ "kind": "server", "host": "pve" })), server("pve"));
    assert_eq!(read(serde_json::json!({ "kind": "cloud", "account": "aws1", "form": "vmPerMachine" })), account("aws1", VmPerMachine));
    assert_eq!(read(serde_json::json!({ "kind": "cloud", "account": "aws1", "form": "service" })), account("aws1", Service));
    let choice: Choice = serde_json::from_value(serde_json::json!({ "here": true, "perMachineVm": true, "defaultPorts": false })).unwrap();
    assert_eq!(choice, Choice { here: true, per_machine_vm: true, default_ports: Some(false), ..Choice::default() });
    let service: Choice = serde_json::from_value(serde_json::json!({ "host": "aws1", "containerService": true })).unwrap();
    assert_eq!(service, Choice { host: Some("aws1".into()), container_service: true, ..Choice::default() });
}

/// A placement already picked (a start the webview or the command line sent as it is) is
/// allowed only where the rule would put it: a server where Isoloom offers it, an account where
/// it generates for that cloud, each host as what it is; never moved elsewhere.
#[test]
fn a_placement_picked_already_is_allowed_only_where_the_rule_would_put_it() {
    let allowed = |runtime: Runtime, options: &RunOptions, placement: &Placement| super::allowed(runtime, options, placement, |id| Ok(kind(id)));
    let said = |r: Result<()>| r.unwrap_err().to_string();
    // A VM lab on a server: Proxmox it runs on, ESXi it doesn't, an account isn't a server.
    allowed(Runtime::Vm, &vms(), &server("pve")).unwrap();
    assert_eq!(said(allowed(Runtime::Vm, &vms(), &server("esx"))), "This lab doesn't run as VMware ESXi.");
    assert_eq!(said(allowed(Runtime::Vm, &vms(), &server("aws1"))), "this host is a cloud account, not a server");
    // In a cloud account: one VM per machine on AWS, none on GCP; a server isn't an account.
    allowed(Runtime::Vm, &vms(), &account("aws1", VmPerMachine)).unwrap();
    assert!(said(allowed(Runtime::Vm, &vms(), &account("gcp1", VmPerMachine))).starts_with("This lab doesn't run as one VM per machine on"));
    assert_eq!(said(allowed(Runtime::Vm, &vms(), &account("pve", OneVm))), "this host is a server, not a cloud account");
    // A container lab as one VM in an account.
    allowed(Runtime::Docker, &dual(), &account("gcp1", OneVm)).unwrap();
    // A container lab on the container service where Isoloom generates it (AWS), not elsewhere.
    allowed(Runtime::Docker, &dual(), &account("aws1", Service)).unwrap();
    assert!(
        said(allowed(Runtime::Docker, &dual(), &account("gcp1", Service)))
            .starts_with("This lab doesn't run as containers on the cloud's container service on")
    );
    // A cloud-services lab runs in an account, nowhere else.
    allowed(Runtime::Cloud, &cloud(), &account("aws1", OneVm)).unwrap();
    assert_eq!(allowed(Runtime::Cloud, &cloud(), &docker(None, false)).unwrap_err().code(), Code::PickCloudAccount);
    // A host since removed is said so, not taken for another.
    assert_eq!(said(allowed(Runtime::Vm, &vms(), &server("gone"))), "that host is no longer set up in the launcher");
    // Here: a VM lab's VMs on a hypervisor it runs on; never as containers.
    allowed(Runtime::Vm, &vms(), &on(Virtualbox)).unwrap();
    assert_eq!(allowed(Runtime::Vm, &vms(), &docker(None, false)).unwrap_err().code(), Code::NoHypervisor);
}
