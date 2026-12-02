//! A scripted CyberBackend for the unit tests: it answers each GraphQL call with the next of its
//! answers and keeps each call's query and variables. A test reaches it through the account's
//! context it gives ([`Backend::account`]).

use serde_json::Value;

use super::http::{Http, Reply};

/// A scripted CyberBackend.
pub struct Backend(Http);

impl Backend {
    /// Serves `answers` (status, body) in order, one per call.
    pub async fn serve(answers: Vec<(u16, Value)>) -> Self {
        let http = Http::script(answers.into_iter().map(|(status, body)| Reply::json(status, body.to_string())).collect()).await;
        Self(http)
    }

    /// Where it answers: also a test's cyber-auth, whose form posts it answers in turn (their
    /// bodies aren't JSON: kept as null).
    pub fn url(&self) -> &str {
        self.0.url()
    }

    /// The account's context with it as CyberBackend and cyber-auth, the session where a test
    /// keeps it ([`crate::account::Context::default`]).
    pub(crate) fn account(&self) -> crate::account::Context {
        crate::account::Context::at(self.url())
    }

    /// The requests it took so far, GraphQL calls and cyber-auth's form posts alike.
    pub fn requests(&self) -> Vec<super::http::Request> {
        self.0.requests()
    }

    /// The calls it took so far: each one's JSON body (`query`, `variables`).
    pub fn calls(&self) -> Vec<Value> {
        self.0.requests().iter().map(super::http::Request::json).collect()
    }
}
