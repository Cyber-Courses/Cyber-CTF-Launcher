//! Running install and removal steps: isothrum-machine's ([`isothrum_machine::install`]), each
//! one program, its output streamed to the setup log; what each is, how it ended and why it failed
//! said here in the player's words.

use isothrum_machine::install::exit_codes::{Done, Known};
use isothrum_machine::install::{Interaction, NotServed, Note, Prompt, Step, StepFailed};
use serde::Serialize;

use crate::error::{Code, Error, Result};

/// Without pkexec there is no graphical password prompt (Debian ships it apart from polkit).
pub const NO_PKEXEC: &str =
    "pkexec isn't installed, so Cyber CTF can't ask for your password. Install it once in a terminal (sudo apt install pkexec), then try again.";

/// An unattended root step sudo refused to run without a password: nothing was changed.
pub const SUDO_REFUSED: &str = "sudo needs a password to act as an administrator here, and none can be asked for unattended, so nothing was changed. Run it as root, or on a terminal without --yes.";

/// A Homebrew that can't update because a lock file is owned by another user (usually left by a
/// `sudo brew`), or a stale lock it thinks another update holds.
const BREW_LOCKED: &str = "Homebrew can't update because a lock file is owned by another user (this happens after running brew with sudo). Open the Terminal app and run: sudo chown -R $(whoami) \"$(brew --prefix)/var/homebrew\". Then try the install again here.";
/// A Homebrew too old to know this macOS ("unknown or unsupported macOS version: :dunno").
const BREW_OUTDATED: &str =
    "Homebrew is out of date for this version of macOS, so it can't install this. Open the Terminal app and run: brew update. Then try the install again here.";
/// A source build Homebrew refuses because the installed Xcode is older than it needs.
const BREW_XCODE_OUTDATED: &str = "Homebrew needs a newer Xcode than the one installed to build this. Update Xcode from the App Store (or delete /Applications/Xcode.app to use the lighter Command Line Tools). Then try the install again here.";
/// An install Homebrew refuses because the Command Line Tools are older than this macOS's.
const BREW_CLT_OUTDATED: &str = "Homebrew can't install this because macOS's Command Line Tools are out of date. Update them in System Settings > General > Software Update (\"Command Line Tools for Xcode\"), then try the install again here.";

/// An install's or a removal's steps.
pub type Plan = Vec<Step>;

/// What an install tells the webview as it runs: a line of its log, or a step starting that asks
/// something of the player (a password prompt opening, a vendor's agreement they accept in its
/// window, a restart after it),
/// which the setup window shows as a live hint above the log.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(rename = "InstallProgress")]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Progress {
    /// A line of the log.
    Line {
        /// The line.
        line: String,
    },
    /// A step starts that asks these of the player, in order.
    Asks {
        /// What it asks.
        interactions: Vec<Interaction>,
    },
}

/// `on_line` as a [`Progress`] sink, for a caller that shows only a log (the command line, a
/// headless setup): what a step asks said as a line of it ([`asks_said`]).
pub fn as_lines(mut on_line: impl FnMut(String)) -> impl FnMut(Progress) {
    move |progress| match progress {
        Progress::Line { line } => on_line(line),
        Progress::Asks { interactions } => interactions.iter().for_each(|i| on_line(asks_said(i))),
    }
}

/// What a step asks of the player, as a line of an English log.
pub fn asks_said(interaction: &Interaction) -> String {
    match interaction {
        Interaction::AdminPassword { via: Prompt::Mac } => "macOS asks for your password in a window of its own.".into(),
        Interaction::AdminPassword { via: Prompt::Uac } => "Windows asks for an administrator's approval in a window of its own.".into(),
        Interaction::AdminPassword { via: Prompt::Pkexec } => "Your system asks for your password in a window of its own.".into(),
        Interaction::VendorAgreement { app, name, url } => {
            format!("{app} shows the {name} when it first starts: accept it there to use it ({url}). Cyber CTF never accepts it for you.")
        }
        Interaction::VendorWindow { app } => format!("{app} opens a window of its own: finish there."),
        Interaction::AllowSystemExtension { vendor } => {
            format!("Then allow {vendor}'s system extension in System Settings > Privacy & Security.")
        }
        Interaction::Restart => "Restart the computer once it is done.".into(),
        Interaction::Relogin => "Sign out and back in once it is done.".into(),
        Interaction::LongBuild { minutes } => format!("This builds from source and can take about {minutes} minutes."),
        other => format!("{other:?}"),
    }
}

/// Runs `plan`'s steps in order, each announced as `$ program args` (redacted) unless it says what
/// it is ([`said`]), and, first, what it asks of the player when it asks something
/// ([`Progress::Asks`]). `removal` says the plan removes its tool, for the words of its outcome.
pub async fn run_plan(rt: &crate::runtime::Context, plan: &[Step], removal: bool, on: &mut impl FnMut(Progress)) -> Result<()> {
    for step in plan {
        if !step.interactions.is_empty() {
            on(Progress::Asks { interactions: step.interactions.clone() });
        }
        on(Progress::Line { line: step_said(step) });
        run_step(rt, step, removal, &mut |line| on(Progress::Line { line })).await?;
    }
    Ok(())
}

/// The line said before `step` runs: what it is in the player's words when it has a note, else its
/// command line (redacted).
pub(crate) fn step_said(step: &Step) -> String {
    match step.note {
        Some(note) => said(note),
        None => crate::platform::redact::redact(&isothrum_machine::install::command_line(step)).into_owned(),
    }
}

/// Runs one step through the app's runner. Whatever it changed, the tools' kept answers (versions,
/// Vagrant's plugins) are forgotten before and after it, so the next machine check asks them
/// again: a check while the step ran (the Machine page checks whenever it is shown) would
/// otherwise keep what it read then, the plugin not installed yet, for minutes after the install.
/// `removal` says the step removes its tool (its caller knows; the step's spelling doesn't), for
/// the words of its outcome: a cancelled removal never reads as a cancelled installation.
pub async fn run_step(rt: &crate::runtime::Context, step: &Step, removal: bool, on_line: &mut impl FnMut(String)) -> Result<()> {
    crate::platform::remembered::forget_all();
    let cx = rt.machine_setup().await;
    // Homebrew says why it refuses on a line of its own, lines before it exits.
    let mut clt_too_old = false;
    let ran = streamed(async move |lines: Lines| isothrum_machine::install::run_step(&cx, step, &mut |l: &str| lines.send(l)).await, &mut |line: String| {
        clt_too_old |= line.contains(crate::machine::system::CLT_TOO_OLD);
        on_line(line);
    })
    .await;
    crate::platform::remembered::forget_all();
    if let Some(done) = ran.map_err(|failed| if clt_too_old { Error::Invalid(BREW_CLT_OUTDATED.into()) } else { step_failed(failed, removal) })? {
        on_line(done_said(done, removal).into());
    }
    Ok(())
}

/// Where a step's lines go while it runs ([`streamed`]).
pub(super) struct Lines(tokio::sync::mpsc::UnboundedSender<String>);

impl Lines {
    /// Passes `line` on (the receiver lives until the run ends: a line is never sent to no one).
    pub(super) fn send(&self, line: &str) {
        self.0.send(line.to_owned()).ok();
    }
}

/// Runs `run`, its lines (`Lines`) passed to `on_line` as they come, each redacted first: through
/// a channel, so the run's future stays `Send` whatever `on_line` is. What `run` answers.
pub(super) async fn streamed<T>(run: impl AsyncFnOnce(Lines) -> T, on_line: &mut impl FnMut(String)) -> T {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    let ran = run(Lines(tx));
    let shown = async {
        while let Some(line) = rx.recv().await {
            on_line(crate::platform::redact::redact(&line).into_owned());
        }
    };
    tokio::join!(ran, shown).0
}

/// What a step is, in the player's words, said before it instead of its command line.
fn said(note: isothrum_machine::install::Note) -> String {
    use isothrum_machine::install::Dependency as Machine;
    let name = |dep| super::install::name_on(dep, isothrum_machine::HostOs::Macos);
    match note {
        // What it asks (macOS's password prompt, the agreement its app shows) is said before it
        // (`Progress::Asks`).
        Note::InstallingFromVendor { dependency, .. } => format!("Installing {} from its vendor's package…", name(dependency)),
        Note::QemuUpdatingHomebrewFirst => "Installing QEMU (updating Homebrew first if it is out of date for this macOS).".into(),
        Note::BuildsFromSource(dependency) => {
            format!("Installing {} with Homebrew, which builds it from source on this Mac: this can take a quarter of an hour or more.", name(dependency))
        }
        Note::InstallingWithMacPorts(dependency) => format!(
            "Installing {} with MacPorts (macOS asks for your password). Where MacPorts has no prebuilt package for this Mac it builds it here, which can take a while.",
            name(dependency)
        ),
        Note::TrustingAzureTap => "Trusting the azure/azure-cli tap (Homebrew 7 asks for it; older versions don't).".into(),
        Note::AzureCliCask => "Installing the prebuilt Azure CLI cask (avoids a long source build on this macOS).".into(),
        Note::DownloadingVmwareUtility { version } => format!("Downloading HashiCorp's Vagrant VMware Utility {version}…"),
        Note::VagrantFromSource { version } => {
            format!("Building Vagrant {version} from HashiCorp's source, which ships no Vagrant for Linux on Arm: this takes a minute or two.")
        }
        Note::Removing(Machine::Docker) => "Running Docker Desktop's own uninstaller…".into(),
        Note::Removing(Machine::Virtualbox) => "Running VirtualBox's own uninstaller (macOS asks for your password)…".into(),
        Note::Removing(Machine::VmwareUtility) if isothrum_runner::this_host() == isothrum_machine::HostOs::Windows => {
            "Removing the Vagrant VMware Utility (Windows asks for an administrator's approval)…".into()
        }
        Note::Removing(Machine::VmwareUtility) => "Removing the Vagrant VMware Utility (macOS asks for your password)…".into(),
        Note::Removing(dep) => format!("Removing {} (macOS asks for your password)…", name(dep)),
        _ => String::new(),
    }
}

/// A step done although its program exited non-zero, in the player's words.
fn done_said(done: Done, removal: bool) -> &'static str {
    match done {
        Done::AlreadyInstalled => "Already installed and up to date: nothing to do.",
        Done::RestartToFinish if removal => "Removed. Restart Windows to finish.",
        _ => "Installed. Restart Windows to finish.",
    }
}

/// What a failed step's codes say happened, in the player's words.
fn known_said(known: Known, removal: bool) -> &'static str {
    match known {
        Known::Cancelled if removal => "The removal was cancelled, so nothing was changed. Try again and accept the administrator prompt.",
        Known::Cancelled => "The installation was cancelled, so nothing was installed. Try again and accept the administrator prompt.",
        Known::AnotherInstall => "Another installation is already running. Wait for it to finish, then try again.",
        Known::NoDiskSpace => "There isn't enough disk space. Free up some space, then try again.",
        Known::NoInternet => "This needs an internet connection. Check your connection, then try again.",
        Known::RestartFirst => "Restart Windows, then try again.",
        Known::Policy => "This is blocked by a policy on this computer. Ask your administrator.",
        Known::AgreementToAccept => {
            "winget asks you to accept an agreement for this package, which Cyber CTF never accepts for you. Run the same winget install in a terminal, read the agreement and accept it there, then re-check."
        }
        _ => "The installer reported an error, so it didn't finish. The details are in the log above.",
    }
}

/// Why a step failed, in the player's words (`removal`: a removal's, for a cancel's words).
pub(crate) fn step_failed(failed: StepFailed, removal: bool) -> Error {
    match failed {
        StepFailed::NoPkexec => Error::Invalid(NO_PKEXEC.into()),
        StepFailed::Missing { program } => Error::Invalid(format!("{program} is not available on this machine.")),
        StepFailed::PromptRefused => {
            Error::Invalid("The password prompt was cancelled or the password was refused, so nothing was changed. Try again and enter your password.".into())
        }
        StepFailed::NoPolkitAgent => {
            Error::Invalid("No password prompt could be shown (no polkit agent is running). Run the command above in a terminal instead.".into())
        }
        StepFailed::SudoRefused => Error::Refused(SUDO_REFUSED.into()),
        StepFailed::NotServed(NotServed::DockerDistribution) => Error::coded(Code::DockerOtherDistribution),
        StepFailed::NotServed(NotServed::HypervEdition) => Error::coded(Code::HypervHomeEdition),
        StepFailed::Homebrew(trouble) => Error::Invalid(
            match trouble {
                isothrum_machine::install::brew::Trouble::Locked => BREW_LOCKED,
                isothrum_machine::install::brew::Trouble::Outdated => BREW_OUTDATED,
                isothrum_machine::install::brew::Trouble::XcodeTooOld => BREW_XCODE_OUTDATED,
            }
            .into(),
        ),
        StepFailed::Exited { program, code, known } => {
            let status = code.map_or_else(|| "a signal".to_owned(), |code| format!("exit status: {code}"));
            Error::Invalid(match known {
                Some(known) => format!("{} (`{program}` exited with {status})", known_said(known, removal)),
                None => format!("`{program}` exited with {status}"),
            })
        }
        other => Error::Io(std::io::Error::other(other.to_string())),
    }
}

#[cfg(test)]
mod tests;
