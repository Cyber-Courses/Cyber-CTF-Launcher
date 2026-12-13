//! The account's commands: the sign-in, the backend's queries, and the agent.

use serde_json::Value;
use tauri::Manager;
use tauri::ipc::Channel;

use crate::AppHandle;
use crate::account::agent::{self, AgentInfo};
use crate::account::api;
use crate::account::api_operation::ApiOperation;
use crate::account::auth::{self, AuthStatus, DeviceCode};
use crate::app::window;
use crate::error::Result;
use crate::platform::AppDirs;

/// What the app's account reaches CyberBackend and cyber-auth through.
fn account(app: &AppHandle) -> crate::account::Context {
    app.state::<crate::account::Context>().inner().clone()
}

/// Signs in through the system browser, the sign-in link sent on `events` (see [`auth::auth_login`]).
/// Once through, the app comes forward from the browser: the player is back where they started.
#[tauri::command]
pub async fn auth_login(app: AppHandle, events: Channel<String>) -> Result<AuthStatus> {
    let status = auth::auth_login(&account(&app), |url| {
        let _ = events.send(url.to_string());
        if let Err(e) = crate::app::links::open(&app, url.as_str()) {
            log::warn!("no browser opened for sign-in ({e}); the link is offered to copy");
        }
    })
    .await?;
    window::reveal_main(&app);
    Ok(status)
}

/// Signs in with a code entered on any device, the code sent on `events` (see
/// [`auth::auth_login_device`]). Once approved, the app comes forward like after a browser sign-in.
#[tauri::command]
pub async fn auth_login_device(app: AppHandle, events: Channel<DeviceCode>) -> Result<AuthStatus> {
    let status = auth::auth_login_device(&account(&app), |code| {
        let _ = events.send(code);
    })
    .await?;
    window::reveal_main(&app);
    Ok(status)
}

/// Ends the sign-in waiting for the browser (or for a code's approval), if any.
#[tauri::command]
pub fn auth_login_cancel(app: AppHandle) {
    auth::auth_login_cancel(&account(&app));
}

/// Whether the player is signed in, and as whom.
#[tauri::command]
pub async fn auth_status(app: AppHandle) -> AuthStatus {
    auth::auth_status(&account(&app)).await
}

/// Signs out; fails when the keychain still holds the session. The values the account's runs
/// were launched with go too (`runtime::launch_values`).
#[tauri::command]
pub async fn auth_logout(app: AppHandle) -> Result<()> {
    auth::auth_logout(&account(&app)).await?;
    crate::runtime::launch_values::forget_all(&AppDirs::from(&app));
    Ok(())
}

/// One of the backend's known queries, with the player's token (see [`api::api_query`]).
#[tauri::command]
pub async fn api_query(app: AppHandle, operation: ApiOperation, variables: Option<Value>) -> Result<Value> {
    api::api_query(&account(&app), operation, variables).await
}

/// This launcher as the website's agent sees it.
#[tauri::command]
pub fn agent_info(app: AppHandle) -> Result<AgentInfo> {
    agent::agent_info(&AppDirs::from(&app), &account(&app))
}

/// The player's answer to a launch the website asked for; whether the launch still waited for it.
#[tauri::command]
pub fn confirm_launch(app: AppHandle, session_id: &str, approve: bool) -> bool {
    agent::confirm_launch(&account(&app), session_id, approve)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    /// What a webview calling `api_query` with `args` gets back, through Tauri's IPC.
    fn invoke_api_query(args: serde_json::Value) -> Result<tauri::ipc::InvokeResponseBody, serde_json::Value> {
        let app = tauri::test::mock_builder()
            .invoke_handler(tauri::generate_handler![super::api_query])
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        let webview = tauri::WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default()).build().unwrap();
        let request = tauri::webview::InvokeRequest {
            cmd: "api_query".into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            // The app's own origin, which Tauri trusts: `http://tauri.localhost` on Windows.
            url: if cfg!(windows) { "http://tauri.localhost" } else { "tauri://localhost" }.parse().unwrap(),
            body: tauri::ipc::InvokeBody::Json(args),
            headers: tauri::http::HeaderMap::default(),
            invoke_key: tauri::test::INVOKE_KEY.to_string(),
        };
        tauri::test::get_ipc_response(&webview, request)
    }

    #[test]
    fn a_webview_can_run_named_operations_only() {
        // Refused while reading the arguments: nothing is sent, with or without a token.
        for operation in ["deleteAccount", "{ me { email } }"] {
            let err = invoke_api_query(json!({ "operation": operation })).unwrap_err().to_string();
            assert!(err.contains("unknown variant"), "{err}");
        }
        let err = invoke_api_query(json!({ "query": "{ me { email } }" })).unwrap_err().to_string();
        assert!(err.contains("missing required key operation"), "{err}");
    }

    /// A sign-in's tokens, as cyber-auth answers them.
    fn tokens() -> serde_json::Value {
        // An ID token naming Ada, made here (a written-out one reads as a secret to the scan).
        use base64::Engine as _;
        let claims = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(r#"{"sub":"u1","name":"Ada","email":"ada@example.com"}"#);
        json!({ "access_token": "at1", "refresh_token": "rt1", "expires_in": 3600, "id_token": format!("h.{claims}.s") })
    }

    #[tokio::test]
    async fn the_browser_sign_in_opens_its_link_and_brings_the_app_forward() {
        let _serial = crate::account::auth::one_sign_in_at_a_time().await;
        let backend = crate::testing::backend::Backend::serve(vec![(200, tokens())]).await;
        let t = crate::testing::test_app::TestApp::reaching(backend.account());
        let sink = crate::testing::test_app::Sink::default();
        let browser = async {
            // The link the page shows: the browser comes back to it with a code.
            let link = loop {
                if let Some(url) = sink.messages().first().and_then(|m| m.as_str().map(str::to_owned)) {
                    break url::Url::parse(&url).unwrap();
                }
                tokio::task::yield_now().await;
            };
            let q: std::collections::HashMap<String, String> = link.query_pairs().into_owned().collect();
            let client = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap();
            client.get(format!("{}?code=c1&state={}", q["redirect_uri"], q["state"])).send().await.unwrap();
        };
        let (status, ()) = tokio::join!(super::auth_login(t.handle().clone(), sink.channel()), browser);
        assert_eq!(serde_json::to_value(status.unwrap()).unwrap()["name"], "Ada");
        assert_eq!(crate::app::links::opened().len(), 1, "the browser was asked to open the link");
        assert_eq!(serde_json::to_value(super::auth_status(t.handle().clone()).await).unwrap()["loggedIn"], true);
        super::auth_logout(t.handle().clone()).await.unwrap();
    }

    #[tokio::test]
    async fn a_link_no_browser_opens_is_logged_and_a_cancel_ends_the_sign_in() {
        let _serial = crate::account::auth::one_sign_in_at_a_time().await;
        let t = crate::testing::test_app::TestApp::new();
        crate::app::links::fail_opening(Some("no browser"));
        crate::testing::logs::take_warnings();
        let app = t.handle().clone();
        let cancel = tokio::spawn(async move {
            while !crate::account::auth::sign_in_waits(&super::account(&app)) {
                tokio::task::yield_now().await;
            }
            super::auth_login_cancel(app);
        });
        let ended = super::auth_login(t.handle().clone(), crate::testing::test_app::Sink::default().channel()).await;
        cancel.await.unwrap();
        crate::app::links::fail_opening(None);
        assert!(matches!(ended, Err(crate::error::Error::Cancelled)));
        assert!(crate::testing::logs::take_warnings().iter().any(|w| w.contains("no browser opened for sign-in (no browser)")));
    }

    #[tokio::test]
    async fn a_code_sign_in_sends_its_code_and_the_agent_and_queries_answer() {
        // Regression: run beside another test's sign-in, this one's was ended as cancelled.
        let _serial = crate::account::auth::one_sign_in_at_a_time().await;
        let grant =
            json!({ "device_code": "dev-1", "user_code": "WDJB-MJHT", "verification_uri": "https://auth.example/device", "expires_in": 600, "interval": 0 });
        let labs = json!({ "data": { "challenges": [] } });
        let backend = crate::testing::backend::Backend::serve(vec![(200, grant), (200, tokens()), (200, labs)]).await;
        let t = crate::testing::test_app::TestApp::reaching(backend.account());
        let sink = crate::testing::test_app::Sink::default();
        let status = super::auth_login_device(t.handle().clone(), sink.channel()).await;
        assert!(status.is_ok(), "{:?}", status.err());
        assert_eq!(sink.messages()[0]["userCode"], "WDJB-MJHT");
        let data = super::api_query(t.handle().clone(), crate::account::api_operation::ApiOperation::Labs, None).await.unwrap();
        assert!(data["challenges"].is_array());
        assert_eq!(serde_json::to_value(super::agent_info(t.handle().clone()).unwrap()).unwrap()["state"], "registering");
        assert!(!super::confirm_launch(t.handle().clone(), "no-such-session", true), "no launch waited for it");
        super::auth_logout(t.handle().clone()).await.unwrap();
    }
}
