//! The launcher's machine check: isothrum-machine's report (tested there, tool by tool) in the
//! shape the webview reads, with the setup's options.

use std::sync::Arc;

use isothrum_runner::fake::{FakeProcesses, Reply};

use crate::runtime::providers::testing::host;

/// The check never runs the OVF Tool, even with a copy there to find: Fusion's is built for Intel
/// Macs, and running it on Apple silicon has macOS warn about Cyber CTF. The ESXi server setup
/// asks for it on its own (`tools::ovftool::check`).
#[tokio::test]
async fn the_machine_check_leaves_the_ovf_tool_alone() {
    use crate::machine::tools::ovftool::managed_dir;
    let root = crate::testing::temp_dir("system");
    let tools = Arc::new(FakeProcesses::model(|call| {
        if std::path::Path::new(&call.program).file_stem().is_some_and(|s| s == "ovftool") {
            Reply::ok("VMware ovftool 5.1.0 (build-24936374)\n")
        } else {
            Reply::missing()
        }
    }));
    let machine = crate::runtime::providers::testing::context_on(Arc::<FakeProcesses>::clone(&tools), host(&root));
    let t = crate::testing::test_app::TestApp::new();
    let exe = isothrum_machine::tools::ovftool::exe(isothrum_runner::this_host());
    std::fs::create_dir_all(managed_dir(t.data())).unwrap();
    std::fs::write(managed_dir(t.data()).join(exe), "").unwrap();
    let report = super::system_check(&machine, t.dirs()).await;
    let json = serde_json::to_value(&report).unwrap();
    assert!(json.get("ovftool").is_none() && json.get("ovftoolLocation").is_none(), "{json}");
    let ran: Vec<String> = tools.calls().into_iter().map(|c| c.program).collect();
    assert!(!ran.iter().any(|p| std::path::Path::new(p).file_stem().is_some_and(|s| s == "ovftool")), "{ran:?}");
}

/// The machine check's report with `tools` as this machine's.
async fn checked(tools: FakeProcesses) -> super::SystemReport {
    let root = crate::testing::temp_dir("system");
    let machine = crate::runtime::providers::testing::context_on(Arc::new(tools), host(&root));
    let t = crate::testing::test_app::TestApp::new();
    super::system_check(&machine, t.dirs()).await
}

/// Docker down and Vagrant missing: the report says so for them, and is made all the same.
#[tokio::test]
async fn the_report_carries_what_isothrum_machine_found() {
    let tools = FakeProcesses::model(|call| match (call.program.as_str(), call.args.first().map(String::as_str)) {
        ("docker", Some("--version")) => Reply::ok("Docker version 28.4.0, build d8eb465"),
        ("docker", _) => Reply::fail(1, "Cannot connect to the Docker daemon at unix:///var/run/docker.sock. Is the docker daemon running?"),
        ("terraform", _) => Reply::ok("Terraform v1.9.8\n"),
        _ => Reply::missing(),
    });
    let report = checked(tools).await;
    assert_eq!(report.docker.version.as_deref(), Some("Docker version 28.4.0, build d8eb465"));
    assert!(!report.docker_running && !report.docker_denied && report.docker_denied_hint.is_none() && report.docker_engine.is_none());
    assert!(!report.vagrant.installed && !report.cloud_clis.azure.installed && report.ready_hypervisors.is_empty());
    assert_eq!(report.terraform.version.as_deref(), Some("Terraform v1.9.8"));
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["pkgManager"]["installed"], false);
    assert_eq!(json["docker"], serde_json::json!({ "installed": true, "version": "Docker version 28.4.0, build d8eb465" }));
}

/// A daemon that refuses this account: denied, with the coded hint the webview says.
#[tokio::test]
async fn a_daemon_that_refuses_this_account_comes_with_its_hint() {
    let tools = FakeProcesses::model(|call| match (call.program.as_str(), call.args.first().map(String::as_str)) {
        ("docker", Some("info")) => Reply::fail(1, "permission denied while trying to connect to the docker API at unix:///var/run/docker.sock"),
        ("docker", Some("--version")) => Reply::ok("Docker version 26.1.5"),
        _ => Reply::missing(),
    });
    let report = checked(tools).await;
    assert!(report.docker_denied && !report.docker_running && report.docker_denied_hint.is_some());
}

/// The webview's `Os` and `Arch` are the ids the report writes: isothrum-machine's for an OS, and
/// Rust's name for a CPU.
#[test]
fn the_reports_os_and_cpu_types_are_what_it_writes() {
    use ts_rs::TS;
    let cfg = ts_rs::Config::default();
    let oses: Vec<String> = isothrum_machine::host::ALL_OSES.iter().map(|os| serde_json::to_string(os).unwrap()).collect();
    assert_eq!(super::OsId::inline(&cfg), oses.join(" | "));
    let cpus: Vec<String> = isothrum_machine::host::ALL_ARCHES.iter().map(|arch| format!("\"{}\"", crate::platform::cpu_name(*arch))).collect();
    assert_eq!(super::CpuName::inline(&cfg), cpus.join(" | "));
}

/// Homebrew's one check for the Command Line Tools, asked on a Mac with Homebrew: its "too
/// outdated" is reported; a pass, any other failure, or no Homebrew, isn't.
#[tokio::test]
async fn the_check_says_when_homebrew_finds_the_command_line_tools_too_old() {
    use isothrum_machine::host::Packages;
    let brew = Some(Packages::Homebrew("/opt/homebrew/bin/brew"));
    let root = crate::testing::temp_dir("system-clt");
    let answering = |reply: fn() -> Reply| {
        let tools = FakeProcesses::model(move |call| if call.args.first().is_some_and(|a| a == "doctor") { reply() } else { Reply::missing() });
        crate::runtime::providers::testing::context_on(Arc::new(tools), host(&root))
    };
    let too_old = || Reply::fail(1, "Warning: Your Command Line Tools are too outdated.\nUpdate them from Software Update in System Settings.");
    {
        let machine = answering(too_old);
        assert!(super::command_line_tools_outdated(&machine, brew).await);
        assert!(!super::command_line_tools_outdated(&machine, None).await, "no Homebrew: nothing asked");
        assert!(!super::command_line_tools_outdated(&machine, Some(Packages::Winget)).await);
    }
    {
        let machine = answering(|| Reply::ok("Your system is ready to brew."));
        assert!(!super::command_line_tools_outdated(&machine, brew).await);
    }
    let machine = answering(|| Reply::fail(1, "Error: Unknown diagnostic check"));
    assert!(!super::command_line_tools_outdated(&machine, brew).await, "another failure isn't this one");
}
