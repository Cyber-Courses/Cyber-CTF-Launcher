//! The runner service this app hosts: its own executable, run as `<exe> serve --home <home>
//! [--detach]` (internal, never listed), is the Isothrum runner service of a home. The app and the
//! `cyberctf` command line connect with `isothrum_client::Client::connect_exact`, which starts this
//! executable as the service when none of this release runs, so the service a client meets is
//! always of the client's own release: whichever starts it first serves the other, and an older one
//! left by a partial update is replaced (or, still busy, said so). One service per home, whatever
//! starts it.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use isothrum_machine::host::tool_path::Env;
use isothrum_runner::{BoxFuture, Exit, OnLine, ProcessError, ProcessRunner, ProcessSpec, Runner, RunnerConfig, SystemProcesses};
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
pub(crate) fn request(args: impl IntoIterator<Item = String>) -> Option<std::result::Result<Serve, String>> {
    let args: Vec<String> = args.into_iter().skip(1).collect();
    if args.first().map(String::as_str) != Some("serve") {
        return None;
    }
    let mut home = None;
    let mut detach = false;
    let mut rest = args.iter().skip(1);
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--home" => home = rest.next().map(PathBuf::from),
            "--detach" => detach = true,
            other => return Some(Err(format!("serve: unknown argument `{other}`"))),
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
pub(crate) fn serve_if_asked(args: impl IntoIterator<Item = String>) -> Option<i32> {
    Some(match request(args)? {
        Ok(serve) => main(serve),
        Err(why) => {
            eprintln!("{why}");
            2
        }
    })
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
/// the tool folders that exist at that moment on its `PATH` ([`FreshPath`]).
pub(crate) fn runner_config(home: &std::path::Path, processes: &SystemProcesses) -> RunnerConfig {
    let mut config = RunnerConfig::new(home);
    config.processes = Arc::new(FreshPath(processes.clone()));
    config
}

/// `SystemProcesses`, each tool started with the `PATH` worked out again for it
/// ([`crate::platform::env_path::for_tool`]) unless its call sets one. The service outlives the app
/// that started it, so the `PATH` it inherited can predate a tool installed since (Docker Desktop
/// installed from the Machine page): every lab then failed with "`docker` is not installed or not
/// on PATH" while the Machine page, in a restarted app, found Docker.
struct FreshPath<R>(R);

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
    let path = crate::platform::env_path::for_tool(env)?;
    let mut fresh = spec.clone();
    fresh.env.push(("PATH".to_owned(), path.to_string_lossy().into_owned()));
    Some(fresh)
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
    use super::{Env, Serve, request, with_fresh_path};
    use isothrum_runner::ProcessSpec;
    use std::path::PathBuf;

    #[cfg(not(windows))]
    fn path_of(spec: &ProcessSpec) -> Vec<PathBuf> {
        let (_, path) = spec.env.iter().find(|(k, _)| k == "PATH").expect("a PATH");
        std::env::split_paths(path).collect()
    }

    /// Regression: the service started before Docker Desktop was installed kept its `PATH`, and
    /// every lab failed with "`docker` is not installed or not on PATH". A tool folder made after
    /// the service started (Docker's per-user CLI folder) is on the next tool's `PATH`.
    #[cfg(not(windows))]
    #[test]
    fn a_tool_folder_made_after_the_service_started_is_on_the_next_tools_path() {
        let home = tempfile::tempdir().expect("a home");
        let env = Env { path: vec![PathBuf::from("/usr/bin"), PathBuf::from("/bin")], home: Some(home.path().to_path_buf()), vars: Vec::new() };
        let spec = ProcessSpec::new("docker", ["info"]);
        let docker_bin = home.path().join(".docker/bin");
        let before = path_of(&with_fresh_path(&spec, &env).expect("a PATH"));
        assert!(!before.contains(&docker_bin), "not there yet: {before:?}");
        std::fs::create_dir_all(&docker_bin).expect("Docker's CLI folder");
        let after = path_of(&with_fresh_path(&spec, &env).expect("a PATH"));
        assert!(after.contains(&docker_bin), "{after:?}");
        assert_eq!(after.get(..2), Some(&env.path[..]), "the service's own entries keep priority");
        assert_eq!(with_fresh_path(&spec, &env).expect("a PATH").program, "docker");
    }

    /// A call that sets its own `PATH` keeps it.
    #[test]
    fn a_call_with_its_own_path_keeps_it() {
        let mut spec = ProcessSpec::new("docker", ["info"]);
        spec.env.push(("PATH".into(), "/only/here".into()));
        assert_eq!(with_fresh_path(&spec, &Env::default()), None);
    }

    fn args(list: &[&str]) -> Vec<String> {
        std::iter::once("cyberctf-desktop").chain(list.iter().copied()).map(str::to_owned).collect()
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
}
