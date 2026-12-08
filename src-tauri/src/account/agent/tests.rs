use std::sync::Mutex;

use super::*;

/// The agent's dependencies against a test app: its data folder, the prompts it shows kept
/// in `prompts`, and a no-op notification (a system notification has nothing to show here).
pub(super) fn test_deps(t: &crate::testing::test_app::TestApp, prompts: Arc<Mutex<Vec<LaunchRequest>>>) -> Deps {
    let prompt = move |request: &LaunchRequest| prompts.lock().unwrap().push(request.clone());
    Deps::new(
        t.dirs(),
        (crate::testing::context(), crate::testing::account()),
        Arc::new(prompt),
        Arc::new(|_: &str, _: &str| {}),
        Arc::new(|_: &str| Box::pin(async {}) as _),
    )
}

#[test]
fn a_claim_is_read_whole_or_refused_saying_what_it_lacks() {
    // Regression: each field was read on its own with a default, so a claim without a lab id
    // or with a runtime this launcher doesn't know ran an empty id, or as containers.
    // The `claimLaunch` answer of lab "web" with `fields` set.
    let answer = |fields: Value| {
        let mut claim = claim_json("web");
        claim.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
        json!({ "claimLaunch": claim })
    };
    let claim = parse_claim(&answer(json!({ "target": "aws1" }))).unwrap();
    let l = &claim.launch;
    assert_eq!((l.lab_id.as_str(), l.runtime, l.repository.as_str(), l.commit.as_str()), ("web", Runtime::Docker, "CyberCTF/web", COMMIT));
    assert_eq!(claim.target.as_deref(), Some("aws1"));
    let vm = parse_claim(&answer(json!({ "runtime": "VM", "target": null }))).unwrap();
    assert_eq!((vm.launch.runtime, vm.target), (Runtime::Vm, None));
    for (broken, missing) in [(json!({ "claimLaunch": { "runtime": "DOCKER" } }), "labId"), (answer(json!({ "runtime": "QUANTUM" })), "QUANTUM")] {
        let err = parse_claim(&broken).err().unwrap().to_string();
        assert!(err.starts_with("the website's launch request is incomplete: ") && err.contains(missing), "{err}");
    }
    assert!(parse_claim(&json!({ "claimLaunch": null })).is_err());
}

#[test]
fn a_launch_goes_to_the_target_picked_on_the_website_while_it_is_set_up() {
    let known = |t: &str| Ok((t == "esxi-1").then(|| "My ESXi".to_string()));
    assert_eq!(picked_target(Some("esxi-1"), known).unwrap().as_deref(), Some("esxi-1"));
    let gone = picked_target(Some("old"), known).unwrap_err();
    assert_eq!(gone.to_string(), "that host is no longer set up in the launcher");
    assert_eq!(picked_target(None, known).unwrap(), None);
    // Regression: saved hosts that can't be read said "no longer set up", as if it were gone.
    let unreadable = |_: &str| Err(Error::Invalid("the launcher's store: expected value".into()));
    let err = picked_target(Some("esxi-1"), unreadable).unwrap_err();
    assert_eq!(err.to_string(), "the launcher's store: expected value");
}

#[tokio::test]
async fn a_launch_runs_on_its_picked_host_else_as_the_saved_preference_says() {
    use crate::runtime::placement::Placement;
    let t = crate::testing::test_app::TestApp::new();
    // The claimed commit installed: its spec is read from there, nothing downloaded.
    let spec = "version: 1\nname: web\nnetworks: { lab: { cidr: 10.70.0.0/24 } }\nmachines:\n  web: { networks: { lab: 10 }, app: { image: nginx:1.27 } }\n";
    t.lab("web", &[("isoloom.yml", spec), (crate::runtime::lab::COMMIT_MARKER, COMMIT)]);
    let aws = t.host("aws1", "aws", json!({ "useCliCreds": true }));
    let on_aws = Claim { target: Some(aws), ..claim_of("web") };
    assert_eq!(
        launch_place(&t.dirs(), &crate::platform::config::GitHub::REAL, &on_aws).await.unwrap(),
        Placement::Cloud { account: "aws1".into(), form: crate::runtime::lab::CloudForm::OneVm }
    );
    let here = Placement::Docker { engine: None, default_ports: false };
    assert_eq!(launch_place(&t.dirs(), &crate::platform::config::GitHub::REAL, &claim_of("web")).await.unwrap(), here, "here, on free ports");
}

#[tokio::test]
async fn a_lab_that_was_never_installed_has_nothing_to_tear_down() {
    // A lab whose download failed: the failure isn't said to have left anything up.
    let t = crate::testing::test_app::TestApp::new();
    let deps = test_deps(&t, Arc::default());
    let tools = crate::runtime::providers::testing::no_tools();
    tear_down(&deps, "gone", Runtime::Docker).await.unwrap();
    tear_down(&deps, "gone", Runtime::Vm).await.unwrap();
    let err = undo_start(&deps, "gone", Runtime::Docker, false, Error::Invalid("download failed: HTTP 404".into())).await;
    assert_eq!(err.to_string(), "download failed: HTTP 404");
    assert_eq!(tools.lines(), [] as [&str; 0]);
}

pub(super) const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

/// A `claimLaunch` answer of lab `id` (Docker) at another commit than the one installed.
fn claim_json(id: &str) -> Value {
    json!({ "labId": id, "runtime": "DOCKER", "repository": "CyberCTF/web", "commit": COMMIT, "env": [] })
}

/// A website claim of lab `id` (Docker) at another commit than the one installed, no target.
pub(super) fn claim_of(id: &str) -> Claim {
    parse_claim(&json!({ "claimLaunch": claim_json(id) })).unwrap()
}

#[tokio::test]
async fn a_refused_website_launch_leaves_the_lab_running_on_the_players_account() {
    // Regression: the agent asked only whether the lab ran *here*. Up on the player's AWS
    // account and launched again from the website after a new version was published, the
    // refusal ("still running on <host>. Stop it, then start it again") was followed by a
    // teardown that ran `terraform destroy` on their lab.
    let t = crate::testing::test_app::TestApp::new();
    let dirs = t.dirs();
    let id = "agent-refused";
    t.lab(id, &[(crate::runtime::lab::COMMIT_MARKER, "ffffffffffffffffffffffffffffffffffffffff"), (".isoloom/cloud-docker/aws/main.tf", "")]);
    let aws = t.host("aws1", "aws", json!({ "useCliCreds": true }));
    crate::runtime::test_support::record_run(t.data(), id, Some(&aws), "cloud-docker", "ready");
    let tools = crate::runtime::providers::testing::no_tools();
    crate::testing::service::serve_silent(&crate::runtime::paths::runner_home(&dirs).unwrap());
    assert!(crate::runtime::lab_present(&dirs, id).await);
    let err =
        run_claimed(&test_deps(&t, Arc::default()), &claim_of(id).launch, &Placement::Docker { engine: None, default_ports: false }, false).await.unwrap_err();
    assert!(err.is_refusal() && err.to_string().contains("still running on Host aws1"), "{err}");
    assert!(tools.made("terraform").is_empty(), "nothing torn down: {:?}", tools.lines());
    assert_eq!(crate::runtime::recorded::Recorded::of(&dirs, id).await.unwrap().host(), Some("aws1"));
}

#[tokio::test]
async fn a_failed_start_of_a_lab_that_was_already_there_is_not_torn_down() {
    // A start that fails on a lab something of which was there before (here, a lab up on a
    // Proxmox host whose start this time failed for another reason) stops nothing.
    let t = crate::testing::test_app::TestApp::new();
    let id = "agent-present";
    t.lab(id, &[]);
    crate::runtime::test_support::record_run(t.data(), id, Some("pve1"), "proxmox", "ready");
    let tools = crate::runtime::providers::testing::no_tools();
    let failure = Error::Invalid("the lab host didn't answer".into());
    let err = undo_start(&test_deps(&t, Arc::default()), id, Runtime::Docker, crate::runtime::lab_present(&t.dirs(), id).await, failure).await;
    assert_eq!(err.to_string(), "the lab host didn't answer");
    assert!(tools.lines().is_empty(), "{:?}", tools.lines());
    assert_eq!(crate::runtime::recorded::Recorded::of(&t.dirs(), id).await.unwrap().host(), Some("pve1"));
}

#[test]
fn only_a_start_that_brought_something_up_is_undone() {
    assert!(undoes(&Error::Invalid("unhealthy".into()), false));
    assert!(!undoes(&Error::Invalid("unhealthy".into()), true), "the lab was there before");
    assert!(!undoes(&Error::Refused("still running on AWS".into()), false), "refused before anything changed");
    assert!(!undoes(&Error::coded(crate::error::Code::NoHypervisor), false), "nowhere to run: nothing started");
    assert!(!undoes(&Error::coded(crate::error::Code::PickCloudAccount), false), "nowhere to run: nothing started");
}

#[test]
fn a_session_update_carries_its_state_and_progress() {
    let p = Progress { local_url: Some("http://127.0.0.1:8080"), message: Some("Running on your machine"), ..Default::default() };
    let vars = update_vars("s-1", "RUNNING", &p);
    assert_eq!(vars["id"], "s-1");
    assert_eq!(vars["s"], "RUNNING");
    assert_eq!(vars["u"], "http://127.0.0.1:8080");
    assert_eq!(vars["m"], "Running on your machine");
    assert!(vars["c"].is_null() && vars["t"].is_null() && vars["n"].is_null());
    let p = Progress::default();
    assert!(p.local_url.is_none() && p.control_url.is_none() && p.token.is_none() && p.nonce.is_none() && p.message.is_none());
}

#[test]
fn the_running_message_names_the_host_or_this_machine() {
    assert_eq!(running_message(Some("My Proxmox".into())), "Running on My Proxmox");
    assert_eq!(running_message(None), "Running on your machine");
}

#[tokio::test]
async fn the_agents_failures_with_the_website_are_logged_not_dropped() {
    // Regression: a failed poll, a session that couldn't be marked failed and a co-location
    // check that couldn't start were all dropped without a word in the log.
    let t = crate::testing::test_app::TestApp::new();
    crate::testing::logs::take_warnings();
    Box::pin(poll_once(&test_deps(&t, Arc::default()), "agent-1")).await;
    report_failed(&crate::testing::account(), "s-1".into(), "it broke".into()).await;
    assert_eq!(control_url("web", Err(Error::Invalid("no free port".into()))), None);
    assert_eq!(control_url("web", Ok(47100)).as_deref(), Some("http://127.0.0.1:47100"));
    let logged = crate::testing::logs::take_warnings();
    assert!(logged[0].starts_with("myPendingLaunches failed: "), "{logged:?}");
    assert!(logged[1].starts_with("lab session s-1 couldn't be marked failed on the website: "), "{logged:?}");
    assert_eq!(logged[2], "the co-location check of web couldn't start: no free port");
    assert_eq!(logged.len(), 3, "{logged:?}");
}

#[test]
fn pending_launches_are_read_by_id() {
    let data = json!({ "myPendingLaunches": [{ "id": "s-1" }, { "other": 1 }, { "id": 7 }, { "id": "s-2" }] });
    assert_eq!(pending_ids(&data), ["s-1", "s-2"]);
    assert_eq!(pending_ids(&json!({ "myPendingLaunches": null })), [] as [&str; 0]);
    assert_eq!(pending_ids(&serde_json::Value::Null), [] as [&str; 0]);
}

#[tokio::test]
async fn a_failed_claim_is_reported_and_the_next_one_still_runs() {
    let claimed = Mutex::new(Vec::new());
    let failed = Mutex::new(Vec::new());
    let ids = vec!["s-1".to_string(), "s-2".to_string(), "s-3".to_string()];
    let claim = |sid: String| {
        claimed.lock().unwrap().push(sid.clone());
        async move { if sid == "s-2" { Err(Error::Refused("Web wasn't approved on this machine, so it didn't start on AWS.".into())) } else { Ok(()) } }
    };
    let fail = |sid: String, why: String| {
        failed.lock().unwrap().push((sid, why));
        async {}
    };
    claim_each(ids, claim, fail).await;
    assert_eq!(*claimed.lock().unwrap(), ["s-1", "s-2", "s-3"]);
    assert_eq!(*failed.lock().unwrap(), [("s-2".to_string(), "Web wasn't approved on this machine, so it didn't start on AWS.".to_string())]);
}

/// Approves (or refuses) the launch of session `sid` here as soon as it is asked. The launches
/// waiting for an answer are the process's, one list for every test: each test asks with its own
/// session id, or an answer meant for one test's launch went to another's, which was refused or
/// waited for ever.
fn answer(sid: &'static str, approve: bool) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        while !confirm_launch(sid, approve) {
            tokio::task::yield_now().await;
        }
    })
}

/// A test app with lab `id` installed at the claimed commit (nothing to download).
fn app_with_lab(id: &str) -> crate::testing::test_app::TestApp {
    let t = crate::testing::test_app::TestApp::new();
    let spec = format!(
        "version: 1\nname: {id}\nnetworks: {{ lab: {{ cidr: 10.70.0.0/24 }} }}\nmachines:\n  web: {{ networks: {{ lab: 10 }}, app: {{ image: nginx:1.27 }} }}\n"
    );
    t.lab(id, &[("isoloom.yml", spec.as_str()), (crate::runtime::lab::COMMIT_MARKER, COMMIT)]);
    t
}

/// The `updateLabSession` answer the website gives.
fn updated() -> Value {
    json!({ "data": { "updateLabSession": { "id": "s-1" } } })
}

#[tokio::test]
async fn a_website_launch_is_claimed_approved_started_and_reported_running_here() {
    use crate::testing::backend::Backend;
    let t = app_with_lab("web");
    crate::account::auth::sign_in_for_test("ada@example.com").await;
    let claim = json!({ "data": { "claimLaunch": claim_json("web") } });
    let backend = Backend::serve(vec![(200, claim), (200, updated()), (200, updated())]).await;
    let notified = Arc::new(Mutex::new(Vec::new()));
    let seen = notified.clone();
    let notify = move |title: &str, body: &str| seen.lock().unwrap().push(format!("{title}: {body}"));
    let deps = Deps::new(
        t.dirs(),
        (crate::testing::context(), backend.account()),
        Arc::new(|_: &LaunchRequest| {}),
        Arc::new(notify),
        Arc::new(|_: &str| Box::pin(async {}) as _),
    );
    let approved = answer("s-claimed", true);
    let started = Arc::new(Mutex::new(None));
    let start = |launch: labs::Launch, place: Placement, present: bool| {
        *started.lock().unwrap() = Some((launch.lab_id, place, present));
        async { Ok(Some("http://127.0.0.1:8080".to_string())) }
    };
    claim_and_start(&deps, "s-claimed", start).await.unwrap();
    approved.await.unwrap();
    assert_eq!(*started.lock().unwrap(), Some(("web".into(), Placement::Docker { engine: None, default_ports: false }, false)));
    let calls = backend.calls();
    assert_eq!(calls[0]["variables"]["id"], "s-claimed");
    assert_eq!((&calls[1]["variables"]["s"], &calls[1]["variables"]["m"]), (&json!("PULLING"), &json!("Waiting for approval on your machine")));
    let running = &calls[2]["variables"];
    assert_eq!((&running["s"], &running["u"], &running["m"]), (&json!("RUNNING"), &json!("http://127.0.0.1:8080"), &json!("Running on your machine")));
    assert!(running["c"].as_str().unwrap().starts_with("http://127.0.0.1:"), "the co-location check's address");
    assert_eq!(notified.lock().unwrap().len(), 1);
    assert!(notified.lock().unwrap()[0].starts_with("Lab running: A lab launched from the website is now running on "));
}

#[tokio::test]
async fn a_lab_that_ran_but_couldnt_be_reported_is_stopped_and_a_failed_start_too() {
    use crate::testing::backend::Backend;
    let t = app_with_lab("web");
    crate::account::auth::sign_in_for_test("ada@example.com").await;
    let claim = || (200, json!({ "data": { "claimLaunch": claim_json("web") } }));
    let refused = (200, json!({ "errors": [{ "message": "session gone" }] }));
    let backend = Backend::serve(vec![claim(), (200, updated()), refused, claim(), (200, updated())]).await;
    let deps = test_deps(&t, Arc::default()).reaching(backend.account());
    crate::testing::service::serve_silent(&crate::runtime::paths::runner_home(&t.dirs()).unwrap());
    let approved = answer("s-reported", true);
    let ran = |_: labs::Launch, _: Placement, _: bool| async { Ok(None) };
    let err = claim_and_start(&deps, "s-reported", ran).await.unwrap_err();
    approved.await.unwrap();
    assert!(err.to_string().contains("session gone"), "{err}");
    let approved = answer("s-reported", true);
    let failed = |_: labs::Launch, _: Placement, _: bool| async { Err(Error::Invalid("one service is unhealthy".into())) };
    let err = claim_and_start(&deps, "s-reported", failed).await.unwrap_err();
    approved.await.unwrap();
    assert!(err.to_string().starts_with("one service is unhealthy"), "{err}");
    assert_eq!(backend.calls().len(), 5);
}

#[tokio::test]
async fn a_pending_launch_that_fails_is_marked_failed_on_the_website() {
    use crate::testing::backend::Backend;
    let t = crate::testing::test_app::TestApp::new();
    crate::account::auth::sign_in_for_test("ada@example.com").await;
    crate::testing::logs::take_warnings();
    let pending = json!({ "data": { "myPendingLaunches": [{ "id": "s-1" }, { "id": "s-2" }] } });
    let no_claim = || (200, json!({ "errors": [{ "message": "already claimed" }] }));
    let not_marked = json!({ "errors": [{ "message": "no such session" }] });
    let backend = Backend::serve(vec![(200, pending), no_claim(), (200, not_marked), no_claim(), (200, updated())]).await;
    Box::pin(poll_once(&test_deps(&t, Arc::default()).reaching(backend.account()), "agent-1")).await;
    let calls = backend.calls();
    assert_eq!((&calls[2]["variables"]["s"], &calls[2]["variables"]["m"]), (&json!("FAILED"), &json!("already claimed")));
    let logged = crate::testing::logs::take_warnings();
    assert!(logged.iter().any(|w| w.contains("lab session s-1 couldn't be marked failed on the website: no such session")), "{logged:?}");
    assert_eq!(calls[4]["variables"]["id"], "s-2", "the next one still ran, and was marked failed");
}

#[tokio::test]
async fn a_claimed_start_that_fails_at_once_has_nothing_to_undo_and_a_failed_undo_is_said() {
    let t = crate::testing::test_app::TestApp::new();
    let deps = test_deps(&t, Arc::default());
    // A claim naming a lab id that isn't one: refused before anything is downloaded or started.
    let mut bad = claim_of("web").launch;
    bad.lab_id = "../web".into();
    let err = run_claimed(&deps, &bad, &Placement::Docker { engine: None, default_ports: false }, false).await.unwrap_err();
    assert!(!err.to_string().contains("Stopping what it had started failed"), "{err}");
    // A lab whose stop fails (its host is gone): the failure says it may still run.
    let id = "agent-undo";
    t.lab(id, &[]);
    crate::runtime::test_support::record_run(t.data(), id, Some("gone-host"), "proxmox", "ready");
    crate::testing::logs::take_warnings();
    let err = undo_start(&deps, id, Runtime::Docker, false, Error::Invalid("unhealthy.".into())).await;
    assert!(err.to_string().starts_with("unhealthy. Stopping what it had started failed too ("), "{err}");
    assert!(crate::testing::logs::take_warnings().iter().any(|w| w.starts_with("stopping what a failed launch of agent-undo started: ")));
}

#[tokio::test]
async fn a_website_launch_brings_its_lab_up_here_and_reports_where_it_is() {
    use crate::runtime::isothrum::compose_engine::{self, Containers};
    use crate::testing::backend::Backend;
    let t = crate::testing::test_app::TestApp::new();
    let spec = "version: 1\nname: web\nnetworks: { lab: { cidr: 10.30.0.0/24 } }\nmachines:\n  web:\n    networks: { lab: 10 }\n    ports: { web: { port: 80, protocol: http } }\n    app: { image: nginx:1.27 }\n";
    t.lab("web", &[("isoloom.yml", spec), (crate::runtime::lab::COMMIT_MARKER, COMMIT)]);
    let engine = compose_engine::serve_for(&t.dirs());
    crate::account::auth::sign_in_for_test("ada@example.com").await;
    let claim = json!({ "data": { "claimLaunch": claim_json("web") } });
    let backend = Backend::serve(vec![(200, claim), (200, updated()), (200, updated())]).await;
    let approved = answer("s-here", true);
    Box::pin(claim_and_run(&test_deps(&t, Arc::default()).reaching(backend.account()), "s-here")).await.unwrap();
    approved.await.unwrap();
    assert_eq!(engine.lock().unwrap().containers, Containers::Up);
    let running = &backend.calls()[2]["variables"];
    assert_eq!(running["s"], "RUNNING");
    assert!(running["u"].as_str().is_some_and(|u| u.starts_with("http://127.0.0.1:")), "{running}");
}
