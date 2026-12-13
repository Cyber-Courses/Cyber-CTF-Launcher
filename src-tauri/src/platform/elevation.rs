//! How a step that needs an administrator is elevated. The app (and the command line on a
//! terminal) asks the player: pkexec's password prompt on Linux, the macOS administrator prompt,
//! Windows' UAC prompt. Unattended (the command line with `--yes` and no terminal: a script, a
//! fresh machine set up from a test harness) nobody is there to answer a prompt, so none may be
//! raised: the process is an administrator already, or (Linux, macOS) sudo runs the step without asking
//! (`sudo -n`, refused at once rather than waiting on a password). [`check_unattended`] tells
//! whether elevation can happen before anything runs.

#[cfg(not(test))]
use std::sync::atomic::{AtomicBool, Ordering};

use crate::error::{Error, Result};

/// Whether this process elevates unattended (see the module).
#[cfg(not(test))]
static UNATTENDED: AtomicBool = AtomicBool::new(false);

#[cfg(test)]
thread_local! {
    /// Per test thread in unit tests: a command-line test going unattended leaves the install
    /// tests running beside it as the app (prompting).
    static UNATTENDED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Elevates unattended from now on (`true`), or through the prompts (`false`, the default).
pub fn set_unattended(on: bool) {
    #[cfg(not(test))]
    UNATTENDED.store(on, Ordering::SeqCst);
    #[cfg(test)]
    UNATTENDED.with(|u| u.set(on));
}

/// Whether this process elevates unattended.
pub fn unattended() -> bool {
    #[cfg(not(test))]
    return UNATTENDED.load(Ordering::SeqCst);
    #[cfg(test)]
    return UNATTENDED.with(std::cell::Cell::get);
}

/// Whether this process runs as root (an administrator, on Windows: elevated).
pub fn is_root() -> bool {
    #[cfg(unix)]
    return crate::platform::sys::is_root();
    #[cfg(windows)]
    return crate::platform::sys::is_elevated();
}

/// What an unattended elevation needs, said when it's missing.
const CANT_ELEVATE: &str = "Nothing can be installed unattended here: no prompt may be shown, and this process can't act as an administrator without one.";

/// Whether this process can elevate unattended: it is an administrator (root, an elevated
/// Windows shell), or on Linux and macOS sudo runs a command without a password (`sudo -n true`, through
/// the platform's process runner, which a test scripts). Run before a setup starts, so it fails before
/// anything changed rather than at its first root step.
///
/// # Errors
///
/// Why it can't, with what to do.
pub async fn check_unattended(runner: &dyn isothrum_runner::ProcessRunner) -> Result<()> {
    if is_root() {
        return Ok(());
    }
    if cfg!(unix) {
        if crate::platform::exec::run(runner, "sudo", &["-n", "true"], None).await.is_ok() {
            return Ok(());
        }
        return Err(Error::Refused(format!("{CANT_ELEVATE} Run it as root, or where sudo needs no password, or on a terminal without --yes to be asked.")));
    }
    let how = if cfg!(windows) { "Run it from an elevated (administrator) terminal" } else { "Run it as root (sudo)" };
    Err(Error::Refused(format!("{CANT_ELEVATE} {how}, or on a terminal without --yes to be asked.")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use isothrum_runner::fake::{FakeProcesses, Reply};

    /// A machine whose `sudo -n true` answers `reply`, and that runs nothing else.
    fn sudo_answering(reply: fn() -> Reply) -> FakeProcesses {
        FakeProcesses::model(move |call| if call.program == "sudo" && call.args == ["-n", "true"] { reply() } else { Reply::missing() })
    }

    /// An administrator elevates unattended. Anyone else does where sudo asks no password (Linux
    /// and macOS), and is otherwise refused before anything runs, told how to run it instead.
    #[tokio::test]
    async fn unattended_elevation_takes_an_administrator_or_a_sudo_asking_nothing() {
        let answers = sudo_answering(|| Reply::ok(""));
        let asks = sudo_answering(|| Reply::fail(1, "sudo: a password is required"));
        if is_root() {
            assert!(check_unattended(&asks).await.is_ok(), "an administrator needs no sudo");
            assert!(asks.calls().is_empty(), "{:?}", asks.calls());
            return;
        }
        let refused = check_unattended(&asks).await.unwrap_err().to_string();
        assert!(refused.starts_with(CANT_ELEVATE), "{refused}");
        if cfg!(unix) {
            assert!(check_unattended(&answers).await.is_ok());
            assert!(refused.contains("where sudo needs no password"), "{refused}");
        } else {
            assert!(check_unattended(&answers).await.is_err(), "sudo isn't asked off Unix");
            assert!(refused.contains("elevated (administrator) terminal"), "{refused}");
            assert!(answers.calls().is_empty(), "{:?}", answers.calls());
        }
    }
}
