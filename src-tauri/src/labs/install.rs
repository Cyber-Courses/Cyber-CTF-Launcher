//! Installing a lab's release: its archive downloaded (or a folder copied) into a staging folder
//! beside the lab's copy, then swapped in, the old copy set aside and deleted; a parked copy of
//! an older version taken down first.

use std::path::{Path, PathBuf};

use super::{Release, extract, validate_source};
use crate::error::{Error, Result};
use crate::platform::AppDirs;
use crate::platform::config::GitHub;
use crate::runtime::{self, Runtime};

/// The lab's GitHub tarball at `commit`, from `github`.
pub(super) async fn download(github: &GitHub, repository: &str, commit: &str) -> Result<Vec<u8>> {
    fetch_archive(&github.archive_url(repository, commit), crate::platform::http::MAX_LAB_ARCHIVE).await
}

/// A lab archive at `url`, streamed with timeouts (a stalled transfer is given up) and refused
/// past `max` bytes. It was read whole into memory with no limit and no timeout: a stalled
/// GitHub transfer hung the launch forever.
pub(super) async fn fetch_archive(url: &str, max: u64) -> Result<Vec<u8>> {
    let res = crate::platform::http::download_client()?.get(url).send().await.map_err(|e| Error::Invalid(format!("download failed: {e}")))?;
    if !res.status().is_success() {
        return Err(Error::Invalid(format!("download failed: HTTP {}", res.status())));
    }
    crate::platform::http::body_limited(res, max).await
}

/// Downloads the lab from `github` into `<app data>/labs/<lab id>/` unless that exact commit is
/// already installed. Extracts next to it, then swaps, so a failed download
/// never leaves a half-installed lab.
pub(super) async fn install(rt: &crate::runtime::Context, dirs: &AppDirs, github: &GitHub, release: Release<'_>, log: &impl Fn(String)) -> Result<PathBuf> {
    install_with(rt, dirs, release, log, || download(github, release.repository, release.commit)).await
}

/// [`install`], the archive fetched by `fetch` (when the commit isn't installed yet).
pub(super) async fn install_with(
    rt: &crate::runtime::Context,
    dirs: &AppDirs,
    release: Release<'_>,
    log: &impl Fn(String),
    fetch: impl AsyncFnOnce() -> Result<Vec<u8>>,
) -> Result<PathBuf> {
    let Release { lab_id, repository, commit, runtime: declared } = release;
    // The lab id comes from the backend and is used to build paths (join, remove_dir_all, rename).
    // Validate it like every other id so a hostile/buggy response can't escape the labs dir with
    // `..` or an absolute path. Reachable unattended through the agent, so this is the guard.
    runtime::validate_id(lab_id)?;
    validate_source(repository, commit)?;
    let slot = Slot::of(dirs, lab_id).await?;
    if runtime::lab::installed_at(&slot.dir, commit) {
        runtime::lab::ensure_instance(&slot.labs, &slot.dir, &slot.in_use)?;
        return Ok(slot.dir);
    }
    let (into, sha) = (slot.dir.clone(), commit.to_owned());
    install_into((rt, dirs), &slot, (lab_id, declared), log, async move || {
        log(runtime::deploy_log::downloading(repository, &commit[..12]));
        let bytes = fetch().await?;
        Ok(move |staging: &Path| fill_staging(staging, &into, &bytes, &sha))
    })
    .await?;
    log(runtime::deploy_log::INSTALLED.into());
    Ok(slot.dir)
}

/// Where an install puts a lab: the labs folder, the lab's folder there, and the address blocks
/// Docker's networks hold now (so a new lab's instance lands on blocks nothing else holds).
pub(super) struct Slot {
    labs: PathBuf,
    pub(super) dir: PathBuf,
    in_use: Vec<String>,
}

impl Slot {
    /// Lab `lab_id`'s slot.
    pub(super) async fn of(dirs: &AppDirs, lab_id: &str) -> Result<Slot> {
        let labs = crate::runtime::paths::labs_root(dirs)?;
        let dir = labs.join(lab_id);
        let in_use = crate::runtime::isothrum::address_blocks_in_use(&crate::runtime::paths::runner_home(dirs)?, lab_id).await;
        Ok(Slot { labs, dir, in_use })
    }
}

/// The steps every install shares, a new version and a re-import alike. One that is up, here or
/// elsewhere, is refused: swapping the folder would pull the files its run reads (its manifest,
/// what its containers bind-mount) out from under it (one taken down outside the app is forgotten
/// first). Then `prepare` says what goes in (a download, a folder to copy) as `fill`, which fills
/// the lab's staging folder; a parked copy of the lab (`id`, declared `runtime`) is taken down,
/// the folder staged (seconds of file work, on a blocking thread) and swapped in all or nothing,
/// and the lab given its own room on this machine (networks, names), so it runs beside the other
/// labs. A staging folder that isn't swapped in goes with the failure.
pub(super) async fn install_into<F>(
    (rt, dirs): (&crate::runtime::Context, &AppDirs),
    slot: &Slot,
    (id, runtime): (&str, Runtime),
    log: &impl Fn(String),
    prepare: impl AsyncFnOnce() -> Result<F>,
) -> Result<()>
where
    F: FnOnce(&Path) -> Result<()> + Send + 'static,
{
    runtime::forget_gone(dirs, id, &mut |l| log(l)).await?;
    runtime::refuse_replace(dirs, &slot.dir, id).await?;
    let fill = prepare().await?;
    // A parked copy of the previous version would be orphaned once its folder (and the runner's
    // record of it) is gone: take it down first, before its markers are carried over.
    clear_parked(rt, dirs, runtime::LabRef { dir: &slot.dir, id, runtime }, log).await?;
    let (labs, into, id) = (slot.labs.clone(), slot.dir.clone(), id.to_owned());
    blocking(move || {
        let staging = stage(&labs, &id, fill)?;
        swap_in(&staging, &into).inspect_err(|_| clear_leftover(&staging))
    })
    .await?;
    runtime::lab::ensure_instance(&slot.labs, &slot.dir, &slot.in_use)?;
    Ok(())
}

/// Takes down a parked copy of `lab` before its folder is replaced ([`runtime::clear_parked`]);
/// when that fails the replacement is refused, the parked copy left as it was.
pub(super) async fn clear_parked(rt: &crate::runtime::Context, dirs: &AppDirs, lab: runtime::LabRef<'_>, log: &impl Fn(String)) -> Result<()> {
    runtime::clear_parked(rt, dirs, lab, &mut |l| log(l)).await.map_err(|e| {
        Error::Refused(format!("A parked copy of this lab is here and couldn't be removed ({e}). Resume it and stop it, then start the lab again."))
    })
}

/// The folder an install of lab `lab_id` fills under `labs` before it is swapped in: one per lab,
/// never two installs of it at once (the run service admits one operation per lab).
pub(super) fn staging_dir(labs: &Path, lab_id: &str) -> PathBuf {
    labs.join(format!(".{lab_id}.staging"))
}

/// Where lab `lab_id`'s previous copy under `labs` waits while a new one is swapped in.
pub(super) fn old_dir(labs: &Path, lab_id: &str) -> PathBuf {
    labs.join(format!(".{lab_id}.old"))
}

/// Lab `lab_id`'s staging folder under `labs`, filled by `fill` (an archive extracted, a folder
/// copied). Returns the staging folder.
pub(super) fn stage(labs: &Path, lab_id: &str, fill: impl FnOnce(&Path) -> Result<()>) -> Result<PathBuf> {
    let staging = staging_dir(labs, lab_id);
    clear_leftover(&staging);
    // A staging that can't be filled (a refused archive, a copy that failed) goes at once, not at
    // the next install: left, `labs/.<id>.staging` stays until then.
    if let Err(e) = std::fs::create_dir_all(&staging).map_err(Error::from).and_then(|()| fill(&staging)) {
        clear_leftover(&staging);
        return Err(e);
    }
    Ok(staging)
}

/// A download's staging folder (`staging`): the archive extracted, the commit marker, and the
/// installed copy (`dir`)'s instance marker when it has one, which stays the installed lab's.
/// Nothing of where the old copy ran comes along: the install refused a lab still up and took a
/// parked one down first, so such a marker could only be stale.
pub(super) fn fill_staging(staging: &Path, dir: &Path, tarball: &[u8], commit: &str) -> Result<()> {
    extract(tarball, staging)?;
    std::fs::write(staging.join(runtime::lab::COMMIT_MARKER), commit)?;
    if let Ok(value) = std::fs::read(dir.join(runtime::lab::INSTANCE_MARKER)) {
        std::fs::write(staging.join(runtime::lab::INSTANCE_MARKER), value)?;
    }
    Ok(())
}

/// Replaces the installed lab with the staged one, all or nothing: the old one is moved aside
/// (a rename, which Windows refuses whole while a file inside is open, where deleting it would
/// stop halfway and leave a broken lab), the new one moved in, and the old one put back if
/// that fails. The old copy is deleted last, best effort; a leftover goes on the next update.
pub(super) fn swap_in(staging: &Path, dir: &Path) -> Result<()> {
    swap_in_with(staging, dir, rename_retrying)
}

/// [`swap_in`], moving folders with `rename`. Should the old copy not go back after the new
/// one failed to move in, the lab is in neither place the launcher looks: that is logged, and
/// the error says where the old copy is.
pub(super) fn swap_in_with(staging: &Path, dir: &Path, rename: impl Fn(&Path, &Path) -> std::io::Result<()>) -> Result<()> {
    let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let old = old_dir(dir.parent().unwrap_or(Path::new("")), &name);
    clear_leftover(&old);
    let had_old = dir.exists();
    if had_old {
        rename(dir, &old).map_err(|e| in_use(e, dir))?;
    }
    if let Err(e) = rename(staging, dir) {
        if had_old && let Err(back) = rename(&old, dir) {
            log::error!("lab update: {} didn't move in ({e}), and the installed copy didn't go back from {} ({back})", dir.display(), old.display());
            return Err(Error::Invalid(format!(
                "Couldn't update the lab, nor put the installed copy back: it is in {}. Move that folder back to {}, or remove the lab and add it again.",
                old.display(),
                dir.display()
            )));
        }
        return Err(in_use(e, dir));
    }
    clear_leftover(&old);
    Ok(())
}

/// Removes `path`, a staging folder or an old copy an earlier install may have left. Best effort:
/// one that won't go is logged, and tried again by the next install.
pub(super) fn clear_leftover(path: &Path) {
    if let Err(e) = crate::platform::fs::remove_dir_if_present(path) {
        log::warn!("couldn't remove {}: {e}", path.display());
    }
}

/// Runs `f`, file work that can take seconds (unpacking an archive, copying a folder, a rename
/// retried while a file is held), on a blocking thread, off the async workers.
pub(super) async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(f).await.map_err(|e| Error::Invalid(format!("installing the lab's files: {e}")))?
}

/// `rename`, retried briefly: on Windows an antivirus or the search indexer holds a just-written
/// file open for a moment, and the rename fails with "access denied" meanwhile.
pub(super) fn rename_retrying(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut last = None;
    for wait_ms in [0, 100, 250, 500, 1000] {
        std::thread::sleep(std::time::Duration::from_millis(wait_ms));
        match std::fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap_or_else(|| std::io::Error::other("rename failed")))
}

/// A rename refused because something holds a file in the lab folder, said as what to do.
pub(super) fn in_use(e: std::io::Error, dir: &Path) -> Error {
    if e.kind() == std::io::ErrorKind::PermissionDenied {
        Error::Invalid(format!(
            "Couldn't update the lab: a file in {} is open in another program (an editor, a terminal, or a VM). Close it and try again.",
            dir.display()
        ))
    } else {
        Error::Io(e)
    }
}
