//! What the app's loopback servers (the sign-in's redirect, the co-location answer and the
//! screen's `WebSocket` bridge) share, in one place: accepting connections ([`serve_each`]: a
//! failed accept never ends a server), reading a request's head however the network cut it
//! ([`read_head`]), a header's value, and the token check that leaks nothing through its timing.

use std::convert::Infallible;
use std::future::Future;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::net::{TcpListener, TcpStream};

/// The largest request head a loopback server reads.
pub const MAX_HEAD: usize = 8 * 1024;

/// How long a server waits after an accept that failed before it accepts again: a failure that
/// lasts (no file descriptor left) must not spin.
const ACCEPT_AGAIN: Duration = Duration::from_millis(100);

/// What a loopback server takes its connections from: a [`TcpListener`], or a unit test's that
/// fails as the system's sometimes does.
pub trait Accept {
    /// The next connection.
    fn accept(&self) -> impl Future<Output = std::io::Result<TcpStream>> + Send;
}

impl Accept for TcpListener {
    async fn accept(&self) -> std::io::Result<TcpStream> {
        TcpListener::accept(self).await.map(|(stream, _)| stream)
    }
}

/// Accepts connections on `listener` for good, each served on a task of its own by `serve`: one
/// that sends nothing holds up no other. An accept that fails (the connection reset before it
/// was taken, `ECONNABORTED`; no file descriptor left, `EMFILE`) is logged, the first of a run,
/// and the server goes on. It ends when dropped.
pub async fn serve_each<L, F, Fut>(listener: &L, mut serve: F) -> Infallible
where
    L: Accept + ?Sized,
    F: FnMut(TcpStream) -> Fut,
    Fut: Future<Output = ()> + Send + 'static,
{
    let mut failing = false;
    loop {
        match listener.accept().await {
            Ok(stream) => {
                failing = false;
                tokio::spawn(serve(stream));
            }
            Err(e) => {
                if !failing {
                    log::warn!("a loopback server couldn't accept a connection, and goes on: {e}");
                }
                failing = true;
                tokio::time::sleep(ACCEPT_AGAIN).await;
            }
        }
    }
}

/// A request's head, as [`read_head`] read it.
#[derive(Debug, PartialEq, Eq)]
pub struct Head {
    /// The request line and headers, up to and with the blank line when [`Head::whole`].
    pub text: String,
    /// The bytes that came after the blank line (a `WebSocket`'s first frames).
    pub rest: Vec<u8>,
    /// Whether the blank line that ends a head came: not for a connection that closed first, or
    /// sent more than [`MAX_HEAD`] without one.
    pub whole: bool,
}

/// Where the head in `buf` ends: after its first blank line (`CRLF CRLF`, or two bare line feeds).
fn head_end(buf: &[u8]) -> Option<usize> {
    let crlf = buf.windows(4).position(|w| w == b"\r\n\r\n").map(|at| at + 4);
    let lf = buf.windows(2).position(|w| w == b"\n\n").map(|at| at + 2);
    crlf.into_iter().chain(lf).min()
}

/// Reads a request's head from `stream`: up to its blank line, in as many reads as the network
/// delivers it (a request split across TCP segments is one request), at most [`MAX_HEAD`]. None
/// when nothing comes within `within`, the head isn't whole by then, or the connection fails; a
/// connection that closes (or reaches the limit) before the blank line gives what it sent, not
/// [`Head::whole`].
pub async fn read_head<S: AsyncRead + Unpin>(stream: &mut S, within: Duration) -> Option<Head> {
    let read = async {
        let mut buf = Vec::with_capacity(1024);
        let mut chunk = [0u8; 1024];
        loop {
            if let Some(end) = head_end(&buf) {
                let rest = buf.split_off(end);
                return Some(Head { text: String::from_utf8_lossy(&buf).into_owned(), rest, whole: true });
            }
            if buf.len() >= MAX_HEAD {
                break;
            }
            match stream.read(&mut chunk).await.ok()? {
                0 => break,
                n => buf.extend_from_slice(chunk.get(..n).unwrap_or_default()),
            }
        }
        (!buf.is_empty()).then(|| Head { text: String::from_utf8_lossy(&buf).into_owned(), rest: Vec::new(), whole: false })
    };
    tokio::time::timeout(within, read).await.ok().flatten()
}

/// The value of request `req`'s header `name` (case-insensitive), trimmed. Only header lines are
/// read: the request line's `:` (a port in an absolute URL, a path) never reads as one.
pub fn header<'a>(req: &'a str, name: &str) -> Option<&'a str> {
    req.lines().skip(1).take_while(|l| !l.trim().is_empty()).find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.trim().eq_ignore_ascii_case(name).then(|| v.trim())
    })
}

/// Constant-time string equality, so a token check doesn't leak through response timing.
pub fn ct_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_header_is_read_from_the_header_lines_only() {
        // As a browser sends a WebSocket upgrade.
        let req = "GET http://host:1/x HTTP/1.1\r\nHost: 127.0.0.1:4100\r\nOrigin: tauri://localhost\r\nUpgrade: websocket\r\n\r\nbody: not a header";
        assert_eq!(header(req, "host"), Some("127.0.0.1:4100"));
        assert_eq!(header(req, "ORIGIN"), Some("tauri://localhost"));
        assert_eq!(header(req, "get http"), None, "the request line is no header");
        assert_eq!(header(req, "body"), None, "the body is no header");
        assert_eq!(header("", "host"), None);
    }

    #[test]
    fn tokens_compare_whole() {
        assert!(ct_eq("abc", "abc") && !ct_eq("abc", "abd") && !ct_eq("abc", "ab") && ct_eq("", ""));
    }

    #[tokio::test]
    async fn a_head_is_read_whole_however_the_network_cut_it() {
        use tokio::io::AsyncWriteExt;
        let limit = Duration::from_secs(5);
        let request = "GET /health?token=t HTTP/1.1\r\nHost: 127.0.0.1:1\r\nOrigin: https://cyberctf.com\r\n\r\n";
        // A pipe of 7 bytes: the head can only arrive in pieces, read one after the other.
        let (mut client, mut server) = tokio::io::duplex(7);
        let sending = tokio::spawn(async move {
            client.write_all(format!("{request}\x01\x02hi").as_bytes()).await.unwrap();
            client
        });
        let head = read_head(&mut server, limit).await.unwrap();
        assert!(head.whole && head.text == request, "{head:?}");
        let _client = sending.await.unwrap();
        // What came with the blank line's read and isn't the head is kept for whoever reads on.
        assert!(b"\x01\x02hi".starts_with(&head.rest), "{:?}", head.rest);
        // Bare line feeds end a head too.
        let mut bare = &b"GET /callback?code=c\n\nrest"[..];
        assert_eq!(read_head(&mut bare, limit).await.unwrap(), Head { text: "GET /callback?code=c\n\n".into(), rest: b"rest".to_vec(), whole: true });
        // Closed before its blank line, or over the limit without one: what came, not whole.
        let mut cut = &b"GET / HTTP/1.1\r\nHost: x\r\n"[..];
        assert_eq!(read_head(&mut cut, limit).await.unwrap(), Head { text: "GET / HTTP/1.1\r\nHost: x\r\n".into(), rest: Vec::new(), whole: false });
        let flood = vec![b'A'; MAX_HEAD + 4000];
        let head = read_head(&mut flood.as_slice(), limit).await.unwrap();
        assert!(!head.whole && (MAX_HEAD..MAX_HEAD + 1024).contains(&head.text.len()), "{}", head.text.len());
        // Nothing at all, closed or silent: none.
        assert_eq!(read_head(&mut &b""[..], limit).await, None);
        let (_silent, mut server) = tokio::io::duplex(64);
        assert_eq!(read_head(&mut server, Duration::from_millis(50)).await, None);
    }

    /// Regression (#113): each loopback server had its own accept loop, and the sign-in's ended
    /// at the first accept that failed.
    #[tokio::test]
    async fn a_failed_accept_is_logged_once_and_the_server_goes_on() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = flaky::Listener::failing(TcpListener::bind("127.0.0.1:0").await.unwrap(), 2);
        let at = listener.local_addr();
        crate::testing::logs::take_warnings();
        let serving = async {
            match serve_each(&listener, |mut stream| async move {
                let _ = stream.write_all(b"served").await;
            })
            .await {}
        };
        let asking = async {
            let mut said = String::new();
            for _ in 0..2 {
                TcpStream::connect(at).await.unwrap().read_to_string(&mut said).await.unwrap();
            }
            said
        };
        tokio::select! {
            () = serving => {}
            said = asking => assert_eq!(said, "servedserved"),
        }
        let warned = crate::testing::logs::take_warnings();
        assert_eq!(warned.len(), 1, "{warned:?}");
        assert!(warned[0].starts_with("a loopback server couldn't accept a connection, and goes on: "), "{warned:?}");
    }
}

/// A listener that fails as the system's sometimes does, for the unit tests of the loopback
/// servers.
#[cfg(test)]
pub mod flaky {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use tokio::net::{TcpListener, TcpStream};

    /// A listener whose first accepts fail.
    pub struct Listener {
        listener: TcpListener,
        failures: AtomicUsize,
    }

    impl Listener {
        /// `listener`, its first `failures` accepts failing as for a connection reset before it
        /// was taken (`ECONNABORTED`).
        pub fn failing(listener: TcpListener, failures: usize) -> Self {
            Self { listener, failures: AtomicUsize::new(failures) }
        }

        /// Where it listens.
        pub fn local_addr(&self) -> std::net::SocketAddr {
            self.listener.local_addr().unwrap()
        }
    }

    impl super::Accept for Listener {
        async fn accept(&self) -> std::io::Result<TcpStream> {
            if self.failures.try_update(Ordering::SeqCst, Ordering::SeqCst, |left| left.checked_sub(1)).is_ok() {
                return Err(std::io::ErrorKind::ConnectionAborted.into());
            }
            super::Accept::accept(&self.listener).await
        }
    }
}
