//! Login with cyber-auth: OAuth authorization code + PKCE (RFC 7636) through the
//! system browser, back to the app by a `cyberctf://` link or a loopback redirect (RFC 8252,
//! see `config::scheme_redirect`); or, when that browser can't be used, with a code entered on
//! any device (RFC 8628, see `device`). Tokens live in the OS keychain (a debug build keeps
//! them in `~/.cyberctf/dev-session.json`, see `store`) and never reach the webview; API calls
//! go through `api.rs`.

mod callback;
mod device;
mod scheme;
mod store;
#[cfg(test)]
mod testing;
mod tokens;
mod waiting;
mod writes;

pub use device::DeviceCode;
pub(crate) use waiting::SignIns;

use std::future::Future;

use serde::Serialize;

use crate::account::Context;
use crate::error::{Code, Error, Result};
use crate::platform::clock::unix_secs;
use crate::platform::config;
use store::Session;
pub(crate) use store::Vault;
use tokens::{TokenResponse, code_challenge, random_b64, refresh_request_at, session_from, token_request_at};
use writes::{SessionWrite, unsaved};

const SCOPES: &str = "openid profile email offline_access";
/// An access token this close to expiry is refreshed before use.
const REFRESH_MARGIN_SECS: u64 = 60;

/// Whether the player is signed in, and who as, for the webview's account menu and its sign-in
/// gates.
#[derive(Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct AuthStatus {
    /// Whether a session is signed in.
    pub(crate) logged_in: bool,
    /// The account's name, when signed in.
    pub(crate) name: Option<String>,
    /// The account's email, when signed in.
    pub(crate) email: Option<String>,
    /// The account's picture, when it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    picture: Option<String>,
    /// Why the session couldn't be read (the keychain is locked, its prompt was dismissed, or
    /// there is no Secret Service), when that is why the player shows as signed out.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub(crate) keychain_error: Option<String>,
    /// Signed out because the session expired (cyber-auth refused its refresh token), not by
    /// the player: said until the next sign-in, so the app can tell them why.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    session_expired: Option<bool>,
}

impl AuthStatus {
    /// The email signed in with; none when signed out.
    pub(crate) fn signed_in_as(&self) -> Option<&str> {
        if self.logged_in { Some(self.email.as_deref().unwrap_or_default()) } else { None }
    }

    fn signed_out() -> Self {
        AuthStatus { logged_in: false, name: None, email: None, picture: None, keychain_error: None, session_expired: None }
    }
}

/// Whether the last session ended because cyber-auth refused its refresh token (see
/// `access_token_renewed_by`): the player was signed out under the app, and is told so until
/// they sign in or out themselves.
#[cfg(not(test))]
static EXPIRED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(test)]
thread_local! {
    /// Per test thread, like the session file (`store::dev_session_path`).
    static EXPIRED: std::sync::atomic::AtomicBool = const { std::sync::atomic::AtomicBool::new(false) };
}

fn expired() -> bool {
    let read = |e: &std::sync::atomic::AtomicBool| e.load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    return EXPIRED.with(read);
    #[cfg(not(test))]
    read(&EXPIRED)
}

fn set_expired(expired: bool) {
    let write = |e: &std::sync::atomic::AtomicBool| e.store(expired, std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    EXPIRED.with(write);
    #[cfg(not(test))]
    write(&EXPIRED);
}

/// The session kept in `vault`, or the error a call needing the account returns: signed out, or
/// why the keychain couldn't be read.
async fn session_or_signed_out(vault: &Vault) -> Result<Session> {
    session_from_read(store::read(vault).await)
}

/// A session read as the session, or the error a call needing the account returns.
fn session_from_read(read: std::result::Result<Option<Session>, String>) -> Result<Session> {
    match read {
        Ok(Some(s)) => Ok(s),
        Ok(None) => Err(Error::coded(Code::SignedOut)),
        Err(why) => Err(Error::Invalid(why)),
    }
}

/// Signs this test thread in as `email` (in the session store of [`Context::default`]), with an
/// access token good for an hour.
#[cfg(test)]
pub(crate) async fn sign_in_for_test(email: &str) {
    sign_in_for_test_until(email, 3600).await;
}

/// Signs this test thread in as `email`, with an access token good for `secs` seconds and no
/// refresh token (so it can't be renewed).
#[cfg(test)]
pub(crate) async fn sign_in_for_test_until(email: &str, secs: u64) {
    let email = Some(email.to_string());
    let session = Session { access_token: "test-token".into(), refresh_token: None, expires_at: unix_secs() + secs, name: None, email, picture: None };
    store::store(&Vault::default(), session).await.unwrap();
}

/// Signs `account` in (where it keeps its session) with the access token `access`, good for an
/// hour by its expiry, and the refresh token `refresh` to renew it with.
#[cfg(test)]
pub(crate) async fn sign_in_renewable_for_test(account: &Context, access: &str, refresh: &str) {
    let session = Session {
        access_token: access.into(),
        refresh_token: Some(refresh.into()),
        expires_at: unix_secs() + 3600,
        name: None,
        email: Some("ada@example.com".into()),
        picture: None,
    };
    store::store(&account.vault, session).await.unwrap();
}

/// Makes this test thread's session unreadable, as a locked keychain leaves it.
#[cfg(test)]
pub(crate) fn lock_session_for_test() {
    let path = store::dev_session_path().unwrap();
    std::fs::create_dir_all(path.join("held")).unwrap();
}

/// Whether a session's access token is still good for a call now.
fn fresh(session: &Session) -> bool {
    session.expires_at > unix_secs() + REFRESH_MARGIN_SECS
}

/// A valid access token for `account`'s CyberBackend, refreshed at its cyber-auth if it expires
/// within a minute.
pub(crate) async fn access_token(account: &Context) -> Result<String> {
    renewed_whatever_the_caller(account.vault.clone(), None, refresh_at(account)).await
}

/// An access token for `account`'s CyberBackend other than `refused`, which the backend just
/// answered with a 401 though it looked good here (this computer's clock is behind, or the token
/// was revoked): the session is renewed at cyber-auth whatever its expiry says, unless another
/// call renewed it meanwhile.
pub(crate) async fn access_token_after_refusal(account: &Context, refused: &str) -> Result<String> {
    renewed_whatever_the_caller(account.vault.clone(), Some(refused.to_owned()), refresh_at(account)).await
}

/// The refresh of a session at `account`'s cyber-auth, for its API: what [`access_token`] renews
/// an expired session with.
fn refresh_at(account: &Context) -> impl FnOnce(String) -> std::pin::Pin<Box<dyn Future<Output = Result<TokenResponse>> + Send>> + Send + 'static {
    let (base, api) = (account.auth_base.clone(), account.api.clone());
    move |refresh: String| Box::pin(async move { refresh_tokens_at(&base, &config::client_id(), &api, &refresh).await })
}

/// [`access_token_renewed_by`] on a task of its own, which runs to its end even when the caller
/// is dropped (a command cancelled by its window reloading or closing). Refresh tokens rotate:
/// a refresh cut off after cyber-auth answered (or while it did) lost the only valid refresh
/// token with the renewed session that was never saved, and the player was signed out at the
/// next call.
async fn renewed_whatever_the_caller<F, Fut>(vault: Vault, refused: Option<String>, renew: F) -> Result<String>
where
    F: FnOnce(String) -> Fut + Send + 'static,
    Fut: Future<Output = Result<TokenResponse>> + Send + 'static,
{
    tokio::spawn(async move { access_token_renewed_by(&vault, refused.as_deref(), renew).await })
        .await
        .map_err(|e| Error::Invalid(format!("renewing the session: {e}")))?
}

/// Exchanges a refresh token at the cyber-auth at `base`, for the API `api`.
async fn refresh_tokens_at(base: &str, client_id: &str, api: &str, refresh: &str) -> Result<TokenResponse> {
    refresh_request_at(base, &[("grant_type", "refresh_token"), ("refresh_token", refresh), ("client_id", client_id), ("resource", api)]).await
}

/// [`access_token`] of the session in `vault`, an expired one renewed by `renew` (given its
/// refresh token). `refused`: an access token the backend no longer takes
/// ([`access_token_after_refusal`]), renewed like an expired one.
async fn access_token_renewed_by<F, Fut>(vault: &Vault, refused: Option<&str>, renew: F) -> Result<String>
where
    F: FnOnce(String) -> Fut,
    Fut: Future<Output = Result<TokenResponse>>,
{
    let usable = |session: &Session| fresh(session) && refused != Some(session.access_token.as_str());
    // The common case reads only: a fresh stored session and nothing waiting to be saved.
    if unsaved().is_none() {
        let session = session_or_signed_out(vault).await?;
        if usable(&session) {
            return Ok(session.access_token);
        }
    }
    let write = SessionWrite::lock(vault).await;
    let session = write.current_session().await?;
    if usable(&session) {
        return Ok(session.access_token);
    }
    let refresh = session.refresh_token.clone().ok_or_else(|| Error::coded(Code::SessionExpired))?;
    let tokens = match renew(refresh.clone()).await {
        Ok(tokens) => tokens,
        // Only the server explicitly rejecting the refresh token (OAuth `invalid_grant`, see
        // `refresh_request_at`) ends the session. On any other failure (network, 5xx, another
        // refusal) it is kept, so a blip near expiry doesn't log the user out and stop the
        // background agent.
        Err(e) if e.code() == Code::SessionExpired => return renewed_elsewhere_or_expired(&write, &refresh, e).await,
        Err(e) => return Err(e),
    };
    let renewed = session_from(tokens, Some(&session));
    let token = renewed.access_token.clone();
    if let Err(e) = write.store(renewed.clone()).await {
        // The rotated refresh token must not be lost with the write: keep serving the renewed
        // session and retry saving it (see `writes`).
        log::warn!("the renewed session couldn't be saved yet ({e}); kept in memory until it can");
        write.set_unsaved(Some(renewed));
    }
    Ok(token)
}

/// What a call gets once cyber-auth refused the refresh token `sent` (`refused`: its answer).
///
/// The write lock orders the refreshes of one process only, and the app and its command line
/// (`labs start`) share the keychain: both find the same expired session after a sleep and send
/// the same refresh token. Refresh tokens rotate, so the second is refused, though the player is
/// signed in: the first saved the renewed session by then. Clearing here deleted that session and
/// signed both out. So the stored session is read again: one with another refresh token that is
/// good for a call is the other process's, and is used. Only the session whose own refresh token
/// was refused is forgotten.
async fn renewed_elsewhere_or_expired(write: &SessionWrite, sent: &str, refused: Error) -> Result<String> {
    match write.stored_session().await {
        Ok(Some(theirs)) if theirs.refresh_token.as_deref() != Some(sent) && fresh(&theirs) => {
            // Theirs is newer than any session of this process still waiting to be saved.
            write.set_unsaved(None);
            return Ok(theirs.access_token);
        }
        // Unreadable for now (the keychain locked): nothing says whose session it holds, so it
        // stays, and the call fails as the keychain does.
        Err(why) => return Err(Error::Invalid(why)),
        Ok(_) => {}
    }
    write.set_unsaved(None);
    if let Err(kept) = write.clear().await {
        log::warn!("the session the server refused stays stored: {kept}");
    }
    set_expired(true);
    Err(refused)
}

/// Who is signed in, to tell accounts apart: the access token's `sub`, else the email. None
/// when signed out; an error when the session is there but can't be read (the keychain locked),
/// which must not read as signed out.
pub(crate) async fn signed_in_user(account: &Context) -> Result<Option<String>> {
    store::read(&account.vault).await.map(|s| s.map(|s| user_of(&s))).map_err(Error::Invalid)
}

fn user_of(session: &Session) -> String {
    tokens::jwt_claim(&session.access_token, "sub").or_else(|| session.email.clone()).unwrap_or_default()
}

/// The authorize URL the browser opens, at `account`'s cyber-auth, for its API.
fn authorize_url(account: &Context, client_id: &str, redirect_uri: &str, state: &str, verifier: &str) -> Result<url::Url> {
    let mut authorize = url::Url::parse(&format!("{}/oauth2/authorize", account.auth_base)).map_err(|e| Error::Invalid(e.to_string()))?;
    authorize
        .query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("scope", SCOPES)
        .append_pair("state", state)
        .append_pair("code_challenge", &code_challenge(verifier))
        .append_pair("code_challenge_method", "S256")
        // The system browser may already be signed in, possibly as someone else: let the player
        // confirm the account or pick another instead of signing in silently.
        .append_pair("prompt", "select_account")
        .append_pair("resource", &account.api);
    Ok(authorize)
}

/// Signs in through the system browser: `show` gets the sign-in link before the wait, to tell
/// the page and open the browser. The page hears it even when no browser could be opened: a
/// browser that takes the link and shows nothing can't be detected, so the app offers the link
/// to copy into one. `auth_login_cancel` (or another sign-in) ends the wait with
/// [`Error::Cancelled`].
pub(crate) async fn auth_login(account: &Context, show: impl FnOnce(&url::Url)) -> Result<AuthStatus> {
    let open = |url: &url::Url| {
        show(url);
        Ok(())
    };
    if config::scheme_redirect() { login_by_link(account, open).await } else { login_by_loopback(account, open).await }
}

/// Whether a sign-in waits now: a test's cue to cancel it.
#[cfg(test)]
pub(crate) fn sign_in_waits(account: &Context) -> bool {
    waiting::is_waiting(&account.sign_ins)
}

/// Held by a test that signs in (or cancels a sign-in) for the whole of it: there is one waiting
/// sign-in, and another test's would end it as cancelled.
#[cfg(test)]
pub(crate) async fn one_sign_in_at_a_time() -> tokio::sync::MutexGuard<'static, ()> {
    waiting::tests::ONE_AT_A_TIME.lock().await
}

/// Ends the sign-in waiting for the browser, if any: it returns [`Error::Cancelled`].
pub fn auth_login_cancel(account: &Context) {
    waiting::cancel(&account.sign_ins);
}

/// Whether `url` is a sign-in link (`cyberctf://auth/callback?…`); one for `account`'s sign-in
/// waiting for it is handed to it ([`scheme`]).
pub fn deliver_link(account: &Context, url: &url::Url) -> bool {
    scheme::deliver(&account.sign_ins, url)
}

/// Sign-in that comes back to a loopback server on one of the registered ports.
async fn login_by_loopback(account: &Context, open: impl FnOnce(&url::Url) -> Result<()>) -> Result<AuthStatus> {
    let (listener, port) = callback::bind_loopback().await?;
    let wait = waiting::begin(&account.sign_ins);
    let disarm = wait.disarm();
    let redirect_uri = format!("http://127.0.0.1:{port}/callback");
    let verifier = random_b64(32);
    let state = random_b64(16);
    let client_id = config::client_id();

    open(&authorize_url(account, &client_id, &redirect_uri, &state, &verifier)?)?;

    // Only the redirect carrying this login's `state` is taken, and the browser hears
    // "signed in" only once the code was exchanged and the session kept.
    let finish = |code: String| {
        disarm.now();
        finish_login(account, code, &redirect_uri, &client_id, &verifier)
    };
    wait.run(callback::receive(listener, &state, finish)).await
}

/// Sign-in that comes back as a `cyberctf://auth/callback` link (see `scheme`): the browser asks
/// to open Cyber CTF, which takes the code and exchanges it.
async fn login_by_link(account: &Context, open: impl FnOnce(&url::Url) -> Result<()>) -> Result<AuthStatus> {
    let wait = waiting::begin(&account.sign_ins);
    let disarm = wait.disarm();
    let verifier = random_b64(32);
    let state = random_b64(16);
    let client_id = config::client_id();
    let link = scheme::expect(&account.sign_ins, &state);
    open(&authorize_url(account, &client_id, scheme::REDIRECT_URI, &state, &verifier)?)?;
    wait.run(async {
        let url = link.await.map_err(|_| Error::Cancelled)?;
        let (code, _) = callback::outcome(&url)?;
        disarm.now();
        finish_login(account, code, scheme::REDIRECT_URI, &client_id, &verifier).await
    })
    .await
}

/// Exchanges the redirect's code for tokens at `account`'s cyber-auth and keeps the session.
async fn finish_login(account: &Context, code: String, redirect_uri: &str, client_id: &str, verifier: &str) -> Result<AuthStatus> {
    let form = code_exchange_form(&code, redirect_uri, client_id, verifier, &account.api);
    keep_tokens(&account.vault, token_request_at(&account.auth_base, &form).await?).await
}

/// The token request that exchanges an authorization code (RFC 6749 §4.1.3, with the PKCE
/// verifier of RFC 7636 §4.5).
fn code_exchange_form<'a>(code: &'a str, redirect_uri: &'a str, client_id: &'a str, verifier: &'a str, api: &'a str) -> [(&'static str, &'a str); 6] {
    [
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", redirect_uri),
        ("client_id", client_id),
        ("code_verifier", verifier),
        ("resource", api),
    ]
}

/// Signs in with a code: `show` gets the code and where to enter it, then the player approves
/// it on cyberauth.co from any device. `auth_login_cancel` (or another sign-in) ends the wait
/// with [`Error::Cancelled`].
pub(crate) async fn auth_login_device(account: &Context, show: impl FnOnce(DeviceCode)) -> Result<AuthStatus> {
    login_by_device(account, show, tokio::time::sleep).await
}

/// [`auth_login_device`], waiting between polls with `sleep`.
async fn login_by_device<S, F>(account: &Context, show: impl FnOnce(DeviceCode), sleep: S) -> Result<AuthStatus>
where
    S: Fn(std::time::Duration) -> F,
    F: Future<Output = ()>,
{
    // Begun before the request, so a browser sign-in still waiting ends now: one sign-in at a time.
    let wait = waiting::begin(&account.sign_ins);
    let disarm = wait.disarm();
    let (base, client_id, api) = (account.auth_base.as_str(), config::client_id(), account.api.as_str());
    let grant = device::request(base, &client_id, api).await?;
    show(grant.shown());
    wait.run_within(grant.lifetime(), async {
        let tokens = device::poll(base, &client_id, api, &grant, sleep).await?;
        disarm.now();
        keep_tokens(&account.vault, tokens).await
    })
    .await
}

/// Keeps a new sign-in's tokens as the session, in `vault`.
async fn keep_tokens(vault: &Vault, tokens: TokenResponse) -> Result<AuthStatus> {
    let session = session_from(tokens, None);
    let (name, email, picture) = (session.name.clone(), session.email.clone(), session.picture.clone());
    store::ask_keychain_again(vault);
    // Signed in at cyber-auth, but the session can't be kept: say so, so the app doesn't look
    // like the login was never accepted.
    keep_signed_in(vault, session).await.map_err(|e| Error::Invalid(format!("You signed in, but the session wasn't saved. {e}")))?;
    set_expired(false);
    Ok(AuthStatus { logged_in: true, name, email, picture, keychain_error: None, session_expired: None })
}

/// Keeps a new sign-in's session, after any refresh in flight (whose renewed session, maybe
/// another account's, would otherwise land over it). A renewed session still waiting to be saved
/// belongs to the session this one replaces: it is dropped.
async fn keep_signed_in(vault: &Vault, session: Session) -> Result<()> {
    let write = SessionWrite::lock(vault).await;
    write.set_unsaved(None);
    write.store(session).await
}

/// Async so the keychain is read off the UI thread: a locked GNOME keyring shows its unlock
/// prompt and waits, which froze the window while this ran on the main thread.
pub(crate) async fn auth_status(account: &Context) -> AuthStatus {
    status_from_read(store::read(&account.vault).await, expired())
}

/// What the app shows for a session read: signed in as someone, signed out (and whether the
/// session expired under the app, see `EXPIRED`), or why the keychain failed.
fn status_from_read(read: std::result::Result<Option<Session>, String>, expired: bool) -> AuthStatus {
    match read {
        Ok(Some(s)) => AuthStatus { logged_in: true, name: s.name, email: s.email, picture: s.picture, keychain_error: None, session_expired: None },
        Ok(None) => AuthStatus { session_expired: expired.then_some(true), ..AuthStatus::signed_out() },
        Err(why) => AuthStatus { keychain_error: Some(why), ..AuthStatus::signed_out() },
    }
}

/// Signs out: forgets the session, here and in the keychain.
///
/// # Errors
///
/// When the keychain (the session file, in a dev build) still holds the session: the player
/// isn't signed out, and is told so rather than signed in again at the next start.
pub(crate) async fn auth_logout(account: &Context) -> Result<()> {
    // After a refresh in flight: it would otherwise store its renewed session right after this
    // clear, and the player would be back in at the next call.
    let write = SessionWrite::lock(&account.vault).await;
    write.set_unsaved(None);
    // Signed out on purpose: not an expiry to explain.
    set_expired(false);
    write.clear().await
}

#[cfg(test)]
mod tests;
