//! The command line driven in-process, on the app's own test app and scripted tools (Isothrum's
//! `FakeProcesses` on the test's machine): every command's JSON shape and exit code, the confirmations, and the
//! guided setup run for real through its steps (installs answered by the fakes, none run).

use serde_json::{Value, json};

use super::Exit;
use isothrum_runner::fake::{FakeProcesses, Reply};

use crate::runtime::providers::testing::{docker_answers, fake};
use crate::testing::test_app::TestApp;

/// A container lab's spec.
const SPEC: &str = "version: 1\nname: web\nnetworks:\n  lab: { cidr: 10.30.0.0/24 }\nmachines:\n  web:\n    networks: { lab: 10 }\n    ports: { web: { port: 80, protocol: http } }\n    app: { image: nginx:1.27 }\n";

/// What a command line run said: its exit, its JSON lines (with `--json`) or its text, and stderr.
struct Ran {
    exit: Exit,
    lines: Vec<Value>,
    text: String,
    stderr: String,
}

impl Ran {
    /// The last JSON line: the result or the error.
    fn last(&self) -> &Value {
        self.lines.last().unwrap_or_else(|| panic!("no JSON line; stdout: {} stderr: {}", self.text, self.stderr))
    }

    /// The events' payloads.
    #[cfg(target_os = "linux")]
    fn events(&self) -> Vec<&Value> {
        self.lines.iter().filter(|l| l["type"] == "event").map(|l| &l["event"]).collect()
    }
}

/// Runs `cyberctf <args>` on `t`'s folders, off a terminal.
async fn cyberctf(t: &TestApp, args: &[&str]) -> Ran {
    run_cyberctf(t, args, false).await
}

/// Runs `cyberctf <args>` on `t`'s folders, on a terminal (`--yes` then still prompts to elevate).
async fn on_a_terminal(t: &TestApp, args: &[&str]) -> Ran {
    run_cyberctf(t, args, true).await
}

/// Runs `cyberctf <args>` on `t`'s folders and context, on a terminal or not (`tty`).
async fn run_cyberctf(t: &TestApp, args: &[&str], tty: bool) -> Ran {
    run_cyberctf_in(t, t.context(), args, tty).await
}

/// [`run_cyberctf`] through `context` (`runtime::Context`) rather than `t`'s.
async fn run_cyberctf_in(t: &TestApp, context: crate::runtime::Context, args: &[&str], tty: bool) -> Ran {
    let command_line = std::iter::once("cyberctf").chain(args.iter().copied()).map(std::ffi::OsString::from).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let exit = super::run(command_line, tty, Some((t.dirs(), context, t.account())), &mut out, &mut err).await;
    let text = String::from_utf8(out).unwrap();
    let lines =
        if args.contains(&"--json") { text.lines().map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{e}: {l}"))).collect() } else { Vec::new() };
    Ran { exit, lines, text, stderr: String::from_utf8(err).unwrap() }
}

#[tokio::test]
async fn the_version_is_a_versioned_json_result() {
    let t = TestApp::new();
    let ran = cyberctf(&t, &["version", "--json"]).await;
    assert_eq!(ran.exit, Exit::Ok);
    let last = ran.last();
    assert_eq!((&last["v"], &last["type"], &last["command"]), (&json!(1), &json!("result"), &json!("version")));
    assert_eq!(last["data"]["version"], env!("CARGO_PKG_VERSION"));
    assert!(last["data"]["isothrum"].is_string() && last["data"]["isoloom"].is_string());
    assert_eq!(cyberctf(&t, &["version"]).await.text.trim(), format!("cyberctf {}", env!("CARGO_PKG_VERSION")));
}

#[tokio::test]
async fn the_shells_completions_name_every_command() {
    let t = TestApp::new();
    for shell in ["bash", "zsh", "fish", "powershell"] {
        let ran = cyberctf(&t, &["completions", shell]).await;
        assert_eq!(ran.exit, Exit::Ok, "{shell}");
        for command in ["labs", "attack-box", "machine", "setup", "servers", "doctor"] {
            assert!(ran.text.contains(command), "{shell} completes {command}");
        }
    }
}

#[tokio::test]
async fn a_wrong_command_line_is_a_usage_error_said_in_json_too() {
    let t = TestApp::new();
    let ran = cyberctf(&t, &["labs", "fly"]).await;
    assert_eq!(ran.exit, Exit::Usage);
    assert!(ran.stderr.contains("fly"), "{}", ran.stderr);
    let ran = cyberctf(&t, &["labs", "fly", "--json"]).await;
    assert_eq!(ran.exit, Exit::Usage);
    assert_eq!((&ran.last()["type"], &ran.last()["exit"]), (&json!("error"), &json!(2)));
    assert_eq!(cyberctf(&t, &["--help"]).await.exit, Exit::Ok);
}

#[tokio::test]
async fn the_installed_labs_are_listed_with_how_each_runs() {
    let (t, _tools) = TestApp::running_nothing();
    let ran = cyberctf(&t, &["labs", "list", "--json"]).await;
    assert_eq!((ran.exit, &ran.last()["data"], &ran.last()["command"]), (Exit::Ok, &json!([]), &json!("labs.list")));
    t.lab("web", &[("isoloom.yml", SPEC)]);
    t.lab("ad", &[("isoloom.yml", "version: 1\nname: ad\nmachines:\n  dc: { os: windows-server@2022 }\n")]);
    let ran = cyberctf(&t, &["labs", "list", "--json"]).await;
    let labs = ran.last()["data"].as_array().unwrap().clone();
    let brief: Vec<(Value, Value, Value)> = labs.iter().map(|l| (l["id"].clone(), l["runtime"].clone(), l["running"].clone())).collect();
    assert_eq!(brief, [(json!("ad"), json!("VM"), json!(false)), (json!("web"), json!("DOCKER"), json!(false))]);
    assert_eq!(labs[1]["name"], "web");
    assert!(cyberctf(&t, &["labs", "list"]).await.text.contains("web"));
}

#[tokio::test]
async fn a_labs_details_mask_its_passwords_unless_asked() {
    use crate::runtime::attack_box::{self, Kind};
    let (t, _tools) = TestApp::running_nothing();
    let dir = t.lab("web", &[("isoloom.yml", SPEC)]);
    attack_box::add_for_test(&dir, Kind::Container { image: "kalilinux/kali-rolling" }, None);
    let password = crate::runtime::reads::box_sign_in(&t.dirs(), "web").unwrap().unwrap().password;
    let ran = cyberctf(&t, &["labs", "show", "web", "--json"]).await;
    assert_eq!(ran.exit, Exit::Ok, "{}", ran.text);
    let data = &ran.last()["data"];
    assert_eq!((&data["runtime"], &data["status"]["running"]), (&json!("DOCKER"), &json!(false)));
    assert_eq!(data["attackBox"], json!({ "user": attack_box::PLAYER, "password": "********" }));
    assert!(!ran.text.contains(&password));
    let shown = cyberctf(&t, &["labs", "show", "web", "--show-secrets", "--json"]).await;
    assert_eq!(shown.last()["data"]["attackBox"]["password"], password);
    assert!(!cyberctf(&t, &["labs", "show", "web"]).await.text.contains(&password), "the text masks it too");
}

#[tokio::test]
async fn an_operation_on_a_lab_that_isnt_installed_is_not_ready_and_a_bad_id_is_a_usage_error() {
    let (t, tools) = TestApp::running_nothing();
    let not_installed: [&[&str]; 4] = [
        &["labs", "stop", "gone", "--yes", "--json"],
        &["labs", "resume", "gone", "--runtime", "vm", "--json"],
        &["attack-box", "start", "gone", "--runtime", "docker", "--json"],
        &["attack-box", "stop", "gone", "--runtime", "cloud", "--json"],
    ];
    for args in not_installed {
        let ran = cyberctf(&t, args).await;
        assert_eq!(ran.exit, Exit::NotReady, "{args:?}: {:?}", ran.lines);
        assert_eq!(ran.last()["error"]["message"], "lab `gone` is not installed");
    }
    let ran = cyberctf(&t, &["labs", "status", "../x", "--runtime", "docker", "--json"]).await;
    assert_eq!((ran.exit, &ran.last()["error"]["message"]), (Exit::Usage, &json!("invalid lab id `../x`")));
    // Refused before the run service: an image that could reach a command line.
    t.lab("web", &[("isoloom.yml", SPEC)]);
    let ran = cyberctf(&t, &["attack-box", "start", "web", "--image", "x;y", "--json"]).await;
    assert_eq!((ran.exit, &ran.last()["error"]["message"]), (Exit::Usage, &json!("invalid attack-box image `x;y`")));
    assert!(tools.lines().is_empty(), "{:?}", tools.lines());
}

/// An installed lab's runtime is the one its spec declares: a cloud's services, containers when
/// every machine has a container form, else VMs, wherever the spec gives a machine its form.
#[test]
fn an_installed_labs_runtime_is_the_one_its_spec_declares() {
    let t = TestApp::new();
    let declared = |spec: &str| crate::runtime::lab::declared_runtime(&t.lab("l", &[("isoloom.yml", spec)]));
    let lab = |common: &str, machine: &str| {
        format!("version: 1\nname: l\nnetworks:\n  lab: {{ cidr: 10.30.0.0/24 }}\n{common}machines:\n  dc:\n    networks: {{ lab: 10 }}\n{machine}")
    };
    assert_eq!(declared("cloud: { provider: aws }\n"), crate::runtime::Runtime::Cloud);
    assert_eq!(declared(&lab("", "    os: windows-server@2022\n")), crate::runtime::Runtime::Vm);
    // Regression: machines whose system is in `common:` (GOAD-Light's) read as containers.
    assert_eq!(declared(&lab("common:\n  os: windows-server@2022\n", "")), crate::runtime::Runtime::Vm);
    assert_eq!(declared(&lab("", "    app: { image: nginx:1.27 }\n")), crate::runtime::Runtime::Docker);
    // One machine with no container form, one with no VM form: nothing runs the whole lab.
    let mixed = lab("", "    os: windows-server@2022\n  web:\n    networks: { lab: 11 }\n    app: { image: nginx:1.27 }\n");
    assert_eq!(declared(&mixed), crate::runtime::Runtime::Docker);
    assert_eq!(declared(""), crate::runtime::Runtime::Docker);
}

#[tokio::test]
async fn a_destructive_command_needs_yes_off_a_terminal() {
    let (t, _tools) = TestApp::running_nothing();
    let dir = t.lab("web", &[("isoloom.yml", SPEC)]);
    for args in [&["labs", "remove", "web", "--json"][..], &["labs", "stop", "web", "--json"], &["storage", "clean", "--json"]] {
        let ran = cyberctf(&t, args).await;
        assert_eq!(ran.exit, Exit::Usage, "{args:?}");
        assert!(ran.last()["error"]["message"].as_str().unwrap().ends_with("this needs --yes when not run on a terminal"), "{:?}", ran.last());
    }
    assert!(dir.is_dir(), "nothing removed");
    let ran = cyberctf(&t, &["labs", "remove", "web", "--yes", "--json"]).await;
    assert_eq!((ran.exit, &ran.last()["data"]["left"]), (Exit::Ok, &json!([])));
    assert!(!dir.exists());
}

#[tokio::test]
async fn a_lab_that_never_ran_has_an_empty_journal_and_nothing_to_follow() {
    let t = TestApp::new();
    let ran = cyberctf(&t, &["labs", "logs", "web", "--follow", "--json"]).await;
    assert_eq!(ran.exit, Exit::Ok);
    assert_eq!(ran.last()["data"], json!({ "lab": "web", "running": false, "operations": [] }));
    assert_eq!(cyberctf(&t, &["labs", "logs", "other"]).await.text.trim(), "no operation recorded");
    assert_eq!(cyberctf(&t, &["labs", "logs", "../x", "--json"]).await.exit, Exit::Usage, "not a lab id");
}

#[tokio::test]
async fn the_saved_servers_are_listed_and_a_default_needs_a_name() {
    let t = TestApp::new();
    t.host("pve", "proxmox", json!({}));
    let ran = cyberctf(&t, &["servers", "list", "--json"]).await;
    assert_eq!(ran.last()["data"]["hosts"][0]["id"], "pve");
    let ran = cyberctf(&t, &["servers", "set-default", "pve", "--json"]).await;
    assert_eq!(ran.exit, Exit::Ok, "{:?}", ran.lines);
    assert_eq!(cyberctf(&t, &["servers", "show", "pve", "--json"]).await.last()["data"]["default"], true);
    assert_eq!(cyberctf(&t, &["servers", "set-default", "--json"]).await.exit, Exit::Usage);
    assert_eq!(cyberctf(&t, &["servers", "show", "nope", "--json"]).await.exit, Exit::NotReady);
}

#[tokio::test]
async fn a_saved_server_is_removed_with_yes_the_default_cleared_and_the_launchers_key_shown() {
    let (t, tools) = TestApp::running_nothing();
    t.host("pve", "proxmox", json!({}));
    let ran = cyberctf(&t, &["servers", "set-default", "pve", "--json"]).await;
    assert_eq!(ran.exit, Exit::Ok);
    let cleared = cyberctf(&t, &["servers", "set-default", "--none", "--json"]).await;
    assert_eq!((cleared.exit, &cleared.last()["data"]), (Exit::Ok, &json!({ "default": null })));
    assert_eq!(cyberctf(&t, &["servers", "show", "pve", "--json"]).await.last()["data"]["default"], false);
    assert_eq!(cyberctf(&t, &["servers", "remove", "pve", "--json"]).await.exit, Exit::Usage, "needs --yes off a terminal");
    crate::runtime::server::secrets::use_test_file(t.data().join("secrets.json"));
    let removed = cyberctf(&t, &["servers", "remove", "pve", "--yes", "--json"]).await;
    assert_eq!((removed.exit, &removed.last()["data"]), (Exit::Ok, &json!({ "removed": "pve" })), "{:?}", removed.lines);
    assert_eq!(cyberctf(&t, &["servers", "list", "--json"]).await.last()["data"]["hosts"], json!([]));
    // The launcher's own key, made already: shown as it is, nothing run.
    let ssh = t.data().join("ssh");
    std::fs::create_dir_all(&ssh).unwrap();
    std::fs::write(ssh.join("id_ed25519"), "private").unwrap();
    std::fs::write(ssh.join("id_ed25519.pub"), "ssh-ed25519 AAAA cyberctf-launcher\n").unwrap();
    let key = cyberctf(&t, &["servers", "public-key"]).await;
    assert_eq!((key.exit, key.text.trim()), (Exit::Ok, "ssh-ed25519 AAAA cyberctf-launcher"));
    assert!(tools.lines().is_empty(), "{:?}", tools.lines());
}

#[tokio::test]
async fn what_is_stored_is_shown_and_a_clean_frees_nothing_when_nothing_is_stored() {
    let tools = fake(FakeProcesses::script().allow("docker image ls -q --no-trunc", Reply::ok("")).allow("vagrant box list", Reply::ok("")).build());
    let t = TestApp::on(tools.context().clone());
    let shown = cyberctf(&t, &["storage", "show", "--json"]).await;
    assert_eq!((shown.exit, &shown.last()["data"]), (Exit::Ok, &json!({ "images": [], "boxes": [] })));
    assert_eq!(cyberctf(&t, &["storage", "show"]).await.text.trim(), "Cyber CTF stores nothing here.");
    let cleaned = cyberctf(&t, &["storage", "clean", "--yes", "--json"]).await;
    assert_eq!((cleaned.exit, &cleaned.last()["data"]), (Exit::Ok, &json!({ "freed": 0 })));
}

#[tokio::test]
async fn the_cloud_clis_status_names_every_cloud_even_with_no_cli_answering() {
    let tools = fake(FakeProcesses::script().allow("aws", Reply::ok("")).allow("az", Reply::ok("")).allow("gcloud", Reply::ok("")).build());
    let t = TestApp::on(tools.context().clone());
    let ran = cyberctf(&t, &["cloud", "status", "--json"]).await;
    assert_eq!(ran.exit, Exit::Ok, "{:?}", ran.lines);
    let data = &ran.last()["data"];
    let clouds: Vec<&String> = data.as_object().unwrap().keys().collect();
    assert_eq!(clouds, ["aws", "azure", "gcp", "oci"]);
    assert!(data["aws"]["profiles"].is_array() && data["azure"]["subscriptions"].is_array(), "{data}");
}

#[tokio::test]
async fn an_installed_lab_that_never_ran_reads_as_not_running() {
    let (t, _tools) = TestApp::running_nothing();
    t.lab("web", &[("isoloom.yml", SPEC)]);
    let ran = cyberctf(&t, &["labs", "status", "web", "--runtime", "docker", "--json"]).await;
    assert_eq!(ran.exit, Exit::Ok, "{:?}", ran.lines);
    let data = &ran.last()["data"];
    assert_eq!((&data["id"], &data["runtime"], &data["status"]["running"], &data["check"]), (&json!("web"), &json!("DOCKER"), &json!(false), &Value::Null));
    assert_eq!(data["status"]["machines"], json!([]));
    assert_eq!(cyberctf(&t, &["labs", "status", "web", "--runtime", "docker"]).await.text.lines().next().map(|l| l.starts_with("web: ")), Some(true));
}

#[tokio::test]
async fn an_unknown_tool_is_a_usage_error_and_a_plugin_isnt_removed_alone() {
    let (t, tools) = TestApp::running_nothing();
    assert_eq!(cyberctf(&t, &["machine", "tools", "install", "nmap", "--yes", "--json"]).await.exit, Exit::Usage);
    assert_eq!(cyberctf(&t, &["machine", "tools", "remove", "plugin:vagrant-qemu", "--yes", "--json"]).await.exit, Exit::Usage);
    assert!(tools.lines().is_empty(), "{:?}", tools.lines());
}

#[tokio::test]
async fn the_machine_check_and_the_doctor_say_each_screen_in_json_and_as_text() {
    // A machine with none of the tools.
    let tools = fake(FakeProcesses::model(|_| Reply::missing()));
    let t = TestApp::on(tools.context().clone());
    let check = cyberctf(&t, &["machine", "check", "--json"]).await;
    assert_eq!((check.exit, &check.last()["data"]["docker"]["installed"]), (Exit::Ok, &json!(false)), "{:?}", check.lines);
    let said = cyberctf(&t, &["machine", "check"]).await.text;
    assert!(said.contains("docker: missing (not running)") && said.contains("vagrant: missing"), "{said}");
    assert!(said.contains("hypervisors ready: none"), "{said}");
    let doctor = cyberctf(&t, &["doctor", "--json"]).await;
    assert_eq!(doctor.exit, Exit::Ok, "{:?}", doctor.lines);
    let data = &doctor.last()["data"];
    assert_eq!((&data["account"]["loggedIn"], &data["labs"], &data["labsError"]), (&json!(false), &json!([]), &Value::Null), "{data}");
    assert_eq!(data["dataDir"], json!(t.data().display().to_string()));
    let report = cyberctf(&t, &["doctor"]).await.text;
    let lines: Vec<&str> = report.lines().collect();
    assert!(lines[0].starts_with("cyberctf ") && lines[1] == format!("data: {}", t.data().display()), "{report}");
    for line in ["account: signed out", "servers: 0 saved", "labs: 0 installed"] {
        assert!(lines.contains(&line), "{line} in {report}");
    }
}

#[tokio::test]
async fn the_tools_list_is_empty_until_cyber_ctf_installs_one_and_it_removes_only_its_own() {
    let (t, _tools) = TestApp::running_nothing();
    let listed = cyberctf(&t, &["machine", "tools", "list", "--json"]).await;
    assert_eq!((listed.exit, &listed.last()["data"]), (Exit::Ok, &json!([])), "{:?}", listed.lines);
    assert_eq!(cyberctf(&t, &["machine", "tools", "list"]).await.text.trim(), "Cyber CTF installed no tool here.");
    let removed = on_a_terminal(&t, &["machine", "tools", "remove", "docker", "--yes", "--json"]).await;
    assert_eq!(removed.exit, Exit::Failed, "{:?}", removed.lines);
    assert_eq!(removed.last()["error"]["message"], "Cyber CTF didn't install this tool, so it won't remove it.");
}

#[tokio::test]
async fn a_tool_install_asks_first_and_a_vagrant_plugin_installs_with_its_output_streamed() {
    // Vagrant installs the plugin; every other tool (the package managers the question looks at) is missing.
    let tools = fake(FakeProcesses::model(|call| {
        if call.program == "vagrant" && call.args.join(" ") == "plugin install vagrant-qemu" {
            Reply::ok("Installed the plugin 'vagrant-qemu (0.3.12)'!\n")
        } else {
            Reply::missing()
        }
    }));
    let t = TestApp::on(tools.context().clone());
    super::answer_next("no");
    let declined = on_a_terminal(&t, &["machine", "tools", "install", "docker", "--json"]).await;
    assert_eq!(declined.exit, Exit::Usage, "{:?}", declined.lines);
    assert!(format!("{}{}", declined.text, declined.stderr).contains("Install docker"), "{} {}", declined.text, declined.stderr);
    let ran = cyberctf(&t, &["machine", "tools", "install", "plugin:vagrant-qemu", "--yes", "--json"]).await;
    assert_eq!((ran.exit, &ran.last()["data"]), (Exit::Ok, &json!({ "tool": "plugin:vagrant-qemu", "change": "install" })), "{:?}", ran.lines);
    let said: Vec<&str> = ran.lines.iter().filter(|l| l["type"] == "event").filter_map(|l| l["event"]["line"].as_str()).collect();
    assert!(said.iter().any(|l| l.contains("Installed the plugin")), "{said:?}");
    assert!(tools.last("vagrant plugin install vagrant-qemu").is_some(), "{:?}", tools.lines());
    let text = cyberctf(&t, &["machine", "tools", "install", "plugin:vagrant-qemu", "--yes"]).await.text;
    assert!(text.contains("    Installed the plugin") && text.trim_end().ends_with("plugin:vagrant-qemu: done."), "{text}");
}

#[tokio::test]
async fn an_unknown_tool_and_a_plugins_removal_are_refused_before_anything_is_asked() {
    let (t, tools) = TestApp::running_nothing();
    for args in [["machine", "tools", "install", "nmap", "--json"], ["machine", "tools", "remove", "plugin:vagrant-qemu", "--json"]] {
        // On a terminal, without --yes: a question would be asked first.
        let ran = on_a_terminal(&t, &args).await;
        assert_eq!(ran.exit, Exit::Usage, "{args:?}: {:?}", ran.lines);
        assert!(!format!("{}{}", ran.text, ran.stderr).contains("[y/N]"), "refused before any question: {} {}", ran.text, ran.stderr);
    }
    assert!(tools.lines().is_empty(), "{:?}", tools.lines());
}

/// A bare Linux machine for the setup's tests: apt, nothing else, until a root step installs
/// Docker (it then answers as installed and running), or fails it when `install_fails`.
#[cfg(target_os = "linux")]
fn bare_linux(install_fails: bool) -> (crate::runtime::providers::testing::Faked, Installed) {
    use std::sync::atomic::Ordering;
    let installed = Installed::default();
    let docker = installed.clone();
    let tools = fake(FakeProcesses::model(move |call| {
        let line = call.args.join(" ");
        match call.program.as_str() {
            "apt" | "apt-get" | "dnf" => Reply::ok("apt 2.9.8 (amd64)\n"),
            "pkexec" | "sudo" if line.starts_with("-n true") => Reply::fail(1, "sudo: a password is required"),
            "pkexec" | "sudo" | "env" if line.contains("docker") => {
                if install_fails {
                    return Reply::fail(1, "E: Unable to locate package docker-ce");
                }
                docker.0.store(true, Ordering::Relaxed);
                Reply::ok("Setting up docker-ce (5:29.1.0) ...\n")
            }
            "docker" if docker.get() => crate::runtime::providers::testing::running_docker(&line),
            "id" | "getent" => Reply::ok("player : player docker\n"),
            _ => Reply::missing(),
        }
    }));
    (tools, installed)
}

/// Whether [`bare_linux`]'s Docker was installed.
#[cfg(target_os = "linux")]
#[derive(Clone, Default)]
struct Installed(std::sync::Arc<std::sync::atomic::AtomicBool>);

#[cfg(target_os = "linux")]
impl Installed {
    fn get(&self) -> bool {
        self.0.load(std::sync::atomic::Ordering::Relaxed)
    }
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn the_setups_plan_is_printed_and_nothing_runs_in_a_dry_run() {
    let (tools, installed) = bare_linux(false);
    let t = TestApp::on(tools.context().clone());
    let ran = cyberctf(&t, &["machine", "setup", "--for", "docker", "--dry-run", "--json"]).await;
    assert_eq!(ran.exit, Exit::Ok, "{:?}", ran.lines);
    let data = &ran.last()["data"];
    assert_eq!(data["ran"], false);
    let steps = data["plan"]["steps"].as_array().unwrap();
    assert_eq!((&steps[0]["item"], &steps[0]["kind"]), (&json!("docker"), &json!("install")), "{steps:?}");
    assert!(steps[0]["does"].as_str().unwrap().starts_with("would install "), "{steps:?}");
    assert!(!installed.get() && tools.last("pkexec").is_none(), "{:?}", tools.lines());
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_failing_setup_step_stops_the_setup_with_its_name_its_output_and_the_setups_id() {
    let (tools, installed) = bare_linux(true);
    let t = TestApp::on(tools.context().clone());
    let ran = cyberctf(&t, &["machine", "setup", "--for", "docker", "--json"]).await;
    assert_eq!(ran.exit, Exit::Usage, "off a terminal it needs --yes");
    assert!(!installed.get());
    // On a terminal with --yes: the prompts' elevation (pkexec), which the fakes answer.
    let tty = on_a_terminal(&t, &["machine", "setup", "--for", "docker", "--yes", "--json"]).await;
    assert_eq!(tty.exit, Exit::Failed, "{:?}", tty.lines);
    let error = &tty.last()["error"];
    let message = error["message"].as_str().unwrap();
    assert!(message.starts_with("step docker failed: "), "{message}");
    assert!(message.contains("E: Unable to locate package docker-ce"), "the output's tail: {message}");
    assert!(error["operation"].as_str().unwrap().starts_with("setup-"), "{error}");
    let events = tty.events();
    let kinds: Vec<(&str, &str)> = events.iter().map(|e| (e["event"].as_str().unwrap(), e["item"].as_str().unwrap())).collect();
    assert_eq!(kinds.first(), Some(&("started", "docker")), "{kinds:?}");
    assert_eq!(kinds.last(), Some(&("ended", "docker")), "it stopped there: {kinds:?}");
    assert_eq!(events.last().unwrap()["outcome"], "failed");
    assert!(events.iter().all(|e| e["operation"] == error["operation"]), "every event carries the setup's id");
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn an_unattended_setup_that_cant_elevate_is_not_ready_before_anything_runs() {
    if crate::platform::elevation::is_root() {
        return;
    }
    let (tools, installed) = bare_linux(false);
    let t = TestApp::on(tools.context().clone());
    let ran = cyberctf(&t, &["machine", "setup", "--for", "docker", "--yes", "--json"]).await;
    assert_eq!(ran.exit, Exit::NotReady, "{:?}", ran.lines);
    assert!(ran.last()["error"]["message"].as_str().unwrap().starts_with("Nothing can be installed unattended here"), "{:?}", ran.last());
    assert!(tools.last("sudo -n true").is_some(), "{:?}", tools.lines());
    assert!(!installed.get() && tools.last("pkexec").is_none(), "no install ran: {:?}", tools.lines());
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn the_setup_installs_through_its_steps_and_a_rerun_finds_nothing_to_do() {
    let (tools, installed) = bare_linux(false);
    let t = TestApp::on(tools.context().clone());
    let Ran { exit, lines, .. } = on_a_terminal(&t, &["machine", "setup", "--for", "docker", "--yes", "--json"]).await;
    assert!(installed.get(), "the install step ran: {:?}", tools.lines());
    let ended: Vec<&Value> = lines.iter().filter(|l| l["event"]["event"] == "ended").map(|l| &l["event"]).collect();
    assert_eq!((&ended[0]["item"], &ended[0]["outcome"]), (&json!("docker"), &json!("done")), "{lines:?}");
    // Done, or stopped before a new login the docker group needs: either way, nothing failed.
    assert!(matches!(exit, Exit::Ok | Exit::NotReady), "{exit:?}: {lines:?}");
    // Run again: Docker is there and runs, so the plan has no install left.
    let again = cyberctf(&t, &["machine", "setup", "--for", "docker", "--dry-run", "--json"]).await;
    let steps = again.last()["data"]["plan"]["steps"].as_array().unwrap().clone();
    assert!(steps.iter().all(|s| s["kind"] != "install"), "{steps:?}");
}

#[tokio::test]
async fn the_saved_servers_are_said_as_text_the_default_marked() {
    let t = TestApp::new();
    assert_eq!(cyberctf(&t, &["servers", "list"]).await.text.trim(), "No server or cloud account is saved.");
    t.host("pve", "proxmox", json!({}));
    t.host("aws1", "aws", json!({ "useCliCreds": true }));
    cyberctf(&t, &["servers", "set-default", "pve"]).await;
    let text = cyberctf(&t, &["servers", "list"]).await.text;
    let rows: Vec<&str> = text.lines().collect();
    assert!(rows[0].starts_with("* pve ") && rows[0].ends_with("Host pve"), "{rows:?}");
    assert!(rows[1].starts_with("  aws1 "), "{rows:?}");
    assert!(cyberctf(&t, &["servers", "show", "pve"]).await.text.contains("\"default\": true"));
}

#[tokio::test]
async fn a_server_test_says_ok_or_failed_with_why() {
    let tools = fake(FakeProcesses::model(|_| Reply::fail(1, "Unable to locate credentials")));
    let t = TestApp::on(tools.context().clone());
    t.host("aws1", "aws", json!({ "useCliCreds": true }));
    let ran = cyberctf(&t, &["servers", "test", "aws1"]).await;
    assert!(ran.text.starts_with("FAILED: ") || ran.text.starts_with("ok: "), "{} {}", ran.text, ran.stderr);
    let json = cyberctf(&t, &["servers", "test", "aws1", "--json"]).await;
    assert!(json.last()["data"]["ok"].is_boolean() || json.last()["error"].is_object(), "{:?}", json.lines);
}

#[tokio::test]
async fn the_cloud_status_is_one_cloud_a_line_and_a_cli_sign_in_that_fails_says_why() {
    let tools = fake(FakeProcesses::model(|_| Reply::fail(1, "not signed in")));
    let t = TestApp::on(tools.context().clone());
    let text = cyberctf(&t, &["cloud", "status"]).await.text;
    assert_eq!(text.lines().collect::<Vec<_>>(), ["aws: not signed in", "azure: 0 subscriptions", "gcp: not signed in", "oci: not configured"]);
    for cloud in ["aws", "azure", "gcp"] {
        let ran = cyberctf(&t, &["cloud", "signin", cloud, "--json"]).await;
        assert_ne!(ran.exit, Exit::Ok, "{cloud}: {:?}", ran.lines);
    }
}

#[tokio::test]
async fn the_account_is_said_signed_in_signed_out_or_unreadable_and_signs_out() {
    let t = TestApp::new();
    assert_eq!(cyberctf(&t, &["account", "status"]).await.text.trim(), "Signed out.");
    crate::account::auth::sign_in_for_test("ada@example.com").await;
    assert_eq!(cyberctf(&t, &["account", "status"]).await.text.trim(), "Signed in as  <ada@example.com>");
    let out = cyberctf(&t, &["account", "signout", "--json"]).await;
    assert_eq!((out.exit, &out.last()["data"]), (Exit::Ok, &json!({ "signedOut": true })));
    assert_eq!(cyberctf(&t, &["account", "signout"]).await.text.trim(), "Signed out.");
    crate::account::auth::lock_session_for_test();
    assert!(cyberctf(&t, &["account", "status"]).await.text.trim().starts_with("Signed out ("), "the keychain's reason");
}

#[tokio::test]
async fn a_sign_in_shows_its_code_or_its_link_and_keeps_the_session() {
    let _serial = crate::account::auth::one_sign_in_at_a_time().await;
    let grant =
        json!({ "device_code": "dev-1", "user_code": "WDJB-MJHT", "verification_uri": "https://auth.example/device", "expires_in": 600, "interval": 0 });
    let tokens = json!({ "access_token": "at1", "refresh_token": "rt1", "expires_in": 3600 });
    let backend = crate::testing::backend::Backend::serve(vec![(200, grant), (200, tokens)]).await;
    let t = TestApp::reaching(backend.account());
    let ran = cyberctf(&t, &["account", "signin"]).await;
    assert!(ran.text.starts_with("Go to https://auth.example/device and enter the code WDJB-MJHT"), "{}", ran.text);
    assert_eq!(ran.exit, Exit::Ok, "{} {}", ran.text, ran.stderr);
    // The browser's sign-in: its link said, then (nobody signs in here) cancelled.
    let account = tauri::Manager::state::<crate::account::Context>(t.handle()).inner().clone();
    let cancel = tokio::spawn(async move {
        while !crate::account::auth::sign_in_waits(&account) {
            tokio::task::yield_now().await;
        }
        crate::account::auth::auth_login_cancel(&account);
    });
    let browser = cyberctf(&t, &["account", "signin", "--browser", "--json"]).await;
    cancel.await.unwrap();
    assert_eq!(browser.lines[0]["event"]["event"], "signInLink", "{:?}", browser.lines);
    assert_ne!(browser.exit, Exit::Ok);
    crate::account::auth::auth_logout(&t.account()).await.unwrap();
}

#[tokio::test]
async fn a_lab_from_a_folder_runs_is_shown_parked_resumed_and_stopped_from_the_command_line() {
    use crate::runtime::isothrum::compose_engine::{self, Containers};
    let docker = docker_answers();
    let t = TestApp::on(docker.context().clone());
    let engine = compose_engine::serve_for(&t.dirs());
    let src = crate::testing::temp_dir("cli-local-lab");
    let folder = src.join("web");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("isoloom.yml"), SPEC).unwrap();
    let installed = cyberctf(&t, &["labs", "install", folder.to_str().unwrap(), "--json"]).await;
    assert_eq!(installed.exit, Exit::Ok, "{:?}", installed.lines);
    let id = installed.last()["data"]["lab"].as_str().unwrap().to_owned();
    assert_eq!(engine.lock().unwrap().containers, Containers::Up);
    // Shown, as JSON and as the details card says it; its status with the check.
    let shown = cyberctf(&t, &["labs", "show", &id, "--runtime", "docker"]).await.text;
    assert!(shown.starts_with(&format!("{id} (DOCKER)\nrunning")), "{shown}");
    let status = cyberctf(&t, &["labs", "status", &id, "--runtime", "docker", "--json"]).await;
    assert_eq!(status.last()["data"]["status"]["running"], true, "{:?}", status.lines);
    assert!(cyberctf(&t, &["labs", "status", &id, "--runtime", "docker"]).await.text.starts_with(&format!("{id}: running")));
    // Parked, resumed, then stopped (confirmed) on the engine.
    let parked = cyberctf(&t, &["labs", "park", &id, "--runtime", "docker"]).await;
    assert_eq!(parked.exit, Exit::Ok, "{} {}", parked.text, parked.stderr);
    assert!(parked.text.trim_end().ends_with(&format!("Pause of {id}: done.")), "{}", parked.text);
    assert_eq!(engine.lock().unwrap().containers, Containers::Paused);
    assert_eq!(cyberctf(&t, &["labs", "resume", &id, "--runtime", "docker", "--json"]).await.exit, Exit::Ok);
    assert_eq!(cyberctf(&t, &["labs", "stop", &id, "--runtime", "docker", "--json"]).await.exit, Exit::Usage, "needs --yes");
    let stopped = cyberctf(&t, &["labs", "stop", &id, "--runtime", "docker", "--yes", "--json"]).await;
    assert_eq!(stopped.exit, Exit::Ok, "{:?}", stopped.lines);
    assert_eq!(engine.lock().unwrap().containers, Containers::None);
    // Its run's journal: the operations it ran, newest first.
    let journal = cyberctf(&t, &["labs", "logs", &id]).await.text;
    assert!(journal.lines().count() >= 3, "{journal}");
    let followed = cyberctf(&t, &["labs", "logs", &id, "--follow", "--json"]).await;
    assert_eq!(followed.last()["data"]["running"], false);
    // Its attack box, which it never had.
    let boxed = cyberctf(&t, &["attack-box", "status", &id, "--runtime", "docker"]).await;
    assert!(boxed.text.starts_with(&format!("attack box of {id}: ")), "{} {}", boxed.text, boxed.stderr);
}

#[tokio::test]
async fn a_lab_that_fails_to_start_says_why_with_its_operation() {
    use crate::runtime::isothrum::compose_engine;
    let docker = docker_answers();
    let t = TestApp::on(docker.context().clone());
    let engine = compose_engine::serve_for(&t.dirs());
    engine.lock().unwrap().failing_up = true;
    let src = crate::testing::temp_dir("cli-failing-lab");
    let folder = src.join("web");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("isoloom.yml"), SPEC).unwrap();
    let ran = cyberctf(&t, &["labs", "install", folder.to_str().unwrap(), "--json"]).await;
    assert_eq!(ran.exit, Exit::Failed, "{:?}", ran.lines);
    assert!(ran.last()["error"]["operation"].is_string(), "{:?}", ran.last());
    assert_ne!(cyberctf(&t, &["labs", "install", "/nonexistent/no-lab-here", "--json"]).await.exit, Exit::Ok);
}

#[tokio::test]
async fn a_catalogue_lab_is_downloaded_and_started_from_the_command_line() {
    use crate::runtime::isothrum::compose_engine::{self, Containers};
    let commit = "0123456789abcdef0123456789abcdef01234567";
    let listed = json!({ "data": { "labs": [{ "runtime": { "runtime": "DOCKER", "repository": "CyberCTF/web", "commit": commit } }] } });
    let started = json!({ "data": { "startLab": { "labId": "web", "runtime": "DOCKER", "repository": "CyberCTF/web", "commit": commit, "env": [] } } });
    let backend = crate::testing::backend::Backend::serve(vec![(200, listed.clone()), (200, listed), (200, started)]).await;
    // Docker installed and running here, as the launcher's checks ask it.
    let docker = docker_answers();
    let t = TestApp::on_reaching(docker.context().clone(), backend.account());
    let engine = compose_engine::serve_for(&t.dirs());
    let github = crate::testing::github::Github::serve(&[("isoloom.yml", SPEC)]).await;
    crate::account::auth::sign_in_for_test("ada@example.com").await;
    let ran = run_cyberctf_in(&t, github.context(t.context()), &["labs", "start", "web", "--json"], false).await;
    assert_eq!(ran.exit, Exit::Ok, "{:?} {}", ran.lines, ran.stderr);
    assert_eq!(engine.lock().unwrap().containers, Containers::Up);
    assert!(t.data().join("labs/web/isoloom.yml").is_file(), "the tarball was installed");
    let asked: Vec<String> =
        backend.calls().iter().map(|c| c["query"].as_str().unwrap_or_default().split_whitespace().take(4).collect::<Vec<_>>().join(" ")).collect();
    assert_eq!(asked.len(), 3, "{asked:?}");
}

#[tokio::test]
async fn on_a_terminal_a_destructive_command_asks_and_takes_only_yes() {
    let t = TestApp::new();
    t.host("pve", "proxmox", json!({}));
    crate::runtime::server::secrets::use_test_file(t.data().join("secrets.json"));
    super::answer_next("no");
    let declined = on_a_terminal(&t, &["servers", "remove", "pve", "--json"]).await;
    assert_eq!(declined.exit, Exit::Usage, "{:?}", declined.lines);
    assert!(declined.stderr.contains("Remove the saved server pve? [y/N]") || declined.text.contains("[y/N]"), "{} {}", declined.text, declined.stderr);
    super::answer_next("Yes");
    let removed = on_a_terminal(&t, &["servers", "remove", "pve", "--json"]).await;
    assert_eq!((removed.exit, &removed.last()["data"]), (Exit::Ok, &json!({ "removed": "pve" })), "{:?}", removed.lines);
}

#[tokio::test]
async fn the_help_and_a_command_line_missing_its_command_are_said_as_text() {
    let t = TestApp::new();
    let help = cyberctf(&t, &["--help"]).await;
    assert_eq!(help.exit, Exit::Ok);
    assert!(help.text.contains("Usage"), "{}", help.text);
    let bare = cyberctf(&t, &[]).await;
    assert_eq!(bare.exit, Exit::Usage, "{} {}", bare.text, bare.stderr);
}

#[test]
fn the_verbose_log_writes_info_and_above_only() {
    use log::Log as _;
    let info = log::Metadata::builder().level(log::Level::Info).build();
    let debug = log::Metadata::builder().level(log::Level::Debug).build();
    assert!(super::StderrLog.enabled(&info) && !super::StderrLog.enabled(&debug));
    super::StderrLog.log(&log::Record::builder().level(log::Level::Info).args(format_args!("said")).build());
    super::StderrLog.log(&log::Record::builder().level(log::Level::Debug).args(format_args!("not said")).build());
    super::StderrLog.flush();
}

#[test]
fn verbose_log_lines_are_redacted_as_the_app_log_is() {
    // Regression: `--verbose` wrote each record as is, a registered secret and a token included.
    // An attack box's password's shape, built from pieces, so a secret scanner doesn't take it for one.
    let password = ["k7mpq", "zrt4w", "hn8xc", "ls2vd"].join("-");
    crate::platform::redact::register(&password);
    let token = crate::platform::redact::samples::github_classic();
    let message = format!("vagrant ssh -c 'echo {password}' failed; GITHUB_TOKEN={token}");
    let line = super::log_line(&log::Record::builder().level(log::Level::Warn).args(format_args!("{message}")).build());
    assert!(line.starts_with("[WARN] vagrant ssh -c"), "{line}");
    assert!(!line.contains(&password) && !line.contains(&token) && line.contains("[redacted]"), "{line}");
}
