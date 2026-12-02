//! A scripted Compose engine for the tests: the fake processes' answers to `docker compose`
//! for an installed lab whose one machine, `web`, publishes port 80, kept in a model of where its
//! containers are. The runner's run tests answer their tools with it, and [`serve_for`] serves a
//! test app's runner home on it, so a lab start in a unit test runs to the end.

use std::sync::{Arc, Mutex};

use isothrum_runner::fake::{Call, FakeProcesses, Reply};

use super::test_lab::{locked, tool_version};
use crate::platform::AppDirs;

/// Serves the runner home of the app at `dirs` on the scripted engine (the tools' version probes
/// answered too), and returns the engine's model.
pub(crate) fn serve_for(dirs: &AppDirs) -> Arc<Mutex<Engine>> {
    let engine = Arc::new(Mutex::new(Engine::default()));
    let model = Arc::clone(&engine);
    let mut config = isothrum_runner::RunnerConfig::new(crate::runtime::paths::runner_home(dirs).unwrap());
    config.processes = Arc::new(FakeProcesses::model(move |call| tool_version(call).unwrap_or_else(|| answer(&model, call))));
    config.ports = Arc::new(isothrum_runner::FakePorts::new((41000..41064).collect::<Vec<u16>>()));
    crate::testing::service::serve_home(config);
    engine
}

/// Where the fake project's containers are, and the host port its web port got.
#[derive(Debug, Default)]
pub(crate) struct Engine {
    pub(crate) containers: Containers,
    pub(crate) host_port: u16,
    /// `compose up` fails (Compose's own error) from now on.
    pub(crate) failing_up: bool,
    /// `compose pull` fails (the registry's refusal) from now on.
    pub(crate) failing_pull: bool,
    /// `compose up` is told here as it begins, then runs until it is cut short (a long download).
    pub(crate) held_up: Option<std::sync::Arc<tokio::sync::Notify>>,
    /// `compose up` takes this long (a slow engine): an operation stays under way that long.
    pub(crate) slow_up: Option<std::time::Duration>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Containers {
    #[default]
    None,
    Up,
    Stopped,
    /// Frozen by `compose pause`: there, and listed without `--all`.
    Paused,
    /// Running, web's health check failing: a lab not up yet.
    Unhealthy,
}

/// The fake Compose engine's answer to `call`.
pub(crate) fn answer(engine: &Mutex<Engine>, call: &Call) -> Reply {
    let mut e = locked(engine);
    let (verb, rest) = match compose_asked(call, e.containers) {
        Ok(asked) => asked,
        Err(answered) => return answered,
    };
    let has = |flag: &str| rest.iter().any(|a| a == flag);
    match verb {
        "ps" => Reply::ok(&ps(e.containers, has("--all"), e.host_port)),
        // The services the project declares (the runner reads a service its listing lacks as gone).
        "config" if has("--services") => Reply::ok("web\n"),
        "config" => Reply::ok(
            r#"{"services":{"web":{"ports":[{"target":80,"host_ip":"127.0.0.1","published":"","protocol":"tcp"}]}},"networks":{"lab":{"name":"cyberctf-web_lab"}}}"#,
        ),
        "up" => up(&mut e, call, has("--no-recreate")),
        "run" if rest.iter().any(|a| a == "isoloom-check") => Reply::ok("isoloom-check: PASS http://web/\nisoloom-check: END 1 passed, 0 failed"),
        "stop" => {
            if e.containers == Containers::Up {
                e.containers = Containers::Stopped;
            }
            Reply::ok("")
        }
        "pause" => {
            if e.containers == Containers::Up {
                e.containers = Containers::Paused;
            }
            Reply::ok("")
        }
        "unpause" => {
            if e.containers == Containers::Paused {
                e.containers = Containers::Up;
            }
            Reply::ok("")
        }
        "down" => {
            e.containers = Containers::None;
            Reply::ok("")
        }
        _ => Reply::ok(""),
    }
}

/// The engine's answer to `compose up` (`resume`: with `--no-recreate`, what exists started as it is).
fn up(e: &mut Engine, call: &Call, resume: bool) -> Reply {
    match () {
        // A slow engine: any `up` (a start or a resume) takes its time.
        () if e.slow_up.is_some() => {
            e.containers = Containers::Up;
            let mut slow = Reply::ok(" Container cyberctf-web-web-1  Started");
            slow.delay = e.slow_up.unwrap_or_default();
            slow
        }
        // Compose pulls what it lacks inside its `up`.
        () if e.failing_pull && !resume => Reply::fail(18, "Error response from daemon: toomanyrequests: You have reached your pull rate limit"),
        // A resume: what exists is started as it is.
        () if resume => {
            if e.containers == Containers::Stopped {
                e.containers = Containers::Up;
            }
            Reply::ok("")
        }
        () if e.failing_up => Reply::fail(1, "Error response from daemon: pull access denied"),
        () if e.held_up.is_some() => {
            e.held_up.iter().for_each(|began| began.notify_one());
            let mut held = Reply::ok("");
            held.delay = std::time::Duration::from_secs(3600);
            held
        }
        () => {
            e.containers = Containers::Up;
            e.host_port = if call.env("ISOLOOM_PUBLISH_FIXED").is_some() { 8080 } else { 41873 };
            Reply::ok(" Container cyberctf-web-web-1  Started")
        }
    }
}

/// The Compose verb of `call` and its arguments, past the project's `-p`, `-f` and `--profile`
/// options; none for a call that isn't `docker compose`.
pub(crate) fn compose_verb(call: &Call) -> Option<(&str, &[String])> {
    // A run pinned to an engine names its context first (`docker --context <it> compose …`).
    let start = if call.args.first().is_some_and(|a| a == "--context") { 2 } else { 0 };
    if call.program != "docker" || call.args.get(start).map(String::as_str) != Some("compose") {
        return None;
    }
    let mut i = start + 1;
    while matches!(call.args.get(i).map(String::as_str), Some("-p" | "-f" | "--profile")) {
        i += 2;
    }
    call.args.get(i).map(|verb| (verb.as_str(), &call.args[i + 1..]))
}

/// The Compose verb `call` asks and its arguments ([`compose_verb`]); else its answer: `docker ps
/// -aq …` (whether any container of the project is there) answered from `containers`, nothing for
/// any other call.
pub(crate) fn compose_asked(call: &Call, containers: Containers) -> std::result::Result<(&str, &[String]), Reply> {
    if call.program == "docker" && call.args.first().is_some_and(|a| a == "ps") && call.args.iter().any(|a| a == "-aq") {
        return Err(Reply::ok(if containers == Containers::None { "" } else { "c1" }));
    }
    compose_verb(call).ok_or_else(|| Reply::ok(""))
}

/// The state `compose ps` lists the project's containers in (`--all`: stopped ones too); none
/// when it lists none.
pub(crate) fn listed_state(containers: Containers, all: bool) -> Option<&'static str> {
    match containers {
        Containers::None => None,
        Containers::Stopped if !all => None,
        Containers::Up | Containers::Unhealthy => Some("running"),
        Containers::Stopped => Some("exited"),
        Containers::Paused => Some("paused"),
    }
}

/// `compose ps --format json` for the lab's web machine and Isoloom's probe.
pub(crate) fn ps(containers: Containers, all: bool, host_port: u16) -> String {
    let Some(state) = listed_state(containers, all) else { return String::new() };
    let publisher = format!(r#"{{"URL":"127.0.0.1","PublishedPort":{host_port},"TargetPort":80,"Protocol":"tcp"}}"#);
    let health = if containers == Containers::Unhealthy { "unhealthy" } else { "" };
    [("web", health, publisher.as_str()), ("isoloom-probe", "", "")]
        .iter()
        .map(|(service, health, publishers)| {
            format!(r#"{{"Service":"{service}","State":"{state}","Health":"{health}","ExitCode":0,"Publishers":[{publishers}]}}"#)
        })
        .collect::<Vec<_>>()
        .join("\n")
}
