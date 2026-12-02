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
/// of a secret asks. A unit test that keeps a secret in a keychain hands its store a fake one
/// (`fake`).
pub fn bypassed() -> bool {
    cfg!(debug_assertions) || cfg!(test) || crate::platform::test_root::root().is_some()
}

/// Names an entry of a keychain.
type Entries = dyn Fn(&str) -> keyring::Result<keyring::Entry> + Send + Sync;

/// A keychain: the system's ([`Keychain::system`]), or a unit test's fake (`fake::Keychain`),
/// handed to what keeps a secret in it rather than set for the whole process. Every clone is the
/// same keychain.
#[derive(Clone)]
pub struct Keychain {
    entries: std::sync::Arc<Entries>,
    /// The most one entry holds, in UTF-16 units ([`pieces::UNITS`] on this system).
    units: usize,
}

impl std::fmt::Debug for Keychain {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Keychain").finish_non_exhaustive()
    }
}

/// How many times a value whose pieces went while it was read is read again (see
/// [`Keychain::get_whole`]): each needs a whole save to land in the middle of a read.
const REREADS: usize = 3;

impl Keychain {
    /// The system's keychain, its entries under the app's service.
    pub fn system() -> Keychain {
        Keychain { entries: std::sync::Arc::new(|name: &str| keyring::Entry::new(KEYCHAIN_SERVICE, name)), units: pieces::UNITS }
    }

    fn entry(&self, name: &str) -> Result<keyring::Entry> {
        (self.entries)(name).map_err(|e| failed(&e))
    }

    /// The value kept under `name`; none when there is no such entry.
    pub fn get(&self, name: &str) -> Result<Option<String>> {
        read(self.entry(name)?.get_password())
    }

    /// Keeps `value` under `name`.
    pub fn set(&self, name: &str, value: &str) -> Result<()> {
        self.entry(name)?.set_password(value).map_err(|e| failed(&e))
    }

    /// Deletes the entry `name`; one that isn't there, or no keychain here at all, is deleted already.
    pub fn delete(&self, name: &str) -> Result<()> {
        removed(self.entry(name)?.delete_credential())
    }

    /// Whether [`Keychain::set_whole`] can keep `value`: it takes no more pieces than are read back.
    pub fn fits(&self, value: &str) -> bool {
        pieces::split(value, self.units, "").is_some()
    }

    /// The value kept under `name` however long it is: one entry, or on Windows the pieces
    /// [`Keychain::set_whole`] split it across ([`pieces`]). None when there is none, or when a
    /// piece it names is gone (a save cut short): read as nothing kept, never as part of a value.
    ///
    /// A save replacing the value while it is read (another process's: the app and its command
    /// line share the keychain) removes the pieces this read was on: the head is read again, and
    /// when it names other pieces now, so are they. A reader never takes that for "nothing kept",
    /// nor joins pieces of two values.
    pub fn get_whole(&self, name: &str) -> Result<Option<String>> {
        let Some(mut head) = self.get(name)? else { return Ok(None) };
        for _ in 0..=REREADS {
            if let Some(value) = self.joined(name, &head)? {
                return Ok(Some(value));
            }
            match self.get(name)? {
                Some(now) if now != head => head = now,
                _ => return Ok(None),
            }
        }
        Err(Error::Invalid(format!("{name} in the system keychain kept changing while it was read. Try again.")))
    }

    /// The value `head` holds, its pieces read when it names some; none when one is gone.
    fn joined(&self, name: &str, head: &str) -> Result<Option<String>> {
        let generation = match pieces::head(head) {
            pieces::Head::Split { generation, .. } => generation.map(str::to_owned),
            pieces::Head::Whole | pieces::Head::Garbled => None,
        };
        let mut failed = None;
        let value = pieces::join(head.to_owned(), |i| {
            self.get(&pieces::name(name, generation.as_deref(), i)).unwrap_or_else(|e| {
                failed.get_or_insert(e);
                None
            })
        });
        failed.map_or(Ok(value), Err)
    }

    /// Keeps `value` under `name`, split where one entry can't hold it (Windows, [`pieces`]) across
    /// pieces of a generation of their own (`name.<generation>.<i>`), written before the head that
    /// names them: until the head is written, every reader finds the value before, whole; after,
    /// the new one. A save cut short leaves the value before as it was. The pieces of the value
    /// before are removed last (one that stays is logged: the value is kept all the same).
    ///
    /// Where an entry holds any value this is one write: nothing is read or removed.
    ///
    /// # Errors
    ///
    /// The keychain refused, or `value` is longer than [`pieces::MAX_CHUNKS`] pieces hold.
    pub fn set_whole(&self, name: &str, value: &str) -> Result<()> {
        if self.units == usize::MAX {
            return self.set(name, value);
        }
        let generation = crate::platform::random_hex(4);
        let (head, parts) =
            pieces::split(value, self.units, &generation).ok_or_else(|| Error::Invalid(format!("{name} is too large to keep in the system keychain")))?;
        let before = self.get(name)?;
        let piece = |i: usize| pieces::name(name, Some(&generation), i);
        let written = parts.iter().enumerate().try_for_each(|(i, part)| self.set(&piece(i + 1), part)).and_then(|()| self.set(name, &head));
        if let Err(e) = written {
            // No head names these pieces: removed as far as the keychain lets them go.
            for i in 1..=parts.len() {
                let _ = self.delete(&piece(i));
            }
            return Err(e);
        }
        if let Some(Err(e)) = before.map(|before| self.delete_pieces(name, &before)) {
            log::warn!("{name} is saved, but a piece of the one before stays in the keychain: {e}");
        }
        Ok(())
    }

    /// Deletes what [`Keychain::set_whole`] kept under `name`: the head first (without it no piece
    /// is read), then the pieces it named, where a system splits values. One that isn't there is
    /// deleted already.
    pub fn delete_whole(&self, name: &str) -> Result<()> {
        // What the head names is read before it goes; where values are never split, nothing is.
        let before = if self.units == usize::MAX { None } else { self.get(name).ok().flatten() };
        self.delete(name)?;
        before.map_or(Ok(()), |before| self.delete_pieces(name, &before))
    }

    /// Deletes the pieces the head `head` of `name` names, every one tried; the first failure. A
    /// head of an earlier version (pieces `name.<i>`, of no generation) has them deleted up to the
    /// first that isn't there, with any a longer value before left.
    fn delete_pieces(&self, name: &str, head: &str) -> Result<()> {
        let pieces::Head::Split { count, generation } = pieces::head(head) else { return Ok(()) };
        let mut outcome = Ok(());
        for i in 1..=pieces::MAX_CHUNKS {
            let gone = self.entry(&pieces::name(name, generation, i)).and_then(|entry| match entry.delete_credential() {
                Err(keyring::Error::NoEntry) => Ok(false),
                answer => removed(answer).map(|()| true),
            });
            // A generation's pieces are the `count` its head names. An earlier version's end at the
            // first that isn't there (or, the keychain refusing, at the count).
            let last = match generation {
                Some(_) => i >= count,
                None => matches!(gone, Ok(false)) || (gone.is_err() && i >= count),
            };
            outcome = outcome.and(gone.map(drop));
            if last {
                break;
            }
        }
        outcome
    }
}

/// A value too long for one keychain entry, split across several. Only Windows caps an entry:
/// the Credential Manager holds at most 2560 bytes (1280 UTF-16 units) in a credential, and a
/// longer value (a session's tokens, a launch's) failed to save, so it was never kept. Elsewhere a
/// value is one entry, so reading it is one keychain access, and one unlock prompt where the
/// keychain asks (macOS asks once per entry for a build it doesn't know).
///
/// A split value is a head entry, `cyberctf-chunks:<count>:<generation>`, and its pieces,
/// `name.<generation>.1`…: each save writes a generation of its own, so the pieces a head names
/// are never written again (see [`super::Keychain::set_whole`]). An earlier version wrote
/// `cyberctf-chunks:<count>` and `name.1`…, over the pieces before: still read.
pub mod pieces {
    /// The most a Windows keychain entry holds here, in UTF-16 units (under the 1280 it takes).
    pub const WINDOWS_CHUNK_UNITS: usize = 1200;
    /// The most a keychain entry holds on this system: only Windows caps it.
    pub const UNITS: usize = if cfg!(windows) { WINDOWS_CHUNK_UNITS } else { usize::MAX };
    /// At most this many pieces. A longer value is refused at save, never half-saved.
    pub const MAX_CHUNKS: usize = 32;
    /// How a head that names its pieces begins: `cyberctf-chunks:<count>[:<generation>]`.
    pub const CHUNKS_PREFIX: &str = "cyberctf-chunks:";

    /// What a head entry is.
    #[derive(Debug, PartialEq, Eq)]
    pub enum Head<'a> {
        /// The value itself.
        Whole,
        /// The value's pieces: how many, and their generation (none: an earlier version's).
        Split {
            /// How many pieces.
            count: usize,
            /// What their entries are named after (none: an earlier version's, `name.<i>`).
            generation: Option<&'a str>,
        },
        /// It names pieces, but no count or generation that is one.
        Garbled,
    }

    /// What the head entry `head` is.
    pub fn head(head: &str) -> Head<'_> {
        let Some(named) = head.strip_prefix(CHUNKS_PREFIX) else { return Head::Whole };
        let (count, generation) = named.split_once(':').map_or((named, None), |(count, generation)| (count, Some(generation)));
        let well_named = generation.is_none_or(|g| !g.is_empty() && g.bytes().all(|b| b.is_ascii_alphanumeric()));
        match count.parse().ok().filter(|n| (1..=MAX_CHUNKS).contains(n)) {
            Some(count) if well_named => Head::Split { count, generation },
            _ => Head::Garbled,
        }
    }

    /// The entry of `name`'s piece `i` (1-based) of `generation` (none: an earlier version's).
    pub fn name(name: &str, generation: Option<&str>, i: usize) -> String {
        generation.map_or_else(|| format!("{name}.{i}"), |generation| format!("{name}.{generation}.{i}"))
    }

    /// What goes in the head entry and, for a value longer than `max_units` UTF-16 units, the
    /// pieces of `generation` (none when it fits one entry). None when it takes more than
    /// [`MAX_CHUNKS`] pieces. A character is never cut: a credential holding half a surrogate pair
    /// isn't a valid string on Windows.
    pub fn split(raw: &str, max_units: usize, generation: &str) -> Option<(String, Vec<String>)> {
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
        (parts.len() <= MAX_CHUNKS).then(|| (format!("{CHUNKS_PREFIX}{}:{generation}", parts.len()), parts))
    }

    /// The value a head entry holds, reading its pieces with `piece(i)` (1-based) when it was
    /// split. None when a piece is missing, or the head names a count that isn't one.
    pub fn join(text: String, mut piece: impl FnMut(usize) -> Option<String>) -> Option<String> {
        match head(&text) {
            Head::Whole => Some(text),
            Head::Split { count, .. } => (1..=count).map(&mut piece).collect(),
            Head::Garbled => None,
        }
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

/// An in-memory keychain for the unit tests: a test makes one ([`Keychain::new`]) and hands its
/// [`keychain`](Keychain::keychain) to the code under test, which never reaches the system's. It
/// can refuse, as a locked keychain does.
#[cfg(test)]
pub mod fake {
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex, PoisonError};

    use keyring::credential::CredentialApi;

    /// How the fake keychain answers.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Answers {
        /// As a keychain that works.
        Normally,
        /// Every read, write and delete refused, as a locked keychain refuses them.
        Locked,
        /// Writes and deletes refused, reads answered: a keychain that locked since it was read.
        WritesRefused,
        /// Deletes refused, the rest answered.
        DeletesRefused,
        /// Reads of a value's pieces (`name.<i>`) refused, the rest answered.
        PiecesLocked,
        /// Writes of a value's head (a name without a `.`) refused, the rest answered: a save cut
        /// short after its pieces.
        HeadWritesRefused,
        /// No entry can even be named (the platform store won't open).
        Unavailable,
    }

    /// The fake keychain's entries and how it answers.
    #[derive(Debug)]
    struct State {
        entries: BTreeMap<String, String>,
        answers: Answers,
        /// How many reads, writes and deletes it took (refused ones too).
        calls: usize,
        /// What happens once, right before the next read of an entry whose name ends so.
        before_read: Option<(String, Interruption)>,
    }

    /// Something else using the keychain in the middle of the code under test (another process's
    /// save, say).
    struct Interruption(Box<dyn FnOnce() + Send>);

    impl std::fmt::Debug for Interruption {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("Interruption")
        }
    }

    /// A fake keychain, empty and working at first. Every clone is the same keychain.
    #[derive(Clone, Debug)]
    pub struct Keychain(Arc<Mutex<State>>);

    impl Keychain {
        /// An empty fake keychain that works.
        pub fn new() -> Self {
            Self(Arc::new(Mutex::new(State { entries: BTreeMap::new(), answers: Answers::Normally, calls: 0, before_read: None })))
        }

        /// It, as the keychain the code under test keeps its secrets in, an entry holding what this
        /// system's does.
        pub fn keychain(&self) -> super::Keychain {
            self.keychain_holding(super::pieces::UNITS)
        }

        /// [`Keychain::keychain`], an entry holding at most `units` UTF-16 units (Windows':
        /// `pieces::WINDOWS_CHUNK_UNITS`), so a longer value is split on any system.
        pub fn keychain_holding(&self, units: usize) -> super::Keychain {
            let state = Arc::clone(&self.0);
            let entries = move |name: &str| {
                if lock(&state).answers == Answers::Unavailable {
                    return Err(keyring::Error::PlatformFailure("the keychain can't be opened".into()));
                }
                Ok(keyring::Entry::new_with_credential(Box::new(Entry { state: Arc::clone(&state), name: name.to_string() })))
            };
            super::Keychain { entries: Arc::new(entries), units }
        }

        /// It answers as `answers` says from now on.
        pub fn answer(&self, answers: Answers) {
            lock(&self.0).answers = answers;
        }

        /// The entries it keeps, by name.
        pub fn entries(&self) -> BTreeMap<String, String> {
            lock(&self.0).entries.clone()
        }

        /// How many reads, writes and deletes it took since the last call of this.
        pub fn take_calls(&self) -> usize {
            std::mem::take(&mut lock(&self.0).calls)
        }

        /// Runs `then` once, right before the next read of an entry whose name ends with
        /// `name_end`: what another user of the keychain does in the middle of a read.
        pub fn before_read_of(&self, name_end: &str, then: impl FnOnce() + Send + 'static) {
            lock(&self.0).before_read = Some((name_end.to_owned(), Interruption(Box::new(then))));
        }
    }

    fn lock(state: &Mutex<State>) -> std::sync::MutexGuard<'_, State> {
        state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Refuses as a locked keychain does.
    fn locked() -> keyring::Error {
        keyring::Error::NoStorageAccess("the keychain is locked".into())
    }

    /// One fake entry, by name.
    #[derive(Debug)]
    struct Entry {
        state: Arc<Mutex<State>>,
        name: String,
    }

    impl CredentialApi for Entry {
        fn set_secret(&self, secret: &[u8]) -> keyring::Result<()> {
            let mut state = lock(&self.state);
            state.calls += 1;
            let head_refused = state.answers == Answers::HeadWritesRefused && !self.name.contains('.');
            if matches!(state.answers, Answers::Locked | Answers::WritesRefused) || head_refused {
                return Err(locked());
            }
            state.entries.insert(self.name.clone(), String::from_utf8_lossy(secret).into_owned());
            Ok(())
        }

        fn get_secret(&self) -> keyring::Result<Vec<u8>> {
            let interruption = {
                let mut state = lock(&self.state);
                let due = state.before_read.as_ref().is_some_and(|(name_end, _)| self.name.ends_with(name_end.as_str()));
                if due { state.before_read.take() } else { None }
            };
            // Run with the keychain free: it uses it.
            if let Some((_, Interruption(run))) = interruption {
                run();
            }
            let mut state = lock(&self.state);
            state.calls += 1;
            match state.answers {
                Answers::Locked => Err(locked()),
                Answers::PiecesLocked if self.name.contains('.') => Err(locked()),
                _ => state.entries.get(&self.name).map(|v| v.clone().into_bytes()).ok_or(keyring::Error::NoEntry),
            }
        }

        fn delete_credential(&self) -> keyring::Result<()> {
            let mut state = lock(&self.state);
            state.calls += 1;
            match state.answers {
                Answers::Locked | Answers::WritesRefused | Answers::DeletesRefused => Err(locked()),
                _ => state.entries.remove(&self.name).map(|_| ()).ok_or(keyring::Error::NoEntry),
            }
        }

        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    #[test]
    fn a_fake_keeps_its_own_entries_and_says_what_it_is() {
        let (one, other) = (Keychain::new(), Keychain::new());
        one.keychain().set("key", "v").unwrap();
        assert_eq!(other.keychain().get("key").unwrap(), None, "another fake's entry");
        assert_eq!(one.clone().keychain().get("key").unwrap().as_deref(), Some("v"), "a clone is the same keychain");
        assert!(format!("{:?}", one.keychain()).starts_with("Keychain"));
        let entry = Entry { state: Arc::clone(&one.0), name: "key".into() };
        assert!(entry.as_any().is::<Entry>());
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

    /// A fake keychain, and it as one whose entries hold 4 units: a 10-unit value is a head and 3
    /// pieces.
    fn small() -> (fake::Keychain, Keychain) {
        let fake = fake::Keychain::new();
        let k = fake.keychain_holding(4);
        (fake, k)
    }

    /// The generation the head of `name` names.
    fn generation(fake: &fake::Keychain, name: &str) -> String {
        match pieces::head(&fake.entries()[name]) {
            pieces::Head::Split { generation: Some(g), .. } => g.to_owned(),
            other => panic!("{name} isn't split: {other:?}"),
        }
    }

    #[test]
    fn a_value_is_kept_read_and_deleted_whole_however_long() {
        let (fake, k) = small();
        assert_eq!(k.get("token").unwrap(), None);
        k.set("token", "t1").unwrap();
        assert_eq!(k.get("token").unwrap().as_deref(), Some("t1"));
        k.delete("token").unwrap();
        k.delete("token").unwrap();
        assert_eq!(k.get("token").unwrap(), None, "deleted, and deleting again is done");
        k.set_whole("key", "0123456789").unwrap();
        assert_eq!(fake.entries().len(), 4);
        let first = generation(&fake, "key");
        assert_eq!(fake.entries()[&format!("key.{first}.3")], "89");
        assert_eq!(k.get_whole("key").unwrap().as_deref(), Some("0123456789"));
        // A shorter value replaces it, in pieces of its own: those of the longer one are removed.
        k.set_whole("key", "01234").unwrap();
        let second = generation(&fake, "key");
        assert_ne!(first, second);
        assert_eq!(fake.entries().keys().cloned().collect::<Vec<_>>(), ["key".to_owned(), format!("key.{second}.1"), format!("key.{second}.2")]);
        assert_eq!(k.get_whole("key").unwrap().as_deref(), Some("01234"));
    }

    #[test]
    fn a_value_too_long_is_refused_whole_and_one_of_one_entry_keeps_no_piece() {
        let (fake, k) = small();
        k.set_whole("key", "01234").unwrap();
        assert!(k.fits(&"x".repeat(pieces::MAX_CHUNKS * 4)) && !k.fits(&"x".repeat(pieces::MAX_CHUNKS * 4 + 1)));
        assert!(k.set_whole("key", &"x".repeat(pieces::MAX_CHUNKS * 4 + 1)).is_err(), "too long: refused at save");
        assert_eq!(k.get_whole("key").unwrap().as_deref(), Some("01234"), "and the value before is kept");
        // One entry again: no piece stays.
        k.set_whole("key", "0123").unwrap();
        assert_eq!(fake.entries().keys().collect::<Vec<_>>(), ["key"]);
        k.set_whole("key", "0123456789").unwrap();
        k.delete_whole("key").unwrap();
        assert!(fake.entries().is_empty());
        // Where an entry holds any value: one entry, nothing to split or delete beyond it.
        let whole = fake.keychain_holding(usize::MAX);
        whole.set_whole("whole", "0123456789").unwrap();
        assert_eq!(whole.get_whole("whole").unwrap().as_deref(), Some("0123456789"));
        whole.delete_whole("whole").unwrap();
        assert_eq!(whole.get_whole("whole").unwrap(), None);
    }

    /// Regression (#113): keeping or forgetting a value deleted 32 pieces that were never there,
    /// on every system: 31 needless keychain round trips at each hourly refresh of the session.
    #[test]
    fn a_value_of_one_entry_is_kept_and_forgotten_in_one_call_where_values_are_never_split() {
        let fake = fake::Keychain::new();
        let k = fake.keychain_holding(usize::MAX);
        k.set_whole("session", "a session").unwrap();
        assert_eq!(fake.take_calls(), 1, "kept: one write");
        assert_eq!(k.get_whole("session").unwrap().as_deref(), Some("a session"));
        assert_eq!(fake.take_calls(), 1, "read: one read");
        k.delete_whole("session").unwrap();
        assert_eq!(fake.take_calls(), 1, "forgotten: one delete");
        // Where they are split (Windows): the head read for what it names, and nothing beyond it.
        let (fake, k) = small();
        k.set_whole("key", "0123456789").unwrap();
        assert_eq!(fake.take_calls(), 5, "the head before read, three pieces and the head written");
        k.set_whole("key", "01234").unwrap();
        assert_eq!(fake.take_calls(), 7, "the head before read, two pieces and the head written, the three pieces before deleted");
        k.delete_whole("key").unwrap();
        assert_eq!(fake.take_calls(), 4, "the head read and deleted, its two pieces deleted");
    }

    /// Regression (#113): a save wrote its pieces over the ones before, then the head. Cut short
    /// between the two, it left the head naming pieces of two values: read as nothing kept, for
    /// good.
    #[test]
    fn a_save_cut_short_leaves_the_value_before_whole() {
        let (fake, k) = small();
        k.set_whole("key", "0123456789").unwrap();
        let before = fake.entries();
        fake.answer(fake::Answers::HeadWritesRefused);
        assert!(k.set_whole("key", "abcdefghij").is_err());
        assert_eq!(k.get_whole("key").unwrap().as_deref(), Some("0123456789"));
        assert_eq!(fake.entries(), before, "and the pieces no head names are removed");
        // Its pieces can't even be removed: the value before is whole all the same.
        fake.answer(fake::Answers::Normally);
        k.set_whole("key", "0123456789").unwrap();
        fake.answer(fake::Answers::WritesRefused);
        assert!(k.set_whole("key", "abcdefghij").is_err());
        assert_eq!(k.get_whole("key").unwrap().as_deref(), Some("0123456789"));
    }

    /// Regression (#113): a reader took no lock, and a save replaced the pieces in place: a read
    /// in the middle of a save joined pieces of two values (no value, so "signed out"), and one
    /// whose pieces were removed under it found nothing kept.
    #[test]
    fn a_value_replaced_while_it_is_read_is_read_whole() {
        let (fake, k) = small();
        k.set_whole("key", "0123456789").unwrap();
        let other = k.clone();
        fake.before_read_of(".2", move || other.set_whole("key", "abcdefghij").unwrap());
        assert_eq!(k.get_whole("key").unwrap().as_deref(), Some("abcdefghij"), "the head named other pieces by then: read again");
        // Replaced by a value of one entry, or deleted, under the read.
        let other = k.clone();
        fake.before_read_of(".3", move || other.set_whole("key", "abc").unwrap());
        assert_eq!(k.get_whole("key").unwrap().as_deref(), Some("abc"));
        k.set_whole("key", "0123456789").unwrap();
        let other = k.clone();
        fake.before_read_of(".1", move || other.delete_whole("key").unwrap());
        assert_eq!(k.get_whole("key").unwrap(), None);
    }

    #[test]
    fn a_value_an_earlier_version_split_is_read_replaced_and_deleted() {
        // `cyberctf-chunks:<count>` and `name.<i>`: what a launcher before generations wrote.
        let (fake, k) = small();
        let earlier = |fake: &fake::Keychain| {
            for (name, value) in [("key", "cyberctf-chunks:3"), ("key.1", "0123"), ("key.2", "4567"), ("key.3", "89")] {
                fake.keychain().set(name, value).unwrap();
            }
        };
        earlier(&fake);
        assert_eq!(k.get_whole("key").unwrap().as_deref(), Some("0123456789"));
        k.set_whole("key", "abcde").unwrap();
        assert_eq!(k.get_whole("key").unwrap().as_deref(), Some("abcde"));
        assert_eq!(fake.entries().len(), 3, "the earlier version's pieces are removed: {:?}", fake.entries().keys());
        k.delete_whole("key").unwrap();
        earlier(&fake);
        k.delete_whole("key").unwrap();
        assert!(fake.entries().is_empty());
    }

    #[test]
    fn a_head_says_what_it_names() {
        use pieces::{Head, head};
        assert_eq!(head(r#"{"access_token":"a"}"#), Head::Whole);
        assert_eq!(head("cyberctf-chunks:3"), Head::Split { count: 3, generation: None });
        assert_eq!(head("cyberctf-chunks:32:0a1b2c3d"), Head::Split { count: 32, generation: Some("0a1b2c3d") });
        // Counts and generations that aren't any: zero, too many, text, a bare prefix, a name
        // that would reach another entry.
        for garbled in ["cyberctf-chunks:0", "cyberctf-chunks:33", "cyberctf-chunks:two", "cyberctf-chunks:", "cyberctf-chunks:2:", "cyberctf-chunks:2:a.b"] {
            assert_eq!(head(garbled), Head::Garbled, "{garbled}");
            assert_eq!(pieces::join(garbled.into(), |_| Some("x".into())), None, "{garbled}");
        }
        assert_eq!(pieces::name("session", None, 2), "session.2");
        assert_eq!(pieces::name("session", Some("0a1b"), 2), "session.0a1b.2");
    }

    #[test]
    fn a_value_too_long_for_one_windows_credential_is_split_and_joined_back() {
        use pieces::{WINDOWS_CHUNK_UNITS, join, split};
        // Windows refuses a credential over 1280 UTF-16 units: a long session was never kept.
        let short = r#"{"access_token":"a"}"#;
        assert_eq!(split(short, WINDOWS_CHUNK_UNITS, "g").unwrap(), (short.to_string(), Vec::new()));
        assert_eq!(join(short.into(), |_| None).as_deref(), Some(short));
        let long = format!(r#"{{"access_token":"{}","name":"Zoë 🦀{}"}}"#, "x".repeat(3000), "é".repeat(700));
        let (head, parts) = split(&long, WINDOWS_CHUNK_UNITS, "g").unwrap();
        assert_eq!(head, format!("cyberctf-chunks:{}:g", parts.len()));
        assert!(parts.len() >= 3);
        assert!(parts.iter().all(|p| p.encode_utf16().count() <= WINDOWS_CHUNK_UNITS));
        assert_eq!(join(head.clone(), |i| parts.get(i - 1).cloned()).as_deref(), Some(long.as_str()));
        // A missing piece reads as no value, never as a cut one.
        assert_eq!(join(head, |i| (i != 2).then(|| parts[i - 1].clone())), None);
        // Only Windows splits: macOS asks once per keychain entry for a build it doesn't know.
        assert_eq!(split(&long, pieces::UNITS, "g").unwrap().1.len() >= 3, cfg!(windows), "split on Windows only");
    }

    #[test]
    fn a_value_is_split_at_exactly_what_a_credential_holds_and_never_inside_a_character() {
        use pieces::{MAX_CHUNKS, WINDOWS_CHUNK_UNITS, join, split};
        // Exactly one credential is kept whole, one unit more is split.
        let exact = "a".repeat(WINDOWS_CHUNK_UNITS);
        assert_eq!(split(&exact, WINDOWS_CHUNK_UNITS, "g").unwrap(), (exact.clone(), Vec::new()));
        let (head, parts) = split(&format!("{exact}b"), WINDOWS_CHUNK_UNITS, "g").unwrap();
        assert_eq!((head.as_str(), parts[0].len(), parts[1].as_str()), ("cyberctf-chunks:2:g", WINDOWS_CHUNK_UNITS, "b"));
        // A character of two UTF-16 units never straddles two pieces (half a surrogate pair isn't
        // a valid string on Windows): it moves whole to the next.
        let raw = format!("{}\u{1f980}b", "a".repeat(WINDOWS_CHUNK_UNITS - 1));
        let (head, parts) = split(&raw, WINDOWS_CHUNK_UNITS, "g").unwrap();
        assert_eq!((parts.len(), parts[0].encode_utf16().count()), (2, WINDOWS_CHUNK_UNITS - 1));
        assert!(parts[1].starts_with('\u{1f980}'));
        assert_eq!(join(head, |i| parts.get(i - 1).cloned()).as_deref(), Some(raw.as_str()));
        // More pieces than are read back: refused at save, never half-saved and read as nothing.
        assert_eq!(split(&"x".repeat(WINDOWS_CHUNK_UNITS * MAX_CHUNKS + 1), WINDOWS_CHUNK_UNITS, "g"), None);
        let fits = "y".repeat(WINDOWS_CHUNK_UNITS * MAX_CHUNKS);
        let (head, parts) = split(&fits, WINDOWS_CHUNK_UNITS, "g").unwrap();
        assert_eq!(parts.len(), MAX_CHUNKS);
        assert_eq!(join(head, |i| parts.get(i - 1).cloned()).as_deref(), Some(fits.as_str()));
    }

    #[test]
    fn a_locked_or_missing_keychain_says_why_and_a_piece_gone_reads_as_nothing_kept() {
        let (fake, k) = small();
        k.set_whole("key", "0123456789").unwrap();
        let piece = |fake: &fake::Keychain, i: usize| format!("key.{}.{i}", generation(fake, "key"));
        k.delete(&piece(&fake, 2)).unwrap();
        assert_eq!(k.get_whole("key").unwrap(), None, "a piece is gone: nothing kept, never part of it");
        fake.answer(fake::Answers::Locked);
        assert!(k.get("key").unwrap_err().to_string().contains("the keychain is locked"));
        assert!(k.get_whole("key").is_err());
        assert!(k.set("key", "v").is_err());
        assert!(k.delete_whole("key").is_err());
        k.set_whole("key", "0123456789").unwrap_err();
        fake.answer(fake::Answers::Normally);
        k.set_whole("key", "0123456789").unwrap();
        fake.answer(fake::Answers::PiecesLocked);
        assert!(k.get_whole("key").unwrap_err().to_string().contains("the keychain is locked"), "a piece unreadable: why, never part of it");
        // The pieces of the value before stay: said, and the new value is kept all the same.
        fake.answer(fake::Answers::DeletesRefused);
        crate::testing::logs::take_warnings();
        k.set_whole("key", "abcdefghij").unwrap();
        assert!(crate::testing::logs::take_warnings().iter().any(|w| w.contains("a piece of the one before stays in the keychain")));
        assert_eq!(k.get_whole("key").unwrap().as_deref(), Some("abcdefghij"));
        assert!(k.delete_whole("key").is_err(), "a value that stays: why");
        fake.answer(fake::Answers::WritesRefused);
        assert_eq!(k.get_whole("key").unwrap().as_deref(), Some("abcdefghij"), "read, though locked for writes");
        assert!(k.set("key", "v").is_err() && k.delete("key").is_err());
        fake.answer(fake::Answers::Unavailable);
        assert!(k.get("key").unwrap_err().to_string().contains("the keychain can't be opened"));
        assert!(k.delete_whole("key").is_err());
    }
}

#[cfg(test)]
mod proptests;
