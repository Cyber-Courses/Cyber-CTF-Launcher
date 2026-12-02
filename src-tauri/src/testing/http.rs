//! A local HTTP server for the unit tests: it answers from a route table ([`Routes`]: a path's
//! status and body, or a closure of the request) or with a script of answers in order
//! ([`Http::script`]), and keeps the requests it took. The scripted CyberBackend, GitHub and
//! cyber-auth are made of it; a test needing another server builds its own routes.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};

/// One request the server took.
#[derive(Debug, Clone)]
pub struct Request {
    /// `GET`, `POST`, …
    pub method: String,
    /// The path asked, with its query.
    pub path: String,
    /// The bearer token it came with (`Authorization: Bearer …`), if any.
    pub bearer: Option<String>,
    /// As much body as its `Content-Length` said.
    pub body: Vec<u8>,
}

impl Request {
    /// The body as JSON (null when it isn't).
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }

    /// The body as a form (`application/x-www-form-urlencoded`), decoded.
    pub fn form(&self) -> HashMap<String, String> {
        url::form_urlencoded::parse(&self.body).into_owned().collect()
    }
}

/// An answer: a status, the body's content type if it says one, and the body.
#[derive(Debug, Clone)]
pub struct Reply {
    pub status: u16,
    pub content_type: Option<&'static str>,
    pub body: Vec<u8>,
}

impl Reply {
    /// `body` with `status`, no content type said.
    pub fn new(status: u16, body: impl Into<Vec<u8>>) -> Self {
        Self { status, content_type: None, body: body.into() }
    }

    /// `body` with `status`, as `application/json`.
    pub fn json(status: u16, body: impl Into<Vec<u8>>) -> Self {
        Self { content_type: Some("application/json"), ..Self::new(status, body) }
    }

    /// 404 with no body: what a path no route matches gets.
    pub fn not_found() -> Self {
        Self::new(404, "")
    }
}

/// What a route answers: always the same [`Reply`], or a closure's of each request.
pub enum Answer {
    Fixed(Reply),
    By(Box<dyn FnMut(&Request) -> Reply + Send>),
}

impl From<Reply> for Answer {
    fn from(reply: Reply) -> Self {
        Answer::Fixed(reply)
    }
}

impl<F: FnMut(&Request) -> Reply + Send + 'static> From<F> for Answer {
    fn from(by: F) -> Self {
        Answer::By(Box::new(by))
    }
}

impl Answer {
    fn reply(&mut self, request: &Request) -> Reply {
        match self {
            Answer::Fixed(reply) => reply.clone(),
            Answer::By(by) => by(request),
        }
    }
}

/// A route table: the first route matching a request's path answers it; none, a 404.
#[derive(Default)]
pub struct Routes(Vec<(Match, Answer)>);

enum Match {
    Exactly(String),
    Under(String),
}

impl Routes {
    pub fn new() -> Self {
        Self::default()
    }

    /// Answers the path `path` (its query included) with `answer`.
    pub fn at(mut self, path: &str, answer: impl Into<Answer>) -> Self {
        self.0.push((Match::Exactly(path.to_owned()), answer.into()));
        self
    }

    /// Answers every path starting with `prefix` with `answer` (`"/"`: every path).
    pub fn under(mut self, prefix: &str, answer: impl Into<Answer>) -> Self {
        self.0.push((Match::Under(prefix.to_owned()), answer.into()));
        self
    }

    fn reply(&mut self, request: &Request) -> Reply {
        let route = self.0.iter_mut().find(|(m, _)| match m {
            Match::Exactly(path) => request.path == *path,
            Match::Under(prefix) => request.path.starts_with(prefix.as_str()),
        });
        route.map_or_else(Reply::not_found, |(_, answer)| answer.reply(request))
    }
}

/// A local HTTP server for one test, at [`Http::url`], until the test's runtime ends. It answers
/// one request at a time, each on a connection of its own (`Connection: close`).
pub struct Http {
    url: String,
    requests: Arc<Mutex<Vec<Request>>>,
}

impl Http {
    /// Serves `routes`.
    pub async fn serve(mut routes: Routes) -> Self {
        Self::start(None, move |request| routes.reply(request)).await
    }

    /// Answers with `answers` in order, one per request whatever its path, then takes no more: a
    /// request after the last is refused, as by a server that is gone.
    pub async fn script(answers: Vec<Reply>) -> Self {
        let count = answers.len();
        let mut answers = answers.into_iter();
        Self::start(Some(count), move |_| answers.next().unwrap_or_else(Reply::not_found)).await
    }

    /// Answers each request with `reply`'s, `limit` of them at most.
    async fn start(limit: Option<usize>, mut reply: impl FnMut(&Request) -> Reply + Send + 'static) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let requests: Arc<Mutex<Vec<Request>>> = Arc::default();
        let seen = requests.clone();
        tokio::spawn(async move {
            let mut left = limit;
            while left != Some(0) {
                let Ok((mut stream, _)) = listener.accept().await else { return };
                let request = read_request(&mut stream).await;
                seen.lock().unwrap_or_else(PoisonError::into_inner).push(request.clone());
                let answer = reply(&request);
                let _ = stream.write_all(&head(&answer)).await;
                let _ = stream.write_all(&answer.body).await;
                let _ = stream.shutdown().await;
                left = left.map(|n| n - 1);
            }
        });
        Self { url, requests }
    }

    /// Where it answers: `http://127.0.0.1:<port>`.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// The requests it took so far, in order.
    pub fn requests(&self) -> Vec<Request> {
        self.requests.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

/// The status line and headers of `reply`.
fn head(reply: &Reply) -> Vec<u8> {
    let reason = reqwest::StatusCode::from_u16(reply.status).ok().and_then(|s| s.canonical_reason()).unwrap_or("X");
    let content_type = reply.content_type.map(|t| format!("Content-Type: {t}\r\n")).unwrap_or_default();
    let head = format!("HTTP/1.1 {} {reason}\r\n{content_type}Content-Length: {}\r\nConnection: close\r\n\r\n", reply.status, reply.body.len());
    head.into_bytes()
}

/// One request: its method and path, then as much body as its `Content-Length` says (the head
/// read up to its empty line, or the end of the connection).
async fn read_request(stream: &mut tokio::net::TcpStream) -> Request {
    let mut reader = tokio::io::BufReader::new(stream);
    let (mut method, mut path, mut length, mut line) = (String::new(), String::new(), 0, String::new());
    let mut bearer = None;
    while reader.read_line(&mut line).await.unwrap_or(0) > 2 {
        if method.is_empty() {
            let mut words = line.split_whitespace();
            method = words.next().unwrap_or_default().to_owned();
            path = words.next().unwrap_or_default().to_owned();
        } else if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            length = value.trim().parse().unwrap_or(0);
        } else if line.to_ascii_lowercase().starts_with("authorization: bearer ") {
            bearer = line.get("authorization: bearer ".len()..).map(|token| token.trim().to_owned());
        }
        line.clear();
    }
    let mut body = vec![0; length];
    let _ = reader.read_exact(&mut body).await;
    Request { method, path, bearer, body }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn get(url: &str) -> (u16, String) {
        let res = reqwest::get(url).await.unwrap();
        (res.status().as_u16(), res.text().await.unwrap())
    }

    #[tokio::test]
    async fn routes_answer_by_path_with_a_reply_or_a_closure_and_the_rest_is_a_404() {
        let mut n = 0;
        let routes = Routes::new().at("/exact", Reply::new(200, "fixed")).under("/count/", move |r: &Request| {
            n += 1;
            Reply::new(201, format!("{n} {}", r.path))
        });
        let server = Http::serve(routes).await;
        assert_eq!(get(&format!("{}/exact", server.url())).await, (200, "fixed".into()));
        assert_eq!(get(&format!("{}/exact/not", server.url())).await.0, 404);
        assert_eq!(get(&format!("{}/count/a", server.url())).await, (201, "1 /count/a".into()));
        assert_eq!(get(&format!("{}/count/b?q=1", server.url())).await, (201, "2 /count/b?q=1".into()));
        let paths: Vec<_> = server.requests().into_iter().map(|r| (r.method, r.path)).collect();
        assert_eq!(paths[0], ("GET".into(), "/exact".into()));
        assert_eq!(paths.len(), 4);
    }

    #[tokio::test]
    async fn a_script_answers_in_order_whatever_the_path_keeps_each_body_then_refuses() {
        let server = Http::script(vec![Reply::json(200, r#"{"a":1}"#), Reply::new(503, "down")]).await;
        let client = reqwest::Client::new();
        let first = client.post(format!("{}/graphql", server.url())).json(&serde_json::json!({ "query": "q" })).send().await.unwrap();
        assert_eq!(first.headers()["content-type"], "application/json");
        assert_eq!(first.json::<Value>().await.unwrap(), serde_json::json!({ "a": 1 }));
        let second = client.post(format!("{}/token", server.url())).bearer_auth("tok").form(&[("grant_type", "g")]).send().await.unwrap();
        assert_eq!(second.status().as_u16(), 503);
        assert!(client.get(server.url()).send().await.is_err(), "a third request refused");
        let requests = server.requests();
        assert_eq!(requests[0].json()["query"], "q");
        assert_eq!(requests[0].bearer, None);
        assert_eq!((requests[1].path.as_str(), requests[1].form()["grant_type"].as_str()), ("/token", "g"));
        assert_eq!(requests[1].bearer.as_deref(), Some("tok"));
        assert_eq!(requests.len(), 2);
    }
}
