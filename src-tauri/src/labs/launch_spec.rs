//! What a launch runs: the backend's launch spec for the signed-in player (`startLab`), else the
//! lab's catalogue source with no launch values (offline, the kept copy).

use serde_json::json;

use super::{Launch, offline, source};
#[cfg(test)]
use super::{launch_env, parse_launch};
use crate::account::{self, api};
use crate::error::{Error, Result};
use crate::platform::AppDirs;
use crate::platform::config::GitHub;
use crate::runtime::{self, Runtime};

/// The backend's operation starting a lab for the signed-in player: what to download and run,
/// and the launch's values (the evidence claim, the player's flags).
pub(super) const START_LAB: &str = "mutation ($id: ID!) { startLab(labId: $id) { labId runtime repository commit env { name value } } }";

/// The data of the `startLab` operation's answer.
#[derive(serde::Deserialize)]
pub(super) struct StartLabData {
    #[serde(rename = "startLab")]
    start_lab: Launch,
}

/// `account`'s backend's `startLab` answer for `lab_id`: what to download and run, and the
/// launch's values, typed at the boundary rather than as raw JSON the caller types a step later.
pub(super) async fn start_lab(account: &account::Context, lab_id: &str) -> Result<Launch> {
    let data = api::graphql_signed_in(account, START_LAB, json!({ "id": lab_id })).await?;
    let answer: StartLabData = serde_json::from_value(data).map_err(|e| Error::Invalid(format!("invalid launch spec: {e}")))?;
    Ok(answer.start_lab)
}

/// The values a launch of `lab_id` gives the lab, as the backend at `base` answers player
/// `token`'s `startLab` (no extras): for the integration tests, against a local test backend.
#[cfg(test)]
pub(crate) async fn launch_values_at(base: &str, token: &str, lab_id: &str) -> Result<Vec<(String, String)>> {
    let data = api::send(base, Some(token.to_owned()), START_LAB, json!({ "id": lab_id })).await?;
    Ok(launch_env(parse_launch(data["startLab"].clone())?.env))
}

/// The launch spec for `lab_id`: `account`'s backend's answer (whose source is kept for a later
/// offline start), or, when the backend can't be reached and the player asked for it (`offline`),
/// the installed lab's (see `offline`).
pub(super) async fn launch_spec(dirs: &AppDirs, account: &account::Context, lab_id: &str, offline: bool, log: &impl Fn(String)) -> Result<Launch> {
    let base = dirs.data()?;
    let user = crate::account::auth::signed_in_user(account).await.unwrap_or_else(|e| {
        log::warn!("the session can't be read, so {lab_id}'s launch isn't kept for an offline start: {e}");
        None
    });
    match start_lab(account, lab_id).await {
        Ok(answer) => {
            if let Some(user) = &user
                && let Err(e) = offline::keep(base, &answer, user)
            {
                log::warn!("couldn't keep {lab_id}'s launch for an offline start: {e}");
            }
            Ok(answer)
        }
        Err(failed) => {
            let spec = offline::instead_of(failed, base, lab_id, user.as_deref(), offline)?;
            log(offline::STARTING_OFFLINE.into());
            Ok(spec)
        }
    }
}

/// The backend's catalogue entry of a lab: the runtime it declares and its source, read without
/// starting it (what a placement is chosen from before the launch is asked for).
pub(super) const CATALOGUE_SOURCE: &str = "query ($id: ID!) { labs(where: { id: { eq: $id } }) { runtime { runtime repository commit } } }";

/// A lab's runtime and source, as the catalogue lists it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub(crate) struct CatalogueSource {
    /// The runtime the lab declares.
    pub(crate) runtime: Runtime,
    /// The CyberCTF repository it comes from.
    pub(crate) repository: String,
    /// The commit the catalogue pins.
    pub(crate) commit: String,
}

impl CatalogueSource {
    /// Its source on `github`, with the catalogue's rule for which repositories may be fetched.
    pub(crate) fn source<'a>(&'a self, github: &'a GitHub) -> runtime::lab::Source<'a> {
        source(github, &self.repository, &self.commit)
    }
}

/// Lab `lab_id`'s runtime and source as `account`'s catalogue lists it; when the backend can't be reached,
/// the source of its last launch online (kept for an offline start) when the player asked for an
/// offline start (`offline`), as [`launch_spec`] falls back.
pub(crate) async fn catalogue_source(dirs: &AppDirs, account: &account::Context, lab_id: &str, offline: bool) -> Result<CatalogueSource> {
    runtime::validate_id(lab_id)?;
    let listed = async {
        let data = api::graphql_signed_in(account, CATALOGUE_SOURCE, json!({ "id": lab_id })).await?;
        let entry = data["labs"].get(0).map(|l| l["runtime"].clone()).filter(|r| !r.is_null());
        let entry = entry.ok_or_else(|| Error::Invalid(format!("the catalogue has no lab `{lab_id}`")))?;
        serde_json::from_value::<CatalogueSource>(entry).map_err(|e| Error::Invalid(format!("the catalogue's entry of `{lab_id}` is incomplete: {e}")))
    };
    match listed.await {
        Ok(listed) => Ok(listed),
        Err(failed) => {
            let user = crate::account::auth::signed_in_user(account).await.ok().flatten();
            let kept = offline::instead_of(failed, dirs.data()?, lab_id, user.as_deref(), offline)?;
            Ok(CatalogueSource { runtime: kept.runtime, repository: kept.repository, commit: kept.commit })
        }
    }
}
