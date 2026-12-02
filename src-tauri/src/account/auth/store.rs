//! Where the session is kept.
//!
//! Release builds keep the session in the OS keychain. Dev builds keep it in a file
//! instead: every `tauri dev` rebuild is an unsigned, different binary, so the keychain
//! re-prompts for access on each run ("...wants to use your confidential information").
//! A file avoids that churn while developing. (A signed release build, with a stable code
//! signature + keychain-access-group, prompts at most once.) Both stores are built in every
//! build, so each is checked and tested; [`Vault::default`] picks the player's: a test, whatever
//! profile built it, keeps the session in a file too, never in the system's keychain, unless it
//! hands the store a fake keychain of its own (`platform::keychain::fake`).

use serde::{Deserialize, Serialize};

use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use crate::error::{Error, Result};
use crate::platform::keychain::{self, Keychain};

#[derive(Serialize, Deserialize, Clone)]
pub(super) struct Session {
    pub access_token: String,
    pub refresh_token: Option<String>,
    /// Seconds since epoch.
    pub expires_at: u64,
    pub name: Option<String>,
    pub email: Option<String>,
    /// The account's picture (the ID token's `picture` claim); none for a session kept before
    /// the launcher read it, or an account without one.
    #[serde(default)]
    pub picture: Option<String>,
}

/// Where the session is kept: a keychain, or a file of the app's (see the module). Handed down
/// with the account's context (`account::Context`); every clone is the same place.
#[derive(Clone, Debug)]
pub(crate) enum Vault {
    /// The dev session file; none where there is no home folder to keep it in.
    File(Option<PathBuf>),
    /// A keychain, and when it last failed (see [`Backoff`]).
    Keychain(Keychain, Arc<Backoff>),
}

impl Default for Vault {
    /// The player's: the system keychain in a release build, else the dev session file
    /// ([`keychain::bypassed`]). One backoff for every vault of the player's.
    fn default() -> Self {
        static PLAYERS: LazyLock<Arc<Backoff>> = LazyLock::new(Arc::default);
        if keychain::bypassed() { Vault::File(dev_session_path()) } else { Vault::Keychain(Keychain::system(), Arc::clone(&PLAYERS)) }
    }
}

impl Vault {
    /// The session kept in `keychain`, a test's (`platform::keychain::fake`), with a backoff of
    /// its own.
    #[cfg(test)]
    pub(crate) fn in_keychain(keychain: Keychain) -> Vault {
        Vault::Keychain(keychain, Arc::default())
    }
}

/// The keychain entry holding the session: whole, or on Windows the head of its pieces, kept and
/// read by the keychain's own rule for a long value ([`Keychain::set_whole`]), so a reader in
/// another process (the app and its command line share the keychain) finds the session before a
/// save or the one after, never part of each.
const SESSION: &str = "session";

pub(super) fn dev_session_path() -> Option<PathBuf> {
    // Unit tests never read or replace the developer's own session, nor each other's: each test
    // thread has its own, removed when the thread ends (a `#[tokio::test]` runs its tasks on its
    // one thread, and the file is resolved there, when its `Vault` is made).
    #[cfg(test)]
    let path = Some(crate::testing::thread_dir("test-session").join("dev-session.json"));
    #[cfg(not(test))]
    let path = home_session_path();
    path
}

/// The dev session file in the home folder (an end-to-end run's, in one).
fn home_session_path() -> Option<PathBuf> {
    Some(crate::platform::own_home()?.join(".cyberctf").join("dev-session.json"))
}

/// The session `raw` holds; none when it isn't one this version reads (a launcher update changed
/// the session's fields, a save cut short), which signs the player out: logged, so support can
/// tell that sign-out from one the player asked for. Only where the text stops being a session is
/// said, never the text (it holds the tokens).
fn session_of(raw: &str) -> Option<Session> {
    serde_json::from_str(raw)
        .inspect_err(|e| {
            log::warn!("the stored session isn't one this version reads, so you're signed out: {:?} at line {}, column {}", e.classify(), e.line(), e.column());
        })
        .ok()
}

/// The session kept in a dev session file: none when there is no file or it doesn't parse (as a
/// keychain entry that isn't a session), an error when it can't be read.
fn load_file(path: &Path) -> std::result::Result<Option<Session>, String> {
    match std::fs::read_to_string(path) {
        Ok(raw) => Ok(session_of(&raw)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("the session file {} can't be read: {e}", path.display())),
    }
}

/// Writes the session to a dev session file, creating its folder: both this user's only (the
/// file holds the session's tokens).
fn save_file(path: &Path, raw: &str) -> Result<()> {
    crate::platform::private_fs::create_dir(path.parent().unwrap_or_else(|| Path::new(".")))?;
    crate::platform::atomic_file::write_private(path, raw)?;
    Ok(())
}

/// The stored session: `Ok(None)` when there is none, `Err` when the keychain couldn't be read.
/// Blocking (the Secret Service may show its unlock prompt and wait): call `read`.
fn load_blocking(vault: &Vault) -> std::result::Result<Option<Session>, String> {
    match vault {
        Vault::File(file) => file.as_deref().map_or(Ok(None), load_file),
        Vault::Keychain(keychain, backoff) => load_keychain(keychain, backoff),
    }
}

/// The session in `keychain`, unless it failed a moment ago (see [`Backoff`]). None when there is
/// none, a piece of it is gone or the text isn't a session (another app's entry): that reads as
/// signed out, never as a keychain error, and the next sign-in writes over it. An entry the
/// keychain couldn't read is that error: the session is there, unreadable for now.
fn load_keychain(keychain: &Keychain, backoff: &Backoff) -> std::result::Result<Option<Session>, String> {
    if let Some(why) = backoff.active() {
        return Err(why);
    }
    let read = keychain.get_whole(SESSION).map(|raw| raw.and_then(|raw| session_of(&raw))).map_err(|e| e.to_string());
    if let Err(why) = &read {
        backoff.set(Some(why.clone()));
    }
    read
}

/// After the keychain fails (locked, its unlock prompt dismissed, no Secret Service), it isn't
/// asked again for a minute: the background agent reads the session every few seconds, and each
/// read would raise the unlock prompt again right after the player dismissed it. Signing in
/// clears it.
#[derive(Debug, Default)]
pub(crate) struct Backoff(std::sync::Mutex<Option<(std::time::Instant, String)>>);

impl Backoff {
    const RETRY: std::time::Duration = std::time::Duration::from_secs(60);

    fn held(&self) -> std::sync::MutexGuard<'_, Option<(std::time::Instant, String)>> {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Why the keychain failed, while it isn't to be asked again.
    fn active(&self) -> Option<String> {
        self.held().as_ref().filter(|(at, _)| at.elapsed() < Self::RETRY).map(|(_, why)| why.clone())
    }

    fn set(&self, why: Option<String>) {
        *self.held() = why.map(|w| (std::time::Instant::now(), w));
    }
}

/// A fresh sign-in asks the keychain again, even right after it failed.
pub(super) fn ask_keychain_again(vault: &Vault) {
    if let Vault::Keychain(_, backoff) = vault {
        backoff.set(None);
    }
}

/// `load_blocking` on a blocking thread, never the UI thread or an async worker.
pub(super) async fn read(vault: &Vault) -> std::result::Result<Option<Session>, String> {
    let vault = vault.clone();
    tokio::task::spawn_blocking(move || load_blocking(&vault)).await.unwrap_or_else(|e| Err(e.to_string()))
}

fn save_blocking(session: &Session, vault: &Vault) -> Result<()> {
    let raw = serde_json::to_string(session).map_err(|e| Error::Invalid(e.to_string()))?;
    match vault {
        Vault::File(file) => save_file(file.as_deref().ok_or_else(|| Error::Invalid("no home directory".into()))?, &raw),
        Vault::Keychain(keychain, backoff) => save_in_keychain(keychain, backoff, &raw),
    }
}

/// Keeps the session text `raw` in `keychain`. A session of more pieces than are read back is
/// refused, never half-saved and read as signed out.
fn save_in_keychain(keychain: &Keychain, backoff: &Backoff, raw: &str) -> Result<()> {
    if !keychain.fits(raw) {
        return Err(Error::Invalid(
            "Your session is too large to keep in the system keychain. Sign in again; if this keeps happening, contact support.".into(),
        ));
    }
    keychain.set_whole(SESSION, raw)?;
    backoff.set(None);
    Ok(())
}

/// `save_blocking` on a blocking thread (the keychain may prompt).
pub(super) async fn store(vault: &Vault, session: Session) -> Result<()> {
    let vault = vault.clone();
    crate::platform::off_runtime(move || save_blocking(&session, &vault)).await
}

fn clear_blocking(vault: &Vault) -> Result<()> {
    match vault {
        Vault::File(file) => file.as_deref().map_or(Ok(()), remove_file),
        Vault::Keychain(keychain, _) => keychain.delete_whole(SESSION),
    }
}

/// Removes the dev build's session file; one that isn't there is removed already.
fn remove_file(path: &Path) -> Result<()> {
    crate::platform::fs::remove_if_present(path).map_err(|e| Error::Invalid(format!("couldn't remove {}: {e}", path.display())))
}

/// Forgets the session, on a blocking thread.
///
/// # Errors
///
/// When the keychain (the session file, in a dev build) still holds it.
pub(super) async fn clear(vault: &Vault) -> Result<()> {
    let vault = vault.clone();
    crate::platform::off_runtime(move || clear_blocking(&vault)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_test_keeps_the_session_in_a_file_whatever_profile_built_it() {
        // `cargo test --profile rig` (a release) has no debug assertions: the keychain, before.
        assert!(matches!(Vault::default(), Vault::File(Some(_))), "a test reaches the system keychain");
    }

    #[test]
    fn a_dev_session_file_round_trips_and_a_bad_one_reads_as_none() {
        let dir = std::env::temp_dir().join(format!("cyberctf-session-{}", rand::random::<u64>()));
        let path = dir.join("nested").join("dev-session.json");
        assert!(matches!(load_file(&path), Ok(None)));
        let session = Session { access_token: "a".into(), refresh_token: Some("r".into()), expires_at: 42, name: Some("N".into()), email: None, picture: None };
        save_file(&path, &serde_json::to_string(&session).unwrap()).unwrap();
        crate::platform::private_fs::tests::assert_private_with_folder(&path);
        let back = load_file(&path).unwrap().unwrap();
        assert_eq!((back.access_token.as_str(), back.refresh_token.as_deref(), back.expires_at), ("a", Some("r"), 42));
        assert_eq!(back.name.as_deref(), Some("N"));
        // Regression: a session that doesn't parse signed the player out with nothing logged.
        std::fs::write(&path, r#"{"access_token":"secret-token","expires_at":"soon"}"#).unwrap();
        crate::testing::logs::take_warnings();
        assert!(matches!(load_file(&path), Ok(None)));
        let warned = crate::testing::logs::take_warnings();
        assert!(
            warned.len() == 1 && warned[0].starts_with("the stored session isn't one this version reads, so you're signed out: Data at line 1"),
            "{warned:?}"
        );
        assert!(!warned[0].contains("secret-token") && !warned[0].contains("soon"), "never the session's text: {warned:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_session_is_forgotten_only_when_its_store_lets_it_go() {
        // Regression: every failure to delete was dropped, and sign-out said it worked while the
        // keychain kept the session.
        // (A keychain delete's rule is platform::keychain's.)
        let dir = std::env::temp_dir().join(format!("cyberctf-clear-{}", rand::random::<u64>()));
        let path = dir.join("dev-session.json");
        assert!(remove_file(&path).is_ok(), "no file: already signed out");
        std::fs::create_dir_all(&path).unwrap();
        assert!(remove_file(&path).is_err(), "a session file that can't be removed is said");
        std::fs::remove_dir(&path).unwrap();
        std::fs::write(&path, "{}").unwrap();
        remove_file(&path).unwrap();
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_dev_session_lives_in_the_home_folder_but_not_in_tests() {
        let p = home_session_path().unwrap();
        assert!(p.ends_with(std::path::Path::new(".cyberctf").join("dev-session.json")));
        assert_ne!(dev_session_path(), Some(p));
        ask_keychain_again(&Vault::default());
    }

    #[test]
    fn a_dev_session_file_that_cant_be_read_is_an_error_not_signed_out() {
        let dir = crate::testing::temp_dir("session-file");
        let path = dir.join("dev-session.json");
        assert!(matches!(load_file(&path), Ok(None)), "no file");
        std::fs::write(&path, "not a session").unwrap();
        assert!(matches!(load_file(&path), Ok(None)));
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir_all(path.join("held")).unwrap();
        assert!(load_file(&path).err().is_some_and(|e| e.starts_with("the session file ")));
        std::fs::remove_dir_all(dir).ok();
    }
}

/// The session store against a keychain: the fake one of `platform::keychain`, on the test's
/// thread (the blocking functions are called there, not through `read`/`store`/`clear`).
#[cfg(test)]
mod keychain_tests {
    use super::*;
    use crate::platform::keychain::fake::{Answers, Keychain as Fake};
    use crate::platform::keychain::pieces::{MAX_CHUNKS, WINDOWS_CHUNK_UNITS};

    /// A fake keychain, and the session kept in it, as this system keeps it.
    fn in_a_fake() -> (Fake, Vault) {
        let fake = Fake::new();
        let vault = Vault::in_keychain(fake.keychain());
        (fake, vault)
    }

    /// A fake keychain, and the session kept in it as Windows keeps it: split, when long.
    fn in_a_windows_fake() -> (Fake, Vault) {
        let fake = Fake::new();
        let vault = Vault::in_keychain(fake.keychain_holding(WINDOWS_CHUNK_UNITS));
        (fake, vault)
    }

    fn ada() -> Session {
        Session { access_token: "at1".into(), refresh_token: Some("rt1".into()), expires_at: 1, name: Some("Ada".into()), email: None, picture: None }
    }

    /// A session too long for one Windows credential, its access token `c` over and over.
    fn long(c: &str) -> Session {
        Session { access_token: c.repeat(3000), ..ada() }
    }

    #[test]
    fn a_session_is_kept_read_and_forgotten_in_the_keychain() {
        let (fake, vault) = in_a_windows_fake();
        assert_eq!(load_blocking(&vault).map(|s| s.is_none()), Ok(true));
        save_blocking(&ada(), &vault).unwrap();
        assert_eq!(load_blocking(&vault).unwrap().unwrap().access_token, "at1");
        // Split where an entry is small (Windows), then shorter again: the old pieces go.
        save_blocking(&long("x"), &vault).unwrap();
        assert!(fake.entries().len() >= 4);
        assert_eq!(load_blocking(&vault).unwrap().unwrap().access_token.len(), 3000, "joined back from its pieces");
        save_blocking(&ada(), &vault).unwrap();
        assert_eq!(fake.entries().keys().collect::<Vec<_>>(), ["session"]);
        save_blocking(&long("x"), &vault).unwrap();
        clear_blocking(&vault).unwrap();
        assert!(fake.entries().is_empty());
        assert_eq!(load_blocking(&vault).map(|s| s.is_none()), Ok(true));
    }

    /// Regression (#113): the store split the session by itself, and deleted 32 pieces that were
    /// never there at each save and sign-out, on every system.
    #[test]
    fn a_save_a_read_and_a_sign_out_are_one_keychain_call_each_where_a_session_is_one_entry() {
        let fake = Fake::new();
        let vault = Vault::in_keychain(fake.keychain_holding(usize::MAX));
        save_blocking(&long("x"), &vault).unwrap();
        assert_eq!((fake.take_calls(), fake.entries().len()), (1, 1));
        assert!(load_blocking(&vault).unwrap().is_some());
        assert_eq!(fake.take_calls(), 1);
        clear_blocking(&vault).unwrap();
        assert_eq!((fake.take_calls(), fake.entries().len()), (1, 0));
    }

    /// Regression (#113), Windows: a refresh saved the renewed session's pieces over the ones
    /// before, then the head. The app's command line reading in the middle found pieces of two
    /// sessions, so no session: signed out. A save that failed in the middle left it so for good.
    #[test]
    fn a_split_session_is_read_whole_while_it_is_saved_and_after_a_save_cut_short() {
        let (fake, vault) = in_a_windows_fake();
        save_blocking(&long("x"), &vault).unwrap();
        // Another process saves the renewed session while this one reads its second piece.
        let theirs = vault.clone();
        fake.before_read_of(".2", move || save_blocking(&long("y"), &theirs).unwrap());
        let read = load_blocking(&vault).unwrap().expect("a session read in the middle of a save reads as signed out");
        assert_eq!(read.access_token, "y".repeat(3000), "the renewed session, whole");
        // A save cut short before its head: the session before is still the one kept.
        fake.answer(Answers::HeadWritesRefused);
        assert!(save_blocking(&long("z"), &vault).is_err());
        fake.answer(Answers::Normally);
        assert_eq!(load_blocking(&vault).unwrap().expect("a save cut short signed the player out").access_token, "y".repeat(3000));
    }

    #[test]
    fn a_session_an_earlier_version_split_is_still_read() {
        // `cyberctf-chunks:<count>` and `session.<i>`: stored by a launcher before this one.
        let (fake, vault) = in_a_windows_fake();
        let raw = serde_json::to_string(&long("x")).unwrap();
        let (first, second) = raw.split_at(WINDOWS_CHUNK_UNITS);
        for (name, value) in [("session", "cyberctf-chunks:2"), ("session.1", first), ("session.2", second)] {
            fake.keychain().set(name, value).unwrap();
        }
        assert_eq!(load_blocking(&vault).unwrap().unwrap().access_token.len(), 3000);
        clear_blocking(&vault).unwrap();
        assert!(fake.entries().is_empty());
    }

    #[test]
    fn a_corrupt_keychain_session_reads_as_no_session_not_as_an_error() {
        // The entry holds text that isn't a session (another app's, a save cut short), a session
        // with a field of the wrong type, or names pieces one of which is gone: no session, so the
        // app shows signed out without a keychain error, and a fresh sign-in replaces it.
        let (fake, vault) = in_a_windows_fake();
        let k = fake.keychain();
        for not_a_session in ["not json", r#"{"access_token":42,"expires_at":1}"#, "cyberctf-chunks:2", "cyberctf-chunks:2:0a1b"] {
            k.set(SESSION, not_a_session).unwrap();
            assert_eq!(load_blocking(&vault).map(|s| s.is_some()), Ok(false), "{not_a_session}");
        }
        save_blocking(&long("x"), &vault).unwrap();
        let piece = fake.entries().keys().find(|name| name.ends_with(".2")).cloned().unwrap();
        k.set(&piece, &"\"".repeat(100)).unwrap();
        assert_eq!(load_blocking(&vault).map(|s| s.is_some()), Ok(false), "a garbled piece");
        k.delete(&piece).unwrap();
        assert_eq!(load_blocking(&vault).map(|s| s.is_some()), Ok(false), "a missing piece");
        save_blocking(&ada(), &vault).unwrap();
        assert_eq!(load_blocking(&vault).unwrap().unwrap().access_token, "at1", "a sign-in replaces it");
    }

    #[test]
    fn a_locked_keychain_is_not_asked_again_for_a_while_unless_the_player_signs_in() {
        let (fake, vault) = in_a_windows_fake();
        save_blocking(&ada(), &vault).unwrap();
        fake.answer(Answers::Locked);
        let why = load_blocking(&vault).err().unwrap();
        assert!(why.contains("the keychain is locked"), "{why}");
        // Unlocked since, but not asked again yet: the unlock prompt isn't raised every few seconds.
        fake.answer(Answers::Normally);
        assert_eq!(load_blocking(&vault).err(), Some(why));
        ask_keychain_again(&vault);
        assert!(load_blocking(&vault).unwrap().is_some(), "a sign-in asks again");
        // A piece it can't read: the session is there, unreadable for now, never signed out.
        save_blocking(&long("x"), &vault).unwrap();
        fake.answer(Answers::PiecesLocked);
        assert!(load_blocking(&vault).is_err());
    }

    #[test]
    fn without_a_home_folder_a_dev_build_has_nowhere_to_keep_the_session() {
        assert_eq!(save_blocking(&ada(), &Vault::File(None)).unwrap_err().to_string(), "no home directory");
    }

    #[test]
    fn a_save_or_sign_out_the_keychain_refuses_says_why() {
        let (fake, vault) = in_a_fake();
        fake.answer(Answers::Locked);
        assert!(save_blocking(&ada(), &vault).is_err());
        assert!(clear_blocking(&vault).is_err());
        // Saved, but a piece of a longer session before stays: logged, the session still kept.
        let (fake, vault) = in_a_windows_fake();
        save_blocking(&long("x"), &vault).unwrap();
        fake.answer(Answers::DeletesRefused);
        crate::testing::logs::take_warnings();
        save_blocking(&ada(), &vault).unwrap();
        assert!(crate::testing::logs::take_warnings().iter().any(|w| w.contains("a piece of the one before stays in the keychain")));
        assert_eq!(load_blocking(&vault).unwrap().unwrap().access_token, "at1");
        let too_long = Session { access_token: "x".repeat(WINDOWS_CHUNK_UNITS * (MAX_CHUNKS + 1)), ..ada() };
        let refused = save_blocking(&too_long, &vault).unwrap_err().to_string();
        assert!(refused.starts_with("Your session is too large to keep in the system keychain."), "{refused}");
        assert_eq!(load_blocking(&vault).unwrap().unwrap().access_token, "at1", "never half-saved");
    }
}
