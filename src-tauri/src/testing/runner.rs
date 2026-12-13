//! Runs as the Isothrum runner records them, for tests that start from a run already there: saved
//! and read back through the runner's public API (its store), never as files of the runner's
//! home, whose layout is the runner's own.

use std::path::Path;

use isothrum_runner::store::Store;
use isothrum_runner::{Desired, RunName, RunRecord, RunState, Runner, RunnerConfig};

/// Terraform as a run of an empty module sees it: its version, no resources, no outputs, and
/// every other command answered with nothing.
pub fn empty_terraform() -> isothrum_runner::fake::FakeProcesses {
    isothrum_runner::fake::FakeProcesses::model(empty_module)
}

/// [`empty_terraform`], but its `on` command (`destroy`, `apply`…) fails, saying `said` on stderr
/// as Terraform would: a run whose module is fine until that one step.
pub fn terraform_failing(on: &'static str, said: &'static str) -> isothrum_runner::fake::FakeProcesses {
    use isothrum_runner::fake::{FakeProcesses, Reply};
    FakeProcesses::model(move |call| match call.args.first() {
        Some(command) if command == on => Reply::fail(1, said),
        _ => empty_module(call),
    })
}

/// How [`empty_terraform`] answers `call`: a model of a test's own answers some of.
pub fn empty_module(call: &isothrum_runner::fake::Call) -> isothrum_runner::fake::Reply {
    use isothrum_runner::fake::Reply;
    match call.args.first().map(String::as_str) {
        Some("version") => Reply::ok(r#"{"terraform_version":"1.10.5"}"#),
        Some("show") => Reply::ok(r#"{"values":{"root_module":{"resources":[]}}}"#),
        Some("output") => Reply::ok("{}"),
        _ => Reply::ok(""),
    }
}

/// The runner's `ssh-keygen` as a cloud start runs it (the key the lab's instances let in): it
/// writes the key pair it is asked for. None for a call to any other tool.
pub fn runner_keygen(call: &isothrum_runner::fake::Call) -> Option<isothrum_runner::fake::Reply> {
    if !call.program.ends_with("ssh-keygen") {
        return None;
    }
    if let Some(key) = call.args.iter().skip_while(|a| *a != "-f").nth(1) {
        std::fs::write(key, "private").unwrap();
        std::fs::write(format!("{key}.pub"), "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAItest runner").unwrap();
    }
    Some(isothrum_runner::fake::Reply::ok(""))
}

/// Saves `record` (a run record, as the runner's JSON) in the store of the runner whose home is
/// `home`, in the state the record says its last operation left it in, wanted as that state
/// says (gone when absent, parked when parked, else running). A run already recorded is replaced.
pub fn save_run(home: &Path, record: &serde_json::Value) {
    let record: RunRecord = serde_json::from_value(record.clone()).unwrap();
    let desired = match record.state {
        RunState::Absent => Desired::Gone,
        RunState::Parked => Desired::Parked,
        _ => Desired::Running,
    };
    std::fs::create_dir_all(home.join("runs").join(record.name.as_str())).unwrap();
    Store::open(home)
        .unwrap()
        .write(|tx| {
            tx.forget_run(&record.name)?;
            tx.save_record(&record, desired)
        })
        .unwrap();
}

/// Run `name`'s record in the runner whose home is `home`, as the runner's JSON.
pub fn run_record(home: &Path, name: &str) -> serde_json::Value {
    let runner = Runner::new(RunnerConfig::new(home)).unwrap();
    let record = runner.run_record(&RunName::new(name).unwrap()).unwrap().unwrap();
    serde_json::to_value(record).unwrap()
}

/// Makes the store of the runner whose home is `home` unreadable, as a damaged disk would: the
/// database and the mirror the runner repairs it from both damaged.
pub fn damage_store(home: &Path) {
    std::fs::create_dir_all(home).unwrap();
    for f in ["state.db", "state.db-wal", "state.db-shm"] {
        let _ = std::fs::remove_file(home.join(f));
    }
    std::fs::write(home.join("state.db"), "not a database").unwrap();
    std::fs::write(home.join("state.mirror"), "not a mirror").unwrap();
}

/// Whether the runner whose home is `home` records run `name`.
pub fn is_recorded(home: &Path, name: &str) -> bool {
    Runner::new(RunnerConfig::new(home)).unwrap().run_record(&RunName::new(name).unwrap()).unwrap().is_some()
}

/// The state the runner whose home is `home` records run `name` in; none for a run it doesn't
/// record (a start that failed before it was recorded).
pub fn run_state(home: &Path, name: &str) -> Option<RunState> {
    Runner::new(RunnerConfig::new(home)).ok()?.run_record(&RunName::new(name).ok()?).ok()?.map(|r| r.state)
}
