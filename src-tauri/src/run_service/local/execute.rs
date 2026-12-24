//! The bodies of the operations the local run service runs ([`execute`]), with the attack box's
//! glue around a launch, a resume and an attach or detach.

use std::sync::Arc;

use super::Log;
use crate::error::{Code, Error, Result};
use crate::platform::AppDirs;
use crate::run_service::{AttachPick, Request};
use crate::runtime::paths::lab_dir;
use crate::runtime::{Context, Runtime, attack_box};

/// The app an operation runs in: its folders, and what it reaches beyond them through.
#[derive(Clone, Copy)]
pub(super) struct Env<'a> {
    pub(super) dirs: &'a AppDirs,
    pub(super) ctx: &'a Context,
    pub(super) account: &'a crate::account::Context,
}

/// Runs `request` in the app `env`, its log lines to `log`; a stop once what
/// runs on its lab was ended: the run's operations cancelled in the runner service, then
/// `earlier_ended`, this process's own operations on it.
pub(super) async fn execute(env: Env<'_>, request: Request, earlier_ended: impl Future<Output = ()>, log: Log) -> Result<()> {
    let (dirs, rt) = (env.dirs, env.ctx);
    // Another process's operation on the lab's run (the command line, the app beside it):
    // refused before the launcher's own steps (a download, the attack box's spec), as the
    // runner service would refuse the run's.
    if !matches!(request, Request::Stop { .. }) && crate::runtime::isothrum::run_busy(dirs, request.lab_id()).await {
        return Err(Error::coded(Code::AlreadyInProgress));
    }
    match request {
        Request::Launch(launch) => {
            let line = |l: String| log(l);
            let crate::labs::PreparedLaunch { launch, place, .. } =
                crate::labs::prepare_launch((rt, dirs), &env.ctx.github, env.account, launch, &line).await?;
            let (id, runtime) = (launch.lab_id.clone(), launch.runtime);
            // Not where the lab is reachable (a read of the run the website alone asks for).
            let up = crate::labs::start((rt, dirs), &env.ctx.github, launch, place.destination(), line);
            Box::pin(up_with_box(env, &id, runtime, up, Arc::clone(&log))).await
        }
        Request::LaunchLocal { lab_id, src, runtime, placement } => {
            let line = Arc::clone(&log);
            let up = crate::labs::run_local((rt, dirs), &lab_id, &src, placement, move |l| line(l));
            Box::pin(up_with_box(env, &lab_id, runtime, up, log)).await
        }
        Request::Resume { lab_id, runtime } => {
            let line = Arc::clone(&log);
            let up = crate::runtime::resume_lab(dirs, &lab_id, runtime, move |l| line(l));
            Box::pin(up_with_box(env, &lab_id, runtime, up, log)).await
        }
        Request::Park { lab_id, runtime, mode } => Box::pin(crate::runtime::park_lab(dirs, &lab_id, runtime, mode, move |l| log(l))).await,
        Request::Provision { lab_id, runtime, machine } => {
            Box::pin(crate::runtime::provision_lab(dirs, &lab_id, runtime, machine.as_deref(), move |l| log(l))).await
        }
        Request::Stop { lab_id, runtime } => {
            // What this process ran on the lab is cut short at its next step; what it began in the
            // runner service is cancelled there, again until it has ended (a launch may begin its
            // next run operation, the attack box's, before it is cut).
            let ended = async {
                tokio::pin!(earlier_ended);
                loop {
                    crate::runtime::isothrum::end_operations(dirs, &lab_id).await;
                    tokio::select! {
                        () = &mut earlier_ended => break,
                        () = tokio::time::sleep(std::time::Duration::from_secs(1)) => {}
                    }
                }
            };
            let end_first = env.account.agent.colocations.retired_after(&lab_id, ended);
            crate::runtime::stop_lab((rt, dirs), &lab_id, runtime, end_first, move |l| log(l)).await
        }
        Request::AttachBox { lab_id, runtime, pick } => Box::pin(attach_box(env, &lab_id, runtime, pick, log)).await,
        Request::DetachBox { lab_id, runtime } => Box::pin(detach_box(rt, dirs, &lab_id, runtime, log)).await,
    }
}

/// Brings lab `id` up with `up` (a launch, an imported lab's too, or a resume), then adds its
/// attack box as the player's setting says ([`with_attack_box`]): the lab's failure is the
/// operation's, the box's never is.
pub(super) async fn up_with_box<T>(env: Env<'_>, id: &str, runtime: Runtime, up: impl Future<Output = Result<T>>, log: Log) -> Result<()> {
    Box::pin(up).await?;
    with_attack_box(env, id, runtime, log).await;
    Ok(())
}

/// Once lab `id` is up (a launch, an imported lab's too, or a resume, from the app, the command
/// line or the website), its attack box is added in the same operation when the player's setting
/// says so ("start it with each lab"), wherever the launcher reaches a run to put it in
/// ([`auto_attack_box`]).
pub(super) async fn with_attack_box(env: Env<'_>, id: &str, runtime: Runtime, log: Log) {
    let dirs = env.dirs;
    let settings = match crate::settings::settings_get(dirs) {
        Ok(settings) => settings,
        Err(e) => {
            log::warn!("the settings can't be read, so {id}'s attack box isn't added: {e}");
            return;
        }
    };
    // Whether the box can go in and isn't in already: the run's record and the lab's files say,
    // not a read of the run (a minute and more on Hyper-V, every VM asked), so the box's step
    // shows as soon as the lab is up instead of after a silent read under green steps.
    let status = async || {
        let dir = lab_dir(dirs, id)?;
        Ok(match attack_box::locate(dirs, &dir, id, runtime).await? {
            Some(_) => attack_box::AttackStatus { reachable: true, added: attack_box::added(&dir)?, ..attack_box::AttackStatus::default() },
            None => attack_box::AttackStatus::default(),
        })
    };
    let attach = async |pick: AttachPick| Box::pin(attach_box(env, id, runtime, pick, Arc::clone(&log))).await;
    auto_attack_box(&settings, status, attach, &|l| log(l)).await;
}

/// The attack box added to a lab just up, as `settings` say: only with "start it with each lab"
/// on, only where the launcher reaches a run to put it in (`status`: never beside a
/// cloud-services lab) and the box isn't in the lab already (one that is came up with
/// the lab's own start; added again, it would be a second box), from the saved image and with the
/// saved desktop choice (`attach`). The lab stays up and usable whatever happens to its box:
/// a box that can't be added is said in the log, never a failed launch.
pub(super) async fn auto_attack_box(
    settings: &crate::settings::Settings,
    status: impl AsyncFnOnce() -> Result<attack_box::AttackStatus>,
    attach: impl AsyncFnOnce(AttachPick) -> Result<()>,
    log: &(dyn Fn(String) + Sync),
) {
    if !settings.attack_auto {
        return;
    }
    let added = match status().await {
        Ok(s) if !s.reachable || s.added => return,
        Ok(_) => {
            log(crate::runtime::deploy_log::ADDING_ATTACK_BOX.to_owned());
            attach(AttachPick { network: None, image: settings.attack_image.clone(), desktop: settings.attack_desktop }).await
        }
        Err(e) => Err(e),
    };
    if let Err(e) = added {
        log(crate::runtime::deploy_log::attack_box_not_added(&e.to_string()));
    }
}

/// Adds the attack box to running lab `id` as a machine of it, on the network the learner picked
/// (else the seat the lab declares, else its first network), then brings the run up to date; a
/// container box pulls its image on the first add.
pub(super) async fn attach_box(env: Env<'_>, id: &str, runtime: Runtime, pick: AttachPick, log: Log) -> Result<()> {
    let dirs = env.dirs;
    let AttachPick { network, image, desktop } = crate::labs::tutorial::box_pick(id, pick);
    if let Some(image) = &image {
        crate::runtime::attack_box::check_image(image)?;
    }
    let run = crate::runtime::attack_box::reachable(dirs, &lab_dir(dirs, id)?, id, runtime).await?;
    let mut line = move |l: String| log(l);
    let image = image.unwrap_or_else(|| attack_box::default_image().to_owned());
    // The size the learner gave the box in Settings (unreadable: the box's own).
    let size = crate::settings::settings_get(dirs).map(|s| s.attack_size).unwrap_or_default();
    // The runner records the image its attach pulls (Storage cleans it).
    Box::pin(run.add(env.ctx, dirs, attack_box::Pick { image: &image, desktop, network: network.as_deref(), size }, &mut line)).await
}

/// Takes the attack box back out of running lab `id`, leaving the rest of the lab up.
pub(super) async fn detach_box(rt: &crate::runtime::Context, dirs: &AppDirs, id: &str, runtime: Runtime, log: Log) -> Result<()> {
    let dir = lab_dir(dirs, id)?;
    let run = crate::runtime::attack_box::reachable(dirs, &dir, id, runtime).await?;
    let mut line = move |l: String| log(l);
    Box::pin(run.remove(rt, dirs, &mut line)).await
}

#[cfg(test)]
mod attack_box_tests {
    use std::sync::Mutex;

    use super::*;
    use crate::settings::Settings;

    /// The box a launch adds with `settings`, the run reading as `status`, the add answering
    /// `added`: the pick it was asked for (none: not asked) and what the log said.
    async fn after_launch(settings: Settings, status: Result<attack_box::AttackStatus>, added: Result<()>) -> (Option<AttachPick>, Vec<String>) {
        let asked = Mutex::new(None);
        let said = Mutex::new(Vec::new());
        let attach = async |pick: AttachPick| {
            *asked.lock().unwrap() = Some(pick);
            added
        };
        auto_attack_box(&settings, async || status, attach, &|l| said.lock().unwrap().push(l)).await;
        (asked.into_inner().unwrap(), said.into_inner().unwrap())
    }

    fn reachable() -> attack_box::AttackStatus {
        attack_box::AttackStatus { reachable: true, ..attack_box::AttackStatus::default() }
    }

    fn on() -> Settings {
        Settings { attack_auto: true, attack_image: Some("kalilinux/kali-rolling:2026.3".into()), attack_desktop: true, ..Settings::default() }
    }

    #[tokio::test]
    async fn a_start_with_the_setting_on_adds_the_box_as_the_settings_say() {
        let (asked, said) = after_launch(on(), Ok(reachable()), Ok(())).await;
        let pick = asked.expect("the box is added in the launch");
        assert_eq!((pick.network, pick.image.as_deref(), pick.desktop), (None, Some("kalilinux/kali-rolling:2026.3"), true));
        assert_eq!(said, ["Adding the attack box…"], "the lab page's own step for it");
    }

    #[tokio::test]
    async fn a_box_that_cant_be_added_leaves_the_lab_up_and_says_so() {
        let (asked, said) = after_launch(on(), Ok(reachable()), Err(Error::Invalid("no space left on the device".into()))).await;
        assert!(asked.is_some());
        assert_eq!(
            said,
            ["Adding the attack box…", "The lab is up, but its attack box couldn't be added (no space left on the device). Add it from the lab's page."]
        );
        // Its place unreadable: the same, and nothing asked.
        let (asked, said) = after_launch(on(), Err(Error::Invalid("the run's status can't be read".into())), Ok(())).await;
        assert!(asked.is_none());
        assert!(said[0].contains("the run's status can't be read"), "{said:?}");
    }

    #[tokio::test]
    async fn no_box_is_added_with_the_setting_off_where_none_is_reached_or_one_runs() {
        let off = Settings { attack_auto: false, ..on() };
        assert_eq!(after_launch(off, Ok(reachable()), Ok(())).await, (None, Vec::new()));
        // On an ESXi host or beside cloud services: no run the launcher reaches.
        assert_eq!(after_launch(on(), Ok(attack_box::AttackStatus::default()), Ok(())).await, (None, Vec::new()));
        let running = attack_box::AttackStatus { added: true, running: true, ..reachable() };
        assert_eq!(after_launch(on(), Ok(running), Ok(())).await, (None, Vec::new()));
    }

    /// Regression: a box in the lab but stopped read as no box (`running` false), and the start
    /// added a second one, at the next address down with a new password.
    #[tokio::test]
    async fn a_box_in_the_lab_but_stopped_is_never_added_again() {
        let stopped = attack_box::AttackStatus { added: true, running: false, ..reachable() };
        assert_eq!(after_launch(on(), Ok(stopped), Ok(())).await, (None, Vec::new()));
    }
}
