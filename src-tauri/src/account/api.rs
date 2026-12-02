//! CyberBackend access. The access token is attached here, on the Rust side, so it
//! never reaches the webview.

use serde_json::{Value, json};

use crate::account::api_operation::ApiOperation;
use crate::account::{Context, auth};
use crate::error::{Error, Result};

/// Who a GraphQL call may run as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Caller {
    /// The signed-in player only: signed out is an error.
    Player,
    /// The player when signed in, anonymous otherwise.
    PlayerOrAnonymous,
}

/// Runs a GraphQL operation at `account`'s CyberBackend as the signed-in player; signed out is an
/// error. Returns `data`, or the first error message.
pub(crate) async fn graphql_signed_in(account: &Context, query: &str, variables: Value) -> Result<Value> {
    graphql(account, query, variables, Caller::Player).await
}

/// Runs a GraphQL operation at `account`'s CyberBackend as the signed-in player, or anonymously
/// when signed out. Returns `data`, or the first error message.
pub(crate) async fn graphql_public(account: &Context, query: &str, variables: Value) -> Result<Value> {
    graphql(account, query, variables, Caller::PlayerOrAnonymous).await
}

async fn graphql(account: &Context, query: &str, variables: Value, caller: Caller) -> Result<Value> {
    let token = token_for_call(auth::access_token(account).await, caller)?;
    send(&account.api, token, query, variables).await
}

/// The token a call goes with: the player's; none (anonymous) only when the call may run
/// anonymously and there is no session to use (signed out, or it expired). A session that is
/// there but couldn't be read or renewed (the keychain locked, the sign-in service unreachable)
/// is that error: as anonymous, the catalogue would lose the player's progress without a word.
fn token_for_call(token: Result<String>, caller: Caller) -> Result<Option<String>> {
    match token {
        Ok(t) => Ok(Some(t)),
        Err(e) if caller == Caller::PlayerOrAnonymous && matches!(e.code(), crate::error::Code::SignedOut | crate::error::Code::SessionExpired) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Posts a GraphQL operation to the API at `base`, with the access token when there is one.
/// Bounded: a backend that accepts the connection and never answers must not hang the agent
/// loop or a UI call forever. The integration tests call a local test backend through it.
pub(crate) async fn send(base: &str, token: Option<String>, query: &str, variables: Value) -> Result<Value> {
    let mut req = crate::platform::http::api_client()?
        .post(format!("{base}/graphql"))
        .timeout(std::time::Duration::from_secs(30))
        .json(&json!({ "query": query, "variables": variables }));
    if let Some(t) = token {
        req = req.bearer_auth(t);
    }
    let res = req.send().await.map_err(|e| Error::Unreachable(format!("API unreachable: {e}")))?;
    let status = res.status();
    let text = res.text().await.map_err(|e| Error::Unreachable(format!("API response interrupted: {e}")))?;
    parse_response(status, &text)
}

/// A GraphQL response body as its `data`, or the first error message, or (for a body that
/// isn't JSON, or a non-success status with no GraphQL error) the HTTP status and the body's
/// message or start. A body that isn't JSON came from
/// something other than the API (a platform error page, a captive portal): unreachable, unless it
/// is a 4xx, a refusal (a gateway or firewall blocking the call) that must not read as an outage.
fn parse_response(status: reqwest::StatusCode, text: &str) -> Result<Value> {
    // Platform errors (e.g. a timed-out cold start) are not GraphQL JSON.
    let body: Value = serde_json::from_str(text).map_err(|_| {
        let excerpt: String = text.chars().take(160).collect();
        let message = format!("API error (HTTP {status}): {excerpt}");
        if status.is_client_error() { Error::Invalid(message) } else { Error::Unreachable(message) }
    })?;
    if let Some(message) = body.pointer("/errors/0/message").and_then(Value::as_str) {
        return Err(Error::Invalid(message.to_string()));
    }
    // Regression: a 5xx (or 4xx) answered with JSON but no GraphQL `errors` (a gateway's JSON
    // error page, `{"message": "Internal Server Error"}`) read as success with no data, so the
    // caller took an outage for "nothing there".
    if !status.is_success() {
        let said = ["/message", "/error/message", "/error"].iter().find_map(|p| body.pointer(p).and_then(Value::as_str));
        let excerpt: String = said.map_or_else(|| text.chars().take(160).collect(), str::to_owned);
        let message = format!("API error (HTTP {status}): {excerpt}");
        return Err(if status.is_server_error() { Error::Unreachable(message) } else { Error::Invalid(message) });
    }
    Ok(body.get("data").cloned().unwrap_or(Value::Null))
}

/// Runs one of the allowed CyberBackend operations for the webview (see [`ApiOperation`]).
pub(crate) async fn api_query(account: &Context, operation: ApiOperation, variables: Option<Value>) -> Result<Value> {
    graphql_public(account, &operation.document(), variables.unwrap_or(Value::Null)).await
}

#[cfg(test)]
mod tests {
    use super::{Caller, parse_response, token_for_call};
    use crate::error::{Code, Error};
    use reqwest::StatusCode;
    use serde_json::json;

    #[test]
    fn only_a_missing_session_makes_a_call_anonymous() {
        assert_eq!(token_for_call(Ok("tok".into()), Caller::Player).unwrap().as_deref(), Some("tok"));
        for code in [Code::SignedOut, Code::SessionExpired] {
            assert_eq!(token_for_call(Err(Error::coded(code.clone())), Caller::PlayerOrAnonymous).unwrap(), None);
            assert_eq!(token_for_call(Err(Error::coded(code.clone())), Caller::Player).unwrap_err().code(), code);
        }
        // Regression: a keychain that couldn't be read, or a refresh that failed, read as signed
        // out: the catalogue loaded as anonymous, and nothing said why.
        let locked = token_for_call(Err(Error::Invalid("the keychain is locked".into())), Caller::PlayerOrAnonymous);
        assert_eq!(locked.unwrap_err().to_string(), "the keychain is locked");
        assert!(token_for_call(Err(Error::Unreachable("cyberauth.co unreachable".into())), Caller::PlayerOrAnonymous).is_err());
    }

    #[test]
    fn a_response_gives_its_data_or_its_first_error() {
        assert_eq!(parse_response(StatusCode::OK, r#"{"data":{"me":{"id":"1"}}}"#).unwrap(), json!({ "me": { "id": "1" } }));
        assert_eq!(parse_response(StatusCode::OK, r#"{"other":1}"#).unwrap(), serde_json::Value::Null);
        let err = parse_response(StatusCode::OK, r#"{"errors":[{"message":"nope"},{"message":"two"}],"data":null}"#).unwrap_err();
        assert_eq!(err.to_string(), "nope");
    }

    #[test]
    fn errors_without_a_text_message_fall_through_to_the_data() {
        // GraphQL requires a message on every error; a body breaking that (a number, an empty
        // list, `errors` not a list) is read for its data rather than refused outright.
        assert_eq!(parse_response(StatusCode::OK, r#"{"errors":[{"message":5}],"data":{"a":1}}"#).unwrap(), json!({ "a": 1 }));
        assert_eq!(parse_response(StatusCode::OK, r#"{"errors":[],"data":null}"#).unwrap(), serde_json::Value::Null);
        assert_eq!(parse_response(StatusCode::OK, r#"{"errors":"down"}"#).unwrap(), serde_json::Value::Null);
        // An empty message is still the error.
        assert_eq!(parse_response(StatusCode::OK, r#"{"errors":[{"message":""}]}"#).unwrap_err().to_string(), "");
        // A JSON body that isn't an object (a bare string from a proxy) is data of nothing.
        assert_eq!(parse_response(StatusCode::OK, r#""ok""#).unwrap(), serde_json::Value::Null);
        // The excerpt counts characters, so a multi-byte body is never cut inside one.
        let err = parse_response(StatusCode::BAD_GATEWAY, &"\u{e9}".repeat(200)).unwrap_err().to_string();
        assert!(err.ends_with(&"\u{e9}".repeat(160)) && !err.ends_with(&"\u{e9}".repeat(161)), "{err}");
    }

    /// Regression (#83): a non-success status is an error whatever the body: a 5xx unreachable
    /// (retryable), a 4xx a refusal, each with the body's own message when it has one. GraphQL's
    /// own `errors` still win.
    #[test]
    fn a_json_error_status_without_graphql_errors_is_an_error() {
        let err = parse_response(StatusCode::INTERNAL_SERVER_ERROR, r#"{"message":"boom"}"#).unwrap_err();
        assert!(matches!(err, crate::error::Error::Unreachable(_)), "{err}");
        assert_eq!(err.to_string(), "API error (HTTP 500 Internal Server Error): boom");
        let err = parse_response(StatusCode::NOT_FOUND, r#"{"error":{"message":"no route"}}"#).unwrap_err();
        assert!(matches!(err, crate::error::Error::Invalid(_)), "{err}");
        assert_eq!(err.to_string(), "API error (HTTP 404 Not Found): no route");
        let err = parse_response(StatusCode::SERVICE_UNAVAILABLE, r#"{"data":null}"#).unwrap_err();
        assert!(matches!(err, crate::error::Error::Unreachable(_)), "no message: the body itself");
        assert_eq!(err.to_string(), r#"API error (HTTP 503 Service Unavailable): {"data":null}"#);
        let err = parse_response(StatusCode::BAD_REQUEST, r#"{"errors":[{"message":"bad query"}]}"#).unwrap_err();
        assert_eq!(err.to_string(), "bad query", "GraphQL's own error first");
    }

    #[test]
    fn a_non_json_body_names_the_status_and_an_excerpt() {
        let long = "x".repeat(500);
        let err = parse_response(StatusCode::BAD_GATEWAY, &format!("<html>{long}")).unwrap_err();
        // Not the API answering: unreachable, unlike a refusal in GraphQL's own errors.
        assert!(matches!(err, crate::error::Error::Unreachable(_)), "{err}");
        assert!(matches!(parse_response(StatusCode::OK, r#"{"errors":[{"message":"no"}]}"#).unwrap_err(), crate::error::Error::Invalid(_)));
        // A captive portal's page is no answer of the API; a firewall's 403 page is a refusal.
        assert!(matches!(parse_response(StatusCode::OK, "<html>login</html>").unwrap_err(), crate::error::Error::Unreachable(_)));
        assert!(matches!(parse_response(StatusCode::FORBIDDEN, "<html>blocked</html>").unwrap_err(), crate::error::Error::Invalid(_)));
        let err = err.to_string();
        assert!(err.starts_with("API error (HTTP 502 Bad Gateway): <html>xx"), "{err}");
        assert!(err.len() < 220);
    }

    #[tokio::test]
    async fn an_operation_is_posted_with_the_token_and_its_data_read_back() {
        use crate::platform::http::tests::serve_once;
        let body = r#"{"data":{"me":{"id":"1"}}}"#;
        let base = serve_once(
            format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).into_bytes(),
        )
        .await;
        let data = super::send(base.trim_end_matches('/'), Some("tok".into()), "{ me { id } }", serde_json::Value::Null).await.unwrap();
        assert_eq!(data, json!({ "me": { "id": "1" } }));
        let base = serve_once(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 4\r\nConnection: close\r\n\r\ndown".to_vec()).await;
        let err = super::send(base.trim_end_matches('/'), None, "{ x }", serde_json::Value::Null).await.unwrap_err().to_string();
        assert_eq!(err, "API error (HTTP 502 Bad Gateway): down");
        let closed = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap();
        let err = super::send(&format!("http://{closed}"), None, "{ x }", serde_json::Value::Null).await.unwrap_err().to_string();
        assert!(err.starts_with("API unreachable: "), "{err}");
        let err = super::send(&format!("http://{closed}"), None, "{ x }", serde_json::Value::Null).await.unwrap_err();
        assert!(matches!(err, crate::error::Error::Unreachable(_)), "{err}");
    }

    /// A backend refusing the call (401: the token isn't accepted, 403: not allowed) is a refusal
    /// the app shows as the call's own error (`other`), whether it answers in GraphQL's words or
    /// with a bare page, never an outage to retry. A 503 page is the outage: unreachable.
    #[tokio::test]
    async fn a_refused_call_is_invalid_and_an_outage_is_unreachable() {
        use crate::error::{Code, Error};
        use crate::platform::http::tests::serve_once;
        let response = |status: &str, body: &str| {
            format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).into_bytes()
        };
        let call = |base: String| async move { super::send(base.trim_end_matches('/'), Some("stale".into()), "{ me { id } }", serde_json::Value::Null).await };
        let err = call(serve_once(response("401 Unauthorized", r#"{"errors":[{"message":"Unauthorized"}]}"#)).await).await.unwrap_err();
        assert!(matches!(err, Error::Invalid(_)), "{err:?}");
        assert_eq!((err.code(), err.to_string()), (Code::Other, "Unauthorized".to_string()));
        let err = call(serve_once(response("403 Forbidden", "<html>blocked by the gateway</html>")).await).await.unwrap_err();
        assert!(matches!(err, Error::Invalid(_)), "{err:?}");
        assert_eq!(err.to_string(), "API error (HTTP 403 Forbidden): <html>blocked by the gateway</html>");
        let err = call(serve_once(response("503 Service Unavailable", "Service Unavailable")).await).await.unwrap_err();
        assert!(matches!(err, Error::Unreachable(_)), "{err:?}");
        assert_eq!(err.code(), Code::Unreachable { detail: "API error (HTTP 503 Service Unavailable): Service Unavailable".into() });
    }

    #[tokio::test]
    async fn signed_out_a_public_query_is_anonymous_and_a_players_one_is_refused() {
        let catalogue = json!({ "data": { "challenges": [], "me": null } });
        let backend = crate::testing::backend::Backend::serve(vec![(200, catalogue.clone()), (200, catalogue)]).await;
        let account = backend.account();
        let data = super::graphql_public(&account, "{ challenges { id } me { authId } }", serde_json::Value::Null).await.unwrap();
        assert!(data["challenges"].is_array() && data["me"].is_null());
        let data = super::api_query(&account, crate::account::api_operation::ApiOperation::Labs, None).await.unwrap();
        assert!(data["challenges"].is_array());
        let err = super::graphql_signed_in(&account, "mutation { startLab(labId: \"x\") { labId } }", serde_json::Value::Null).await.unwrap_err();
        assert_eq!(err.code(), Code::SignedOut);
        let calls = backend.calls();
        assert_eq!(calls.len(), 2, "a call needing the player went out signed out");
        assert_eq!(calls[1]["query"], crate::account::api_operation::ApiOperation::Labs.document());
    }
}
