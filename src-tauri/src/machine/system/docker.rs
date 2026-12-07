//! The Docker-compatible engines, as isothrum-machine finds them ([`isothrum_machine::docker`]),
//! in the launcher's errors; and switching or starting one the way the player would.

use std::time::Duration;

use isothrum_machine::HostOs;
pub use isothrum_machine::docker::{Engine, EngineStatus};
use isothrum_machine::docker::{NoAnswer, START_POLL, START_TRIES, StartFailed};
use isothrum_machine::install::{run_steps, step};
use tokio::time::Instant;

use crate::error::{Code, Error, Result};
use crate::platform::exec::docker_denied_error;
use crate::runtime::docker::{context_error, engine_of};
// A start pins a lab to an engine's context and says the daemon's answers from the runtime,
// below this layer; the machine page says them the same way.
pub(crate) use crate::runtime::docker::{engine_context, no_answer};

/// What isothrum-machine runs Docker with ([`crate::runtime::providers::machine_check`]).
fn machine() -> isothrum_machine::Context {
    crate::runtime::providers::machine_check()
}

/// Points the Docker CLI at another running engine (`docker context use`), as the player
/// would in a terminal. Labs then run on it.
pub async fn docker_use_engine(engine: String) -> Result<()> {
    isothrum_machine::docker::use_engine(&machine(), engine_of(&engine)?).await.map_err(|e| context_error(&engine, e))
}

/// Starts an installed engine that isn't running, the way the player would (open the app or run
/// its CLI), points Docker at it and waits until it answers ([`isothrum_machine::docker::start_engine`]).
/// Docker Desktop and OrbStack take a while on first start, hence the generous wait.
pub async fn docker_start_engine(engine: String) -> Result<()> {
    let Some(id) = Engine::from_id(&engine) else { return Err(cant_start(&engine)) };
    let cx = machine();
    // isothrum-machine starts Docker Desktop on macOS and Windows only: on Linux it is its user's
    // systemd service, started here.
    if cx.host.os == HostOs::Linux && id == Engine::DockerDesktop {
        return start_desktop_on_linux(&cx, kvm_refused()).await;
    }
    let elevation = crate::machine::tools::install::elevation();
    isothrum_machine::docker::start_engine(&cx, id, elevation, &mut |_| {}).await.map_err(|failed| start_failed(id.label(), failed))
}

/// What Docker's install guide has a Linux account run once to use Docker Desktop's VM.
const JOIN_KVM: &str = "sudo usermod -aG kvm $USER";

/// Whether this account may not open `/dev/kvm`: Docker Desktop's VM then never starts (its own
/// window says so and quits). A computer without the device isn't refused: Docker Desktop says
/// what it lacks.
fn kvm_refused() -> bool {
    let opened = std::fs::OpenOptions::new().read(true).write(true).open("/dev/kvm");
    opened.is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied)
}

/// Starts Docker Desktop on Linux, where it is a service of its user's systemd
/// (`systemctl --user start docker-desktop`, as Docker's guide says), points Docker at it and
/// waits until its daemon answers, as [`isothrum_machine::docker::start_engine`] does elsewhere.
/// An account `/dev/kvm` refuses (`kvm_refused`) is told how to join its group instead: started,
/// Docker Desktop would only say so in its window and quit.
async fn start_desktop_on_linux(cx: &isothrum_machine::Context, kvm_refused: bool) -> Result<()> {
    use isothrum_machine::docker::{daemon_info, daemon_os, engine_context, use_engine};
    let engine = Engine::DockerDesktop;
    let failed = |why: StartFailed| start_failed(engine.label(), why);
    if let Err(NoAnswer::Denied(said)) = daemon_os(cx).await {
        return Err(failed(StartFailed::Denied(said)));
    }
    // Running already: only pointed at.
    if let Ok(context) = engine_context(cx, engine).await
        && daemon_info(cx, "{{.OperatingSystem}}", Some(&context)).await.is_ok()
    {
        drop(use_engine(cx, engine).await);
        return Ok(());
    }
    if kvm_refused {
        return Err(Error::Invalid(format!(
            "Docker Desktop can't use /dev/kvm with your account. Run `{JOIN_KVM}`, log out and back in, then start it again."
        )));
    }
    run_steps(cx, &[step("systemctl", &["--user", "start", "docker-desktop"])], &mut |_| {}).await.map_err(|e| failed(StartFailed::Step(e)))?;
    let started = Instant::now();
    let deadline = started + START_WAIT;
    let mut last = String::new();
    while Instant::now() < deadline {
        // Each ask is cut short at the deadline: its Docker CLI calls, each given a probe's time
        // and made again once when they run out of it, can take a minute and more on an engine
        // that never comes up.
        let asked = tokio::time::timeout_at(deadline, async {
            drop(use_engine(cx, engine).await);
            daemon_os(cx).await
        });
        match asked.await {
            Err(_) => break,
            Ok(Ok(_)) => return Ok(()),
            Ok(Err(NoAnswer::Denied(said))) => return Err(failed(StartFailed::Denied(said))),
            Ok(Err(why)) => last = why.to_string(),
        }
        tokio::time::sleep_until(deadline.min(Instant::now() + START_POLL)).await;
    }
    if last.is_empty() {
        last = format!("the Docker CLI gave no answer within {} s", START_WAIT.as_secs());
    }
    Err(failed(StartFailed::NoAnswer { engine, waited: started.elapsed(), last }))
}

/// How long a started engine is waited for: isothrum-machine's asks ([`START_TRIES`],
/// [`START_POLL`] apart), however long each takes.
const START_WAIT: Duration = START_POLL.saturating_mul(START_TRIES);

/// Why `engine` (its name) wasn't started, in the player's words.
fn start_failed(engine: &str, failed: StartFailed) -> Error {
    match failed {
        StartFailed::NotHere(_) => cant_start(engine),
        // Running, but not for this account: starting it again can't help.
        StartFailed::Denied(_) => docker_denied_error(),
        StartFailed::Step(failed) => crate::machine::tools::steps::step_failed(failed, false),
        // Docker's agreement is the player's to accept, in Docker Desktop's own window: nothing
        // accepts it for them, and its engine starts once they have.
        StartFailed::AgreementNotAccepted(_) => Error::coded(Code::DockerDesktopAgreement),
        StartFailed::WaitingForUser(_) => {
            Error::Invalid("Docker Desktop is waiting for you in its window: accept its agreement or finish its setup there, then re-check.".into())
        }
        StartFailed::NoAnswer { waited, .. } => {
            Error::Invalid(format!("{engine} didn't answer within {} minutes. Check its window, then re-check.", waited.as_secs() / 60))
        }
        other => Error::Invalid(other.to_string()),
    }
}

/// An engine Cyber CTF doesn't start on this OS.
fn cant_start(engine: &str) -> Error {
    Error::Invalid(format!("Cyber CTF can't start {engine} here; start it yourself, then re-check."))
}

#[cfg(test)]
mod tests;
