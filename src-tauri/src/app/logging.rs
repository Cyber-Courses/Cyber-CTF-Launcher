//! The log file: what a player can send when something went wrong. A release build has no
//! console (on Windows its stderr goes nowhere), so without it a crash leaves no trace.
//!
//! Files live in the app's log folder (`%LOCALAPPDATA%\org.cyberctf.desktop\logs` on Windows,
//! `~/Library/Logs/org.cyberctf.desktop` on macOS, `~/.local/share/org.cyberctf.desktop/logs` on
//! Linux): `cyberctf.log`, the app's. A lab's operations are the runner service's, which records
//! them in the run's journal (`cyberctf labs logs <lab>`).
//!
//! They record `info` and above; `CYBERCTF_LOG` (`error`, `warn`, `info`, `debug`, `trace`) sets
//! another level for the run. Every line is redacted first (`platform::redact`): a token,
//! password or key that reaches a log line is replaced, so the files can be sent on.

use std::path::PathBuf;

use tauri::plugin::TauriPlugin;
use tauri::{Manager, Runtime};
use tauri_plugin_log::{RotationStrategy, Target, TargetKind, TimezoneStrategy};

use crate::platform::redact::redact;

/// A file is rotated past this size; the last few are kept, so the folder stays small.
const MAX_FILE_BYTES: u128 = 2 * 1024 * 1024;
const KEEP_FILES: usize = 4;

/// The app's log file.
pub const APP_LOG: &str = "cyberctf";

/// The variable that sets the log level for a run.
pub const LEVEL_VAR: &str = "CYBERCTF_LOG";

/// The log plugin writing to `<log dir>/<file_name>.log`, and to stdout in development, at the
/// level `CYBERCTF_LOG` sets (info without it), each line redacted.
///
/// One file per writer: Windows can't rename a file another process holds open, so two processes
/// rotating the same file would fail. The app has one instance, so it gets its own file.
pub fn plugin<R: Runtime>(file_name: &str) -> TauriPlugin<R> {
    let mut builder = tauri_plugin_log::Builder::new()
        .clear_targets()
        .target(redacted(TargetKind::LogDir { file_name: Some(file_name.to_owned()) }))
        .level(level(std::env::var(LEVEL_VAR).ok().as_deref()))
        .max_file_size(MAX_FILE_BYTES)
        .rotation_strategy(RotationStrategy::KeepSome(KEEP_FILES))
        .timezone_strategy(TimezoneStrategy::UseLocal);
    if cfg!(debug_assertions) {
        builder = builder.target(redacted(TargetKind::Stdout));
    }
    builder.build()
}

/// A log target whose lines (the whole formatted line, its time and level included) are
/// redacted before they are written.
fn redacted(kind: TargetKind) -> Target {
    Target::new(kind).format(|out, line, _record| out.finish(format_args!("{}", redact(&line.to_string()))))
}

/// The log level `CYBERCTF_LOG` names (`setting`, any case), info when it is unset or names none:
/// a level that can't be read keeps the default rather than silencing the log.
fn level(setting: Option<&str>) -> log::LevelFilter {
    setting.and_then(|s| s.trim().parse().ok()).unwrap_or(log::LevelFilter::Info)
}

/// The folder the log files are in.
pub fn log_dir(app: &crate::AppHandle) -> crate::error::Result<PathBuf> {
    app.path().app_log_dir().map_err(|e| crate::error::Error::Invalid(format!("no log folder: {e}")))
}

/// Opens the log folder in the system's file manager (Settings > About), so a player can send
/// the files to support.
pub fn open_log_folder(app: &crate::AppHandle) -> crate::error::Result<()> {
    let dir = log_dir(app)?;
    std::fs::create_dir_all(&dir)?;
    super::open_folder(&dir)
}

/// Records every panic in the log file, with where it happened and a backtrace, then runs the
/// default hook (stderr). A panic in an async task doesn't end the app, so without this it would
/// pass unseen; one on the main thread does, and this is its only trace.
pub fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let backtrace = std::backtrace::Backtrace::force_capture();
        log::error!("panic on thread '{}': {info}\n{backtrace}", thread.name().unwrap_or("<unnamed>"));
        log::logger().flush();
        previous(info);
    }));
}

/// The first lines of a session's log: which build, on what, from where. Enough to tell a Store
/// install from an NSIS one, or an x64 build running under emulation on ARM.
pub fn log_startup(app: &crate::AppHandle, role: &str) {
    let exe = std::env::current_exe().map_or_else(|e| format!("<unknown: {e}>"), |p| p.display().to_string());
    log::info!(
        "Cyber CTF {} {role} starting: {} {} ({}), pid {}, exe {exe}",
        app.package_info().version,
        std::env::consts::OS,
        std::env::consts::ARCH,
        os_version(),
        std::process::id(),
    );
    if let Some(problem) = level_problem(std::env::var(LEVEL_VAR).ok().as_deref()) {
        log::warn!("{problem}");
    }
}

/// What is wrong with `CYBERCTF_LOG`'s value (`setting`), if it names no level. A blank one is
/// unset, like every variable the launcher reads.
fn level_problem(setting: Option<&str>) -> Option<String> {
    let setting = setting.filter(|s| !s.trim().is_empty())?;
    setting
        .trim()
        .parse::<log::LevelFilter>()
        .is_err()
        .then(|| format!("{LEVEL_VAR}={setting:?} isn't a log level (error, warn, info, debug, trace): logging at info"))
}

fn os_version() -> String {
    sysinfo::System::long_os_version().unwrap_or_else(|| "unknown OS version".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_folder_is_the_apps_own() {
        let t = crate::testing::test_app::TestApp::new();
        let dir = log_dir(t.handle()).unwrap();
        assert!(dir.is_absolute(), "{}", dir.display());
    }

    #[test]
    fn the_log_level_comes_from_cyberctf_log() {
        assert_eq!(level(None), log::LevelFilter::Info);
        assert_eq!(level(Some("debug")), log::LevelFilter::Debug);
        assert_eq!(level(Some(" TRACE ")), log::LevelFilter::Trace);
        assert_eq!(level(Some("warn")), log::LevelFilter::Warn);
        assert_eq!(level(Some("off")), log::LevelFilter::Off);
        assert_eq!(level(Some("loud")), log::LevelFilter::Info, "a level that isn't one keeps the default");
        assert_eq!(LEVEL_VAR, "CYBERCTF_LOG");
        assert_eq!(level_problem(None), None);
        assert_eq!((level_problem(Some("")), level_problem(Some("  "))), (None, None), "blank is unset");
        assert_eq!(level_problem(Some("debug")), None);
        assert_eq!(level_problem(Some("loud")).as_deref(), Some(r#"CYBERCTF_LOG="loud" isn't a log level (error, warn, info, debug, trace): logging at info"#));
    }

    #[test]
    fn the_log_plugin_is_built_for_the_apps_file() {
        // Built, not installed: a test process keeps its own logger.
        let plugin = plugin::<tauri::test::MockRuntime>("cyberctf-test");
        assert_eq!(tauri::plugin::Plugin::name(&plugin), "log");
    }

    #[test]
    fn the_log_folder_opens_in_the_file_manager_or_says_why_not() {
        let t = crate::testing::test_app::TestApp::new();
        open_log_folder(t.handle()).unwrap();
        let dir = log_dir(t.handle()).unwrap();
        assert!(dir.is_dir(), "made first");
        assert_eq!(crate::app::links::opened(), [dir.display().to_string()]);
        crate::app::links::fail_opening(Some("no file manager"));
        let err = open_log_folder(t.handle()).unwrap_err().to_string();
        crate::app::links::fail_opening(None);
        assert!(err.starts_with("couldn't open ") && err.ends_with(": no file manager"), "{err}");
    }

    #[test]
    fn a_session_says_its_build_first_and_a_panic_is_logged_with_where_it_happened() {
        let t = crate::testing::test_app::TestApp::new();
        log_startup(t.handle(), "app");
        install_panic_hook();
        // The hook logs on the panicking thread: read there, once the panic is caught.
        let logged = std::thread::Builder::new()
            .name("panicking".into())
            .spawn(|| {
                crate::testing::logs::take_warnings();
                assert!(std::panic::catch_unwind(|| panic!("on purpose")).is_err());
                crate::testing::logs::take_warnings()
            })
            .unwrap()
            .join()
            .unwrap();
        // The default hook back: the app's takes a backtrace on every panic, slow on Windows, and
        // the other tests' panics (on purpose, most) don't need one.
        drop(std::panic::take_hook());
        assert!(logged.iter().any(|l| l.contains("panic on thread 'panicking': ") && l.contains("on purpose")), "{logged:?}");
        assert_ne!(os_version(), "");
    }
}
