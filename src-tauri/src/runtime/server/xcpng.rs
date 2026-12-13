//! An XCP-ng host, through isothrum-machine's `place::xcpng`: its Test connection (signed in on
//! the certificate the player confirmed, then the storage repository and uplink checked), its
//! capacity, and what a run needs before it starts, beyond its variables: the runner's key let in
//! to the host's root (the module's control-domain SSH signs in with it), and the confirmed
//! certificate written as PEM, as the module's provider checks a certificate against a CA file,
//! never a fingerprint (`place::pinned_pem`).

use std::path::{Path, PathBuf};

use isothrum_machine::place::xcpng::{self, SignInError, check};
use isothrum_machine::place::{self, NoPinnedCertificate};

use super::capacity::HostCapacity;

use super::profile::HostProfile;
use super::secrets::get_secret;
use super::store::load_host;
use super::tls_pin;
use crate::error::{Error, Result};
use crate::platform::AppDirs;
use crate::runtime::providers::Provider;
use crate::runtime::proxmox;

/// The module's variable naming the PEM its provider checks the API's certificate against.
pub const CA_VAR: &str = "xcpng_ca_cert_path";

/// How long reading the host's certificate may take.
const READ_LIMIT: std::time::Duration = std::time::Duration::from_secs(10);

/// Readies saved host `id` for a run when it is an XCP-ng host: lets the runner's key `public` in
/// to its root over SSH (signed in once with the stored password, through the launcher's key
/// `identity`'s folder; idempotent), and writes the certificate confirmed for it as PEM. The
/// variable naming that file, or None for another kind of host.
pub(crate) async fn prepare(rt: &crate::runtime::Context, dirs: &AppDirs, id: &str, identity: &Path, public: &str) -> Result<Option<(String, String)>> {
    let host = load_host(dirs, id)?;
    if host.provider != Provider::XcpNg {
        return Ok(None);
    }
    let pem = pinned_pem(&host).await?;
    let path = ca_path(dirs, id)?;
    crate::platform::atomic_file::write(&path, pem)?;
    proxmox::authorize_launcher_key(rt, &host, &get_secret(id)?, identity, public).await?;
    Ok(Some((CA_VAR.to_owned(), path.to_string_lossy().into_owned())))
}

/// The certificate host `h` offers, as PEM, when it is the one the player confirmed.
async fn pinned_pem(h: &HostProfile) -> Result<String> {
    let Some(pin) = h.tls_fingerprint.filter(|_| h.insecure_tls) else {
        return Err(Error::Invalid(format!("Confirm the certificate of the XCP-ng host {} in its settings first.", h.name)));
    };
    place::pinned_pem(&h.host, h.port, pin, READ_LIMIT).await.map_err(|e| match e {
        NoPinnedCertificate::Refused(refused) => tls_pin::refused(refused, &h.name),
        other => Error::Invalid(other.to_string()),
    })
}

/// Where the certificate of saved host `id` is written.
fn ca_path(dirs: &AppDirs, id: &str) -> Result<PathBuf> {
    Ok(dirs.data()?.join("servers").join(format!("{id}.xcp-ng-ca.pem")))
}

/// The uplink network Isoloom's module stands the router on when the profile names none.
const DEFAULT_UPLINK: &str = "Pool-wide network 0";

/// What a Test connection of host `h` found: whether labs can go there, whether the sign-in was
/// accepted (None: never asked), and what to tell the player.
pub(crate) struct Tested {
    /// Whether labs can go there.
    pub ok: bool,
    /// Whether the host accepted the sign-in; None when it was never asked.
    pub authenticated: Option<bool>,
    /// What the player is told.
    pub message: String,
}

/// Signs in to host `h` with `password` on the certificate confirmed for it, and checks that its
/// storage repository and uplink network (the profile's, else the module's defaults) can take a
/// lab.
pub(crate) async fn test(h: &HostProfile, password: &str) -> Tested {
    let failed = |authenticated, message: String| Tested { ok: false, authenticated, message };
    let session = match sign_in(h, password).await {
        Ok(session) => session,
        Err(SignInError::Rejected) => return failed(Some(false), format!("The XCP-ng host refused the user {} or its password.", h.username)),
        Err(e) => return failed(None, format!("Couldn't sign in to the XCP-ng host: {e}")),
    };
    let needs = check::Needs {
        storage: h.datastore.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| check::DEFAULT_STORAGE.to_owned()),
        uplink: h.network.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| DEFAULT_UPLINK.to_owned()),
    };
    let found = check::check(&session, &needs).await;
    let product = session.host().await.map_or_else(|_| "XCP-ng".to_owned(), |host| host.product());
    session.sign_out().await;
    match found {
        Ok(findings) if findings.is_empty() => Tested {
            ok: true,
            authenticated: Some(true),
            message: format!("Signed in to {product}: labs go on {}, out through {}.", needs.storage, needs.uplink),
        },
        Ok(findings) => {
            let said: Vec<String> = findings.iter().map(|f| capitalized(&f.to_string())).collect();
            failed(Some(true), format!("{}. Change it in the host's placement.", said.join(". ")))
        }
        Err(e) => failed(Some(true), format!("Couldn't read the host's storage and networks: {e}")),
    }
}

/// The CPUs and memory of host `h`, read from its API.
pub(crate) async fn capacity(h: &HostProfile, password: &str) -> Result<HostCapacity> {
    let session = sign_in(h, password).await.map_err(|e| match e {
        SignInError::Certificate(refused) => tls_pin::refused(refused, &h.name),
        other => Error::Invalid(format!("couldn't sign in to the XCP-ng host: {other}")),
    })?;
    let read = match session.host().await {
        Ok(host) => session.capacity(&host).await,
        Err(e) => Err(e),
    };
    session.sign_out().await;
    let c = read
        .map_err(|e| Error::Invalid(format!("couldn't read the XCP-ng host's capacity: {e}")))?
        .ok_or_else(|| Error::Invalid("the XCP-ng host reported no CPU or memory figures".into()))?;
    Ok(HostCapacity { cores: c.cpus, mem_total: c.mem_total, mem_free: c.mem_free })
}

/// A session on host `h`'s API, its certificate trusted as the profile says.
async fn sign_in(h: &HostProfile, password: &str) -> std::result::Result<xcpng::Session, SignInError> {
    xcpng::sign_in(&xcpng::Server::new(h.host.as_str(), h.port), &h.username, password, h.tls_trust()).await
}

/// `s` with its first letter in upper case: a finding as the start of a sentence.
fn capitalized(s: &str) -> String {
    let mut chars = s.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

#[cfg(test)]
mod tests;
