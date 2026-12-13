//! Restarting Windows to finish turning a feature on (WSL 2, Hyper-V): one restart per
//! countdown whichever feature and window asks, the app reopened once at the next sign-in
//! (`RunOnce`), WSL marked as restarted for (its mark is [`super::wsl`]'s).

use super::wsl::{RESTART_MARK, mark, unmark};
use crate::error::{Error, Result};
use crate::machine::setup::WindowsFeature;
use crate::platform::AppDirs;

/// The note Windows shows while it counts down, when the UI sends none.
pub(super) const DEFAULT_REASON: &str = "Cyber CTF: restarting to finish turning on WSL 2.";

/// The restart note: one line, at most 200 characters (shutdown.exe takes 512).
pub(super) fn reason(text: &str) -> Result<String> {
    let text = text.trim();
    if text.chars().count() > 200 || text.chars().any(char::is_control) {
        return Err(Error::Invalid("The restart note must be one line of at most 200 characters.".into()));
    }
    Ok(if text.is_empty() { DEFAULT_REASON.to_string() } else { text.to_string() })
}

/// The restart of this run of the app, in its state: each window has its own WSL step (and the
/// onboarding remounts it), but Windows restarts once and `RunOnce` is written once. It holds when the last
/// restart was scheduled; asks take turns on it, so a second one hears how the first went.
#[derive(Default)]
pub(crate) struct Restart(pub(super) tokio::sync::Mutex<Option<std::time::Instant>>);

/// Opening the app once at the next sign-in (shared across the command's await: `Sync`).
pub(super) trait Reopen {
    /// Registers it; whether it was written.
    fn register(&self) -> bool;
    fn unregister(&self);
}

/// How long Windows counts down to the restart.
pub(super) const RESTART_AFTER: std::time::Duration = std::time::Duration::from_secs(5);

/// How long past its countdown a scheduled restart still stands for the next ask: Windows takes a
/// while to close the apps. Later, the app still running, it was called off (`shutdown /a`) and
/// the next ask schedules it again.
pub(super) const RESTART_LAPSES: std::time::Duration = std::time::Duration::from_secs(60);

/// Asks Windows to restart in a few seconds ([`isothrum_machine::setup::schedule_restart`]), once
/// per countdown: a second ask while it counts down (another window, a remounted step, the other
/// feature, or a restart Windows has scheduled already) is the same restart, once the first ask
/// has it scheduled; an ask while the first is still asking waits for its outcome. A restart for
/// WSL is marked as one even when it joins one asked for Hyper-V. `RunOnce` is removed again only
/// if this call wrote it and the restart couldn't be scheduled.
pub(super) async fn schedule_restart(
    (rt, dirs): (&crate::runtime::Context, &AppDirs),
    restart: &Restart,
    reason: &str,
    reopen: &(dyn Reopen + Sync),
    feature: WindowsFeature,
) -> Result<()> {
    let mut scheduled = restart.0.lock().await;
    // WSL's own mark: Hyper-V's restart alone is no restart for WSL (its turned-on mark expires
    // with this boot by itself), but one WSL asks for too is.
    let for_wsl = feature == WindowsFeature::Wsl;
    if for_wsl {
        mark(dirs, RESTART_MARK, sysinfo::System::boot_time());
    }
    if scheduled.is_some_and(|at| at.elapsed() < RESTART_AFTER + RESTART_LAPSES) {
        return Ok(());
    }
    let registered = reopen.register();
    match isothrum_machine::setup::schedule_restart(&rt.machine(), RESTART_AFTER, reason).await {
        Ok(_) => {
            *scheduled = Some(std::time::Instant::now());
            Ok(())
        }
        Err(e) => {
            if registered {
                reopen.unregister();
            }
            if for_wsl {
                unmark(dirs, RESTART_MARK);
            }
            *scheduled = None;
            Err(Error::Invalid(e.to_string()))
        }
    }
}

/// Restarts Windows in a few seconds (`shutdown /r`), to finish turning WSL 2 (or Hyper-V) on. Before that,
/// asks Windows to open Cyber CTF once when the player signs back in (`RunOnce`). Once per
/// countdown of the app's `restart`. Windows only.
pub async fn machine_restart(rt: &crate::runtime::Context, dirs: AppDirs, restart: &Restart, reason: String, feature: WindowsFeature) -> Result<()> {
    let reason = self::reason(&reason)?;
    if !cfg!(windows) {
        return Err(Error::Invalid("Restarting from Cyber CTF is only available on Windows.".into()));
    }
    schedule_restart((rt, &dirs), restart, &reason, &*reopen_here(rt), feature).await
}

/// How the app opens again once Windows restarted: the player's `RunOnce`, on `rt`'s machine when
/// it is this one. A unit test's machine is its own: it never restarts the computer it runs on,
/// nor writes its `RunOnce`.
#[cfg(windows)]
fn reopen_here(rt: &crate::runtime::Context) -> Box<dyn Reopen + Send + Sync> {
    let machines = rt.machine.tools.are_the_machines();
    Box::new(windows::UserRunOnce(if machines { windows::reopen_command() } else { None }))
}

/// Anywhere but Windows, nothing reopens the app (nothing restarts it either).
#[cfg(not(windows))]
fn reopen_here(_: &crate::runtime::Context) -> Box<dyn Reopen + Send + Sync> {
    struct Nowhere;
    impl Reopen for Nowhere {
        fn register(&self) -> bool {
            false
        }
        fn unregister(&self) {}
    }
    Box::new(Nowhere)
}

/// The command that opens this app again, for `RunOnce`: the executable itself, or for the
/// Store (MSIX) build, whose executable can't be started by path, its app through the shell.
/// (The Store build writes the real `RunOnce`: its manifest turns registry virtualization off.)
#[cfg(any(windows, test))]
pub(super) fn reopen_line(exe: &str) -> Option<String> {
    if exe.is_empty() || exe.contains('"') {
        return None;
    }
    let parts: Vec<&str> = exe.split(['\\', '/']).collect();
    if let Some(i) = parts.iter().position(|p| p.eq_ignore_ascii_case("WindowsApps")) {
        // `<Name>_<Version>_<Arch>_<ResourceId>_<PublisherId>`: the family is `<Name>_<PublisherId>`.
        let folder: Vec<&str> = parts.get(i + 1)?.split('_').collect();
        let (name, publisher) = (folder.first()?, folder.last()?);
        let plain = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
        if folder.len() < 5 || !plain(name) || !plain(publisher) {
            return None;
        }
        return Some(format!(r"explorer.exe shell:AppsFolder\{name}_{publisher}!CyberCTF"));
    }
    Some(format!("\"{exe}\""))
}

/// [`reopen_line`] for the executable at `exe` (the setup's own reopen, `system::reopen`).
#[cfg(windows)]
pub(super) fn reopen_line_for(exe: &std::path::Path) -> Option<String> {
    reopen_line(exe.to_str()?)
}

/// The command line that opens this app again at the next sign-in, when there is one (Windows).
pub(super) fn reopen_command() -> Option<String> {
    #[cfg(windows)]
    {
        windows::reopen_command()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(windows)]
pub(super) mod windows {
    #[cfg(test)]
    use crate::platform::sys::{Hive, registry_value_exists};
    use crate::platform::sys::{delete_user_registry_value, set_user_registry_string};

    const RUN_ONCE: &str = r"Software\Microsoft\Windows\CurrentVersion\RunOnce";
    const RUN_ONCE_NAME: &str = "CyberCTF";

    /// The command line that opens this app again, when there is one.
    pub fn reopen_command() -> Option<String> {
        super::reopen_line(std::env::current_exe().ok()?.to_str()?)
    }

    /// The player's own `RunOnce` (no admin rights), opening `.0` at the next sign-in.
    pub struct UserRunOnce(pub Option<String>);

    impl super::Reopen for UserRunOnce {
        fn register(&self) -> bool {
            self.0.as_deref().is_some_and(|line| set_run_once(RUN_ONCE_NAME, line))
        }

        fn unregister(&self) {
            delete_run_once(RUN_ONCE_NAME);
        }
    }

    pub(in crate::machine::system) fn set_run_once(name: &str, line: &str) -> bool {
        set_user_registry_string(RUN_ONCE, name, line)
    }

    pub(in crate::machine::system) fn delete_run_once(name: &str) {
        delete_user_registry_value(RUN_ONCE, name);
    }

    #[cfg(test)]
    pub(in crate::machine::system) fn run_once_exists(name: &str) -> Option<bool> {
        registry_value_exists(Hive::CurrentUser, RUN_ONCE, name)
    }
}
