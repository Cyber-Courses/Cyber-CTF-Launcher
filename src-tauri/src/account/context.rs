//! What the account reaches beyond this computer through, handed down from the entry points (a
//! command, the website agent, the run service, the command line) rather than read from a
//! process-wide setting: the player's app gets [`Context::default`], the real ones; a unit test
//! builds one with fakes (a scripted CyberBackend and cyber-auth, `testing::backend`, a fake
//! keychain, `platform::keychain::fake`).

use crate::account::auth::{SignIns, Vault};
use crate::platform::config;

/// The account's ways out (see the module).
#[derive(Clone, Debug)]
pub(crate) struct Context {
    /// CyberBackend's origin; also the OAuth `resource` (the token's audience).
    pub(crate) api: String,
    /// cyber-auth's Better Auth base.
    pub(crate) auth_base: String,
    /// Where the session is kept.
    pub(crate) vault: Vault,
    /// The sign-in waiting now, shared by every clone (`auth::SignIns`).
    pub(crate) sign_ins: std::sync::Arc<SignIns>,
    /// The website agent's live state, shared by every clone (`agent::Live`).
    pub(crate) agent: std::sync::Arc<crate::account::agent::Live>,
}

impl Default for Context {
    /// The player's: the endpoints of the build (`config`), the session where this build keeps
    /// it.
    fn default() -> Self {
        Context {
            api: config::api_url(),
            auth_base: config::auth_base(),
            vault: Vault::default(),
            sign_ins: std::sync::Arc::default(),
            agent: std::sync::Arc::default(),
        }
    }
}

impl Context {
    /// [`Context::default`], with CyberBackend and cyber-auth both at `base` (a unit test's
    /// scripted server).
    #[cfg(test)]
    pub(crate) fn at(base: &str) -> Context {
        Context { api: base.to_owned(), auth_base: base.to_owned(), ..Context::default() }
    }
}
