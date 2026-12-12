//! A lab machine's screen in its own window: its graphical console, which the runner reaches on
//! this computer's loopback (or through Proxmox's API), shown in the window's VNC viewer through
//! the window's own bridge ([`bridge`]), or handed to the system's Remote Desktop client
//! ([`rdp`]). One session per screen window, ended with it: its bridge stops, and a tunnel the
//! runner opened to the console closes.

pub(crate) mod bridge;
pub(crate) mod native;
pub(crate) mod process;
pub(crate) mod rdp;
pub(crate) mod ws;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use serde::Serialize;

use crate::error::{Error, Result};
use crate::run_service::{Cursored, RunEvent};
use crate::runtime::Runtime;

/// The machine a screen window shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Which {
    /// The lab's id, its folder under `<app data>/labs/`.
    pub(crate) id: String,
    /// The lab's runtime, as the page declares it.
    pub(crate) runtime: Runtime,
    /// The machine's name in the lab's spec.
    pub(crate) machine: String,
}

/// A machine's console as the runner reached it, in the launcher's terms.
pub(crate) struct Reached {
    /// `vnc` or `rdp`.
    pub(crate) protocol: Protocol,
    /// Where it answers.
    pub(crate) at: bridge::Target,
    /// The account it signs in as (RDP).
    pub(crate) user: Option<String>,
    /// Its password: the VNC password, or the account's.
    pub(crate) password: Option<String>,
    /// What the run says of it.
    pub(crate) note: Option<String>,
    /// Whether an SSH tunnel carries it.
    pub(crate) tunnelled: bool,
    /// What keeps it reachable while the window lives (the runner's console, its tunnel).
    pub(crate) keep: Option<Box<dyn Send>>,
}

/// A console's protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "lowercase")]
#[ts(rename = "ScreenProtocol")]
pub(crate) enum Protocol {
    /// VNC, shown in the window.
    Vnc,
    /// RDP, opened in the system's client.
    Rdp,
}

/// A screen window's SSH tunnel that ended on its own, as the window is told
/// ([`crate::app::events::SCREEN_TUNNEL_CLOSED`]).
#[derive(Debug, Clone, Serialize)]
pub(crate) struct TunnelClosed {
    /// The window's label.
    pub(crate) label: String,
    /// Why it ended, in the runner's words.
    pub(crate) reason: String,
}

impl Reached {
    /// The runner's console `held` (its service holds a tunnel that carries it for as long as
    /// `held` lives), kept for the window's life, or handed back when a tunnel carries it: the
    /// caller keeps that alive too ([`Reached::hold`]), and watches it end. `trust`: how the
    /// server's certificate is trusted, when its console is reached through its API (a
    /// self-signed one by the fingerprint the learner confirmed for it).
    pub(crate) fn of(
        held: isothrum_client::HeldConsole,
        trust: crate::runtime::server::tls_pin::Trust,
    ) -> Result<(Reached, Option<isothrum_client::HeldConsole>)> {
        let mut reached = Reached::to(&held.console, trust)?;
        if reached.tunnelled {
            return Ok((reached, Some(held)));
        }
        reached.keep = Some(Box::new(held));
        Ok((reached, None))
    }

    /// How the window reaches `console`: its protocol, where it answers (the bridge's target), and
    /// how to sign in; nothing kept yet. `trust`: as in [`Reached::of`].
    fn to(console: &isothrum_client::proto::ReachedConsole, trust: crate::runtime::server::tls_pin::Trust) -> Result<Reached> {
        use isothrum_client::proto::ConsoleEndpoint;
        let protocol = match crate::runtime::isothrum::protocol_word(console.protocol) {
            "vnc" => Protocol::Vnc,
            "rdp" => Protocol::Rdp,
            _ => return Err(Error::Invalid(format!("{} has no screen", console.machine))),
        };
        let at = match &console.endpoint {
            ConsoleEndpoint::Loopback { address } => bridge::Target::Tcp(*address),
            ConsoleEndpoint::ProxmoxVnc { websocket, header, authorization, insecure, .. } => bridge::Target::WebSocket {
                url: websocket.clone(),
                header: Some((header.clone(), authorization.clone())),
                trust: if *insecure { trust } else { crate::runtime::server::tls_pin::Trust::System },
            },
            ConsoleEndpoint::EsxiWebMks { websocket, insecure } => bridge::Target::WebSocket {
                url: websocket.clone(),
                header: None,
                trust: if *insecure { trust } else { crate::runtime::server::tls_pin::Trust::System },
            },
            _ => return Err(Error::Invalid("the runner reached the screen where this launcher can't show it".into())),
        };
        let (user, password, note) = (console.user.clone(), console.password.clone(), console.note.clone());
        Ok(Reached { protocol, at, user, password, note, tunnelled: console.tunnelled, keep: None })
    }

    /// A screen carried by `command`'s input and output (a container box's desktop): VNC with no
    /// password, the command started when the viewer connects and ended with it.
    pub(crate) fn through(command: isothrum_runner::ShellCommand) -> Reached {
        Reached { protocol: Protocol::Vnc, at: bridge::Target::Process(command), user: None, password: None, note: None, tunnelled: false, keep: None }
    }

    /// Keeps `guard` (what owns the console's tunnel) for as long as the console is kept: the
    /// window closing, or connecting again, drops it and ends the tunnel.
    pub(crate) fn hold(&mut self, guard: Box<dyn Send>) {
        self.keep = Some(Box::new((self.keep.take(), guard)));
    }
}

/// A server's web console the browser will warn about: its certificate is self-signed, trusted by
/// the launcher only by the fingerprint the player confirmed, which the browser doesn't know.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BrowserWarns {
    /// The server's name, as saved.
    pub(crate) server: String,
    /// The SHA-256 fingerprint of its certificate, the one the player confirmed.
    pub(crate) fingerprint: String,
}

/// What the screen window is told of its machine's screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(rename = "ScreenConnection")]
pub(crate) struct Connection {
    /// `vnc` (shown in the window) or `rdp` (the system's client).
    pub(crate) protocol: Protocol,
    /// VNC: the bridge's URL the viewer connects to, once (its one-time token in it).
    pub(crate) url: Option<String>,
    /// VNC: the password the viewer answers the server with.
    pub(crate) password: Option<String>,
    /// Where the screen answers on this computer's loopback (the RDP client connects there; the
    /// VNC viewer's error names it); none for Proxmox's console, reached through its API.
    pub(crate) address: Option<String>,
    /// RDP: the account to sign in as.
    pub(crate) user: Option<String>,
    /// RDP: whether the launcher holds the account's password (to copy on request).
    pub(crate) has_password: bool,
    /// RDP: the system's client the launcher found, by name; none when it found none.
    pub(crate) client: Option<String>,
    /// What the run says of the screen (VirtualBox's extension pack).
    pub(crate) note: Option<String>,
    /// Whether an SSH tunnel carries it (it closes with the window).
    pub(crate) tunnelled: bool,
}

/// A screen window's session: its machine, its bridge, and once connected, what keeps its
/// console reachable and the `.rdp` file the client was given.
struct Session {
    which: Which,
    bridge: bridge::Bridge,
    reached: Option<Reached>,
    rdp_file: Option<PathBuf>,
}

/// The screen windows' sessions, by window label. Made once, where the app is put together
/// (`app::services`), and reached through the app's state: a cheap handle.
#[derive(Clone, Default)]
pub(crate) struct Screens(Arc<Mutex<HashMap<String, Session>>>);

/// The app's screen sessions, from its state.
pub(crate) fn of<R: tauri::Runtime>(app: &impl tauri::Manager<R>) -> Screens {
    app.state::<Screens>().inner().clone()
}

impl Screens {
    fn with<T>(&self, f: impl FnOnce(&mut HashMap<String, Session>) -> T) -> T {
        f(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// A machine name a window label and a page's query take as it is.
fn plain(name: &str) -> bool {
    !name.is_empty() && name.len() <= 63 && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Screen window `which`'s label and page (`screen-<lab>:<machine>`, under the screen
/// windows' capability, `screen-*`).
pub(crate) fn window(which: &Which) -> Result<(String, String)> {
    crate::runtime::validate_id(&which.id)?;
    if !plain(&which.machine) {
        return Err(Error::Invalid(format!("invalid machine name `{}`", which.machine)));
    }
    let page = format!("screen?id={}&runtime={}&machine={}", which.id, which.runtime.tag(), which.machine);
    Ok((label(&which.id, &which.machine), page))
}

/// The label of the screen window of lab `id`'s machine `machine`.
fn label(id: &str, machine: &str) -> String {
    format!("screen-{id}:{machine}")
}

/// The screen window a request for a page at `path` with query `query` is for: the label its
/// query names (`screen?id=…&machine=…`, as [`window`] writes it), none for any other page.
fn window_of(path: &str, query: Option<&str>) -> Option<String> {
    if path.trim_end_matches(".html") != "/screen" {
        return None;
    }
    let (mut id, mut machine) = (None, None);
    for (key, value) in url::form_urlencoded::parse(query?.as_bytes()) {
        match key.as_ref() {
            "id" => id = Some(value.into_owned()),
            "machine" => machine = Some(value.into_owned()),
            _ => {}
        }
    }
    let (id, machine) = (id?, machine?);
    (crate::runtime::validate_id(&id).is_ok() && plain(&machine)).then(|| label(&id, &machine))
}

impl Screens {
    /// The content security policy `csp` of the page at `path` (with `query`), as every window's
    /// page responses get it (`app::window::from_config`): a screen window's page with its bridge's
    /// address ([`csp_with_bridge`]), the session found by the page's own query ([`window_of`]), not
    /// by which window asks; None for any other page. On Linux the windows share one web context,
    /// where the app's scheme keeps the handler of the first window registered (the main window's)
    /// and drops every later one: a screen window's own never ran there, and its viewer was refused
    /// its bridge ("The operation is insecure").
    pub(crate) fn page_csp(&self, path: &str, query: Option<&str>, csp: &str) -> Option<String> {
        let port = window_of(path, query).and_then(|label| self.with(|s| s.get(&label).map(|s| s.bridge.port())))?;
        Some(csp_with_bridge(csp, port))
    }
}

/// The content security policy `csp` with the bridge's own address (`ws://127.0.0.1:<port>`)
/// added to `connect-src`: what the screen window's viewer may connect to, and nothing else.
pub(crate) fn csp_with_bridge(csp: &str, port: u16) -> String {
    let source = format!("ws://127.0.0.1:{port}");
    let mut found = false;
    let mut directives: Vec<String> = csp
        .split(';')
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .map(|d| {
            if d.split_whitespace().next() == Some("connect-src") {
                found = true;
                format!("{d} {source}")
            } else {
                d.to_owned()
            }
        })
        .collect();
    if !found {
        directives.push(format!("connect-src 'self' {source}"));
    }
    directives.join("; ")
}

impl Screens {
    /// Starts screen window `label`'s session for `which`, its bridge bound (its port is what the
    /// window's policy lets it connect to). None when the window already has one (it is open, or
    /// another open of it is under way): that session is kept. Replacing it, a second click on the
    /// same screen took the session from under the window the first click opened.
    pub(crate) async fn start(&self, label: &str, which: Which) -> Result<Option<u16>> {
        let bridge = bridge::Bridge::bind().await?;
        let port = bridge.port();
        Ok(self.with(|s| match s.entry(label.to_owned()) {
            std::collections::hash_map::Entry::Occupied(_) => None,
            std::collections::hash_map::Entry::Vacant(v) => {
                v.insert(Session { which, bridge, reached: None, rdp_file: None });
                Some(port)
            }
        }))
    }

    /// Window `label`'s machine.
    pub(crate) fn which(&self, label: &str) -> Result<Which> {
        self.with(|s| s.get(label).map(|s| s.which.clone())).ok_or_else(|| Error::Invalid("this screen window has no session".into()))
    }

    /// Connects window `label` to its machine's console `reached`: VNC through its bridge (armed
    /// with a fresh token, the window's URL), RDP with the client this computer has. The console is
    /// kept until the window closes or connects again.
    pub(crate) fn connect(&self, label: &str, reached: Reached, client: Option<&rdp::Client>) -> Result<Connection> {
        self.with(|s| {
            let session = s.get_mut(label).ok_or_else(|| Error::Invalid("this screen window has no session".into()))?;
            let connection = match reached.protocol {
                Protocol::Vnc => {
                    let token = session.bridge.arm(reached.at.clone());
                    Connection {
                        protocol: Protocol::Vnc,
                        url: Some(format!("ws://127.0.0.1:{}/{token}", session.bridge.port())),
                        password: reached.password.clone(),
                        address: match &reached.at {
                            bridge::Target::Tcp(at) => Some(at.to_string()),
                            bridge::Target::WebSocket { .. } | bridge::Target::Process(_) => None,
                        },
                        user: None,
                        has_password: false,
                        client: None,
                        note: reached.note.clone(),
                        tunnelled: reached.tunnelled,
                    }
                }
                Protocol::Rdp => {
                    let bridge::Target::Tcp(at) = &reached.at else {
                        return Err(Error::Invalid("a Remote Desktop screen answers on the loopback only".into()));
                    };
                    Connection {
                        protocol: Protocol::Rdp,
                        url: None,
                        password: None,
                        address: Some(at.to_string()),
                        user: reached.user.clone(),
                        has_password: reached.password.is_some(),
                        client: client.map(rdp::Client::name),
                        note: reached.note.clone(),
                        tunnelled: reached.tunnelled,
                    }
                }
            };
            session.reached = Some(reached);
            Ok(connection)
        })
    }

    /// The RDP password of window `label`'s console, for the learner to paste (copied on request).
    pub(crate) fn password(&self, label: &str) -> Result<String> {
        self.with(|s| s.get(label).and_then(|s| s.reached.as_ref()).and_then(|r| r.password.clone()))
            .ok_or_else(|| Error::Invalid("this screen has no password to copy".into()))
    }

    /// Opens window `label`'s Remote Desktop in `client`: its `.rdp` file written owner-only in
    /// `dir` (removed when the window closes), `FreeRDP` given the password on its input, this
    /// computer's clipboard shared with the machine only when the learner asked (`clipboard`).
    pub(crate) fn open_rdp(&self, label: &str, client: &rdp::Client, dir: &std::path::Path, clipboard: bool) -> Result<()> {
        let (connection, password) = self
            .with(|s| {
                let r = s.get(label).and_then(|s| s.reached.as_ref()).filter(|r| r.protocol == Protocol::Rdp)?;
                let bridge::Target::Tcp(at) = &r.at else { return None };
                Some((rdp::Connection { address: at.to_string(), user: r.user.clone(), clipboard }, r.password.clone()))
            })
            .ok_or_else(|| Error::Invalid("this screen isn't a Remote Desktop".into()))?;
        crate::platform::private_fs::create_dir(dir).map_err(Error::Io)?;
        let file = dir.join(format!("{}.rdp", label.replace([':', '/', '\\'], "-")));
        crate::platform::private_fs::write(&file, rdp::file(&connection)).map_err(Error::Io)?;
        self.with(|s| s.get_mut(label).map(|s| s.rdp_file = Some(file.clone())));
        let launch = rdp::command(client, &file, &connection, password.is_some());
        let stdin = launch.password_on_stdin;
        #[allow(clippy::disallowed_methods, reason = "the remote-desktop client opens as the player's own app, left running past the call")]
        let mut cmd = std::process::Command::new(&launch.program);
        cmd.args(&launch.args).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        cmd.stdin(if stdin { std::process::Stdio::piped() } else { std::process::Stdio::null() });
        let mut child = cmd.spawn().map_err(|e| Error::Invalid(format!("couldn't open {}: {e}", client.name())))?;
        let given = match (stdin, child.stdin.take(), password) {
            (true, Some(mut input), Some(p)) => {
                use std::io::Write as _;
                input.write_all(format!("{p}\n").as_bytes()).map_err(Error::Io)
            }
            _ => Ok(()),
        };
        reap_when_done(child, client.name());
        given
    }

    /// Ends window `label`'s session: its bridge stops, its console's tunnel closes, its `.rdp`
    /// file goes.
    pub(crate) fn close(&self, label: &str) {
        if let Some(session) = self.with(|s| s.remove(label))
            && let Some(file) = &session.rdp_file
            && let Err(e) = std::fs::remove_file(file)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            log::warn!("the screen's .rdp file wasn't removed: {e}");
        }
    }

    /// Ends the sessions of lab `id`'s windows, its run having left its standing state (taken down,
    /// a machine retired, failed): their bridges and tunnels go, as the run's own down ends those it
    /// holds.
    pub(crate) fn close_lab(&self, id: &str) {
        let labels: Vec<String> = self.with(|s| s.iter().filter(|(_, session)| session.which.id == id).map(|(label, _)| label.clone()).collect());
        for label in labels {
            log::info!("{label}: its lab's run left its standing state: the screen's session ends");
            self.close(&label);
        }
    }

    /// Hears a run event: a lab whose run left its standing state ([`RunEvent::Left`]) has its
    /// windows' sessions end ([`Screens::close_lab`]).
    pub(crate) fn on_run_event(&self, e: &Cursored) {
        if let RunEvent::Left { lab_id } = &e.event {
            self.close_lab(lab_id);
        }
    }

    /// Ends every window's session, as the app quits: their bridges, tunnels and `.rdp` files go
    /// with it, rather than outliving the app.
    pub(crate) fn close_all(&self) {
        let labels: Vec<String> = self.with(|s| s.keys().cloned().collect());
        for label in labels {
            self.close(&label);
        }
    }

    /// Whether window `label` has a session (for tests).
    #[cfg(test)]
    pub(crate) fn has_session(&self, label: &str) -> bool {
        self.with(|s| s.contains_key(label))
    }
}

/// Waits for a client the learner closes in their own time, off the calling thread: a child that
/// is never waited on stays a zombie for as long as the app runs, one per screen opened.
fn reap_when_done(mut child: std::process::Child, name: String) {
    std::thread::spawn(move || {
        if let Err(e) = child.wait() {
            log::warn!("couldn't reap {name} ({}): {e}", child.id());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn which(machine: &str) -> Which {
        Which { id: "goad".into(), runtime: Runtime::Vm, machine: machine.into() }
    }

    fn reached(protocol: Protocol, at: &str) -> Reached {
        Reached {
            protocol,
            at: bridge::Target::Tcp(at.parse().unwrap()),
            user: (protocol == Protocol::Rdp).then(|| "isoloom".to_owned()),
            password: Some("pw-1".into()),
            note: None,
            tunnelled: protocol == Protocol::Rdp,
            keep: None,
        }
    }

    #[test]
    fn a_screen_window_is_named_by_lab_and_machine() {
        assert_eq!(window(&which("dc01")).unwrap(), ("screen-goad:dc01".into(), "screen?id=goad&runtime=VM&machine=dc01".into()));
        assert!(matches!(window(&which("a/b")).unwrap_err(), crate::error::Error::Invalid(_)));
        assert!(matches!(window(&which("x&machine=y")).unwrap_err(), crate::error::Error::Invalid(_)));
        assert!(matches!(window(&Which { id: "../x".into(), ..which("web") }).unwrap_err(), crate::error::Error::Invalid(_)));
    }

    #[test]
    fn the_window_may_connect_to_its_bridge_and_nowhere_else() {
        let csp = "default-src 'self'; connect-src ipc: http://ipc.localhost; img-src 'self'";
        assert_eq!(csp_with_bridge(csp, 4100), "default-src 'self'; connect-src ipc: http://ipc.localhost ws://127.0.0.1:4100; img-src 'self'");
        assert_eq!(csp_with_bridge("default-src 'self'", 4100), "default-src 'self'; connect-src 'self' ws://127.0.0.1:4100");
    }

    /// Regression: on Linux every window's page came through the main window's handler (one web
    /// context, the app's scheme registered once), so a screen window's own never added its
    /// bridge, and its viewer was refused it ("The operation is insecure"). The shared step finds
    /// the session by the page's query, whichever window's handler runs it.
    #[tokio::test]
    async fn every_windows_handler_gives_a_screen_page_its_own_bridge() {
        let screens = Screens::default();
        let (dc03, dc04) = ("screen-goad:dc03", "screen-goad:dc04");
        let port3 = screens.start(dc03, which("dc03")).await.unwrap().expect("a new session");
        let port4 = screens.start(dc04, which("dc04")).await.unwrap().expect("a new session");
        let base = "default-src 'self'; connect-src ipc: http://ipc.localhost";
        let served = |uri: &str| {
            let (path, query) = uri
                .strip_prefix("tauri://localhost")
                .unwrap()
                .split_once('?')
                .map_or((uri.strip_prefix("tauri://localhost").unwrap(), None), |(p, q)| (p, Some(q)));
            screens.page_csp(path, query, base).unwrap_or_else(|| base.to_owned())
        };
        let (_, page3) = window(&which("dc03")).unwrap();
        assert_eq!(served(&format!("tauri://localhost/{page3}")), csp_with_bridge(base, port3));
        assert_eq!(served("tauri://localhost/screen.html?id=goad&runtime=VM&machine=dc04"), csp_with_bridge(base, port4), "each its own");
        // Another page, a screen without a session, or a query that names no window: as served.
        for uri in [
            "tauri://localhost/?window=settings",
            "tauri://localhost/shell?id=goad&machine=dc03",
            "tauri://localhost/screen?id=goad&runtime=VM&machine=gone",
            "tauri://localhost/screen?id=../goad&machine=dc03",
            "tauri://localhost/screen",
        ] {
            assert_eq!(served(uri), base, "{uri}");
        }
        screens.close(dc03);
        screens.close(dc04);
    }

    /// Regression: a double click on a machine's screen started its session twice; the second
    /// replaced the first, and once its own window failed to open (the first had it) it closed
    /// the session, so the open window had none ("this screen window has no session").
    #[tokio::test]
    async fn a_second_start_of_the_same_windowkeeps_its_session() {
        let screens = Screens::default();
        let label = "screen-goad:dc02";
        let port = screens.start(label, which("dc02")).await.unwrap().expect("a new session");
        assert_eq!(screens.start(label, which("dc02")).await.unwrap(), None, "the window already has a session");
        let vnc = screens.connect(label, reached(Protocol::Vnc, "127.0.0.1:5900"), None).unwrap();
        assert!(vnc.url.unwrap().starts_with(&format!("ws://127.0.0.1:{port}/")), "the first session's bridge serves the window");
        screens.close(label);
        assert!(!screens.has_session(label));
    }

    #[tokio::test]
    async fn a_lab_whose_run_left_its_standing_state_has_its_screens_end() {
        let screens = Screens::default();
        // Labs of their own: the sessions are the process's, shared with the other tests.
        let of = |id: &str, machine: &str| Which { id: id.into(), runtime: Runtime::Vm, machine: machine.into() };
        let (dc01, dc02, other) = ("screen-leftlab:dc01", "screen-leftlab:dc02", "screen-stayinglab:dc01");
        for (label, which) in [(dc01, of("leftlab", "dc01")), (dc02, of("leftlab", "dc02")), (other, of("stayinglab", "dc01"))] {
            screens.start(label, which).await.unwrap().expect("a new session");
        }
        let events = crate::run_service::EventLog::default();
        let heard = screens.clone();
        events.listen(Box::new(move |e| heard.on_run_event(e)));
        events.emit(RunEvent::Running { lab_ids: vec![] });
        assert!(screens.has_session(dc01) && screens.has_session(dc02), "another event ends nothing");
        events.emit(RunEvent::Left { lab_id: "leftlab".into() });
        assert!(!screens.has_session(dc01) && !screens.has_session(dc02), "the lab's screens ended");
        assert!(screens.has_session(other), "another lab's screen stays");
        screens.close(other);
    }

    #[tokio::test]
    async fn a_vnc_screen_gets_a_one_time_url_and_an_rdp_one_its_address_and_client() {
        let screens = Screens::default();
        let label = "screen-goad:web";
        let port = screens.start(label, which("web")).await.unwrap().expect("a new session");
        let vnc = screens.connect(label, reached(Protocol::Vnc, "127.0.0.1:5900"), None).unwrap();
        let url = vnc.url.unwrap();
        assert!(url.starts_with(&format!("ws://127.0.0.1:{port}/")) && url.len() > 30, "{url}");
        assert_eq!(vnc.password.as_deref(), Some("pw-1"));
        let again = screens.connect(label, reached(Protocol::Vnc, "127.0.0.1:5900"), None).unwrap();
        assert_ne!(again.url.unwrap(), url, "a fresh token each time");
        let client = rdp::Client::FreeRdp("/usr/bin/xfreerdp".into());
        let rdp_ = screens.connect(label, reached(Protocol::Rdp, "127.0.0.1:24001"), Some(&client)).unwrap();
        assert_eq!(
            (rdp_.address.as_deref(), rdp_.user.as_deref(), rdp_.has_password, rdp_.client.as_deref(), rdp_.url, rdp_.password),
            (Some("127.0.0.1:24001"), Some("isoloom"), true, Some("FreeRDP"), None, None),
            "the password stays in the launcher until copied"
        );
        assert_eq!(screens.password(label).unwrap(), "pw-1");
        screens.close(label);
        assert!(!screens.has_session(label));
        assert!(screens.connect(label, reached(Protocol::Vnc, "127.0.0.1:5900"), None).is_err(), "the session ended with the window");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn the_rdp_file_is_owner_only_and_goes_with_the_window() {
        let screens = Screens::default();
        use std::os::unix::fs::PermissionsExt as _;
        let label = "screen-goad:rdp01";
        screens.start(label, which("rdp01")).await.unwrap().expect("a new session");
        screens.connect(label, reached(Protocol::Rdp, "127.0.0.1:24002"), None).unwrap();
        let dir = crate::testing::temp_dir("screen-rdp");
        // `true` stands in for the client: it opens nothing.
        open_rdp(label, &rdp::Client::Mstsc("true".into()), &dir, false).unwrap();
        let file = dir.join("screen-goad-rdp01.rdp");
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("full address:s:127.0.0.1:24002") && !text.contains("pw-1"), "{text}");
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        screens.close(label);
        assert!(!file.exists(), "removed with the window");
    }

    /// Regression: the Remote Desktop client was spawned and never waited on, so each one the
    /// learner closed stayed a zombie for as long as the app ran.
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn a_closed_remote_desktop_client_is_reaped() {
        let screens = Screens::default();
        use std::os::unix::fs::PermissionsExt as _;
        let label = "screen-goad:rdp02";
        screens.start(label, which("rdp02")).await.unwrap();
        screens.connect(label, reached(Protocol::Rdp, "127.0.0.1:24003"), None).unwrap();
        let dir = crate::testing::temp_dir("screen-rdp-reaped");
        // A client that says its pid beside the file it was given, then closes.
        let client = dir.join("client.sh");
        std::fs::write(&client, "#!/bin/sh\necho $$ > \"$1.pid.tmp\" && mv \"$1.pid.tmp\" \"$1.pid\"\n").unwrap();
        std::fs::set_permissions(&client, std::fs::Permissions::from_mode(0o700)).unwrap();
        open_rdp(label, &rdp::Client::Mstsc(client), &dir, false).unwrap();
        let said = dir.join("screen-goad-rdp02.rdp.pid");
        let reaped = |pid: &str| std::fs::read_to_string(format!("/proc/{pid}/stat")).map_or(true, |stat| !stat.contains(") Z "));
        let mut gone = false;
        for _ in 0..100 {
            if let Ok(pid) = std::fs::read_to_string(&said)
                && reaped(pid.trim())
            {
                gone = true;
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        screens.close(label);
        assert!(gone, "the client that closed was left a zombie");
    }

    /// A console as the runner's service sends it, `endpoint` its wire form.
    fn console(protocol: &str, endpoint: &serde_json::Value) -> isothrum_client::proto::ReachedConsole {
        serde_json::from_value(
            serde_json::json!({ "machine": "web", "protocol": protocol, "endpoint": endpoint, "user": "kali", "password": "pw", "tunnelled": true }),
        )
        .unwrap()
    }

    #[test]
    fn a_console_is_reached_on_the_loopback_or_through_proxmox_as_the_runner_says() {
        use crate::runtime::server::tls_pin::{Fingerprint, Trust, tests::FINGERPRINT_A};
        let pinned = || Trust::Pinned(Some(Fingerprint::parse(FINGERPRINT_A).unwrap()));
        let loopback = serde_json::json!({ "at": "loopback", "address": "127.0.0.1:5901" });
        let vnc = Reached::to(&console("vnc", &loopback), pinned()).unwrap();
        assert_eq!((vnc.protocol, vnc.user.as_deref(), vnc.password.as_deref(), vnc.tunnelled), (Protocol::Vnc, Some("kali"), Some("pw"), true));
        assert!(matches!(vnc.at, bridge::Target::Tcp(at) if at.port() == 5901));
        assert_eq!(Reached::to(&console("rdp", &loopback), pinned()).unwrap().protocol, Protocol::Rdp);
        let proxmox = |insecure: bool| serde_json::json!({ "at": "proxmox_vnc", "websocket": "wss://pve:8006/x", "port": 5900, "ticket": "t", "header": "Authorization", "authorization": "PVEAPIToken=a", "insecure": insecure });
        // A self-signed Proxmox is trusted by its confirmed fingerprint; one with a real certificate by the system.
        let trusted = |insecure| match Reached::to(&console("vnc", &proxmox(insecure)), pinned()).unwrap().at {
            bridge::Target::WebSocket { trust, .. } => trust,
            bridge::Target::Tcp(_) | bridge::Target::Process(_) => panic!("Proxmox's console is a websocket"),
        };
        assert_eq!((trusted(true), trusted(false)), (pinned(), Trust::System));
        // An ESXi host's: its URL holds the ticket, no header signs it in.
        let esxi = serde_json::json!({ "at": "esxi_web_mks", "websocket": "wss://esxi/ticket/t", "insecure": true });
        match Reached::to(&console("vnc", &esxi), pinned()).unwrap().at {
            bridge::Target::WebSocket { url, header, trust } => assert_eq!((url.as_str(), header, trust), ("wss://esxi/ticket/t", None, pinned())),
            bridge::Target::Tcp(_) | bridge::Target::Process(_) => panic!("an ESXi console is a websocket"),
        }
        let err = Reached::to(&console("none", &loopback), pinned()).err().unwrap();
        assert_eq!(err.to_string(), "web has no screen");
    }
}
