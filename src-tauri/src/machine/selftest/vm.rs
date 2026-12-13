//! The VM self-test, run by isothrum-machine (`selftest::hypervisor`): a real throwaway VM on a
//! local hypervisor, through a runner of its own. The hypervisor it runs on and the test box's
//! download are decided here; each step is said here, in the app's words.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use tokio::sync::watch;

use isothrum_machine::selftest::Progress;
use isothrum_machine::selftest::hypervisor::{self, ADDRESSES, Choices, Failure, Found, Step, StepProgress, TestVm};
use isothrum_runner::BoxFuture;

use super::Reporter;
use crate::error::{Error, Result};
use crate::platform::AppDirs;
use crate::runtime::providers::{self, Provider};
use crate::runtime::selftest_report::StepState;

/// How the test VM shows up in the hypervisor's own app while it runs.
pub(crate) const VM_NAME: &str = "CyberCTF test VM";
/// The test VM's host name inside.
const HOSTNAME: &str = "cyberctf-selftest";

/// A test box download in flight, as whoever waits on it sees it: started, its last progress line,
/// then how it ended.
#[derive(Clone, Debug, PartialEq)]
enum Flight {
    Started,
    Line(String),
    Done(std::result::Result<(), String>),
}

/// The box downloads in flight (setup's, ahead of the test, or the test's), one per box and
/// provider: a second caller waits on the first's.
static FLIGHTS: Mutex<BTreeMap<(isothrum_runner::Provider, &'static str), watch::Receiver<Flight>>> = Mutex::new(BTreeMap::new());

/// A caller's turn at a box: download it, or wait on the download in flight.
enum Turn {
    Download(Downloading),
    Wait(watch::Receiver<Flight>),
}

/// The one download of a box in flight, said to its waiters. Leaves [`FLIGHTS`] on drop, so a
/// cancelled download frees the next caller to start its own (its waiters see the channel close).
struct Downloading {
    key: (isothrum_runner::Provider, &'static str),
    said: watch::Sender<Flight>,
}

impl Downloading {
    fn say(&self, flight: Flight) {
        self.said.send_replace(flight);
    }
}

impl Drop for Downloading {
    fn drop(&mut self) {
        // Its own entry: another is only made once this one is gone.
        FLIGHTS.lock().unwrap_or_else(PoisonError::into_inner).remove(&self.key);
    }
}

/// The download of box `bx` for `p` when none is in flight, else a wait on the one that is.
fn turn(p: isothrum_runner::Provider, bx: &'static str) -> Turn {
    let mut flights = FLIGHTS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(rx) = flights.get(&(p, bx)) {
        return Turn::Wait(rx.clone());
    }
    let (said, rx) = watch::channel(Flight::Started);
    flights.insert((p, bx), rx);
    Turn::Download(Downloading { key: (p, bx), said })
}

/// The local provider the VM test uses ([`providers::pick`] of the hypervisors ready here, Vagrant
/// included): the preferred one (Settings) when it's ready, else the first ready one.
pub(super) async fn test_provider(rt: &crate::runtime::Context, preferred: Option<Provider>) -> Option<Provider> {
    providers::pick(preferred, &providers::ready_here(rt).await)
}

/// Why no local hypervisor can run the test VM, of `statuses` ([`providers::detect`]'s): what keeps
/// the preferred one (else the first one installed) from running VMs, in the words the machine
/// check uses (`/dev/kvm` this account can't open, a group that applies from the next login…).
fn none_ready(preferred: Option<Provider>, statuses: &[providers::ProviderStatus]) -> String {
    let installed = |s: &&providers::ProviderStatus| !s.remote && s.hypervisor == Some(true);
    let blocked = statuses
        .iter()
        .filter(installed)
        .find(|s| preferred.is_some_and(|p| s.provider == p))
        .or_else(|| statuses.iter().find(installed))
        .and_then(|s| s.reason.as_ref().map(|why| (Provider::from(s.provider), why)));
    match blocked {
        Some((p, why)) => format!("{} can't run VMs here: {}", p.label(), providers::said(why)),
        None => "no local hypervisor with its Vagrant plugin is installed".to_owned(),
    }
}

/// Makes sure box `bx` is here for `p`: added once (the app's runner records it, for Storage),
/// or waited for while another download of it runs, its progress said to `on_line` either way and
/// its failure returned. Whether it was there without being added by this call.
pub(super) async fn ensure_box(
    rt: &crate::runtime::Context,
    dirs: &AppDirs,
    p: isothrum_runner::Provider,
    bx: &'static str,
    on_line: &(dyn Fn(String) + Send + Sync),
) -> Result<bool> {
    let cx = rt.machine();
    let mut waited = false;
    loop {
        if hypervisor::box_for(&cx, p).await == Some((bx, true)) {
            return Ok(true);
        }
        let mut flight = match turn(p, bx) {
            Turn::Download(downloading) => {
                on_line(format!("Downloading {bx} for {}, once…", p.id()));
                let mut line = |l: &str| {
                    let l = box_line::shown(l);
                    if !l.is_empty() {
                        downloading.say(Flight::Line(l.clone()));
                        on_line(l);
                    }
                };
                let added = add_box_patiently(&cx, p, bx, &mut line, on_line).await;
                downloading.say(Flight::Done(added.as_ref().map(drop).map_err(Clone::clone)));
                super::keep(dirs, added.map_err(Error::Invalid)?).await;
                return Ok(waited);
            }
            Turn::Wait(flight) => flight,
        };
        waited = true;
        loop {
            let now = flight.borrow_and_update().clone();
            match now {
                Flight::Started => on_line(format!("Finishing the background download of {bx}…")),
                Flight::Line(l) => on_line(l),
                Flight::Done(Ok(())) => return Ok(true),
                Flight::Done(Err(e)) => return Err(Error::Invalid(e)),
            }
            // Closed unfinished (that download was cancelled): look again, and download it here.
            if flight.changed().await.is_err() {
                break;
            }
        }
    }
}

/// How long to wait before each new try of a box download the box server turned away for too
/// many requests (HTTP 429): Vagrant Cloud limits downloads per address for a while.
const BUSY_WAITS: [std::time::Duration; 2] = [std::time::Duration::from_secs(30), std::time::Duration::from_secs(60)];

/// Whether a failed `vagrant box add` was the box server turning the download away for too many
/// requests (`The requested URL returned error: 429`).
fn turned_away(error: &str) -> bool {
    error.contains("returned error: 429") || error.contains("429 Too Many Requests")
}

/// The box server's refusal, in the player's words: nothing is wrong on this computer.
pub(super) const BOX_SERVER_BUSY: &str = "Vagrant's box server is turning downloads away right now (too many requests, HTTP 429): nothing is wrong on this computer. Wait a few minutes, then press Retry.";

/// `vagrant box add` of `bx` for `p`, tried again after a wait when the box server turns it away
/// for too many requests ([`BUSY_WAITS`]), each wait said to `on_line`; a last refusal in the
/// player's words ([`BOX_SERVER_BUSY`]), any other failure as Vagrant said it.
async fn add_box_patiently(
    cx: &isothrum_machine::Context,
    p: isothrum_runner::Provider,
    bx: &'static str,
    line: &mut (dyn FnMut(&str) + Send),
    on_line: &(dyn Fn(String) + Send + Sync),
) -> std::result::Result<Option<isothrum_runner::DownloadToAdopt>, String> {
    let mut waits = BUSY_WAITS.iter();
    loop {
        match hypervisor::add_box(cx, p, bx, line).await {
            Err(e) if turned_away(&e) => match waits.next() {
                Some(wait) => {
                    on_line(format!("The box server is busy (too many requests): trying again in {} s…", wait.as_secs()));
                    tokio::time::sleep(*wait).await;
                }
                None => return Err(BOX_SERVER_BUSY.to_owned()),
            },
            added => return added,
        }
    }
}

/// What the test asks of the app: the hypervisor (Settings' preference, else the first ready),
/// and the box (fetched once, for Storage to clean up).
struct Picks<'a> {
    rt: &'a crate::runtime::Context,
    dirs: &'a AppDirs,
    preferred: Option<Provider>,
}

impl Choices for Picks<'_> {
    fn provider(&self) -> BoxFuture<'_, std::result::Result<isothrum_runner::Provider, String>> {
        Box::pin(async move {
            match test_provider(self.rt, self.preferred).await.and_then(Provider::vagrant) {
                Some(p) => Ok(p),
                None => Err(none_ready(self.preferred, &providers::detect(self.rt, true).await)),
            }
        })
    }

    fn fetch_box<'a>(
        &'a self,
        p: isothrum_runner::Provider,
        name: &'static str,
        line: &'a (dyn Fn(String) + Send + Sync),
    ) -> BoxFuture<'a, std::result::Result<bool, String>> {
        Box::pin(async move { ensure_box(self.rt, self.dirs, p, name, line).await.map_err(|e| e.to_string()) })
    }
}

/// A step's id and label, as the page shows it.
fn named(step: Step) -> (&'static str, &'static str) {
    match step {
        Step::Leftover => ("leftover", "Remove the VM an earlier test left"),
        Step::Vagrant => ("vagrant", "Vagrant is installed"),
        Step::Provider => ("provider", "A hypervisor is ready"),
        Step::Hypervisor => ("hypervisor", "Hypervisor responds"),
        Step::Box => ("box", "Get a small test VM image"),
        Step::Boot => ("boot", "Boot the test VM"),
        Step::Exec => ("exec", "Run a command inside the VM"),
        Step::Network => ("network", "VM reachable on a lab network"),
        Step::Networks => ("networks", "Remove the networks the test made"),
        _ => crate::runtime::selftest_report::UNKNOWN_STEP,
    }
}

/// What a passed (or skipped) step found, as its detail line.
fn detail(found: Found) -> Option<String> {
    match found {
        Found::Version(v) => Some(v),
        Found::Provider(p) => Some(p.id().to_owned()),
        Found::NothingToProbe => Some("nothing to probe for this provider".to_owned()),
        Found::Box { name, held: true } => Some(format!("{name} (ready)")),
        Found::Box { name, held: false } => Some(name.to_owned()),
        Found::Booted { name, provider } => Some(format!("{name} on {}", provider.id())),
        Found::Uname(said) => Some(said),
        Found::Reached { address } => Some(format!("this machine → {address}")),
        Found::AddressesTaken => Some(format!("every test address ({}…) is taken on this machine", ADDRESSES[0])),
        Found::NoPrivateNetwork(p) => Some(format!("{} has no private networks", p.id())),
        Found::Removed(from) => Some(format!("removed from {}", from.join(", "))),
        Found::NetworksRemoved(names) => Some(names.join(", ")),
        _ => None,
    }
}

/// Why a step failed, as the app's error: the runner's report as a lab's start says it (UTM
/// refused by the system: the way out), a VM of the test's name that is someone else's in the
/// app's words.
fn error(failure: Failure) -> Error {
    match failure {
        Failure::Runner(report) => crate::runtime::isothrum::errors::coded(&report),
        Failure::Foreign { hypervisor } => Error::Invalid(format!(
            "{hypervisor} has a VM named \"{VM_NAME}\" that isn't this test's, so it was left alone. Rename or remove it in {hypervisor}, then test again."
        )),
        other => Error::Invalid(other.to_string()),
    }
}

/// Says one step's progress through `r`; the networks' removal is kept in `networks`, said after
/// the VM's deletion.
fn say(r: &Reporter, networks: &Mutex<Option<StepProgress>>, progress: StepProgress) {
    match progress {
        Progress::Passed(step, Found::Line(line)) => {
            let (id, label) = named(step);
            r.progress(id, label, &line);
        }
        later @ (Progress::Passed(Step::Networks, _) | Progress::Failed(Step::Networks, _)) => {
            if let Ok(mut kept) = networks.lock() {
                *kept = Some(later);
            }
        }
        other => super::say(r, other, named, detail, error),
    }
}

/// The test on `preferred` (else the first hypervisor ready), its VM and runner in `dir`. What it
/// downloads goes to the app's runner record (Storage cleans it).
pub(super) async fn run_test(rt: &crate::runtime::Context, dirs: &AppDirs, dir: &Path, preferred: Option<Provider>, r: &Reporter) -> Result<()> {
    let cx = rt.machine();
    let vm = TestVm::new(VM_NAME, HOSTNAME);
    let networks = Mutex::new(None);
    let ran = hypervisor::run(&cx, dir, &vm, &Picks { rt, dirs, preferred }, &|p| say(r, &networks, p)).await;
    let passed = ran.passed.map_err(error);
    // The box stays cached for the next test.
    if let Some(down) = ran.cleaned_up {
        r.cleanup("Delete the test VM", &passed, down.map_err(error), Some("test box kept for next time".into()));
    }
    let (id, label) = named(Step::Networks);
    match networks.lock().ok().and_then(|mut kept| kept.take()) {
        Some(Progress::Passed(_, found)) => r.send(id, label, StepState::Ok, detail(found)),
        Some(Progress::Failed(_, why)) => r.send(id, label, StepState::Fail, Some(why.to_string())),
        _ => {}
    }
    passed
}

mod box_line;

#[cfg(test)]
mod tests;
