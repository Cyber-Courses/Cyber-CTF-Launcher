//! A scripted CyberBackend for the unit tests: it answers each GraphQL call with the next of its
//! answers, keeps each call's query and variables, and is the test thread's API
//! (`config::api_url`) while it is kept.

use serde_json::Value;

use super::http::{Http, Reply};
use crate::platform::config;

/// A scripted CyberBackend: the test thread's API until it is dropped.
pub struct Backend(Http);

impl Backend {
    /// Serves `answers` (status, body) in order, one per call, and points the test thread's
    /// API at it.
    pub async fn serve(answers: Vec<(u16, Value)>) -> Self {
        let http = Http::script(answers.into_iter().map(|(status, body)| Reply::json(status, body.to_string())).collect()).await;
        config::set_test_api_url(Some(http.url().to_owned()));
        Self(http)
    }

    /// Where it answers: also a test's cyber-auth (`config::set_test_auth_base`), whose form
    /// posts it answers in turn (their bodies aren't JSON: kept as null).
    pub fn url(&self) -> &str {
        self.0.url()
    }

    /// The calls it took so far: each one's JSON body (`query`, `variables`).
    pub fn calls(&self) -> Vec<Value> {
        self.0.requests().iter().map(super::http::Request::json).collect()
    }
}

impl Drop for Backend {
    fn drop(&mut self) {
        config::set_test_api_url(None);
    }
}
