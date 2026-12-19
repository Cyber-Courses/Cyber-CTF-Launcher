//! The player's settings and what the launcher remembers of this machine for them: the attack
//! box's options, where labs run here (the hypervisor, the Docker engine, the host ports, a
//! dual-form lab's VM form), the last self-tests and server VM tests, and when and where each lab
//! was last started, and how long its last start took there. One typed set ([`Settings`]), each setting with its default here and nowhere else,
//! kept in the launcher's store (`crate::store`, one key each), so the app, its command line and
//! its background work read the same values without a window. The webview reads them whole
//! (`settings_get`) and changes them one by one (`settings_change`).

use std::collections::BTreeMap;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::{Error, Result};
use crate::machine::system::docker::Engine;
use crate::platform::AppDirs;
use crate::runtime::placement::Placement;
use crate::runtime::providers::Provider;
use crate::store::{self, settings as kv};

/// How a container lab here gets its host ports.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum PortMode {
    /// Free ports, picked at each start: never a clash.
    Random,
    /// Each service on its own container port (`CTFd` on 8000): the start fails when one is taken.
    Default,
}

/// Where the attack box's shell opens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ShellTerminal {
    /// The app's own shell window.
    #[default]
    App,
    /// The system's terminal app.
    System,
}

/// The form a dual-form lab (containers or VMs) takes here, saved by "don't ask again".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum VmForm {
    /// One VM per machine of the lab.
    Vms,
}

/// How a test ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum TestResult {
    /// It passed.
    Ok,
    /// It failed.
    Fail,
}

/// A test's last run, as the Machine and Servers pages show it ("tested 2 days ago").
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TestRecord {
    /// How it ended.
    pub result: TestResult,
    /// When, in milliseconds since the Unix epoch (the webview's clock).
    pub at: u64,
    /// Why it failed: the failing step's detail; none for a test that passed.
    #[serde(default)]
    pub why: Option<String>,
}

/// Every setting, each at its value or its default.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// The attack box image the player chose; none follows the launcher's pinned default.
    pub attack_image: Option<String>,
    /// Start the attack box with each lab, wherever it runs (on by default).
    pub attack_auto: bool,
    /// A VM attack box gets Kali's desktop (off by default: a shell is enough).
    pub attack_desktop: bool,
    /// Where the attack box's shell opens (the app's own shell window by default).
    pub attack_shell: ShellTerminal,
    /// The attack box's CPUs, memory and a VM box's disk; each none keeps the box's own.
    pub attack_size: crate::runtime::attack_box::BoxSize,
    /// The hypervisor VM labs run on here; none picks one.
    pub vm_provider: Option<Provider>,
    /// A VM lab's start here asks which ready hypervisor to run on, each time (off by default).
    /// On, `vm_provider` is none: asking and a saved hypervisor are one choice, not two.
    pub vm_provider_ask: bool,
    /// The Docker engine a lab here runs on; none follows the current Docker context.
    pub docker_engine: Option<Engine>,
    /// How a container lab here gets its host ports; none asks at each start.
    pub port_mode: Option<PortMode>,
    /// A dual-form lab's form here; none asks.
    pub vm_form: Option<VmForm>,
    /// The last self-test of each kind (`docker`, `vm`) and of each engine or hypervisor
    /// (`docker.orbstack`, `vm.utm`).
    pub self_tests: BTreeMap<String, TestRecord>,
    /// The last VM test of each saved server, by its id.
    pub server_tests: BTreeMap<String, TestRecord>,
    /// When each lab was last started here, in milliseconds since the Unix epoch, by lab id.
    pub last_runs: BTreeMap<String, u64>,
    /// Where each lab was last started here, by lab id: the placement its launch was sent with,
    /// the player's own earlier choice, which starting it again with nothing newly picked repeats.
    pub last_places: BTreeMap<String, Placement>,
    /// How long each lab's last start that went through took here, in milliseconds, by lab id
    /// and then by the kind of place it ran (`docker`, `vms`, `server`, `cloud`): from the
    /// launch to the run up, as the runner said it. A start that failed or was cancelled keeps
    /// the one before.
    pub start_times: BTreeMap<String, BTreeMap<String, u64>>,
}

impl Default for Settings {
    /// The settings of a player who chose nothing.
    fn default() -> Settings {
        Settings {
            attack_image: None,
            attack_auto: true,
            attack_desktop: false,
            attack_shell: ShellTerminal::App,
            attack_size: crate::runtime::attack_box::BoxSize::default(),
            vm_provider: None,
            vm_provider_ask: false,
            docker_engine: None,
            port_mode: None,
            vm_form: None,
            self_tests: BTreeMap::new(),
            server_tests: BTreeMap::new(),
            last_runs: BTreeMap::new(),
            last_places: BTreeMap::new(),
            start_times: BTreeMap::new(),
        }
    }
}

/// One change to the settings. `null` (`None`) puts an optional setting back to its default.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "setting", content = "value", rename_all = "camelCase")]
pub enum Change {
    /// The attack box image; blank, the default or an earlier default follows the default.
    AttackImage(Option<String>),
    /// Start the attack box with each lab.
    AttackAuto(bool),
    /// A VM attack box gets Kali's desktop.
    AttackDesktop(bool),
    /// Where the attack box's shell opens.
    AttackShell(ShellTerminal),
    /// The attack box's size, for boxes added from now on: refused outside what a box may be
    /// given.
    AttackSize(crate::runtime::attack_box::BoxSize),
    /// The hypervisor VM labs run on here: one of this machine's, never a server or a cloud.
    VmProvider(Option<Provider>),
    /// Ask which hypervisor at each VM lab's start here. On, it forgets the saved hypervisor;
    /// saving a hypervisor (or Automatic) turns it off.
    VmProviderAsk(bool),
    /// The Docker engine a lab here runs on.
    DockerEngine(Option<Engine>),
    /// How a container lab here gets its host ports.
    PortMode(Option<PortMode>),
    /// A dual-form lab's form here.
    VmForm(Option<VmForm>),
    /// A self-test's last run, under its key (`docker`, `vm.utm`).
    SelfTest {
        /// The kind, or the kind and the engine or hypervisor.
        key: String,
        /// How and when it ended.
        record: TestRecord,
    },
    /// A saved server's last VM test.
    ServerTest {
        /// The server's id.
        host: String,
        /// How and when it ended.
        record: TestRecord,
    },
    /// When and where a lab was last started here; none forgets both, and its start times (the
    /// lab was removed).
    LastRun {
        /// The lab's id.
        lab: String,
        /// When, in milliseconds since the Unix epoch.
        at: Option<u64>,
        /// Where: the placement its launch was sent with; none keeps the one noted before (a
        /// resume brings the lab back where it was).
        place: Option<Placement>,
    },
    /// How long a lab's start that went through took, at the place it was sent to: kept for that
    /// kind of place, replacing the one before.
    StartTook {
        /// The lab's id.
        lab: String,
        /// Where: the placement its launch was sent with.
        place: Placement,
        /// From the launch to the run up, in milliseconds.
        ms: u64,
    },
}

/// Each setting's key in the store's `settings` table.
mod key {
    pub(super) const ATTACK_IMAGE: &str = "attack_box.image";
    pub(super) const ATTACK_AUTO: &str = "attack_box.auto";
    pub(super) const ATTACK_DESKTOP: &str = "attack_box.desktop";
    pub(super) const ATTACK_SHELL: &str = "attack_box.shell";
    pub(super) const ATTACK_SIZE: &str = "attack_box.size";
    pub(super) const VM_PROVIDER: &str = "labs.vm_provider";
    pub(super) const VM_PROVIDER_ASK: &str = "labs.vm_provider_ask";
    pub(super) const DOCKER_ENGINE: &str = "labs.docker_engine";
    pub(super) const PORT_MODE: &str = "labs.port_mode";
    pub(super) const VM_FORM: &str = "labs.vm_form";
    pub(super) const SELF_TESTS: &str = "self_tests";
    pub(super) const SERVER_TESTS: &str = "server_tests";
    pub(super) const LAST_RUNS: &str = "last_runs";
    pub(super) const LAST_PLACES: &str = "last_places";
    pub(super) const START_TIMES: &str = "start_times";
}

/// The settings kept in the store of `dirs`.
///
/// # Errors
///
/// The store can't be opened or read.
pub(crate) fn settings_get(dirs: &AppDirs) -> Result<Settings> {
    store::open(dirs)?.read(load)
}

/// Applies `changes` in order, all or none, and answers the settings after them.
///
/// # Errors
///
/// A change that isn't valid (a hypervisor that isn't this machine's), or the store can't be
/// written: nothing changed.
pub(crate) fn settings_change(dirs: &AppDirs, changes: &[Change]) -> Result<Settings> {
    store::open(dirs)?.write(|tx| {
        for change in changes {
            apply(tx, change)?;
        }
        load(tx)
    })
}

/// The settings `conn`'s store keeps. A value that isn't one (a newer build's, a hand edit) reads
/// as the default, logged, as the webview read its own storage.
pub(crate) fn load(conn: &Connection) -> Result<Settings> {
    let d = Settings::default();
    Ok(Settings {
        attack_image: lenient::<String>(conn, key::ATTACK_IMAGE)?.filter(|i| !follows_default(i)),
        attack_auto: lenient(conn, key::ATTACK_AUTO)?.unwrap_or(d.attack_auto),
        attack_desktop: lenient(conn, key::ATTACK_DESKTOP)?.unwrap_or(d.attack_desktop),
        attack_shell: lenient(conn, key::ATTACK_SHELL)?.unwrap_or(d.attack_shell),
        attack_size: lenient::<crate::runtime::attack_box::BoxSize>(conn, key::ATTACK_SIZE)?.filter(|s| s.checked().is_ok()).unwrap_or(d.attack_size),
        vm_provider: lenient::<Provider>(conn, key::VM_PROVIDER)?.filter(|p| !p.is_remote()),
        vm_provider_ask: lenient(conn, key::VM_PROVIDER_ASK)?.unwrap_or(d.vm_provider_ask),
        docker_engine: lenient(conn, key::DOCKER_ENGINE)?,
        port_mode: lenient(conn, key::PORT_MODE)?,
        vm_form: lenient(conn, key::VM_FORM)?,
        self_tests: lenient_map(conn, key::SELF_TESTS)?,
        server_tests: lenient_map(conn, key::SERVER_TESTS)?,
        last_runs: lenient_map(conn, key::LAST_RUNS)?,
        last_places: lenient_map(conn, key::LAST_PLACES)?,
        start_times: lenient_map(conn, key::START_TIMES)?,
    })
}

/// Setting `key` as a `T`; none when unset or when what is kept isn't a `T` (logged).
fn lenient<T: serde::de::DeserializeOwned>(conn: &Connection, key: &str) -> Result<Option<T>> {
    let Some(value) = kv::get::<serde_json::Value>(conn, key)? else { return Ok(None) };
    match serde_json::from_value(value) {
        Ok(v) => Ok(Some(v)),
        Err(e) => {
            log::warn!("the setting {key} isn't one this version reads, so it reads as its default: {e}");
            Ok(None)
        }
    }
}

/// The map setting `key`, entry by entry: an entry that isn't a `T` (a newer build's placement,
/// a hand edit) is left out (logged), the others read. Read whole, one such entry emptied the map.
fn lenient_map<T: serde::de::DeserializeOwned>(conn: &Connection, key: &str) -> Result<BTreeMap<String, T>> {
    let entries: BTreeMap<String, serde_json::Value> = lenient(conn, key)?.unwrap_or_default();
    Ok(entries
        .into_iter()
        .filter_map(|(entry, value)| match serde_json::from_value(value) {
            Ok(v) => Some((entry, v)),
            Err(e) => {
                log::warn!("the entry {entry} of the setting {key} isn't one this version reads, so it is left out: {e}");
                None
            }
        })
        .collect())
}

/// Applies one change in `conn`'s transaction.
fn apply(conn: &Connection, change: &Change) -> Result<()> {
    match change {
        Change::AttackImage(image) => {
            let image = image.as_deref().map(str::trim).filter(|i| !i.is_empty() && !follows_default(i));
            kv::set(conn, key::ATTACK_IMAGE, image.as_ref())
        }
        Change::AttackAuto(on) => kv::set(conn, key::ATTACK_AUTO, Some(on)),
        Change::AttackDesktop(on) => kv::set(conn, key::ATTACK_DESKTOP, Some(on)),
        Change::AttackShell(terminal) => kv::set(conn, key::ATTACK_SHELL, Some(terminal)),
        Change::AttackSize(size) => {
            let size = size.checked()?;
            kv::set(conn, key::ATTACK_SIZE, (size != crate::runtime::attack_box::BoxSize::default()).then_some(&size))
        }
        Change::VmProvider(provider) => {
            if let Some(p) = provider.filter(|p| p.is_remote()) {
                return Err(Error::Invalid(format!("{} isn't a hypervisor of this machine", p.label())));
            }
            kv::set(conn, key::VM_PROVIDER, provider.as_ref())?;
            kv::set(conn, key::VM_PROVIDER_ASK, None::<&bool>)
        }
        Change::VmProviderAsk(on) => {
            if *on {
                kv::set(conn, key::VM_PROVIDER, None::<&Provider>)?;
            }
            kv::set(conn, key::VM_PROVIDER_ASK, Some(on))
        }
        Change::DockerEngine(engine) => kv::set(conn, key::DOCKER_ENGINE, engine.as_ref()),
        Change::PortMode(mode) => kv::set(conn, key::PORT_MODE, mode.as_ref()),
        Change::VmForm(form) => kv::set(conn, key::VM_FORM, form.as_ref()),
        Change::SelfTest { key: test, record } => update_map(conn, key::SELF_TESTS, test, Some(record.clone())),
        Change::ServerTest { host, record } => update_map(conn, key::SERVER_TESTS, host, Some(record.clone())),
        Change::LastRun { lab, at, place } => {
            update_map(conn, key::LAST_RUNS, lab, *at)?;
            match (at, place) {
                (None, _) => {
                    update_map::<Placement>(conn, key::LAST_PLACES, lab, None)?;
                    update_map::<BTreeMap<String, u64>>(conn, key::START_TIMES, lab, None)
                }
                (Some(_), Some(place)) => update_map(conn, key::LAST_PLACES, lab, Some(place.clone())),
                (Some(_), None) => Ok(()),
            }
        }
        Change::StartTook { lab, place, ms } => {
            // The lab's times at its other places kept, a newer build's among them.
            let mut times: BTreeMap<String, serde_json::Value> = lenient::<BTreeMap<String, serde_json::Value>>(conn, key::START_TIMES)?
                .and_then(|mut all| all.remove(lab))
                .and_then(|v| serde_json::from_value(v).ok())
                .unwrap_or_default();
            times.insert(place.kind().to_owned(), serde_json::Value::from(*ms));
            update_map(conn, key::START_TIMES, lab, Some(times))
        }
    }
}

/// Sets (or, for `None`, removes) `entry` in the map kept under `key`, every other entry kept as
/// it is, one this version can't read included (a newer build's, read again after an update).
/// Regression: the map was read as `T`s, so one such entry read it as empty, and the change
/// wrote back its own entry alone.
fn update_map<T: Serialize>(conn: &Connection, key: &str, entry: &str, value: Option<T>) -> Result<()> {
    let mut map: BTreeMap<String, serde_json::Value> = lenient(conn, key)?.unwrap_or_default();
    match value {
        Some(v) => map.insert(entry.to_owned(), serde_json::to_value(v).map_err(|e| Error::Invalid(format!("the setting {key}: {e}")))?),
        None => map.remove(entry),
    };
    kv::set(conn, key, (!map.is_empty()).then_some(&map))
}

/// Whether attack box image `image` is the launcher's default, now or once (its repository, its
/// floating tag, an earlier pinned digest): saved, it would hold the player on an old image.
fn follows_default(image: &str) -> bool {
    image == crate::runtime::attack_box::default_image() || crate::runtime::attack_box::earlier_default_images().iter().any(|i| i == image)
}

#[cfg(test)]
mod tests;
