//! A scripted CyberBackend for the unit tests: it answers each GraphQL call with the next of its
//! answers, keeps each call's query and variables, and is the test thread's API
//! (`config::api_url`) while it is kept.

use std::sync::{Arc, Mutex, PoisonError};

use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};

use crate::platform::config;

/// A scripted CyberBackend: the test thread's API until it is dropped.
pub struct Backend {
    calls: Arc<Mutex<Vec<Value>>>,
    url: String,
}

impl Backend {
    /// Serves `answers` (status, body) in order, one per call, and points the test thread's
    /// API at it.
    pub async fn serve(answers: Vec<(u16, Value)>) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        config::set_test_api_url(Some(url.clone()));
        let calls: Arc<Mutex<Vec<Value>>> = Arc::default();
        let seen = calls.clone();
        tokio::spawn(async move {
            for (status, body) in answers {
                let Ok((mut stream, _)) = listener.accept().await else { return };
                let call = read_body(&mut stream).await;
                seen.lock().unwrap_or_else(PoisonError::into_inner).push(call);
                let body = body.to_string();
                let reply =
                    format!("HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                let _ = stream.write_all(reply.as_bytes()).await;
                let _ = stream.shutdown().await;
            }
        });
        Self { calls, url }
    }

    /// Where it answers: also a test's cyber-auth (`config::set_test_auth_base`), whose form
    /// posts it answers in turn (their bodies aren't JSON: kept as null).
    pub fn url(&self) -> &str {
        &self.url
    }

    /// The calls it took so far: each one's JSON body (`query`, `variables`).
    pub fn calls(&self) -> Vec<Value> {
        self.calls.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

impl Drop for Backend {
    fn drop(&mut self) {
        config::set_test_api_url(None);
    }
}

/// A request's JSON body, as much as its `Content-Length` says (null when it isn't JSON).
async fn read_body(stream: &mut tokio::net::TcpStream) -> Value {
    serde_json::from_slice(&read_request(stream).await.1).unwrap_or(Value::Null)
}

/// One HTTP request a test's server took: its path, then as much body as its `Content-Length`
/// says (the head read up to its empty line, or the end of the connection).
pub async fn read_request(stream: &mut tokio::net::TcpStream) -> (String, Vec<u8>) {
    let mut reader = tokio::io::BufReader::new(stream);
    let (mut path, mut length, mut line) = (String::new(), 0, String::new());
    while reader.read_line(&mut line).await.unwrap_or(0) > 2 {
        if path.is_empty() {
            path = line.split_whitespace().nth(1).unwrap_or_default().to_string();
        } else if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            length = value.trim().parse().unwrap_or(0);
        }
        line.clear();
    }
    let mut body = vec![0; length];
    let _ = reader.read_exact(&mut body).await;
    (path, body)
}
