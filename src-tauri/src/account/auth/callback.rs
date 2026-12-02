//! The loopback redirect (RFC 8252): a one-shot local server the browser comes back to after
//! sign-in, and the page it shows there.

use std::future::Future;
use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream};

use crate::error::{Code, Error, Result};
use crate::platform::config;
use crate::platform::loopback_http::{Accept, read_head, serve_each};

/// The loopback ports a sign-in comes back to: the ones registered on the OAuth client.
#[cfg(not(test))]
const LOOPBACK_PORTS: [u16; 3] = config::REDIRECT_PORTS;

/// In a unit test, any free one: tests running at once never compete for the registered three
/// (no cyber-auth checks the redirect there).
#[cfg(test)]
const LOOPBACK_PORTS: [u16; 1] = [0];

/// The first free loopback port a sign-in comes back to.
pub(super) async fn bind_loopback() -> Result<(TcpListener, u16)> {
    bind_first(&LOOPBACK_PORTS).await
}

/// The first of `ports` free on the loopback, bound, and its number.
async fn bind_first(ports: &[u16]) -> Result<(TcpListener, u16)> {
    for port in ports {
        if let Ok(listener) = TcpListener::bind(("127.0.0.1", *port)).await {
            let port = listener.local_addr()?.port();
            return Ok((listener, port));
        }
    }
    Err(Error::Invalid("no free login callback port (47290-47292)".into()))
}

/// The answer the browser gets once Cyber Auth sends the player back: a redirect to the
/// website's page saying how the sign-in went, so the tab leaves the 127.0.0.1 address (and the
/// code in it). The code is spent by then, and no referrer carries it on.
fn sign_in_redirect(ok: bool) -> String {
    let result = if ok { "done" } else { "failed" };
    format!(
        "HTTP/1.1 303 See Other\r\nLocation: {}/{result}\r\nReferrer-Policy: no-referrer\r\nCache-Control: no-store\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        config::SIGN_IN_PAGE
    )
}

/// The redirect's URL, from the raw request's target (`GET /callback?code=… HTTP/1.1`).
fn request_url(request: &str) -> Option<url::Url> {
    let target = request.split_whitespace().nth(1).unwrap_or("");
    url::Url::parse(&format!("http://127.0.0.1{target}")).ok()
}

/// What a callback URL says: (code, state), or why sign-in failed.
pub(super) fn outcome(url: &url::Url) -> Result<(String, String)> {
    let param = |k: &str| url.query_pairs().find(|(key, _)| key == k).map(|(_, v)| v.into_owned());
    if let Some(error) = param("error") {
        // The player said no on cyber-auth's consent screen: not a failure of the app.
        if error == "access_denied" {
            return Err(Error::coded(Code::SignInDenied));
        }
        return Err(Error::Invalid(format!("login failed: {error}")));
    }
    match (param("code"), param("state")) {
        (Some(code), Some(state)) => Ok((code, state)),
        _ => Err(Error::Invalid("login callback without code".into())),
    }
}

/// How long a connection may take to send its request line and headers. A browser opens
/// speculative connections that send nothing; each is read on its own and dropped after this.
const READ_TIMEOUT: Duration = Duration::from_secs(5);

/// Whether a callback URL belongs to this sign-in: it carries the `state` this login sent.
pub(super) fn state_matches(url: &url::Url, state: &str) -> bool {
    url.query_pairs().any(|(k, v)| k == "state" && v == state)
}

/// Waits for the browser's redirect for this sign-in (`state`), then finishes it with
/// `finish(code)` (the token exchange) before answering the browser: it is sent to the "signed
/// in" page only once that succeeded. Each connection is read in its own task, so an idle one (a
/// browser's preconnect) can't hold up the real redirect, and a callback with a wrong or missing
/// state is answered and ignored. A connection that couldn't be accepted (reset before it was
/// taken, no file descriptor left for a moment) is not the redirect either: the wait goes on
/// (`serve_each`).
pub(super) async fn receive<L, T, F, Fut>(listener: L, state: &str, mut finish: F) -> Result<T>
where
    L: Accept,
    F: FnMut(String) -> Fut,
    Fut: Future<Output = Result<T>>,
{
    let (tx, mut rx) = tokio::sync::mpsc::channel::<(TcpStream, url::Url)>(8);
    let accepting = serve_each(&listener, |mut stream| {
        let tx = tx.clone();
        async move {
            let Some(url) = read_head(&mut stream, READ_TIMEOUT).await.and_then(|head| request_url(&head.text)) else { return };
            if url.path() != "/callback" {
                let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                return;
            }
            let _ = tx.send((stream, url)).await;
        }
    });
    tokio::pin!(accepting);
    loop {
        let (mut stream, url) = tokio::select! {
            never = &mut accepting => match never {},
            Some(callback) = rx.recv() => callback,
        };
        if !state_matches(&url, state) {
            // Not this sign-in's redirect (an old tab, another page): keep waiting.
            let _ = stream.write_all(sign_in_redirect(false).as_bytes()).await;
            continue;
        }
        let result = match outcome(&url) {
            Ok((code, _)) => finish(code).await,
            Err(e) => Err(e),
        };
        let _ = stream.write_all(sign_in_redirect(result.is_ok()).as_bytes()).await;
        let _ = stream.shutdown().await;
        return result;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncReadExt;

    #[test]
    fn the_callback_gives_the_code_and_state_or_the_error() {
        let url = request_url("GET /callback?code=abc&state=xyz HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
        assert_eq!(url.path(), "/callback");
        assert_eq!(outcome(&url).unwrap(), ("abc".to_string(), "xyz".to_string()));
        let denied = request_url("GET /callback?error=access_denied&state=xyz HTTP/1.1").unwrap();
        assert_eq!(outcome(&denied).unwrap_err().code(), Code::SignInDenied);
        let failed = request_url("GET /callback?error=server_error&state=xyz HTTP/1.1").unwrap();
        assert_eq!(outcome(&failed).unwrap_err().to_string(), "login failed: server_error");
        let bare = request_url("GET /callback HTTP/1.1").unwrap();
        assert_eq!(outcome(&bare).unwrap_err().to_string(), "login callback without code");
        assert_eq!(request_url("GET /favicon.ico HTTP/1.1").unwrap().path(), "/favicon.ico");
    }

    #[test]
    fn the_browser_is_sent_on_to_the_website_page_saying_how_it_went() {
        let done = sign_in_redirect(true);
        assert!(done.starts_with("HTTP/1.1 303 See Other\r\n"), "{done}");
        assert!(done.contains("\r\nLocation: https://www.cyberctf.org/launcher/sign-in/done\r\n"), "{done}");
        assert!(done.contains("Referrer-Policy: no-referrer") && done.ends_with("Content-Length: 0\r\nConnection: close\r\n\r\n"));
        assert!(sign_in_redirect(false).contains("Location: https://www.cyberctf.org/launcher/sign-in/failed\r\n"));
    }

    const SIGNED_IN: &str = "/launcher/sign-in/done";
    const FAILED: &str = "/launcher/sign-in/failed";

    async fn send(port: u16, request: &str) -> String {
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut out = String::new();
        let _ = stream.read_to_string(&mut out).await;
        out
    }

    /// A listener on a free port, waiting for sign-in `s1` whose exchange answers `exchange`.
    async fn waiting(exchange: Result<&'static str>) -> (u16, tokio::task::JoinHandle<Result<String>>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let mut exchange = Some(exchange);
        let task = tokio::spawn(async move {
            receive(listener, "s1", move |code| {
                let answer = exchange.take().unwrap().map(|t| format!("{t}:{code}"));
                async move { answer }
            })
            .await
        });
        (port, task)
    }

    #[tokio::test]
    async fn receive_skips_other_paths_and_finishes_the_callback() {
        let (port, task) = waiting(Ok("token")).await;
        assert!(send(port, "GET /favicon.ico HTTP/1.1\r\n\r\n").await.starts_with("HTTP/1.1 404"));
        let page = send(port, "GET /callback?code=c1&state=s1 HTTP/1.1\r\n\r\n").await;
        assert!(page.starts_with("HTTP/1.1 303") && page.contains(SIGNED_IN));
        assert_eq!(task.await.unwrap().unwrap(), "token:c1");
    }

    #[tokio::test]
    async fn an_idle_connection_does_not_block_the_redirect() {
        // A browser preconnect that never sends anything held the one-at-a-time listener.
        let (port, task) = waiting(Ok("token")).await;
        let _idle = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let page = tokio::time::timeout(Duration::from_secs(3), send(port, "GET /callback?code=c1&state=s1 HTTP/1.1\r\n\r\n")).await.unwrap();
        assert!(page.contains(SIGNED_IN));
        assert!(task.await.unwrap().is_ok());
    }

    #[tokio::test]
    async fn a_callback_with_a_wrong_or_missing_state_is_ignored() {
        // It ended the login before the state was checked.
        let (port, task) = waiting(Ok("token")).await;
        assert!(send(port, "GET /callback?code=evil&state=other HTTP/1.1\r\n\r\n").await.contains(FAILED));
        assert!(send(port, "GET /callback?code=evil HTTP/1.1\r\n\r\n").await.contains(FAILED));
        assert!(!task.is_finished());
        assert!(send(port, "GET /callback?code=c2&state=s1 HTTP/1.1\r\n\r\n").await.contains(SIGNED_IN));
        assert_eq!(task.await.unwrap().unwrap(), "token:c2");
    }

    #[tokio::test]
    async fn a_failed_exchange_shows_the_failure_page() {
        // "Signed in" was shown before the token exchange ran.
        let (port, task) = waiting(Err(Error::Invalid("invalid_grant".into()))).await;
        let page = send(port, "GET /callback?code=c1&state=s1 HTTP/1.1\r\n\r\n").await;
        assert!(page.contains(FAILED) && !page.contains(SIGNED_IN));
        assert_eq!(task.await.unwrap().unwrap_err().to_string(), "invalid_grant");
    }

    #[test]
    fn repeated_and_encoded_parameters_take_the_first_decoded_value() {
        // A query is decoded before it is read, and a repeated key keeps its first value (a
        // second `code` appended to the URL never replaces the one Cyber Auth sent).
        let url = request_url("GET /callback?code=a%2Bb&code=second&state=s%31 HTTP/1.1\r\n\r\n").unwrap();
        assert_eq!(outcome(&url).unwrap(), ("a+b".to_string(), "s1".to_string()));
        assert!(state_matches(&url, "s1"));
        assert!(!state_matches(&url, "s%31"), "compared decoded, not as typed");
        // An error wins over a code that comes with it.
        let both = request_url("GET /callback?code=c&error=access_denied&state=s1 HTTP/1.1").unwrap();
        assert_eq!(outcome(&both).unwrap_err().code(), Code::SignInDenied);
    }

    #[tokio::test]
    async fn a_request_without_an_http_version_or_with_bare_line_feeds_is_still_the_redirect() {
        // HTTP/0.9 style: no version, LF-only line endings. Both are read and finish the login.
        assert_eq!(request_url("GET /callback?code=c&state=s1\n").unwrap().path(), "/callback");
        let (port, task) = waiting(Ok("token")).await;
        let page = send(port, "GET /callback?code=c1&state=s1\n\n").await;
        assert!(page.contains(SIGNED_IN), "{page}");
        assert_eq!(task.await.unwrap().unwrap(), "token:c1");
    }

    #[tokio::test]
    async fn an_oversized_garbled_or_closed_request_is_read_as_not_the_callback() {
        // Read directly: the request head is capped at 8 KiB and whatever came is parsed, so a
        // flood with no request line is a 404, not a hang; binary junk is decoded lossily and has
        // no target; a connection closed without a byte is nothing at all.
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let mut client = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let (mut server, _) = listener.accept().await.unwrap();
        client.write_all(&vec![b'A'; 12_000]).await.unwrap();
        let head = read_head(&mut server, READ_TIMEOUT).await.unwrap().text;
        assert!((8192..12_000).contains(&head.len()), "{}", head.len());
        assert_eq!(request_url(&head).unwrap().path(), "/");
        let mut client = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let (mut server, _) = listener.accept().await.unwrap();
        client.write_all(b"\xff\xfe\n\n").await.unwrap();
        let head = read_head(&mut server, READ_TIMEOUT).await.unwrap().text;
        assert_eq!(request_url(&head).unwrap().path(), "/");
        let client = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let (mut server, _) = listener.accept().await.unwrap();
        drop(client);
        assert_eq!(read_head(&mut server, READ_TIMEOUT).await, None);
    }

    /// Regression (#113): the first accept that failed (`ECONNABORTED`: a connection reset before
    /// it was taken, `EMFILE`) ended the browser sign-in with that error, the browser still on
    /// cyber-auth's page.
    #[tokio::test]
    async fn an_accept_that_fails_does_not_end_the_sign_in() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let flaky = crate::platform::loopback_http::flaky::Listener::failing(listener, 2);
        let task = tokio::spawn(async move { receive(flaky, "s1", |code| async move { Ok(code) }).await });
        let page = send(port, "GET /callback?code=c1&state=s1 HTTP/1.1\r\n\r\n").await;
        assert!(page.contains(SIGNED_IN), "{page}");
        assert_eq!(task.await.unwrap().expect("an accept that failed ended the sign-in"), "c1");
    }

    #[tokio::test]
    async fn receive_shows_the_failure_page_on_an_error() {
        let (port, task) = waiting(Ok("token")).await;
        let page = send(port, "GET /callback?error=access_denied&state=s1 HTTP/1.1\r\n\r\n").await;
        assert!(page.contains(FAILED));
        assert!(task.await.unwrap().is_err());
    }

    /// Every loopback port registered on the OAuth client is taken (another launcher, another
    /// app): the sign-in fails naming the problem, instead of listening on a port cyber-auth would
    /// never redirect to. Freed, the first free one is taken again.
    #[tokio::test]
    async fn sign_in_fails_plainly_when_every_callback_port_is_busy() {
        // The browser sign-in test binds one of these ports while it runs.
        let _serial = crate::account::auth::waiting::tests::ONE_AT_A_TIME.lock().await;
        let mut held = Vec::new();
        for port in config::REDIRECT_PORTS {
            // One something else already holds is busy all the same.
            if let Ok(listener) = TcpListener::bind(("127.0.0.1", port)).await {
                held.push(listener);
            }
        }
        let err = bind_first(&config::REDIRECT_PORTS).await.unwrap_err();
        assert!(matches!(err, Error::Invalid(_)), "{err:?}");
        assert_eq!(err.to_string(), "no free login callback port (47290-47292)");
        drop(held);
        let (listener, port) = bind_first(&config::REDIRECT_PORTS).await.unwrap();
        assert!(config::REDIRECT_PORTS.contains(&port));
        assert_eq!(listener.local_addr().unwrap().port(), port);
        // A test's sign-in comes back to any free port, never one of the registered three.
        let (any, port) = bind_loopback().await.unwrap();
        assert_eq!(any.local_addr().unwrap().port(), port);
    }
}

#[cfg(test)]
mod proptests;
