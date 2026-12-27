//! One local lab through the launcher's real launch path, end to end, at the adapter layer. It
//! imports and starts the lab as `lab_launch_local` does (its operation's body, `labs::run_local`),
//! reads it through the `lab_status` and `lab_check` commands, parks and resumes it through the
//! runtime operations, then stops it and asserts nothing of it is left. This covers the import and
//! start-locked path a real launch takes, which the engine-level `corpus_docker` tests do not. The
//! assertion helpers are shared with the other integration tests (`integration_tests::support`).
//!
//! Opt-in (it needs Docker and a local lab folder whose image is cached or buildable in time):
//!
//! ```text
//! CYBERCTF_TEST_LOCAL_LAB=/path/to/lab \
//! cargo test --lib -- --ignored --nocapture --test-threads=1 --exact integration_tests::launch_commands::a_local_lab_launches_and_tears_down_through_the_commands
//! ```

use super::support::lab::{every_machine_runs, leftovers};
use super::support::{check, log, scenario};
use crate::commands::labs::{lab_check, lab_status};
use crate::labs::{local_id, run_local};
use crate::runtime::{Park, Runtime, park_lab, resume_lab, stop_lab};

#[tokio::test]
#[ignore = "needs Docker and a local lab folder (CYBERCTF_TEST_LOCAL_LAB)"]
async fn a_local_lab_launches_and_tears_down_through_the_commands() {
    let Some(src) = super::support::knob("CYBERCTF_TEST_LOCAL_LAB") else { return };
    let src = std::path::PathBuf::from(src);
    let t = crate::testing::test_app::TestApp::scenario();
    let app = t.handle().clone();
    let dirs = crate::platform::AppDirs::from(&app);
    let id = local_id(&src).expect("a lab folder with an isoloom.yml");
    let mut f = Vec::new();

    scenario(
        &mut f,
        async |f: &mut Vec<String>| {
            // The operation's log, which the lab page's deploy log shows: counted as it streams.
            let lines = std::cell::Cell::new(0_usize);
            let here = crate::runtime::placement::Placement::Docker { engine: None, default_ports: false };
            let started = run_local((&crate::runtime::Context::default(), &dirs), &id, &src, here, |l: String| {
                lines.set(lines.get() + 1);
                println!("[{id}] {l}");
            })
            .await;
            check(started.is_ok(), format!("{id}: it imports and starts ({:?})", started.as_ref().err()), f);
            if started.is_err() {
                return;
            }
            check(lines.get() > 0, format!("{id}: its import and start stream their log ({} lines)", lines.get()), f);
            // Where the website opens it: a web port the lab declares, published here.
            let url = started.as_ref().ok().cloned().flatten();
            check(url.as_deref().is_some_and(|u| u.starts_with("http://127.0.0.1:")), format!("{id}: it says where it opens ({url:?})"), f);
            let s = lab_status(app.clone(), id.clone(), Runtime::Docker).await;
            check(
                s.as_ref().is_ok_and(every_machine_runs),
                format!("{id}: lab_status reports it up ({})", s.as_ref().err().map(ToString::to_string).unwrap_or_default()),
                f,
            );
            let c = lab_check(app.clone(), id.clone(), Runtime::Docker).await;
            check(c.as_ref().is_ok_and(|c| c.available && c.ok && !c.results.is_empty()), format!("{id}: lab_check passes ({c:?})"), f);
            let parked = park_lab(&dirs, &id, Runtime::Docker, Park::Shutdown, log(&id)).await;
            check(parked.is_ok(), format!("{id}: it parks ({:?})", parked.err()), f);
            let resumed = resume_lab(&dirs, &id, Runtime::Docker, log(&id)).await;
            check(resumed.is_ok(), format!("{id}: it resumes ({:?})", resumed.err()), f);
            let again = lab_status(app.clone(), id.clone(), Runtime::Docker).await;
            check(
                again.as_ref().is_ok_and(every_machine_runs),
                format!("{id}: it is up again after resume ({})", again.as_ref().err().map(ToString::to_string).unwrap_or_default()),
                f,
            );
        },
        async |f: &mut Vec<String>| {
            let stopped = stop_lab((&crate::runtime::Context::default(), &dirs), &id, Runtime::Docker, std::future::ready(()), log(&id)).await;
            check(stopped.is_ok(), format!("{id}: it stops ({:?})", stopped.err()), f);
            let left = leftovers(&crate::runtime::Context::default(), &id).await;
            check(left.is_empty(), format!("{id}: nothing of it is left ({left:?})"), f);
        },
    )
    .await;

    assert!(f.is_empty(), "the lab failed through the command path:\n{}", f.join("\n"));
}
