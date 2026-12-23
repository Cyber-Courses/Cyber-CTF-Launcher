//! The runner service this app hosts: the `cyberctf` command line's executable, run as `<exe>
//! serve --home <home> [--detach]` (internal, never listed), is the Isothrum runner service of a
//! home. The app and the command line connect with `isothrum_client::Client::connect_exact`, which
//! starts that executable as the service when none of this release and build runs, so the service a
//! client meets is always of the client's own release: whichever starts it first serves the other,
//! as Docker Desktop and the `docker` command share one engine, and an older one left by a partial
//! update is replaced (or, still busy, said so). One service per home, whatever starts it.
//!
//! Both clients name the same executable ([`service_executable`]): Isothrum tells builds apart by
//! the file it would start (its size and modification time), so with each starting its own the app
//! and the command line of one release replaced each other's service, and one busy with a lab's
//! start left the other unable to reach the runner at all.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use isothrum_runner::{Runner, RunnerConfig, SystemProcesses};
use isothrum_service::{RunnerEngine, ServeOptions, Service};

/// How long a detached service waits with no client and no operation before it exits: it doesn't
/// outlive the app (or the command line) that started it for long.
const IDLE: Duration = Duration::from_secs(300);

/// What `serve` was asked: the home, and whether it runs detached (started by a client).
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Serve {
    /// The runner's home.
    pub(crate) home: PathBuf,
    /// Started by a client, its terminal not its own: it idles out.
    pub(crate) detach: bool,
}

/// The `serve` request in `args` (the program's arguments, its name first): none when the
/// program isn't run as the service; an error when it is but names no home (it never guesses one).
/// Read as the OS gives them: an argument that isn't UTF-8 (a lab folder's path given to the
/// command line) is no reason to panic, and a home that isn't is still a path.
pub(crate) fn request(args: impl IntoIterator<Item = OsString>) -> Option<std::result::Result<Serve, String>> {
    let args: Vec<OsString> = args.into_iter().skip(1).collect();
    if args.first().is_none_or(|a| a != "serve") {
        return None;
    }
    let mut home = None;
    let mut detach = false;
    let mut rest = args.iter().skip(1);
    while let Some(arg) = rest.next() {
        if arg == "--home" {
            home = rest.next().map(PathBuf::from);
        } else if arg == "--detach" {
            detach = true;
        } else {
            return Some(Err(format!("serve: unknown argument `{}`", arg.to_string_lossy())));
        }
    }
    Some(match home {
        Some(home) if home.is_absolute() => Ok(Serve { home, detach }),
        Some(home) => Err(format!("serve: --home must be an absolute path, not `{}`", home.display())),
        None => Err("serve: --home <home> is required".into()),
    })
}

/// This process's exit code as the runner service, when `args` (the program's, its name first)
/// ask for it (`serve`, see [`request`]): served until it ends, or 2 when the request is wrong (said
/// on stderr). None when the program isn't run as the service. Both executables answer it: each
/// client starts its own executable as the service (`Client::connect_exact`).
pub(crate) fn serve_if_asked(args: impl IntoIterator<Item = OsString>) -> Option<i32> {
    Some(match request(args)? {
        Ok(serve) => main(serve),
        Err(why) => {
            eprintln!("{why}");
            2
        }
    })
}

/// The command line's executable, without its `.exe` on Windows.
const CLI: &str = "cyberctf";

/// The executable both clients start as the runner service: the `cyberctf` command line beside
/// this one (the app's bundles put it there on every platform), else this executable itself (the
/// command line, or an app run without it, as in `tauri dev`). A test serves its home in its own
/// process instead (`testing::service`).
#[cfg(not(test))]
pub(crate) fn service_executable() -> Option<PathBuf> {
    std::env::current_exe().ok().map(|exe| service_executable_of(&exe))
}

/// [`service_executable`] for a client running as `exe`.
fn service_executable_of(exe: &std::path::Path) -> PathBuf {
    let cli = exe.with_file_name(format!("{CLI}{}", std::env::consts::EXE_SUFFIX));
    if cli.is_file() { cli } else { exe.to_path_buf() }
}

/// Runs the service `serve` asks for, in this process, until it is asked to stop (a client's
/// `shutdown`, Ctrl-C) or, detached, idles out: the process's exit code.
pub(crate) fn main(serve: Serve) -> i32 {
    let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(e) => {
            eprintln!("serve: no runtime: {e}");
            return 1;
        }
    };
    match runtime.block_on(run(serve)) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("serve: {e}");
            1
        }
    }
}

/// The runner the service of `home` runs, on this host's tools (`processes`): a run's docker
/// calls go to the Docker context its start recorded (the runner's own). Each tool starts with
/// the tool folders that exist at that moment on its `PATH`
/// ([`FreshPath`](crate::platform::env_path::FreshPath)).
pub(crate) fn runner_config(home: &std::path::Path, processes: &SystemProcesses) -> RunnerConfig {
    let mut config = RunnerConfig::new(home);
    config.processes = Arc::new(crate::platform::env_path::FreshPath(processes.clone()));
    config
}

/// Serves `serve.home` (see [`main`]).
async fn run(serve: Serve) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let service = Service::hold(serve.home)?;
    let processes = SystemProcesses::default();
    let runner = Arc::new(Runner::new(runner_config(service.home(), &processes))?);
    let stop: isothrum_service::StopSignal = Box::new(|| {
        Box::pin(async {
            if tokio::signal::ctrl_c().await.is_err() {
                // No signal handler: a client's `shutdown` or the idle time stop the service.
                std::future::pending::<()>().await;
            }
        })
    });
    let mut options = ServeOptions::new(Arc::new(RunnerEngine::new(runner)), stop);
    options.tools = Some(processes);
    options.idle = serve.detach.then_some(IDLE);
    // The launcher reaps its own expired labs (the app's reaper, with the account's credentials a
    // cloud lab's `down` needs, which the service has none of): the service's reaper never runs.
    options.reap_every = None;
    service.serve(options).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Serve, request, service_executable_of};
    use std::ffi::OsString;
    use std::path::PathBuf;

    #[test]
    fn the_app_and_the_command_line_start_one_executable_as_the_service() {
        // Regression: each started its own, so Isothrum saw two builds of one release, and a
        // `cyberctf labs start` replaced the app's service (the app then said the runner was busy).
        let dir = tempfile::tempdir().unwrap();
        let named = |name: &str| dir.path().join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        let (app, cli) = (named("cyberctf-desktop"), named("cyberctf"));
        std::fs::write(&app, b"app").unwrap();
        // Without the command line beside it, the app serves with its own executable.
        assert_eq!(service_executable_of(&app), app);
        std::fs::write(&cli, b"cli").unwrap();
        assert_eq!(service_executable_of(&app), cli, "the app starts the command line");
        assert_eq!(service_executable_of(&cli), cli, "the command line starts itself");
        // A folder of that name is no executable.
        let other = tempfile::tempdir().unwrap();
        std::fs::create_dir(other.path().join(format!("cyberctf{}", std::env::consts::EXE_SUFFIX))).unwrap();
        let lone = other.path().join("cyberctf-desktop");
        assert_eq!(service_executable_of(&lone), lone);
    }

    fn args(list: &[&str]) -> Vec<OsString> {
        std::iter::once("cyberctf-desktop").chain(list.iter().copied()).map(OsString::from).collect()
    }

    #[test]
    fn serve_is_asked_for_by_name_with_an_absolute_home_and_never_guesses_one() {
        assert_eq!(request(args(&[])), None, "the app itself");
        assert_eq!(request(args(&["cyberctf://lab/x"])), None, "a deep link");
        assert_eq!(request(args(&["labs", "serve"])), None, "serve only as the first argument");
        let home = if cfg!(windows) { r"C:\data\isothrum" } else { "/data/isothrum" };
        assert_eq!(request(args(&["serve", "--home", home, "--detach"])), Some(Ok(Serve { home: PathBuf::from(home), detach: true })));
        assert_eq!(request(args(&["serve", "--home", home])), Some(Ok(Serve { home: PathBuf::from(home), detach: false })));
        assert!(request(args(&["serve"])).unwrap().unwrap_err().contains("--home <home> is required"));
        assert!(request(args(&["serve", "--home", "relative"])).unwrap().unwrap_err().contains("absolute"));
        assert!(request(args(&["serve", "--home", home, "--port", "1"])).unwrap().unwrap_err().contains("unknown argument `--port`"));
    }

    #[cfg(unix)]
    #[test]
    fn an_argument_that_isnt_utf8_is_read_not_a_panic() {
        // Regression: the arguments were read as Strings before clap ran, and `cyberctf labs
        // install <folder>` panicked on a folder whose name isn't UTF-8.
        use std::os::unix::ffi::OsStringExt as _;
        let odd = |path: &[u8]| OsString::from_vec(path.to_vec());
        let mut install = args(&["labs", "install"]);
        install.push(odd(b"/labs/caf\xe9"));
        assert_eq!(request(install), None, "not the service: left to clap");
        let mut serve = args(&["serve", "--home"]);
        serve.push(odd(b"/data/caf\xe9"));
        assert_eq!(request(serve), Some(Ok(Serve { home: PathBuf::from(odd(b"/data/caf\xe9")), detach: false })));
        let mut unknown = args(&["serve"]);
        unknown.push(odd(b"--h\xe9"));
        assert!(request(unknown).unwrap().unwrap_err().contains("unknown argument `--h\u{fffd}`"));
    }
}
