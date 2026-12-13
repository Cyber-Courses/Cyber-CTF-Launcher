//! The launcher's side of the engines: isothrum-machine's answers in its errors, and starting an
//! engine. How engines and contexts are read is isothrum-machine's, tested there.

use std::time::Duration;

use isothrum_runner::fake::{FakeProcesses, Reply};

use super::*;
use crate::runtime::providers::testing::{Faked, fake};
use crate::testing::Switch;

/// `docker info`'s operating system line, as the launcher's error when the daemon gives none.
async fn daemon_os(rt: &crate::runtime::Context) -> Result<String> {
    isothrum_machine::docker::daemon_os(&rt.machine_check()).await.map_err(no_answer)
}

const DENIED: &str = "permission denied while trying to connect to the Docker daemon socket at unix:///var/run/docker.sock";
const DOWN: &str = "Cannot connect to the Docker daemon at unix:///var/run/docker.sock. Is the docker daemon running?";

#[tokio::test]
async fn a_daemon_that_refuses_this_account_is_the_denied_error_and_a_stopped_one_isnt() {
    let tools = fake(FakeProcesses::script().expect("docker info", Reply::fail(1, DENIED)).build());
    // Told apart by isothrum-machine (`says_denied`), each in the CLI's own words.
    assert!(matches!(daemon_os(tools.context()).await.unwrap_err(), Error::CommandFailed { stderr, .. } if stderr.contains(DENIED)));
    let tools = fake(FakeProcesses::script().expect("docker info", Reply::fail(1, DOWN)).build());
    let err = daemon_os(tools.context()).await.unwrap_err();
    assert!(
        matches!(&err, Error::CommandFailed { stderr, .. } if stderr.contains(DOWN)) && err.to_string().contains("Cannot connect to the Docker daemon"),
        "{err}"
    );
    let tools = fake(FakeProcesses::script().expect("docker", Reply::missing()).build());
    assert!(matches!(daemon_os(tools.context()).await.unwrap_err(), Error::ToolMissing { tool: "docker" }));
}

#[tokio::test]
async fn an_engines_context_is_resolved_for_pinning_a_lab_to_it() {
    let tools = fake(FakeProcesses::script().allow("docker context ls", Reply::ok("default *\norbstack\ncolima-dev\n")).build());
    assert_eq!(engine_context(tools.context(), "colima").await.unwrap(), "colima-dev");
    assert_eq!(engine_context(tools.context(), "podman").await.unwrap_err().to_string(), "no Docker context for podman");
    assert_eq!(engine_context(tools.context(), "some-engine").await.unwrap_err().to_string(), "no Docker context for some-engine");
}

#[tokio::test]
async fn contexts_that_cant_be_listed_say_so_not_that_the_engine_has_none() {
    let tools = fake(FakeProcesses::script().expect("docker context ls", Reply::fail(1, "error: invalid config file")).build());
    let err = engine_context(tools.context(), "orbstack").await.unwrap_err().to_string();
    assert!(err.starts_with("couldn't list the Docker contexts to find orbstack's: "), "{err}");
    assert!(err.contains("invalid config file"), "{err}");
}

#[tokio::test]
async fn the_cli_is_pointed_at_the_context_of_the_engine_asked_for() {
    let script = FakeProcesses::script().allow("docker context ls", Reply::ok("default *\norbstack\ncolima-dev\n")).expect_times(
        "docker context use colima-dev",
        1,
        Reply::ok(""),
    );
    let tools = fake(script.build());
    docker_use_engine(tools.context(), "colima".into()).await.unwrap();
    assert_eq!(docker_use_engine(tools.context(), "podman".into()).await.unwrap_err().to_string(), "no Docker context for podman");
}

/// An engine a setup starts on this computer: its id, the program its start runs, and the Docker
/// context it shows once up. Colima's CLI on macOS and Linux; on Windows, where colima doesn't
/// run, Docker Desktop's program (opened by PowerShell).
const ENGINE: (&str, &str, &str) = if cfg!(windows) { ("docker-desktop", "powershell", "desktop-linux") } else { ("colima", "colima", "colima") };

/// Docker with [`ENGINE`] installed: its start brings its daemon up, which then answers `info`
/// as `daemon` does, and its context shows up.
fn startable(daemon: Reply) -> (Faked, Switch) {
    let (_, program, context) = ENGINE;
    let up = Switch::default();
    let running = up.clone();
    let tools = fake(FakeProcesses::model(move |call| {
        let up = running.is_on();
        match (call.program.as_str(), call.args.first().map(String::as_str)) {
            (p, _) if p == program => {
                running.turn_on();
                Reply::ok("")
            }
            (_, Some("info")) if !up => Reply::fail(1, DOWN),
            (_, Some("info")) => daemon.clone(),
            (_, Some("context")) if call.args.get(1).map(String::as_str) == Some("ls") => {
                Reply::ok(&if up { format!("default *\n{context}\n") } else { "default *\n".to_owned() })
            }
            _ => Reply::ok(""),
        }
    }));
    (tools, up)
}

/// Whether `tools` ran [`ENGINE`]'s start.
fn started(tools: &FakeProcesses) -> bool {
    tools.calls().iter().any(|c| c.program == ENGINE.1)
}

#[tokio::test]
async fn an_engine_is_started_docker_pointed_at_it_and_its_daemon_waited_for() {
    let (tools, up) = startable(Reply::ok("Ubuntu 24.04 LTS"));
    docker_start_engine(tools.context(), ENGINE.0.into()).await.unwrap();
    assert!(up.is_on() && started(&tools));
}

#[tokio::test]
async fn a_daemon_this_account_cannot_use_is_reported_without_waiting() {
    // Running already, for another account: not started again.
    let tools = fake(FakeProcesses::model(|call| match call.args.first().map(String::as_str) {
        Some("info") => Reply::fail(1, DENIED),
        _ => Reply::ok(""),
    }));
    let err = docker_start_engine(tools.context(), ENGINE.0.into()).await.unwrap_err();
    assert!(matches!(err.code(), crate::error::Code::DockerDenied { .. } | crate::error::Code::DockerDeniedWindows { .. }), "{err}");
    assert!(!started(&tools));
    // Up once started, but denied: said at once, not after 3 minutes.
    let (tools, up) = startable(Reply::fail(1, DENIED));
    let err = docker_start_engine(tools.context(), ENGINE.0.into()).await.unwrap_err();
    assert!(up.is_on() && started(&tools));
    assert!(matches!(err.code(), crate::error::Code::DockerDenied { .. } | crate::error::Code::DockerDeniedWindows { .. }), "{err}");
}

#[tokio::test]
async fn an_engine_that_cannot_be_started_here_is_refused() {
    let tools = fake(FakeProcesses::model(|_| Reply::fail(1, DOWN)));
    // Named as the player reads it, not by its id.
    for (engine, name) in [("some-engine", "some-engine"), ("podman", "Podman")] {
        let err = docker_start_engine(tools.context(), engine.into()).await.unwrap_err();
        assert!(err.to_string().contains(&format!("can't start {name} here")), "{err}");
    }
    assert_eq!(tools.calls().len(), 0, "nothing run");
}

#[test]
fn docker_desktop_waiting_for_its_agreement_asks_the_player_to_accept_it_in_its_window() {
    let engine = isothrum_machine::docker::Engine::DockerDesktop;
    let waits = start_failed("docker-desktop", StartFailed::AgreementNotAccepted(engine));
    assert_eq!(waits.code(), Code::DockerDesktopAgreement, "the webview tells it apart: a hint, not a failure");
    let said = waits.to_string();
    assert!(said.contains("waiting for you to accept its Subscription Service Agreement in its window"), "{said}");
    let said = start_failed("docker-desktop", StartFailed::WaitingForUser(engine)).to_string();
    assert!(said.contains("waiting for you in its window"), "{said}");
}

/// Docker Desktop on Linux: `systemctl --user start docker-desktop` brings its daemon up, and
/// its context shows.
fn desktop_on_linux() -> (Faked, Switch) {
    let up = Switch::default();
    let running = up.clone();
    let tools = fake(FakeProcesses::model(move |call| {
        let up = running.is_on();
        // `info` may follow `--context <name>`.
        let asks = |word: &str| call.args.iter().any(|a| a == word);
        match call.program.as_str() {
            "systemctl" => {
                running.turn_on();
                Reply::ok("")
            }
            _ if asks("info") && !up => Reply::fail(1, DOWN),
            _ if asks("info") => Reply::ok("Docker Desktop"),
            _ if asks("ls") => Reply::ok(if up { "default *\ndesktop-linux\n" } else { "default *\n" }),
            _ => Reply::ok(""),
        }
    }));
    (tools, up)
}

#[tokio::test]
async fn docker_desktop_on_linux_is_started_as_its_users_service() {
    let (tools, up) = desktop_on_linux();
    start_desktop_on_linux(&tools.context().machine_check(), false).await.unwrap();
    assert!(up.is_on());
    let calls = tools.calls();
    let start = calls.iter().find(|c| c.program == "systemctl").expect("its service started");
    assert_eq!(start.args, ["--user", "start", "docker-desktop"]);
    assert!(calls.iter().any(|c| c.args == ["context", "use", "desktop-linux"]), "Docker pointed at it");
    // Running already: only pointed at, nothing started again.
    let before = tools.calls().iter().filter(|c| c.program == "systemctl").count();
    start_desktop_on_linux(&tools.context().machine_check(), false).await.unwrap();
    assert_eq!(tools.calls().iter().filter(|c| c.program == "systemctl").count(), before);
}

/// Regression (Windows on Arm, Docker Desktop whose engine never came up): each ask's Docker CLI
/// calls ran out of their probe's time, about 50 s an ask, and a wait said to be 3 minutes lasted
/// 76, its 90 asks made in full. It ends at its time however long each ask takes, the one still
/// running then cut short.
#[tokio::test(start_paused = true)]
async fn a_started_engine_whose_cli_answers_late_is_given_up_on_at_the_end_of_the_wait() {
    // Once its service is started, Docker Desktop's CLI answers late: within a probe's time, or
    // never.
    for late in [Duration::from_secs(20), Duration::from_secs(3600)] {
        let up = Switch::default();
        let running = up.clone();
        let tools = fake(FakeProcesses::model(move |call| {
            if call.program == "systemctl" {
                running.turn_on();
                return Reply::ok("");
            }
            let down = Reply::fail(1, DOWN);
            if running.is_on() { down.after(late) } else { down }
        }));
        let started = tokio::time::Instant::now();
        let said = start_desktop_on_linux(&tools.context().machine_check(), false).await.unwrap_err().to_string();
        assert!(up.is_on(), "{late:?}: started");
        assert_eq!(started.elapsed(), START_WAIT, "{late:?}");
        assert!(said.contains("didn't answer within 3 minutes"), "{late:?}: {said}");
    }
}

#[tokio::test]
async fn an_account_kvm_refuses_is_told_how_to_join_its_group_and_nothing_is_started() {
    let (tools, up) = desktop_on_linux();
    let said = start_desktop_on_linux(&tools.context().machine_check(), true).await.unwrap_err().to_string();
    assert!(said.contains("sudo usermod -aG kvm $USER") && said.contains("log out and back in"), "{said}");
    assert!(!up.is_on() && !tools.calls().iter().any(|c| c.program == "systemctl"));
}
