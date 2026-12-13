//! A whole setup run on this machine, step by step ([`walk`], isothrum-machine's): each step of
//! the plan run by the function the setup window's command for it calls, the machine checked
//! again after each. What the window does one click at a time, for a caller without one: the
//! command line's `machine setup` and the test rig's headless setup (`integration_tests::setup`)
//! both walk it.

use serde::Serialize;

use super::{Action, Wanted, WindowsFeature, distribution_said};
use crate::machine::system::{self, SystemReport, docker};
use crate::machine::tools::install::{self, name};
use crate::machine::tools::steps::as_lines;
use crate::platform::AppDirs;
use isothrum_machine::setup::Steps;
use isothrum_machine::setup::{LeftAlone, Shared};
pub use isothrum_machine::setup::{OnFailure, Walked};

/// How a step the setup runs (or leaves alone) ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "outcome", content = "note", rename_all = "camelCase")]
pub enum Outcome {
    /// It did what it is for (`"Docker installed"`).
    Done(String),
    /// The player's to take, or nothing to do: the note says why.
    Skipped(String),
    /// It failed, or can't run here: the note says why.
    Failed(String),
}

/// What a walk tells as it goes.
pub type Event = isothrum_machine::setup::Event<Outcome>;

/// A step the setup doesn't run itself: the player's to take (skipped) or one that can't run here
/// (failed). None for a step the setup runs.
pub fn left_alone(action: &Action) -> Option<Outcome> {
    Some(match isothrum_machine::setup::left_alone(action)? {
        LeftAlone::Distribution { dependency } => Outcome::Skipped(distribution_said(dependency)),
        LeftAlone::LinksOut { url } => Outcome::Skipped(format!("links out: {}", url.as_deref().unwrap_or("its vendor's site"))),
        LeftAlone::CantRun { reason } => Outcome::Failed(format!("can't run here: {}", crate::runtime::providers::said(&reason))),
        other => Outcome::Failed(format!("{other:?}")),
    })
}

/// What the setup would do for a step it runs, said by a dry run (`would …`); None for one it
/// leaves alone ([`left_alone`]).
pub fn would(action: &Action) -> Option<String> {
    Some(match action {
        Action::Install { dependency, .. } => format!("would install {}", name(*dependency)),
        Action::Plugin { plugin } => format!("would install the Vagrant plugin {plugin}"),
        Action::StartEngine { engine } => format!("would start {}", engine.id()),
        Action::UseEngine { engine } => format!("would point Docker at {}", engine.id()),
        Action::ShareVirtualization { .. } => "would let VirtualBox share the CPU's virtualization with KVM".to_owned(),
        Action::Restart { feature } => format!(
            "would restart the computer to turn {} on",
            match feature {
                WindowsFeature::Wsl => "WSL 2",
                WindowsFeature::Hyperv => "Hyper-V",
            }
        ),
        Action::Relogin => "would sign out and back in".to_owned(),
        Action::Blocked { reason } if action.ends_pass() => format!("would restart the computer: {}", crate::runtime::providers::said(reason)),
        Action::Manual { .. } | Action::Blocked { .. } => return None,
    })
}

/// Runs `action` by the function the window's command for it calls, its output into `on_line`.
/// A restart or a new login is never run: it ends the pass, the caller's to say.
pub async fn run_step(rt: &crate::runtime::Context, dirs: &AppDirs, action: &Action, mut on_line: impl FnMut(String)) -> Outcome {
    if let Some(left) = left_alone(action) {
        return left;
    }
    let done = match action {
        Action::Install { dependency, .. } => {
            install::install_dependency(rt, dirs.clone(), *dependency, as_lines(&mut on_line)).await.map(|()| format!("{} installed", name(*dependency)))
        }
        Action::Plugin { plugin } => install::install_vagrant_plugin(rt, plugin.clone(), &mut on_line).await.map(|()| format!("{plugin} installed")),
        Action::StartEngine { engine } => docker::docker_start_engine(rt, engine.id().to_owned()).await.map(|()| format!("{} started", engine.id())),
        Action::UseEngine { engine } => docker::docker_use_engine(rt, engine.id().to_owned()).await.map(|()| format!("Docker uses {}", engine.id())),
        Action::ShareVirtualization { .. } => install::share_virtualization(rt, as_lines(&mut on_line)).await.map(|shared| match shared {
            Shared::Now => "KVM shares the CPU's virtualization with VirtualBox".to_owned(),
            Shared::AfterRestart => "KVM shares the CPU's virtualization with VirtualBox from the next restart".to_owned(),
        }),
        Action::Restart { .. } | Action::Relogin | Action::Manual { .. } | Action::Blocked { .. } => {
            return Outcome::Skipped(would(action).unwrap_or_default().replacen("would ", "needs to ", 1));
        }
    };
    done.map_or_else(|e| Outcome::Failed(e.to_string()), Outcome::Done)
}

/// Walks the setup `wanted` from the machine `report` describes: each step run by [`run_step`]
/// and told to `on`, the machine checked again after it, until none is left, or (`on_failure`)
/// one fails.
pub async fn walk(
    (rt, dirs): (&crate::runtime::Context, &AppDirs),
    wanted: &Wanted,
    report: SystemReport,
    on_failure: OnFailure,
    on: impl FnMut(Event),
) -> Walked {
    let first = (super::machine(rt, &report), report.setup);
    isothrum_machine::setup::walk(
        wanted,
        first,
        on_failure,
        Steps {
            run: async |step: &isothrum_machine::setup::Step, line: &mut dyn FnMut(String)| run_step(rt, dirs, &step.action, line).await,
            failed: |outcome: &Outcome| matches!(outcome, Outcome::Failed(_)),
            check: async || {
                let report = system::system_check(rt, dirs.clone()).await;
                (super::machine(rt, &report), report.setup)
            },
        },
        on,
    )
    .await
}

#[cfg(test)]
mod tests {
    use isothrum_machine::providers::Unavailable;
    use isothrum_machine::setup::ManualReason;
    use isothrum_runner::fake::{FakeProcesses, Reply};

    use super::*;
    use crate::machine::system::docker::Engine;
    use crate::machine::tools::install::Dependency;

    fn manual(reason: ManualReason, url: Option<&str>) -> Action {
        Action::Manual { interactions: Vec::new(), reason, dependency: Some(Dependency::Vagrant), url: url.map(str::to_owned) }
    }

    #[test]
    fn a_step_the_setup_doesnt_run_is_skipped_or_failed_saying_why() {
        assert!(matches!(left_alone(&manual(ManualReason::Distribution, None)), Some(Outcome::Skipped(_))));
        assert_eq!(
            left_alone(&manual(ManualReason::Vendor, Some("https://vendor.example"))),
            Some(Outcome::Skipped("links out: https://vendor.example".into()))
        );
        assert_eq!(left_alone(&manual(ManualReason::Vendor, None)), Some(Outcome::Skipped("links out: its vendor's site".into())));
        let blocked = Action::Blocked { reason: Unavailable::VagrantMissing };
        assert!(matches!(left_alone(&blocked), Some(Outcome::Failed(why)) if why.starts_with("can't run here: ")));
        assert_eq!(left_alone(&Action::Relogin), None, "the setup's own step");
    }

    #[test]
    fn a_dry_run_says_what_each_step_would_do() {
        let install = Action::Install { dependency: Dependency::Vagrant, interactions: Vec::new() };
        assert_eq!(would(&install).unwrap(), format!("would install {}", name(Dependency::Vagrant)));
        assert_eq!(would(&Action::Plugin { plugin: "vagrant-qemu".into() }).unwrap(), "would install the Vagrant plugin vagrant-qemu");
        assert_eq!(would(&Action::StartEngine { engine: Engine::Colima }).unwrap(), format!("would start {}", Engine::Colima.id()));
        assert_eq!(would(&Action::UseEngine { engine: Engine::Colima }).unwrap(), format!("would point Docker at {}", Engine::Colima.id()));
        assert!(would(&Action::ShareVirtualization { interactions: Vec::new() }).unwrap().contains("share the CPU's virtualization"));
        assert_eq!(would(&Action::Restart { feature: WindowsFeature::Wsl }).unwrap(), "would restart the computer to turn WSL 2 on");
        assert_eq!(would(&Action::Restart { feature: WindowsFeature::Hyperv }).unwrap(), "would restart the computer to turn Hyper-V on");
        assert_eq!(would(&Action::Relogin).unwrap(), "would sign out and back in");
        assert!(would(&Action::Blocked { reason: Unavailable::KvmSharesAfterRestart }).unwrap().starts_with("would restart the computer: "));
        assert_eq!(would(&Action::Blocked { reason: Unavailable::VagrantMissing }), None);
        assert_eq!(would(&manual(ManualReason::Vendor, None)), None);
    }

    #[tokio::test]
    async fn each_step_runs_by_the_windows_command_and_a_restart_is_left_to_say() {
        let tools = crate::runtime::providers::testing::fake(FakeProcesses::model(|_| Reply::fail(1, "refused")));
        let t = crate::testing::test_app::TestApp::on(tools.context().clone());
        let dirs = t.dirs();
        // Every tool refuses: each step the setup runs fails, saying why.
        let mut lines = Vec::new();
        for action in [
            Action::Install { dependency: Dependency::Vagrant, interactions: Vec::new() },
            Action::Plugin { plugin: "vagrant-qemu".into() },
            Action::StartEngine { engine: Engine::Colima },
            Action::UseEngine { engine: Engine::Colima },
        ] {
            let outcome = run_step(tools.context(), &dirs, &action, |l| lines.push(l)).await;
            assert!(matches!(outcome, Outcome::Failed(_)), "{action:?}: {outcome:?}");
        }
        // KVM's sharing is Linux's own (where nothing uses KVM in a test, it is done at once).
        let shared = run_step(tools.context(), &dirs, &Action::ShareVirtualization { interactions: Vec::new() }, |l| lines.push(l)).await;
        assert_eq!(matches!(shared, Outcome::Done(_)), cfg!(target_os = "linux"), "{shared:?}");
        assert_eq!(run_step(tools.context(), &dirs, &Action::Relogin, |_| {}).await, Outcome::Skipped("needs to sign out and back in".into()));
        assert!(matches!(run_step(tools.context(), &dirs, &manual(ManualReason::Vendor, None), |_| {}).await, Outcome::Skipped(_)));
    }

    #[tokio::test]
    async fn a_walk_stops_at_the_first_failed_step_when_asked() {
        let tools = crate::runtime::providers::testing::fake(FakeProcesses::model(|_| Reply::fail(1, "refused")));
        let t = crate::testing::test_app::TestApp::on(tools.context().clone());
        let report = system::system_check(tools.context(), t.dirs()).await;
        let mut events = Vec::new();
        // Ready for containers on a machine without them: its first step (WSL on Windows, Docker
        // elsewhere) is run, or left to the player where the guided setup doesn't install (an
        // unknown Linux), and ended.
        let wanted = Wanted { paths: vec![isothrum_machine::setup::SetupPath::Docker], ..Wanted::default() };
        let walked = walk((tools.context(), &t.dirs()), &wanted, report, OnFailure::Stop, |e| events.push(e)).await;
        assert!(format!("{events:?}").contains("Ended { item: "), "{walked:?}: {events:?}");
    }
}
