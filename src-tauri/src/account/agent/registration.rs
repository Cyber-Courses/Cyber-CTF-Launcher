//! This machine's registration with the website, for the signed-in account: registering (again
//! for another account), the heartbeat that keeps it online, and what the UI says of it.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde_json::json;

use super::identity::{app_version, arch, capabilities, install_id, machine_name, os_label};
use super::{Deps, poll_once};
use crate::account::{Context, api, auth};
use crate::error::{Error, Result};
use crate::platform::AppDirs;
use crate::platform::policy::{self, Key};
use crate::platform::sync::{OwnedTask, every_pass, paced};
use crate::runtime::server;

/// Upserts this machine as the player's launcher agent and returns the server agent id.
async fn register(dirs: &AppDirs, account: &Context) -> Result<String> {
    let data = api::graphql_signed_in(
        account,
        "mutation ($i: ID!, $n: String!, $c: [String!]!, $a: String, $t: [LaunchTargetInput!], $v: String, $o: String) { registerLauncher(installId: $i, name: $n, capabilities: $c, arch: $a, targets: $t, version: $v, os: $o) { id } }",
        json!({ "i": install_id(dirs)?, "n": machine_name(), "c": capabilities(), "a": arch(), "t": server::launch_targets(dirs)?, "v": app_version(), "o": os_label() }),
    )
    .await?;
    let registered: Registered = serde_json::from_value(data).map_err(|e| Error::Invalid(format!("registerLauncher returned no id: {e}")))?;
    Ok(registered.register_launcher.id)
}

/// The data of the `registerLauncher` answer.
#[derive(serde::Deserialize)]
struct Registered {
    /// The agent the server keeps for this machine.
    #[serde(rename = "registerLauncher")]
    register_launcher: Agent,
}

/// An agent as the server names it.
#[derive(serde::Deserialize)]
struct Agent {
    /// Its id.
    id: String,
}

/// Keep-alive, re-reporting the targets so hosts added since registering show on the website, and
/// the app version and OS, so an update installed since registering shows too.
async fn heartbeat(dirs: &AppDirs, account: &Context, agent_id: &str) -> Result<()> {
    api::graphql_signed_in(
        account,
        "mutation ($id: ID!, $t: [LaunchTargetInput!], $v: String, $o: String) { launcherHeartbeat(agentId: $id, targets: $t, version: $v, os: $o) { id } }",
        json!({ "id": agent_id, "t": server::launch_targets(dirs)?, "v": app_version(), "o": os_label() }),
    )
    .await
    .map(|_| ())
}

/// The agent this machine is registered as, and the account it was registered for.
#[derive(Clone, Debug, PartialEq)]
struct Registration {
    user: String,
    agent_id: String,
}

/// What the agent loop does next, from whom it is registered for and who is signed in now.
#[derive(Debug, PartialEq)]
enum Next {
    /// Signed out: no agent (its id is forgotten), wait for a sign-in.
    SignedOut,
    /// Signed in as someone it isn't registered for (first sign-in, or another account).
    Register,
    /// Registered for the signed-in account: heartbeat and poll.
    Run,
}

/// `user`: who is signed in (see `auth::signed_in_user`).
fn next_step(current: Option<&Registration>, user: Option<&str>) -> Next {
    match (current, user) {
        (_, None) => Next::SignedOut,
        (Some(r), Some(u)) if r.user == u => Next::Run,
        _ => Next::Register,
    }
}

/// The agent this machine is registered as now, for the signed-in account: none while signed
/// out, and while it registers (again, for another account). What `agent_info` says of it.
static REGISTRATION: Mutex<Option<Registration>> = Mutex::new(None);

/// The registration in `current`, poisoned or not (it is only ever replaced whole).
fn registration(current: &Mutex<Option<Registration>>) -> MutexGuard<'_, Option<Registration>> {
    current.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The current registration's agent id, if any.
fn agent_id_of(current: &Mutex<Option<Registration>>) -> Option<String> {
    registration(current).as_ref().map(|r| r.agent_id.clone())
}

/// The agent to heartbeat for: the current registration's, while it is for the account signed in
/// (`user`). None while signed out, or signed in as another account (it registers again first):
/// the heartbeat never says the agent of one account is online with another's token.
fn heartbeat_agent(current: &Mutex<Option<Registration>>, user: Option<&str>) -> Option<String> {
    registration(current).as_ref().filter(|r| Some(r.user.as_str()) == user).map(|r| r.agent_id.clone())
}

/// How long the agent loop waits after a turn that panicked, before the next one.
const AFTER_PANIC: Duration = Duration::from_secs(30);

/// Heartbeats (~30s) for the current registration, on its own task: claiming and running a lab
/// can block for a long time (a cloud launch waits on terraform apply, up to tens of minutes),
/// and the machine must keep reporting that it's online for the whole launch, not drop offline
/// while busy. It lives as long as what it returns is kept: the agent loop keeps it, so it ends
/// (and is cancelled) with the loop.
fn spawn_heartbeat(dirs: AppDirs, account: Context, current: &'static Mutex<Option<Registration>>) -> OwnedTask {
    OwnedTask::spawn(every_pass(Duration::from_secs(30), move || {
        let (dirs, account) = (dirs.clone(), account.clone());
        async move { beat(&dirs, &account, current).await }
    }))
}

/// One heartbeat for the registration in `current`, when it is for the account signed in now.
/// A session that can't be read is logged by the agent loop: no heartbeat then.
async fn beat(dirs: &AppDirs, account: &Context, current: &Mutex<Option<Registration>>) {
    if let Ok(user) = auth::signed_in_user(account).await
        && let Some(agent_id) = heartbeat_agent(current, user.as_deref())
        && auth::access_token(account).await.is_ok()
        && let Err(e) = heartbeat(dirs, account, &agent_id).await
    {
        log::warn!("launcherHeartbeat failed: {e}");
    }
}

/// Runs the background agent, unless the policy turns it off: waits for login, registers, then
/// heartbeats (~30s) and polls for launches (~6s) for as long as the app runs. Signing out forgets the agent, and
/// signing in as another account registers again, so launches are never polled for (and
/// the machine never shows online for) an account that isn't signed in here. The app shell spawns
/// this on its runtime (see `crate::app`), with the effects (`Deps`) the agent reaches the player
/// through, so this loop itself is free of `tauri`.
pub async fn run(deps: Deps) {
    if policy::current().is_on(Key::DisableWebsiteAgent) {
        log::info!("the website agent is off (policy {}): this machine takes no launches from the website", Key::DisableWebsiteAgent.name());
        return;
    }
    let current = &REGISTRATION;
    let _heartbeat = spawn_heartbeat(deps.dirs().clone(), deps.account().clone(), current);
    let deps = std::sync::Arc::new(deps);
    paced(AFTER_PANIC, move || {
        let deps = std::sync::Arc::clone(&deps);
        async move { cycle(&deps, current).await }
    })
    .await;
}

/// One turn of the agent loop: registers (again) or forgets the registration as the session
/// says, and polls for launches once registered. Returns how long to wait before the next turn.
async fn cycle(deps: &Deps, current: &Mutex<Option<Registration>>) -> Duration {
    // A session that can't be read now (the keychain locked) keeps the registration: read as
    // signed out, it dropped the agent until the next sign-in.
    let user = match auth::signed_in_user(deps.account()).await {
        Ok(user) => user,
        Err(e) => {
            log::warn!("the agent can't read the session, and waits with its registration kept: {e}");
            return Duration::from_secs(30);
        }
    };
    let registered = registration(current).clone();
    match next_step(registered.as_ref(), user.as_deref()) {
        Next::SignedOut => {
            *registration(current) = None;
            return Duration::from_secs(5);
        }
        Next::Register => {
            // Not online for the account registered before while this one registers.
            *registration(current) = None;
            // No token yet, or registering failed: wait and start the cycle over.
            if let Attempt::RetryAfter(wait) = try_register(deps, current, user).await {
                return wait;
            }
        }
        Next::Run => {}
    }
    if let Some(agent_id) = agent_id_of(current)
        && auth::access_token(deps.account()).await.is_ok()
    {
        Box::pin(poll_once(deps, &agent_id)).await;
    }
    Duration::from_secs(6)
}

/// How one registration attempt ended.
enum Attempt {
    /// This machine is registered: the loop goes on to poll.
    Registered,
    /// Not registered: the loop waits this long and starts over, so a poll is never made for an
    /// account this machine isn't registered as.
    RetryAfter(Duration),
}

/// Registers this machine for `user`, keeping its agent id in `current`. Retries after a while
/// when there is no access token yet, or `registerLauncher` failed.
async fn try_register(deps: &Deps, current: &Mutex<Option<Registration>>, user: Option<String>) -> Attempt {
    if auth::access_token(deps.account()).await.is_err() {
        return Attempt::RetryAfter(Duration::from_secs(5));
    }
    match register(deps.dirs(), deps.account()).await {
        Ok(agent_id) => {
            log::info!("launcher agent online: {agent_id}");
            *registration(current) = Some(Registration { user: user.unwrap_or_default(), agent_id });
            Attempt::Registered
        }
        Err(e) => {
            log::warn!("registerLauncher failed, retrying: {e}");
            Attempt::RetryAfter(Duration::from_secs(15))
        }
    }
}

/// This machine's launcher-agent identity, for the UI ("running as ...").
#[derive(serde::Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct AgentInfo {
    install_id: String,
    name: String,
    arch: &'static str,
    capabilities: Vec<String>,
    /// Whether the website sees this machine, as of now.
    state: AgentState,
}

/// Whether the website sees this machine as somewhere to launch labs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub enum AgentState {
    /// The administrator's policy turned the agent off (`DisableWebsiteAgent`).
    OffByPolicy,
    /// Not registered (yet) for the signed-in account: waiting for its first registration, or
    /// retrying one that failed.
    Registering,
    /// Registered for the signed-in account: it shows online and takes launches.
    Online,
}

/// The agent's state, from whether the policy turns it `off` and whether it is `registered`.
fn agent_state(off: bool, registered: bool) -> AgentState {
    match (off, registered) {
        (true, _) => AgentState::OffByPolicy,
        (false, false) => AgentState::Registering,
        (false, true) => AgentState::Online,
    }
}

/// This machine's identity, for the UI ("running as ..."), and whether the website sees it.
pub fn agent_info(dirs: &AppDirs) -> Result<AgentInfo> {
    let state = agent_state(policy::current().is_on(Key::DisableWebsiteAgent), registration(&REGISTRATION).is_some());
    Ok(AgentInfo { install_id: install_id(dirs)?, name: machine_name(), arch: arch(), capabilities: capabilities(), state })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::account::agent::tests::test_deps;
    use crate::testing::backend::Backend;

    #[test]
    fn the_agent_registers_again_for_another_account_and_forgets_it_on_sign_out() {
        // After signing out and in as someone else, the old agent id was still polled with.
        let a = Registration { user: "u1".into(), agent_id: "agent-1".into() };
        assert_eq!(next_step(None, None), Next::SignedOut);
        assert_eq!(next_step(None, Some("u1")), Next::Register);
        assert_eq!(next_step(Some(&a), Some("u1")), Next::Run);
        assert_eq!(next_step(Some(&a), Some("u2")), Next::Register);
        assert_eq!(next_step(Some(&a), None), Next::SignedOut);
        let current = Mutex::new(Some(a));
        assert_eq!(agent_id_of(&current).as_deref(), Some("agent-1"));
        // Regression: during a long claim, a sign-in as another account sent the first account's
        // agent with the new account's token.
        assert_eq!(heartbeat_agent(&current, Some("u1")).as_deref(), Some("agent-1"));
        assert_eq!(heartbeat_agent(&current, Some("u2")), None);
        assert_eq!(heartbeat_agent(&current, None), None);
        *current.lock().unwrap() = None;
        assert_eq!(agent_id_of(&current), None);
    }

    #[test]
    fn the_agent_is_online_only_registered_and_never_against_the_policy() {
        // Regression: Settings showed every signed-in machine online, the policy's too.
        assert_eq!(agent_state(true, false), AgentState::OffByPolicy);
        assert_eq!(agent_state(true, true), AgentState::OffByPolicy);
        assert_eq!(agent_state(false, false), AgentState::Registering);
        assert_eq!(agent_state(false, true), AgentState::Online);
        let t = crate::testing::test_app::TestApp::new();
        let _policy = policy::Override::with(&[Key::DisableWebsiteAgent]);
        assert_eq!(serde_json::to_value(agent_info(&t.dirs()).unwrap()).unwrap()["state"], "offByPolicy");
    }

    #[test]
    fn this_machines_identity_is_its_install_id_name_and_arch() {
        let t = crate::testing::test_app::TestApp::new();
        let info = || serde_json::to_value(agent_info(&t.dirs()).unwrap()).unwrap();
        let first = info();
        assert_eq!(first["installId"].as_str().unwrap().len(), 32);
        assert_eq!(info()["installId"], first["installId"], "kept");
        let info = first;
        assert_eq!(info["arch"], arch());
        assert_eq!(info["capabilities"], json!(["docker"]));
    }

    #[tokio::test]
    async fn the_policy_keeps_the_agent_off() {
        // With the website agent off the loop returns at once: it never registers nor polls.
        let t = crate::testing::test_app::TestApp::new();
        let _policy = policy::Override::with(&[Key::DisableWebsiteAgent]);
        let ran = tokio::time::timeout(Duration::from_secs(5), Box::pin(run(test_deps(&t, Arc::default())))).await;
        assert!(ran.is_ok(), "the agent kept running");
    }
    /// A `registerLauncher` answer naming agent `id`.
    fn registered(id: &str) -> serde_json::Value {
        json!({ "data": { "registerLauncher": { "id": id } } })
    }

    /// A `myPendingLaunches` answer with nothing to launch.
    fn nothing_pending() -> serde_json::Value {
        json!({ "data": { "myPendingLaunches": [] } })
    }

    #[tokio::test]
    async fn signed_in_the_agent_registers_heartbeats_and_polls_for_its_account() {
        let t = crate::testing::test_app::TestApp::new();
        auth::sign_in_for_test("ada@example.com").await;
        let heartbeat = json!({ "data": { "launcherHeartbeat": { "id": "agent-7" } } });
        let backend = Backend::serve(vec![(200, registered("agent-7")), (200, nothing_pending()), (200, nothing_pending()), (200, heartbeat)]).await;
        let deps = test_deps(&t, Arc::default()).reaching(backend.account());
        let current = Mutex::new(None);
        assert_eq!(cycle(&deps, &current).await, Duration::from_secs(6), "registered, then polled");
        assert_eq!(*registration(&current), Some(Registration { user: "ada@example.com".into(), agent_id: "agent-7".into() }));
        assert_eq!(cycle(&deps, &current).await, Duration::from_secs(6), "registered already: polled only");
        // Signed in still, but the token ran out and can't be renewed: no poll with it.
        auth::sign_in_for_test_until("ada@example.com", 0).await;
        assert_eq!(cycle(&deps, &current).await, Duration::from_secs(6));
        auth::sign_in_for_test("ada@example.com").await;
        beat(&t.dirs(), &backend.account(), &current).await;
        let calls = backend.calls();
        assert_eq!(calls.len(), 4);
        assert!(calls[0]["query"].as_str().unwrap().contains("registerLauncher"));
        let register = &calls[0]["variables"];
        assert_eq!(register["i"].as_str().unwrap().len(), 32, "the install id");
        assert_eq!((&register["n"], &register["v"], &register["o"]), (&json!(machine_name()), &json!(app_version()), &json!(os_label())));
        for poll in &calls[1..3] {
            assert!(poll["query"].as_str().unwrap().contains("myPendingLaunches"));
            assert_eq!(poll["variables"]["a"], "agent-7");
        }
        assert!(calls[3]["query"].as_str().unwrap().contains("launcherHeartbeat"));
        assert_eq!(calls[3]["variables"]["id"], "agent-7");
    }

    #[tokio::test]
    async fn a_refused_registration_is_retried_and_never_polled_with() {
        crate::testing::logs::take_warnings();
        let t = crate::testing::test_app::TestApp::new();
        auth::sign_in_for_test("ada@example.com").await;
        let refused = json!({ "errors": [{ "message": "not allowed" }] });
        let backend = Backend::serve(vec![(200, refused), (200, json!({ "data": { "registerLauncher": null } }))]).await;
        let deps = test_deps(&t, Arc::default()).reaching(backend.account());
        let current = Mutex::new(None);
        assert_eq!(cycle(&deps, &current).await, Duration::from_secs(15));
        assert_eq!(*registration(&current), None);
        assert!(crate::testing::logs::take_warnings().iter().any(|w| w.contains("registerLauncher failed, retrying: not allowed")));
        let err = register(&t.dirs(), &backend.account()).await.unwrap_err().to_string();
        assert!(err.starts_with("registerLauncher returned no id"), "{err}");
        assert_eq!(backend.calls().len(), 2, "no poll without a registration");
    }

    #[tokio::test]
    async fn a_failed_heartbeat_is_logged_and_none_is_sent_for_another_account() {
        crate::testing::logs::take_warnings();
        let t = crate::testing::test_app::TestApp::new();
        auth::sign_in_for_test("ada@example.com").await;
        let backend = Backend::serve(vec![(200, json!({ "errors": [{ "message": "unknown agent" }] }))]).await;
        let other = Mutex::new(Some(Registration { user: "bob@example.com".into(), agent_id: "agent-1".into() }));
        beat(&t.dirs(), &backend.account(), &other).await;
        assert!(backend.calls().is_empty(), "a heartbeat for another account's agent");
        let mine = Mutex::new(Some(Registration { user: "ada@example.com".into(), agent_id: "agent-7".into() }));
        beat(&t.dirs(), &backend.account(), &mine).await;
        assert_eq!(backend.calls().len(), 1);
        assert!(crate::testing::logs::take_warnings().iter().any(|w| w.contains("launcherHeartbeat failed")));
    }

    #[tokio::test]
    async fn signed_out_the_agent_forgets_its_registration_and_a_locked_session_keeps_it() {
        // Regression: a session that couldn't be read (the keychain locked) read as signed out,
        // and the agent forgot its registration.
        crate::testing::logs::take_warnings();
        let t = crate::testing::test_app::TestApp::new();
        let deps = test_deps(&t, Arc::default());
        let a = Registration { user: "ada@example.com".into(), agent_id: "agent-7".into() };
        let current = Mutex::new(Some(a.clone()));
        assert_eq!(cycle(&deps, &current).await, Duration::from_secs(5));
        assert_eq!(*registration(&current), None);
        *registration(&current) = Some(a.clone());
        auth::lock_session_for_test();
        assert_eq!(cycle(&deps, &current).await, Duration::from_secs(30));
        assert_eq!(*registration(&current), Some(a));
        assert!(crate::testing::logs::take_warnings().iter().any(|w| w.contains("the agent can't read the session")));
    }

    #[tokio::test]
    async fn without_a_token_yet_registering_waits() {
        let t = crate::testing::test_app::TestApp::new();
        let current = Mutex::new(None);
        let attempt = try_register(&test_deps(&t, Arc::default()), &current, Some("ada".into())).await;
        assert!(matches!(attempt, Attempt::RetryAfter(wait) if wait == Duration::from_secs(5)));
    }

    #[tokio::test]
    async fn the_agent_runs_until_the_app_ends() {
        // Signed out, the loop waits for a sign-in: it never returns on its own.
        let t = crate::testing::test_app::TestApp::new();
        let ran = tokio::time::timeout(Duration::from_millis(200), Box::pin(run(test_deps(&t, Arc::default())))).await;
        assert!(ran.is_err(), "the agent loop ended");
    }
}
