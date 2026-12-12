//! The folders the app keeps its data and cache in, worked out before Tauri is built, and the
//! `PATH` the tools are searched on: isothrum-machine works it out
//! ([`isothrum_machine::host::tool_path`]), this sets it.
//!
//! A GUI app on macOS (and some Linux desktops) starts with a minimal `PATH`, not the user's
//! shell's: the folders the tools labs need are installed in are appended once at startup
//! ([`augment`]), then the folders of the tools the app places itself (the OVF Tool, under the
//! app data folder), last and before they exist, so a tool placed while the app runs is found
//! without a restart. On Windows the `PATH` goes stale as installers write theirs to the registry:
//! [`refresh`] merges it back in before each check.

use std::path::PathBuf;

use isothrum_machine::host::tool_path::{self, Env};
use isothrum_runner::{BoxFuture, Exit, OnLine, ProcessError, ProcessRunner, ProcessSpec};

/// The app data folder of the app `identifier`, as Tauri resolves it (`app_data_dir`: the OS's
/// data folder, then the identifier), for startup, before Tauri is built.
pub fn app_data_dir(identifier: &str) -> Option<PathBuf> {
    let data = if cfg!(target_os = "macos") {
        super::home_dir().map(|h| h.join("Library").join("Application Support"))
    } else if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|d| d.is_absolute()).or_else(|| super::home_dir().map(|h| h.join(".local").join("share")))
    };
    data.filter(|d| !d.as_os_str().is_empty()).map(|d| d.join(identifier))
}

/// The app cache folder of the app `identifier`, as Tauri resolves it (`app_cache_dir`: the OS's
/// cache folder, then the identifier), for a process of the app's that runs without Tauri.
pub fn app_cache_dir(identifier: &str) -> Option<PathBuf> {
    let cache = if cfg!(target_os = "macos") {
        super::home_dir().map(|h| h.join("Library").join("Caches"))
    } else if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).filter(|d| d.is_absolute()).or_else(|| super::home_dir().map(|h| h.join(".cache")))
    };
    cache.filter(|d| !d.as_os_str().is_empty()).map(|d| d.join(identifier))
}

/// Merges the `PATH` an installer has since written to the registry (machine, then user), and
/// the tool folders that exist now, into this process's `PATH` (Windows; nothing to merge
/// elsewhere). Children inherit it, so a restart from the app keeps it too. Cheap (two registry
/// reads, through `cx`'s runner): call before each machine check.
pub async fn refresh(cx: &isothrum_machine::Context) {
    let Some(dirs) = tool_path::refreshed(cx, &Env::here()).await else { return };
    #[cfg(windows)]
    if let Ok(path) = std::env::join_paths(dirs) {
        log::info!("PATH refreshed from the registry");
        crate::platform::sys::set_path(&path);
    }
    #[cfg(not(windows))]
    drop(dirs);
}

/// The `PATH` a tool starts with in a process that outlives tool installs (the runner service,
/// which the app starts once and every later app reuses): `env`'s, with each tool folder that
/// exists now appended ([`tool_path::augmented`]). None when it adds nothing. Worked out again on
/// each call, so a tool installed after the process started (Docker Desktop's CLI, in its app or
/// in `~/.docker/bin`) is found without the process's own `PATH` changing.
pub fn for_tool(env: &Env) -> Option<std::ffi::OsString> {
    let dirs = tool_path::augmented(isothrum_runner::this_host(), env, &[])?;
    std::env::join_paths(dirs).ok()
}

/// The `PATH` a tool the app starts itself is searched on (the attack box's shell, a native
/// console's app): [`for_tool`]'s, worked out again now, else this process's. The process's own
/// predates a tool installed since: the lab started, but its shell said `docker` wasn't found
/// until the app restarted.
pub fn search_path() -> Option<std::ffi::OsString> {
    for_tool(&Env::here()).or_else(|| std::env::var_os("PATH"))
}

/// A runner whose tools each start with the `PATH` worked out again for them ([`for_tool`])
/// unless their call sets one. A process's `PATH` predates a tool installed since (Docker Desktop
/// installed from the Machine page): the runner service outlives the app that started it, and the
/// app itself only augments its own at startup. Without this every lab failed with "`docker` is
/// not installed or not on PATH", and the guided setup, finding Docker Desktop's daemon through
/// its bundled CLI but no `docker` on `PATH`, offered "Use Docker Desktop" for the engine already
/// in use.
pub struct FreshPath<R>(pub R);

impl<R: ProcessRunner> ProcessRunner for FreshPath<R> {
    fn run<'a>(&'a self, spec: &'a ProcessSpec, on_line: OnLine<'a>) -> BoxFuture<'a, Result<Exit, ProcessError>> {
        match with_fresh_path(spec, &Env::here()) {
            Some(fresh) => Box::pin(async move { self.0.run(&fresh, on_line).await }),
            None => self.0.run(spec, on_line),
        }
    }
}

/// `spec` with `PATH` set to `env`'s plus the tool folders that exist now: none when its call sets
/// a `PATH` of its own, or nothing would be added.
fn with_fresh_path(spec: &ProcessSpec, env: &Env) -> Option<ProcessSpec> {
    if spec.env.iter().any(|(k, _)| k.eq_ignore_ascii_case("PATH")) {
        return None;
    }
    let path = for_tool(env)?;
    let mut fresh = spec.clone();
    fresh.env.push(("PATH".to_owned(), path.to_string_lossy().into_owned()));
    Some(fresh)
}

/// Puts on `PATH` the folders a GUI launch misses and the folders of the tools the app places
/// itself (`own`, which may not exist yet), while `only` this thread runs.
pub fn augment(only: &crate::platform::sys::SingleThreaded, own: &[PathBuf]) {
    let Some(dirs) = tool_path::augmented(isothrum_runner::this_host(), &Env::here(), own) else { return };
    if let Ok(path) = std::env::join_paths(dirs) {
        crate::platform::sys::set_env_at_startup(only, "PATH", &path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(windows))]
    fn path_of(spec: &ProcessSpec) -> Vec<PathBuf> {
        let (_, path) = spec.env.iter().find(|(k, _)| k == "PATH").expect("a PATH");
        std::env::split_paths(path).collect()
    }

    /// Regression: a process started before Docker Desktop was installed kept its `PATH`: every
    /// lab failed with "`docker` is not installed or not on PATH", and the guided setup offered
    /// "Use Docker Desktop" for the engine in use. A tool folder made after the process started (Docker's per-user CLI folder) is on the next tool's `PATH`.
    #[cfg(not(windows))]
    #[test]
    fn a_tool_folder_made_after_the_process_started_is_on_the_next_tools_path() {
        let home = tempfile::tempdir().expect("a home");
        let env = Env { path: vec![PathBuf::from("/usr/bin"), PathBuf::from("/bin")], home: Some(home.path().to_path_buf()), vars: Vec::new() };
        let spec = ProcessSpec::new("docker", ["info"]);
        let docker_bin = home.path().join(".docker/bin");
        let before = path_of(&with_fresh_path(&spec, &env).expect("a PATH"));
        assert!(!before.contains(&docker_bin), "not there yet: {before:?}");
        std::fs::create_dir_all(&docker_bin).expect("Docker's CLI folder");
        let after = path_of(&with_fresh_path(&spec, &env).expect("a PATH"));
        assert!(after.contains(&docker_bin), "{after:?}");
        assert_eq!(after.get(..2), Some(&env.path[..]), "the process's own entries keep priority");
        assert_eq!(with_fresh_path(&spec, &env).expect("a PATH").program, "docker");
    }

    /// A call that sets its own `PATH` keeps it.
    #[test]
    fn a_call_with_its_own_path_keeps_it() {
        let mut spec = ProcessSpec::new("docker", ["info"]);
        spec.env.push(("PATH".into(), "/only/here".into()));
        assert_eq!(with_fresh_path(&spec, &Env::default()), None);
    }

    /// On this machine, with the PATH a Finder-launched app gets, the tools labs need are
    /// found after `augment()` (opt-in: it changes the process PATH; run single-threaded):
    ///   `cargo test --lib finder_path_finds_tools -- --ignored --test-threads=1`
    #[test]
    #[ignore = "changes the process PATH: run alone, with --test-threads=1"]
    fn finder_path_finds_tools() {
        // SAFETY: run alone, with --test-threads=1 (see the `ignore` reason).
        #[allow(unsafe_code, reason = "this test runs alone, so it is the only thread")]
        let only = unsafe { crate::platform::sys::SingleThreaded::assume() };
        crate::platform::sys::set_env_at_startup(&only, "PATH", std::ffi::OsStr::new("/usr/bin:/bin:/usr/sbin:/sbin"));
        let found = |tool: &str| std::process::Command::new(tool).arg("--version").output().is_ok();
        assert!(!found("docker"), "docker should be missing on the bare Finder PATH");
        augment(&only, &[]);
        for tool in ["docker", "vagrant"] {
            assert!(found(tool), "{tool} not found after augment(); PATH={:?}", std::env::var("PATH"));
        }
        let compose = std::process::Command::new("docker").args(["compose", "version", "--short"]).output().unwrap();
        assert!(compose.status.success(), "docker compose plugin not found");
    }

    /// The data folder worked out at startup, before Tauri is built, is the one Tauri resolves:
    /// the OVF Tool the setup places there is on the `PATH` the app started with.
    #[test]
    fn the_startup_data_folder_is_the_one_tauri_resolves() {
        let t = crate::testing::test_app::TestApp::new();
        let identifier = &t.handle().config().identifier;
        assert_eq!(app_data_dir(identifier).as_deref(), Some(t.data()));
    }

    /// The startup cache folder is the OS's cache folder, then the app's identifier.
    #[test]
    fn the_startup_cache_folder_is_the_oss_then_the_apps() {
        let cache = app_cache_dir("org.cyberctf.test").unwrap();
        assert!(cache.is_absolute() && cache.ends_with("org.cyberctf.test"), "{}", cache.display());
    }
}
