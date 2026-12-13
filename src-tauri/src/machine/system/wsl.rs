//! WSL 2 on Windows, as the launcher keeps it: isothrum-machine says where WSL 2 stands
//! ([`isothrum_machine::wsl`], its readiness classifier over `wsl.exe`, the registry and WMI); the
//! launcher remembers what it did itself, by boot (its own "Turn on WSL 2", and the restart it made
//! for it, handed to the check as [`Marks`]), and restarts Windows to finish turning WSL 2 or
//! Hyper-V on.

#![cfg_attr(not(windows), allow(dead_code, reason = "off Windows only the UI's types and the tests use most of this"))]

pub use isothrum_machine::wsl::WslState;
use isothrum_machine::wsl::{Marks, Wsl};
use serde::Serialize;

use crate::error::Error;
use crate::platform::AppDirs;

/// The WSL part of the system check (Windows only).
#[derive(Serialize, Clone, Debug, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct WslReport {
    /// Whether WSL 2 is on, waits for a restart, or is missing.
    pub state: WslState,
    /// Whether a restart from Cyber CTF opens it again once the player signs back in.
    pub reopens_after_restart: bool,
    /// The Virtual Machine Platform is on but no hypervisor runs, a restart having (likely)
    /// passed: virtualization is probably off in the firmware (BIOS/UEFI).
    pub virtualization_off: bool,
}

// ---------- What Cyber CTF did, by boot ----------

/// The app data file holding the boot time at which "Turn on WSL 2" last ran.
const INSTALL_MARK: &str = "wsl-install-boot";
/// The app data file holding the boot time in which Cyber CTF restarted Windows for WSL.
pub(super) const RESTART_MARK: &str = "wsl-restart-boot";
/// The app data file holding the boot time at which Cyber CTF turned Hyper-V on.
const HYPERV_MARK: &str = "hyperv-on-boot";

/// Boot times read a second or so apart within one boot (they're derived from the uptime);
/// two boots are minutes apart.
fn same_boot(a: u64, b: u64) -> bool {
    a.abs_diff(b) <= 30
}

/// Remembers boot `boot` in the mark `name`. One that can't be written is logged: the check then
/// can't tell, after the app is opened again, that a restart is due for WSL or was made for it.
pub(super) fn mark(dirs: &AppDirs, name: &str, boot: u64) {
    let written = dirs.data().and_then(|data| crate::platform::atomic_file::write(&data.join(name), boot.to_string()).map_err(Error::from));
    if let Err(e) = written {
        log::warn!("couldn't keep the WSL mark {name}: {e}");
    }
}

pub(super) fn marked_boot(dirs: &AppDirs, name: &str) -> Option<u64> {
    std::fs::read_to_string(dirs.data_file(name)?).ok()?.trim().parse().ok()
}

/// Forgets the mark `name`; one that isn't there is forgotten already. One that can't be removed
/// is logged: the check would go on reading it.
pub(super) fn unmark(dirs: &AppDirs, name: &str) {
    let Some(f) = dirs.data_file(name) else { return };
    if let Err(e) = crate::platform::fs::remove_if_present(&f) {
        log::warn!("couldn't remove the WSL mark {}: {e}", f.display());
    }
}

/// Remembers that "Turn on WSL 2" ran in this boot, so the check asks for the restart even
/// after the app was closed and opened again before it. A new install starts over: the next
/// restart is one to ask for again.
pub fn mark_installed(dirs: &AppDirs) {
    mark(dirs, INSTALL_MARK, sysinfo::System::boot_time());
    unmark(dirs, RESTART_MARK);
}

/// Whether "Turn on WSL 2" ran in boot `boot` (a mark from an earlier boot is removed).
fn installed_this_boot(dirs: &AppDirs, boot: u64) -> bool {
    marked_this_boot(dirs, INSTALL_MARK, boot)
}

/// Whether the mark `name` is of boot `boot` (one from an earlier boot is removed).
fn marked_this_boot(dirs: &AppDirs, name: &str, boot: u64) -> bool {
    match marked_boot(dirs, name) {
        Some(marked) if same_boot(marked, boot) => true,
        Some(_) => {
            unmark(dirs, name);
            false
        }
        None => false,
    }
}

/// Remembers that Cyber CTF turned Hyper-V on in this boot: the feature starts at the next
/// restart, so the setup asks for one until then (Hyper-V reads as off meanwhile).
pub fn mark_hyperv_on(dirs: &AppDirs) {
    mark(dirs, HYPERV_MARK, sysinfo::System::boot_time());
}

/// Whether Cyber CTF turned Hyper-V on in this boot, so a restart is due for it.
pub fn hyperv_on_this_boot(dirs: &AppDirs) -> bool {
    marked_this_boot(dirs, HYPERV_MARK, sysinfo::System::boot_time())
}

/// Whether Cyber CTF restarted Windows for WSL in a boot before `boot`.
fn restarted_for_wsl(dirs: &AppDirs, boot: u64) -> bool {
    marked_boot(dirs, RESTART_MARK).is_some_and(|marked| !same_boot(marked, boot))
}

/// What Cyber CTF did itself in this boot and the ones before, for isothrum-machine's check.
pub fn marks(dirs: &AppDirs) -> Marks {
    let boot = sysinfo::System::boot_time();
    Marks { installed_this_boot: installed_this_boot(dirs, boot), restarted_for_wsl: restarted_for_wsl(dirs, boot) }
}

/// What the check found, as the launcher reports it, and what it remembers: once WSL 2 is ready,
/// the restart done for it is forgotten.
pub fn report(dirs: &AppDirs, found: &Wsl) -> WslReport {
    remember(dirs, found.state);
    log_if_changed(&format!("WSL check: {:?} -> {:?}", found.probes, found.state));
    WslReport { state: found.state, reopens_after_restart: super::restart::reopen_command().is_some(), virtualization_off: found.virtualization_off }
}

/// Forgets the restart made for WSL once it is ready (`state`).
fn remember(dirs: &AppDirs, state: WslState) {
    if state == WslState::Ready {
        unmark(dirs, RESTART_MARK);
    }
}

/// Logs a WSL check's `outcome` at `info` when it differs from the last one, else at `debug`, so
/// a Machine page left open doesn't fill the log with the same line; whether it was new (the
/// name says it logs).
fn log_if_changed(outcome: &str) -> bool {
    static LAST: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
    let mut last = LAST.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let new = *last != outcome;
    if new {
        log::info!("{outcome}");
        outcome.clone_into(&mut last);
    } else {
        log::debug!("{outcome}");
    }
    new
}

#[cfg(test)]
mod tests;
