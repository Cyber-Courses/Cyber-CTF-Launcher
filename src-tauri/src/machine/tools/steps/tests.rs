use isothrum_machine::install::step;
use isothrum_runner::fake::{FakeProcesses, Reply};

use crate::runtime::providers::testing::fake;

use super::*;

#[tokio::test]
async fn what_a_check_read_while_a_step_ran_is_forgotten_once_it_ends() {
    // Regression: the kept answers were forgotten only before the step, so a machine check
    // during a `vagrant plugin install` kept the plugin list without the plugin, and the
    // finished install still read as "needs setup" for minutes.
    use crate::platform::remembered::{is_kept, keep};
    let key = format!("vagrant plugin list {}", rand::random::<u32>());
    let (during, set) = (key.clone(), crate::platform::exec::ToolSet::fresh());
    let tools = fake(FakeProcesses::model(move |call| {
        if call.program != "vagrant" {
            // A Linux host's package manager, looked up before the step runs: none here.
            return Reply::missing();
        }
        // A machine check reading the plugin list while the step runs.
        keep(set, &during, "vagrant-qemu (0.8.0, global)");
        Reply::ok("Installed the plugin 'vagrant-vmware-desktop (3.0.5)'!")
    }));
    run_step(tools.context(), &step("vagrant", &["plugin", "install", "vagrant-vmware-desktop"]), false, &mut |_| {}).await.unwrap();
    assert!(!is_kept(set, &key), "what the check read during the step is forgotten");
}

#[tokio::test]
async fn a_plan_streams_its_lines_says_its_notes_and_stops_at_its_first_failure() {
    let tools = fake(
        FakeProcesses::script()
            .expect("first a", Reply::ok("out-1\nout-2"))
            .expect("second", Reply::fail(1, "broken"))
            // A Linux host's package manager, looked up before each step: none here.
            .allow("apt-get --version", Reply::missing())
            .allow("dnf --version", Reply::missing())
            // A Windows host's PATH, read again from the registry after each step: none here.
            .allow("reg query", Reply::missing())
            .build(),
    );
    let mut noted = step("first", &["a"]);
    noted.note = Some(Note::QemuUpdatingHomebrewFirst);
    let mut lines = Vec::new();
    let err = run_plan(tools.context(), &[noted, step("second", &[]), step("third", &[])], false, &mut as_lines(|l| lines.push(l))).await.unwrap_err();
    assert_eq!(lines, [said(Note::QemuUpdatingHomebrewFirst).as_str(), "out-1", "out-2", "$ second ", "broken"]);
    assert_eq!(err.to_string(), "`second` exited with exit status: 1");
}

#[test]
fn isothrum_machines_step_failures_read_as_the_launcher_said_them() {
    use isothrum_machine::install::brew::Trouble;
    assert_eq!(step_failed(StepFailed::NoPkexec, false).to_string(), NO_PKEXEC);
    assert!(step_failed(StepFailed::PromptRefused, false).to_string().contains("cancelled"));
    assert!(step_failed(StepFailed::NoPolkitAgent, false).to_string().contains("polkit agent"));
    assert_eq!(step_failed(StepFailed::SudoRefused, false).to_string(), SUDO_REFUSED);
    // A script that stopped where it doesn't serve: the catalogue's words, as the script said them before.
    assert_eq!(
        step_failed(StepFailed::NotServed(NotServed::DockerDistribution), false).to_string(),
        "Cyber CTF installs Docker on Debian, Ubuntu and the distributions built on them. Install Docker Engine from your distribution or https://docs.docker.com/engine/install/, then check again."
    );
    assert_eq!(
        step_failed(StepFailed::NotServed(NotServed::HypervEdition), false).to_string(),
        "This edition of Windows (Home) has no Hyper-V. Run VM labs with VirtualBox, on a server or in the cloud."
    );
    assert_eq!(step_failed(StepFailed::Homebrew(Trouble::Locked), false).to_string(), BREW_LOCKED);
    assert_eq!(step_failed(StepFailed::Homebrew(Trouble::Outdated), false).to_string(), BREW_OUTDATED);
    assert_eq!(step_failed(StepFailed::Homebrew(Trouble::XcodeTooOld), false).to_string(), BREW_XCODE_OUTDATED);
    assert_eq!(step_failed(StepFailed::Missing { program: "vagrant".into() }, false).to_string(), "vagrant is not available on this machine.");
    let exited = |known| StepFailed::Exited { program: "winget".into(), code: Some(-1_978_335_226), known };
    assert_eq!(step_failed(exited(None), false).to_string(), "`winget` exited with exit status: -1978335226");
    let cancelled = step_failed(exited(Some(Known::Cancelled)), false).to_string();
    assert!(cancelled.starts_with("The installation was cancelled") && cancelled.ends_with("(`winget` exited with exit status: -1978335226)"), "{cancelled}");
    assert!(step_failed(exited(Some(Known::Cancelled)), true).to_string().starts_with("The removal was cancelled"));
    assert!(step_failed(exited(Some(Known::NoDiskSpace)), false).to_string().starts_with("There isn't enough disk space"));
}

/// An agreement winget asks for is the player's to accept, in winget itself: Cyber CTF never
/// passes winget an `--accept-*-agreements` flag.
#[test]
fn an_agreement_winget_asks_for_is_the_players_to_accept() {
    let failed = StepFailed::Exited { program: "winget".into(), code: Some(-1_978_335_167), known: Some(Known::AgreementToAccept) };
    let said = step_failed(failed, false).to_string();
    assert!(said.contains("never accepts for you") && said.contains("accept it there"), "{said}");
}

#[test]
fn a_step_done_although_it_exited_non_zero_reads_as_the_launcher_said_it() {
    assert_eq!(done_said(Done::AlreadyInstalled, false), "Already installed and up to date: nothing to do.");
    assert_eq!(done_said(Done::RestartToFinish, true), "Removed. Restart Windows to finish.");
    assert_eq!(done_said(Done::RestartToFinish, false), "Installed. Restart Windows to finish.");
}

/// Regression (#129): a removal was told by its first argument being `uninstall`, so a vendor's
/// uninstaller run through PowerShell, cancelled at its prompt, read as a cancelled installation.
#[tokio::test]
async fn a_cancelled_removal_spelled_otherwise_than_uninstall_reads_as_a_removal() {
    let tools = fake(FakeProcesses::model(|call| if call.program == "powershell" { Reply::fail(1223, "") } else { Reply::missing() }));
    let removal = step("powershell", &["-NoProfile", "-Command", "Start-Process -Verb RunAs -Wait vendor-remove.exe"]);
    let err = run_step(tools.context(), &removal, true, &mut |_| {}).await.unwrap_err();
    assert!(err.to_string().starts_with("The removal was cancelled"), "{err}");
}

#[test]
fn isothrum_machines_notes_read_as_the_launcher_said_them() {
    use isothrum_machine::install::Dependency as Machine;
    let vendor = |dep| {
        let brew = Some(isothrum_machine::host::Packages::Homebrew("/opt/homebrew/bin/brew"));
        let plan = isothrum_machine::install::macos::install(dep, brew, isothrum_machine::Arch::Arm64, isothrum_machine::install::Elevation::Prompt);
        said(plan.unwrap().remove(0).note.unwrap())
    };
    // What it asks (the password, the agreement Docker Desktop shows) is said before it, as
    // `Progress::Asks`.
    assert_eq!(vendor(Machine::Utm), "Installing UTM from its vendor's package…");
    assert_eq!(vendor(Machine::Docker), "Installing Docker Desktop from its vendor's package…");
    assert_eq!(said(Note::DownloadingVmwareUtility { version: "1.0.24" }), "Downloading HashiCorp's Vagrant VMware Utility 1.0.24…");
    assert_eq!(said(Note::Removing(Machine::Vagrant)), "Removing Vagrant (macOS asks for your password)…");
    assert_eq!(said(Note::Removing(Machine::Docker)), "Running Docker Desktop's own uninstaller…");
    assert!(said(Note::QemuUpdatingHomebrewFirst).starts_with("Installing QEMU (updating Homebrew first"));
}

#[tokio::test]
async fn a_step_that_asks_something_says_it_before_it_runs() {
    use isothrum_machine::install::{Interaction, Prompt};
    let tools = fake(
        FakeProcesses::script()
            .expect("first", Reply::ok("out"))
            .expect("second", Reply::ok(""))
            .allow("apt-get --version", Reply::missing())
            .allow("dnf --version", Reply::missing())
            // A Windows host's PATH, read again from the registry after each step: none here.
            .allow("reg query", Reply::missing())
            .build(),
    );
    let asks = vec![Interaction::AdminPassword { via: Prompt::Uac }, Interaction::Restart];
    let mut asking = step("second", &[]);
    asking.interactions.clone_from(&asks);
    let mut told = Vec::new();
    run_plan(tools.context(), &[step("first", &[]), asking], false, &mut |p| told.push(p)).await.unwrap();
    let line = |l: &str| Progress::Line { line: l.to_owned() };
    assert_eq!(told, [line("$ first "), line("out"), Progress::Asks { interactions: asks }, line("$ second ")]);

    let mut lines = Vec::new();
    as_lines(|l| lines.push(l))(Progress::Asks { interactions: vec![Interaction::AdminPassword { via: Prompt::Mac }, Interaction::LongBuild { minutes: 15 }] });
    assert_eq!(lines, ["macOS asks for your password in a window of its own.", "This builds from source and can take about 15 minutes."]);
}

#[test]
fn a_vendors_agreement_is_said_as_the_players_to_accept_in_its_window() {
    let said = asks_said(&isothrum_machine::install::Interaction::VendorAgreement {
        app: "Docker Desktop",
        name: "Docker Subscription Service Agreement",
        url: "https://www.docker.com/legal/docker-subscription-service-agreement/",
    });
    assert_eq!(
        said,
        "Docker Desktop shows the Docker Subscription Service Agreement when it first starts: accept it there to use it (https://www.docker.com/legal/docker-subscription-service-agreement/). Cyber CTF never accepts it for you."
    );
}

/// Every reason winget's codes give has words of its own: none reads as the generic error, nor
/// as another's.
#[test]
fn every_known_failure_has_words_of_its_own() {
    let known = [Known::Cancelled, Known::AnotherInstall, Known::NoDiskSpace, Known::NoInternet, Known::RestartFirst, Known::Policy, Known::AgreementToAccept];
    let generic = known_said(Known::InstallerError, false);
    assert!(generic.contains("details are in the log above"), "{generic}");
    let mut seen = std::collections::BTreeSet::new();
    for k in known {
        let words = known_said(k, false);
        assert_ne!(words, generic, "{k:?}");
        assert!(seen.insert(words), "{k:?} reads as another reason: {words}");
    }
    assert!(known_said(Known::NoInternet, false).contains("internet connection"));
    assert!(known_said(Known::RestartFirst, false).starts_with("Restart Windows"));
    assert!(known_said(Known::Policy, false).contains("Ask your administrator"));
    assert!(known_said(Known::AnotherInstall, false).contains("already running"));
    // Only a cancel reads differently for a removal.
    assert_eq!(known_said(Known::Policy, true), known_said(Known::Policy, false));
}

/// The notes of a Mac's slower or odder steps say what the player waits for, and a removal says
/// who asks for the password.
#[test]
fn a_long_or_unusual_steps_note_says_what_it_does() {
    use isothrum_machine::install::Dependency as Machine;
    let source = said(Note::BuildsFromSource(Machine::Qemu));
    assert!(source.starts_with("Installing QEMU with Homebrew") && source.contains("a quarter of an hour"), "{source}");
    assert!(said(Note::TrustingAzureTap).starts_with("Trusting the azure/azure-cli tap"));
    assert!(said(Note::AzureCliCask).contains("prebuilt Azure CLI cask"));
    assert_eq!(
        said(Note::VagrantFromSource { version: "2.4.9" }),
        "Building Vagrant 2.4.9 from HashiCorp's source, which ships no Vagrant for Linux on Arm: this takes a minute or two."
    );
    assert_eq!(said(Note::Removing(Machine::Virtualbox)), "Running VirtualBox's own uninstaller (macOS asks for your password)…");
    let utility = said(Note::Removing(Machine::VmwareUtility));
    if isothrum_runner::this_host() == isothrum_machine::HostOs::Windows {
        assert!(utility.contains("administrator's approval"), "{utility}");
    } else {
        assert_eq!(utility, "Removing the Vagrant VMware Utility (macOS asks for your password)…");
    }
}

/// A vendor's own window and a system extension to allow are said as what the player does there.
#[test]
fn a_vendors_window_and_its_system_extension_are_the_players_to_finish() {
    use isothrum_machine::install::Interaction;
    assert_eq!(asks_said(&Interaction::VendorWindow { app: "VirtualBox" }), "VirtualBox opens a window of its own: finish there.");
    let extension = asks_said(&Interaction::AllowSystemExtension { vendor: "Oracle America, Inc." });
    assert_eq!(extension, "Then allow Oracle America, Inc.'s system extension in System Settings > Privacy & Security.");
    assert_eq!(asks_said(&Interaction::Relogin), "Sign out and back in once it is done.");
}

/// Homebrew says the Command Line Tools are too old lines before it exits 1: the failure is that,
/// in the player's words, not the bare exit status.
#[tokio::test]
async fn an_install_homebrew_refuses_for_old_command_line_tools_says_to_update_them() {
    // Regression: "Install Terraform failed", then only "`/opt/homebrew/bin/brew` exited with
    // exit status: 1" under Homebrew's own advice (`sudo rm -rf /Library/Developer/…`).
    let refused = "Error: Your Command Line Tools are too outdated.\nUpdate them from Software Update in System Settings.\nYou should download the Command Line Tools for Xcode 27.0.";
    let tools = fake(FakeProcesses::model(move |call| if call.program == "brew" { Reply::fail(1, refused) } else { Reply::missing() }));
    let mut lines = Vec::new();
    let err = run_step(tools.context(), &step("brew", &["install", "hashicorp/tap/terraform"]), false, &mut |l| lines.push(l)).await.unwrap_err();
    assert_eq!(err.to_string(), BREW_CLT_OUTDATED);
    assert!(lines.iter().any(|l| l.contains("too outdated")), "Homebrew's own lines stay in the log: {lines:?}");
}
