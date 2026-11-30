//! The OS keychain (the macOS Keychain, Windows' Credential Manager, the Secret Service on Linux):
//! one entry per name under the app's service. One rule for an entry that isn't there (a read
//! finds none, a delete is done already, as it is where there is no keychain at all), and one
//! error for a keychain that fails, which says what
//! to do on Linux, where it fails most. A failure is never read as "none": the sign-in session and
//! the servers' secrets both keep that rule.
//!
//! A call blocks: the OS may show its unlock prompt and wait for the player.

use crate::error::{Error, Result};
use crate::platform::config::KEYCHAIN_SERVICE;

/// Whether this build keeps the app's secrets (the sign-in session, the servers' secrets) in a
/// file of the app's rather than the keychain: a dev build (every `tauri dev` rebuild is a new
/// unsigned binary the keychain would re-prompt for), a test build whatever its profile (a test
/// binary built with a release-like profile has no debug assertions, and went to the system's
/// keychain), or an end-to-end run's app (`platform::test_root`). One decision, which every store
/// of a secret asks.
pub fn bypassed() -> bool {
    #[cfg(test)]
    if fake::installed() {
        return false;
    }
    cfg!(debug_assertions) || cfg!(test) || crate::platform::test_root::root().is_some()
}

fn entry(name: &str) -> Result<keyring::Entry> {
    keyring::Entry::new(KEYCHAIN_SERVICE, name).map_err(|e| failed(&e))
}

/// The value kept under `name`; none when there is no such entry.
pub fn get(name: &str) -> Result<Option<String>> {
    read(entry(name)?.get_password())
}

/// Keeps `value` under `name`.
pub fn set(name: &str, value: &str) -> Result<()> {
    entry(name)?.set_password(value).map_err(|e| failed(&e))
}

/// Deletes the entry `name`; one that isn't there, or no keychain here at all, is deleted already.
pub fn delete(name: &str) -> Result<()> {
    removed(entry(name)?.delete_credential())
}

/// The value kept under `name` however long it is: one entry, or on Windows the pieces
/// [`set_whole`] split it across ([`pieces`]). None when there is none, or when a piece it names
/// is gone (a save cut short): read as nothing kept, never as part of a value.
pub fn get_whole(name: &str) -> Result<Option<String>> {
    let Some(head) = get(name)? else { return Ok(None) };
    let mut failed = None;
    let value = pieces::join(head, |i| {
        get(&pieces::name(name, i)).unwrap_or_else(|e| {
            failed.get_or_insert(e);
            None
        })
    });
    failed.map_or(Ok(value), Err)
}

/// Keeps `value` under `name`, split across `name.1`, `name.2`… where one entry can't hold it
/// (Windows, [`pieces`]): the pieces first, then the head naming them, so a reader never finds a
/// head whose pieces aren't there yet; pieces of a longer value before are removed.
///
/// # Errors
///
/// The keychain refused, or `value` is longer than [`pieces::MAX_CHUNKS`] pieces hold.
pub fn set_whole(name: &str, value: &str) -> Result<()> {
    set_whole_in(name, value, pieces::UNITS)
}

/// [`set_whole`] where one entry holds at most `units` UTF-16 units.
fn set_whole_in(name: &str, value: &str, units: usize) -> Result<()> {
    let (head, parts) = pieces::split(value, units).ok_or_else(|| Error::Invalid(format!("{name} is too large to keep in the system keychain")))?;
    for (i, part) in parts.iter().enumerate() {
        set(&pieces::name(name, i + 1), part)?;
    }
    set(name, &head)?;
    delete_pieces(name, parts.len() + 1, units)
}

/// Deletes what [`set_whole`] kept under `name`: the head first (without it no piece is read),
/// then its pieces, where a system splits values. One that isn't there is deleted already.
pub fn delete_whole(name: &str) -> Result<()> {
    delete_whole_in(name, pieces::UNITS)
}

/// [`delete_whole`] where one entry holds at most `units` UTF-16 units.
fn delete_whole_in(name: &str, units: usize) -> Result<()> {
    delete(name)?;
    delete_pieces(name, 1, units)
}

/// Deletes `name`'s pieces from `from` on, up to the first that isn't there (they are written in
/// order); none where values are never split (`units`: what one entry holds).
fn delete_pieces(name: &str, from: usize, units: usize) -> Result<()> {
    if units == usize::MAX {
        return Ok(());
    }
    for i in from..=pieces::MAX_CHUNKS {
        match entry(&pieces::name(name, i))?.delete_credential() {
            Err(keyring::Error::NoEntry) => break,
            answer => removed(answer)?,
        }
    }
    Ok(())
}

/// A value too long for one keychain entry, split across several. Only Windows caps an entry:
/// the Credential Manager holds at most 2560 bytes (1280 UTF-16 units) in a credential, and a
/// longer value (a session's tokens, a launch's) failed to save, so it was never kept. Elsewhere a
/// value is one entry, so reading it is one keychain access, and one unlock prompt where the
/// keychain asks (macOS asks once per entry for a build it doesn't know).
pub mod pieces {
    /// The most a Windows keychain entry holds here, in UTF-16 units (under the 1280 it takes).
    pub const WINDOWS_CHUNK_UNITS: usize = 1200;
    /// The most a keychain entry holds on this system: only Windows caps it.
    pub const UNITS: usize = if cfg!(windows) { WINDOWS_CHUNK_UNITS } else { usize::MAX };
    /// At most this many pieces. A longer value is refused at save, never half-saved.
    pub const MAX_CHUNKS: usize = 32;
    /// How a head that names its pieces begins: `cyberctf-chunks:<count>`.
    pub const CHUNKS_PREFIX: &str = "cyberctf-chunks:";

    /// The entry of `name`'s piece `i` (1-based).
    pub fn name(name: &str, i: usize) -> String {
        format!("{name}.{i}")
    }

    /// What goes in the head entry and, for a value longer than `max_units` UTF-16 units, the
    /// pieces (none when it fits one entry). None when it takes more than [`MAX_CHUNKS`] pieces.
    /// A character is never cut: a credential holding half a surrogate pair isn't a valid string
    /// on Windows.
    pub fn split(raw: &str, max_units: usize) -> Option<(String, Vec<String>)> {
        if raw.encode_utf16().count() <= max_units {
            return Some((raw.to_string(), Vec::new()));
        }
        let mut parts = vec![String::new()];
        let mut units = 0;
        for c in raw.chars() {
            if units + c.len_utf16() > max_units {
                parts.push(String::new());
                units = 0;
            }
            units += c.len_utf16();
            if let Some(p) = parts.last_mut() {
                p.push(c);
            }
        }
        (parts.len() <= MAX_CHUNKS).then(|| (format!("{CHUNKS_PREFIX}{}", parts.len()), parts))
    }

    /// The value a head entry holds, reading its pieces with `piece(i)` (1-based) when it was
    /// split. None when a piece is missing, or the head names a count that isn't one.
    pub fn join(head: String, mut piece: impl FnMut(usize) -> Option<String>) -> Option<String> {
        let Some(n) = head.strip_prefix(CHUNKS_PREFIX) else { return Some(head) };
        let n: usize = n.parse().ok().filter(|n| (1..=MAX_CHUNKS).contains(n))?;
        (1..=n).map(&mut piece).collect()
    }
}

/// What a read found: the value, none for an entry that isn't there, else why the keychain failed.
fn read(answer: keyring::Result<String>) -> Result<Option<String>> {
    match answer {
        Ok(value) => Ok(Some(value)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(failed(&e)),
    }
}

/// The outcome of a delete: gone, never there, or no keychain here at all (nothing can be kept in
/// one that isn't there); else why it stays.
fn removed(answer: keyring::Result<()>) -> Result<()> {
    match answer {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) if no_keychain(&e) => Ok(()),
        Err(e) => Err(failed(&e)),
    }
}

/// What the Secret Service backend's error says when this computer has no keychain at all: no
/// provider answers on the session bus (`ServiceUnknown`), or there is no session bus. A locked
/// keychain is another error (`NoStorageAccess`), and so is any other failure.
const NO_KEYCHAIN: [&str; 3] = ["org.freedesktop.DBus.Error.ServiceUnknown", "Unable to autolaunch a dbus-daemon", "No DBus session"];

/// Whether `e` says there is no keychain here at all (Linux without a Secret Service provider).
fn no_keychain(e: &keyring::Error) -> bool {
    let keyring::Error::PlatformFailure(cause) = e else { return false };
    let said = format!("{cause} {cause:?}");
    NO_KEYCHAIN.iter().any(|m| said.contains(m))
}

/// The keychain failing is the common Linux case: no Secret Service (GNOME Keyring, KWallet)
/// running, or it is locked. Says what to do; the raw error stays in parentheses for support.
fn failed(e: &keyring::Error) -> Error {
    Error::Invalid(format!(
        "Cyber CTF couldn't use the system keychain. On Linux, start and unlock a keyring (GNOME Keyring or KWallet), then try again. ({e})"
    ))
}

/// An in-memory keychain for the unit tests, per test thread. While a test keeps [`Keychain`],
/// the keychain calls made on its thread go to it (never to the system's), and secrets stored on
/// this thread go to the keychain rather than to a file ([`bypassed`] is false here). It can
/// refuse, as a locked keychain does.
#[cfg(test)]
pub mod fake {
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::sync::Once;

    use keyring::credential::{Credential, CredentialApi, CredentialBuilderApi};

    /// How the fake keychain answers.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Answers {
        /// As a keychain that works.
        Normally,
        /// Every read, write and delete refused, as a locked keychain refuses them.
        Locked,
        /// Deletes refused, the rest answered.
        DeletesRefused,
        /// Reads of a value's pieces (`name.<i>`) refused, the rest answered.
        PiecesLocked,
        /// No entry can even be named (the platform store won't open).
        Unavailable,
    }

    /// This thread's fake keychain: its entries and how it answers.
    struct State {
        entries: BTreeMap<String, String>,
        answers: Answers,
    }

    thread_local! {
        static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    }

    /// The fake keychain of this test thread, empty and working at first; gone when dropped.
    pub struct Keychain;

    impl Keychain {
        /// Installs an empty fake keychain on this test thread.
        pub fn install() -> Self {
            static BUILDER: Once = Once::new();
            BUILDER.call_once(|| keyring::set_default_credential_builder(Box::new(Builder)));
            STATE.with(|s| *s.borrow_mut() = Some(State { entries: BTreeMap::new(), answers: Answers::Normally }));
            Self
        }

        /// Answers as `answers` says from now on.
        #[expect(clippy::unused_self, reason = "a method of the installed keychain, so a test can only call it while it has one")]
        pub fn answer(&self, answers: Answers) {
            STATE.with(|s| s.borrow_mut().as_mut().map(|s| s.answers = answers));
        }

        /// The entries kept, by name.
        #[expect(clippy::unused_self, reason = "a method of the installed keychain, so a test can only call it while it has one")]
        pub fn entries(&self) -> BTreeMap<String, String> {
            STATE.with(|s| s.borrow().as_ref().map(|s| s.entries.clone()).unwrap_or_default())
        }
    }

    impl Drop for Keychain {
        fn drop(&mut self) {
            STATE.with(|s| *s.borrow_mut() = None);
        }
    }

    /// Whether this thread has a fake keychain.
    pub(super) fn installed() -> bool {
        STATE.with(|s| s.borrow().is_some())
    }

    /// Runs `f` on this thread's keychain state, or refuses where there is none (another
    /// thread's call never reaches the system's keychain from a test).
    fn with<T>(f: impl FnOnce(&mut State) -> keyring::Result<T>) -> keyring::Result<T> {
        STATE.with(|s| match s.borrow_mut().as_mut() {
            Some(state) => f(state),
            None => Err(keyring::Error::NoStorageAccess("no fake keychain on this thread".into())),
        })
    }

    /// Refuses as a locked keychain does.
    fn locked() -> keyring::Error {
        keyring::Error::NoStorageAccess("the keychain is locked".into())
    }

    /// Makes the fake entries.
    #[derive(Debug)]
    struct Builder;

    impl CredentialBuilderApi for Builder {
        fn build(&self, _: Option<&str>, _: &str, user: &str) -> keyring::Result<Box<Credential>> {
            with(|state| match state.answers {
                Answers::Unavailable => Err(keyring::Error::PlatformFailure("the keychain can't be opened".into())),
                _ => Ok(Box::new(Entry(user.to_string())) as Box<Credential>),
            })
        }

        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    /// One fake entry, by name.
    #[derive(Debug)]
    struct Entry(String);

    impl CredentialApi for Entry {
        fn set_secret(&self, secret: &[u8]) -> keyring::Result<()> {
            with(|state| {
                if state.answers == Answers::Locked {
                    return Err(locked());
                }
                state.entries.insert(self.0.clone(), String::from_utf8_lossy(secret).into_owned());
                Ok(())
            })
        }

        fn get_secret(&self) -> keyring::Result<Vec<u8>> {
            with(|state| match state.answers {
                Answers::Locked => Err(locked()),
                Answers::PiecesLocked if self.0.contains('.') => Err(locked()),
                _ => state.entries.get(&self.0).map(|v| v.clone().into_bytes()).ok_or(keyring::Error::NoEntry),
            })
        }

        fn delete_credential(&self) -> keyring::Result<()> {
            with(|state| match state.answers {
                Answers::Locked | Answers::DeletesRefused => Err(locked()),
                _ => state.entries.remove(&self.0).map(|_| ()).ok_or(keyring::Error::NoEntry),
            })
        }

        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    #[test]
    fn the_fake_is_this_threads_only_and_says_what_it_is() {
        let _keychain = Keychain::install();
        let elsewhere = std::thread::spawn(|| super::get("key")).join().unwrap();
        assert!(elsewhere.unwrap_err().to_string().contains("no fake keychain on this thread"), "another thread reached a keychain");
        assert!(Builder.as_any().is::<Builder>());
        assert!(Entry("key".into()).as_any().is::<Entry>());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_missing_entry_reads_as_none_and_a_failure_says_what_to_do() {
        assert_eq!(read(Ok("pw".into())).unwrap().as_deref(), Some("pw"));
        assert_eq!(read(Err(keyring::Error::NoEntry)).unwrap(), None);
        let locked = read(Err(keyring::Error::NoStorageAccess("the keychain is locked".into()))).unwrap_err().to_string();
        // Regression: the servers' secrets said "keychain: …" alone; only the session's store
        // said how to unlock a keyring.
        assert!(locked.contains("On Linux, start and unlock a keyring") && locked.ends_with("the keychain is locked)"), "{locked}");
        assert!(removed(Ok(())).is_ok() && removed(Err(keyring::Error::NoEntry)).is_ok());
        let refused = removed(Err(keyring::Error::PlatformFailure("the keychain is locked".into()))).unwrap_err();
        assert!(refused.to_string().contains("the keychain is locked"), "{refused}");
    }

    #[test]
    fn deleting_where_there_is_no_keychain_at_all_is_done_and_a_locked_one_says_why() {
        // Linux without a Secret Service provider, or without a session bus: nothing can be kept,
        // so nothing is left to delete.
        for missing in [
            "Unexpected Error: Dbus(D-Bus error: The name org.freedesktop.secrets was not provided by any .service files (org.freedesktop.DBus.Error.ServiceUnknown))",
            "Unexpected Error: Dbus(D-Bus error: Unable to autolaunch a dbus-daemon without a $DISPLAY for X11 (org.freedesktop.DBus.Error.NotSupported))",
            "No DBus session or Secret Service provider found",
        ] {
            assert!(removed(Err(keyring::Error::PlatformFailure(missing.into()))).is_ok(), "{missing}");
        }
        // A keychain that is there and refuses: why, never "deleted".
        assert!(removed(Err(keyring::Error::NoStorageAccess("Secret Service: object locked".into()))).is_err());
        assert!(removed(Err(keyring::Error::PlatformFailure("Unexpected Error: Parse".into()))).is_err());
        // Only a delete reads it so: a read from no keychain still fails, never reads as none.
        let read_missing = read(Err(keyring::Error::PlatformFailure("org.freedesktop.DBus.Error.ServiceUnknown".into())));
        assert!(read_missing.is_err());
    }

    #[test]
    fn a_value_is_kept_read_and_deleted_whole_however_long() {
        let keychain = fake::Keychain::install();
        assert!(!bypassed(), "a test with a keychain keeps its secrets there");
        assert_eq!(get("token").unwrap(), None);
        set("token", "t1").unwrap();
        assert_eq!(get("token").unwrap().as_deref(), Some("t1"));
        delete("token").unwrap();
        delete("token").unwrap();
        assert_eq!(get("token").unwrap(), None, "deleted, and deleting again is done");
        // Where one entry holds 4 units: a 10-unit value is a head and 3 pieces.
        set_whole_in("key", "0123456789", 4).unwrap();
        assert_eq!(keychain.entries().len(), 4);
        assert_eq!(get_whole("key").unwrap().as_deref(), Some("0123456789"));
        // A shorter value replaces it: the pieces of the longer one are removed.
        set_whole_in("key", "01234", 4).unwrap();
        assert_eq!(keychain.entries().keys().collect::<Vec<_>>(), ["key", "key.1", "key.2"]);
        assert_eq!(get_whole("key").unwrap().as_deref(), Some("01234"));
        assert!(set_whole_in("key", &"x".repeat(pieces::MAX_CHUNKS * 4 + 1), 4).is_err(), "too long: refused at save");
        delete_whole_in("key", 4).unwrap();
        assert!(keychain.entries().is_empty());
        // Where an entry holds any value: one entry, nothing to split or delete beyond it.
        set_whole("whole", "0123456789").unwrap();
        assert_eq!(get_whole("whole").unwrap().as_deref(), Some("0123456789"));
        delete_whole("whole").unwrap();
        assert_eq!(get_whole("whole").unwrap(), None);
    }

    #[test]
    fn a_locked_or_missing_keychain_says_why_and_a_piece_gone_reads_as_nothing_kept() {
        let keychain = fake::Keychain::install();
        set_whole_in("key", "0123456789", 4).unwrap();
        delete("key.2").unwrap();
        assert_eq!(get_whole("key").unwrap(), None, "a piece is gone: nothing kept, never part of it");
        keychain.answer(fake::Answers::Locked);
        assert!(get("key").unwrap_err().to_string().contains("the keychain is locked"));
        assert!(get_whole("key").is_err());
        assert!(set("key", "v").is_err());
        assert!(delete_whole("key").is_err());
        set_whole_in("key", "0123456789", 4).unwrap_err();
        keychain.answer(fake::Answers::Normally);
        set_whole_in("key", "0123456789", 4).unwrap();
        keychain.answer(fake::Answers::PiecesLocked);
        assert!(get_whole("key").unwrap_err().to_string().contains("the keychain is locked"), "a piece unreadable: why, never part of it");
        keychain.answer(fake::Answers::DeletesRefused);
        assert!(delete_pieces("key", 1, 4).is_err(), "a piece that stays: why");
        keychain.answer(fake::Answers::Unavailable);
        assert!(get("key").unwrap_err().to_string().contains("the keychain can't be opened"));
        assert!(delete_pieces("key", 1, 4).is_err());
    }
}
