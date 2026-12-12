//! Collecting what a removal, an update or an import left under the app's data folder: a copy
//! that couldn't be deleted when it was set aside (a file in it held open on Windows, the app
//! quit halfway), and the offline source of a lab that is no longer here. Each is tried once when
//! it is left, and without this only again at the next removal or install of the same lab.
//!
//! What is collected, for a lab no operation acts on:
//!
//! - `labs/.<id>.removing`: a removed lab's copy, moved aside to be deleted.
//! - `labs/.<id>.staging`: an install's copy, never swapped in.
//! - `labs/.<id>.old`: an update's old copy, once the new one is in place. With no lab in place
//!   it is the lab's only copy (a swap that failed both ways) and stays.
//! - `offline/<id>.json`: the source kept for an offline start, which needs the installed copy.
//!
//! An installed lab is never collected, stopped or not: its copy is what a start runs, and an
//! imported lab's is the lab. Nor is anything in the OS keychain: its entries can't be listed
//! without asking the player for it. What can't be deleted is logged and tried at the next pass.

use std::path::{Path, PathBuf};

use super::blocking;
use crate::error::Result;
use crate::platform::AppDirs;
use crate::runtime::paths;

/// The suffixes of the copies set aside under `labs`, as `.<id><suffix>`.
const ASIDE: [&str; 3] = [".removing", ".staging", ".old"];

/// Deletes every leftover under the app's data folder (see the module), but those of a lab an
/// operation acts on: its install is filling the staging copy, its removal deleting the other.
/// Each is claimed with `claim` (the app shell's run service) while it is deleted.
/// Returns how many went.
///
/// # Errors
///
/// No data folder.
pub(crate) async fn collect<H>(dirs: &AppDirs, claim: impl Fn(&str) -> Result<H>) -> Result<usize> {
    let base = dirs.data()?.to_path_buf();
    let found = blocking(move || Ok(leftovers(&base))).await?;
    let mut gone = 0;
    for (id, path) in found {
        // Held while it is deleted: a start or an install asked meanwhile is refused, not raced.
        let Ok(_held) = claim(&id) else {
            log::debug!("leftovers: {} is left for a later pass (an operation acts on {id})", path.display());
            continue;
        };
        let target = path.clone();
        match blocking(move || Ok(super::remove::delete(&target))).await? {
            Ok(()) => {
                log::info!("leftovers: deleted {}", path.display());
                gone += 1;
            }
            Err(e) => log::warn!("leftovers: {} stays, tried again later: {e}", path.display()),
        }
    }
    Ok(gone)
}

/// Every leftover under the data folder `base`, with the lab it is of.
fn leftovers(base: &Path) -> Vec<(String, PathBuf)> {
    let labs = paths::labs_root_in(base);
    let installed = |id: &str| labs.join(id).is_dir();
    let mut found: Vec<(String, PathBuf)> = names(&labs)
        .into_iter()
        .filter_map(|name| {
            let (id, suffix) = aside(&name)?;
            // An old copy with no lab in place is the lab: kept.
            (suffix != ".old" || installed(id)).then(|| (id.to_owned(), labs.join(&name)))
        })
        .collect();
    let offline = base.join("offline");
    found.extend(names(&offline).into_iter().filter_map(|name| {
        let id = name.strip_suffix(".json").filter(|id| paths::is_lab_id(id) && !installed(id))?;
        Some((id.to_owned(), offline.join(&name)))
    }));
    found.sort();
    found
}

/// The lab id and suffix of `name` when it is a copy set aside (`.<id>.removing`, …).
fn aside(name: &str) -> Option<(&str, &'static str)> {
    let rest = name.strip_prefix('.')?;
    ASIDE.into_iter().find_map(|suffix| Some((rest.strip_suffix(suffix).filter(|id| paths::is_lab_id(id))?, suffix)))
}

/// The names of what is in `dir`; none when it can't be read (not there yet).
fn names(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    entries.flatten().filter_map(|e| e.file_name().into_string().ok()).collect()
}

#[cfg(test)]
mod tests;
