//! A scripted cyber-auth for the tests: it answers each request with the next of its answers,
//! and keeps what each request asked for (`testing::http`).

use crate::testing::http::{Http, Reply};

/// Serves `answers` (status, JSON body) in order, one per request, at the returned base URL; the
/// server keeps the requests it took (each one's path and form: `Request::form`).
pub(super) async fn serve(answers: Vec<(u16, &'static str)>) -> (String, Http) {
    let http = Http::script(answers.into_iter().map(|(status, body)| Reply::json(status, body)).collect()).await;
    (http.url().to_owned(), http)
}
