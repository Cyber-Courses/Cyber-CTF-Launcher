use std::time::Duration;

use isothrum_runner::fake::{FakeProcesses, Reply};

use super::*;

/// `program args` through `tools`, with `timeout` if any.
async fn ran(tools: FakeProcesses, program: &'static str, args: &[&str], timeout: Option<Duration>) -> Result<String> {
    run_on(&tools, program, &spec(program, args, None, &[]), timeout).await
}

#[tokio::test]
async fn a_tool_that_isnt_installed_is_said_missing_by_its_name() {
    let tools = FakeProcesses::script().expect("vagrant status", Reply::missing()).build();
    let err = ran(tools, "vagrant", &["status"], None).await.unwrap_err();
    assert!(matches!(err, Error::ToolMissing { tool: "vagrant" }), "{err:?}");
}

#[tokio::test]
async fn a_tool_that_fails_says_its_command_and_the_end_of_what_it_wrote_to_stderr() {
    let tools = FakeProcesses::script().expect("docker rm -f web", Reply::fail(1, "  no such container: web\n")).build();
    let err = ran(tools, "docker", &["rm", "-f", "web"], None).await.unwrap_err();
    assert!(matches!(&err, Error::CommandFailed { command, stderr } if command == "docker rm -f web" && stderr == "no such container: web"), "{err:?}");
    assert!(!timed_out(&err), "a tool that failed didn't run out of time");
}

#[tokio::test(start_paused = true)]
async fn a_timed_tool_that_outlasts_its_limit_is_given_up_on_and_said_timed_out() {
    let tools = FakeProcesses::script().expect("vboxmanage list vms", Reply::ok("").after(Duration::from_secs(60))).build();
    let err = ran(tools, "vboxmanage", &["list", "vms"], Some(Duration::from_secs(5))).await.unwrap_err();
    assert!(timed_out(&err), "{err:?}");
    assert!(err.to_string().contains("timed out after 5s (the tool or its backend may be stuck)"), "{err}");
}

/// A call that names no limit still has one: a wedged daemon during a teardown fails it rather
/// than holding the lab for good.
#[tokio::test(start_paused = true)]
async fn a_tool_with_no_limit_of_its_own_is_given_up_on_after_the_default() {
    let tools = FakeProcesses::script().expect("docker compose down", Reply::ok("").after(DEFAULT_TIMEOUT + Duration::from_secs(1))).build();
    let err = ran(tools, "docker", &["compose", "down"], None).await.unwrap_err();
    assert!(timed_out(&err), "{err:?}");
    assert!(err.to_string().contains(&format!("timed out after {}s", DEFAULT_TIMEOUT.as_secs())), "{err}");
}

#[tokio::test]
async fn a_tool_that_answers_in_time_gives_its_output_and_runs_where_and_with_what_it_was_asked() {
    let tools = FakeProcesses::script().expect("vboxmanage list vms", Reply::ok("\"lab\" {1234}\n\"other\" {5678}")).build();
    let dir = std::path::PathBuf::from("/labs/web");
    let env = [("VBOX_USER_HOME".to_owned(), "/labs/vbox".to_owned())];
    let out = run_on(&tools, "vboxmanage", &spec("vboxmanage", &["list", "vms"], Some(&dir), &env), Some(Duration::from_secs(5))).await.unwrap();
    assert_eq!(out, "\"lab\" {1234}\n\"other\" {5678}");
    let call = tools.calls().remove(0);
    assert_eq!((call.cwd.as_deref(), call.env.as_slice()), (Some(dir.as_path()), env.as_slice()));
}

#[test]
fn a_tool_the_runner_refused_or_couldnt_start_keeps_the_runners_reason() {
    let refused = not_run("hyperv", isothrum_runner::ProcessError::Elevation { reason: "the prompt was declined".into() });
    assert!(matches!(&refused, Error::Invalid(why) if why == "elevation: the prompt was declined"), "{refused:?}");
    let unstartable =
        not_run("docker", isothrum_runner::ProcessError::Io { program: "docker".into(), source: std::io::Error::from(std::io::ErrorKind::PermissionDenied) });
    assert!(matches!(&unstartable, Error::Io(e) if e.kind() == std::io::ErrorKind::PermissionDenied), "the OS's own reason: {unstartable:?}");
}
