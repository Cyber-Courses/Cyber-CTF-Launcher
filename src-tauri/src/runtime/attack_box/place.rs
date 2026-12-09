//! Where the lab the box joins runs, and how the box goes in and out of it there: the box added
//! to (or taken out of) the lab's spec, the lab regenerated for its form, then the run brought up
//! to date with the regenerated lab, with what changing it needs (a cloud account's credentials,
//! a server's connection). The same on every form; only the run and its place differ.

use std::path::{Path, PathBuf};

use crate::runtime::lab::Target;

use super::status::{AttackStatus, status_of};
use super::{Cpu, Inside, Kind, Shared};
use crate::error::{Error, Result};
use crate::platform::AppDirs;
use crate::runtime::host::{self, Failed, Host};
use crate::runtime::providers::Provider;
use crate::runtime::{Context, Runtime, lab};
use isothrum_machine::{Arch, HostOs};

/// The lab the box joins: its run (`host`, [`crate::runtime::host`]), its folder, the Isoloom
/// target it is generated for, and whether its machines are VMs (the box is Kali then) or
/// containers (the picked image).
pub(crate) struct Placed {
    /// Where the lab runs, and its run there.
    pub(crate) host: Host,
    /// The lab's folder.
    pub(crate) dir: PathBuf,
    /// The Isoloom target the lab is generated for.
    pub(crate) target: Target,
    /// Whether the lab's machines are VMs (the box is a Kali VM) rather than containers.
    pub(crate) vm: bool,
}

/// Where lab `id`, installed in `dir` and declared `runtime`, runs, as [`host::locate`] finds it:
/// its run on this machine, on a Proxmox or ESXi server or in a cloud account. `None` where the
/// launcher adds no box: beside cloud services, which have no machines for it to join
/// ([`Host::has_machines`]), wherever they run.
pub(crate) async fn locate(dirs: &AppDirs, dir: &Path, id: &str, runtime: Runtime) -> Result<Option<Placed>> {
    Ok(match host::locate(dirs, dir, id, runtime).await? {
        None => None,
        Some(host) if !host.has_machines() => None,
        // Its machines are VMs wherever its target runs them (on Proxmox, whatever its catalogue form).
        Some(host) => host.target().map(|target| Placed { target, host, dir: dir.to_path_buf(), vm: !matches!(target, Target::Docker | Target::CloudDocker) }),
    })
}

/// Where lab `id`'s attack box goes ([`locate`]), or the error an operation on the box gets when
/// the launcher reaches no run of the lab it could join.
pub(crate) async fn reachable(dirs: &AppDirs, dir: &Path, id: &str, runtime: Runtime) -> Result<Placed> {
    locate(dirs, dir, id, runtime)
        .await?
        .ok_or_else(|| Error::Invalid("This lab has no attack box the launcher can reach. Work from what the lab gives you.".into()))
}

/// What the learner picked for the box: the image a container box runs, and whether a VM box gets
/// Kali's desktop.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Pick<'a> {
    /// The image a container box runs.
    pub(crate) image: &'a str,
    /// A VM box gets Kali's desktop.
    pub(crate) desktop: bool,
    /// The lab network the box joins (else the seat the lab declares, else its first network).
    pub(crate) network: Option<&'a str>,
    /// Its size, as the learner gave it in Settings.
    pub(crate) size: super::BoxSize,
}

impl Placed {
    /// Adds the box onto the picked network (else the lab's first machine's), from the picked
    /// image beside containers, set up with `ctx`'s scripts, then brings the run up to date with it.
    ///
    /// A failure before the run could have changed puts the lab back as it was (the box out of
    /// its spec, its files regenerated): the box's spec or the lab's files couldn't be written,
    /// the run's place couldn't be reached, or the runner refused before acting (the run isn't
    /// up, another operation holds it). A failure while the runner changed the run keeps the box
    /// in the lab, so the learner's Stop retires whatever of it the run already has.
    ///
    /// A box in the lab already (one the run has stopped, or one whose add failed while the run
    /// changed) isn't added again: the run is brought up to date with the lab as it is, which
    /// starts it where it was, with its password and seat; `pick` is the first add's.
    pub(crate) async fn add(&self, ctx: &Context, dirs: &AppDirs, pick: Pick<'_>, log: &mut (impl FnMut(String) + Send)) -> Result<()> {
        if super::added(&self.dir)? {
            lab::prepare(&self.dir, self.target)?;
            return self.host.update(dirs, log).await.map_err(|f| f.error);
        }
        let kind = match super::desktop_pick(pick.image) {
            _ if self.vm => Kind::Vm { desktop: pick.desktop },
            Some(image) => Kind::ContainerDesktop { image },
            None => Kind::Container { image: pick.image },
        };
        let shared = self.shared_folder(dirs, log).await?;
        let scripts = ctx.scripts.scripts(dirs, log).await?;
        let written = super::add(&self.dir, kind, self.cpu(), pick.network, Inside { scripts: &scripts, shared: shared.as_ref(), size: pick.size })
            .and_then(|()| lab::prepare(&self.dir, self.target).map(drop));
        let failed = match written {
            Err(error) => Failed { error, run_changed: false },
            Ok(()) => match self.host.update(dirs, log).await {
                Ok(()) => return Ok(()),
                Err(failed) => failed,
            },
        };
        if !failed.run_changed
            && let Err(e) = self.undo_add()
        {
            log::warn!("couldn't put the lab back as it was after a failed attack box add: {e}");
        }
        Err(failed.error)
    }

    /// The lab as it was before an add: the box out of its spec, its files regenerated.
    fn undo_add(&self) -> Result<()> {
        super::remove(&self.dir)?;
        lab::prepare(&self.dir, self.target).map(drop)
    }

    /// Takes the box out: retired from the run (what the update wouldn't remove itself), out of
    /// the lab, then the run brought up to date. Nothing to do when the lab hasn't it.
    pub(crate) async fn remove(&self, dirs: &AppDirs, log: &mut impl FnMut(String)) -> Result<()> {
        if !super::added(&self.dir)? {
            return Ok(());
        }
        self.host.retire(dirs, &super::name(&self.dir)?, log).await?;
        super::remove(&self.dir)?;
        lab::prepare(&self.dir, self.target)?;
        self.host.update(dirs, log).await.map_err(|f| f.error)
    }

    /// The box as the lab page shows it: read by its name from the run's status (down before
    /// the lab's files exist), with the networks it can join ([`super::networks`]).
    pub(crate) async fn status(&self) -> Result<AttackStatus> {
        let super::Networks { pickable, default } = super::networks(&self.dir)?;
        let mut seen = match self.host.run_status().await? {
            None => AttackStatus { vm: self.vm, ..AttackStatus::default() },
            Some(status) => {
                let name = super::name(&self.dir)?;
                // The network the box joined, as the lab's spec (with the box added) says.
                let spec = lab::lab(&self.dir)?.spec();
                let network = spec.machines.get(&name).and_then(|m| m.networks.keys().next().cloned());
                let declared = network.as_deref().and_then(|net| declared_address(&self.dir, &name, net, self.vm));
                status_of(&status, &name, network.as_deref(), declared.as_deref(), self.vm)
            }
        };
        let console = screen(seen.console.take(), seen.running, self.has_desktop()?, self.vm && super::headless_vm(&self.dir)?);
        Ok(AttackStatus { reachable: true, added: super::added(&self.dir)?, networks: pickable, default_network: default, console, ..seen })
    }

    /// Whether the box is a container with a desktop the launcher can show: one from the attack
    /// image's desktop build, in a lab run on this computer (its screen is carried by an `exec`
    /// into the container, [`Placed::desktop_command`]).
    fn has_desktop(&self) -> Result<bool> {
        Ok(!self.vm && self.local() && super::container_desktop(&self.dir)?.is_some())
    }

    /// The command that carries the screen of the box `machine`, when it is a container with a
    /// desktop ([`Placed::has_desktop`]); none for any other machine.
    pub(crate) async fn desktop_command(&self, machine: &str) -> Result<Option<isothrum_runner::ShellCommand>> {
        if !self.has_desktop()? || super::container_desktop(&self.dir)?.as_deref() != Some(machine) {
            return Ok(None);
        }
        let shell = self.shell_command().await?;
        super::desktop_command(&shell).map(Some).ok_or_else(|| Error::Invalid("the attack box's desktop can't be reached in this run".into()))
    }

    /// The command that opens a shell into the box, as the player's account ([`super::PLAYER`]).
    pub(crate) async fn shell_command(&self) -> Result<isothrum_runner::ShellCommand> {
        self.host.console(&super::name(&self.dir)?, Some(super::PLAYER)).await
    }

    /// The learner's shared folder for the box, when it is on and the lab runs where a machine
    /// can mount a folder of this computer ([`shares_folders`]); otherwise none, `log` saying why
    /// when it is on (or when the setting or the folder can't be used). Refused when the
    /// hypervisor lacks what it shares the folder through (libvirt's or QEMU's virtiofsd on Linux,
    /// [`crate::runtime::providers::can_share`]): said before the box is added, not as the
    /// hypervisor's failure once its VM starts. Squashed where the hypervisor writes it as its
    /// owner whoever writes ([`squashed`]).
    async fn shared_folder(&self, dirs: &AppDirs, log: &mut impl FnMut(String)) -> Result<Option<Shared>> {
        let folder = match crate::shared_folder::current(dirs) {
            Ok(Some(folder)) => folder,
            Ok(None) => return Ok(None),
            Err(e) => {
                log(format!("The shared folder isn't mounted in the attack box: {e}."));
                return Ok(None);
            }
        };
        // The run's record says its hypervisor: no status read (a `vagrant status`) for it.
        let provider = if self.host.is_here() {
            match self.host.run.recorded_provider().await {
                Ok(provider) => provider,
                Err(e) => {
                    log::warn!("couldn't read the lab's hypervisor for the shared folder: {e}");
                    None
                }
            }
        } else {
            None
        };
        let os = isothrum_runner::this_host();
        if shares_folders(self.local(), self.target, provider.as_deref(), os) {
            if let Some(p) = provider.as_deref().and_then(Provider::from_id) {
                crate::runtime::providers::can_share(p)?;
            }
            return Ok(Some(Shared { folder, squashed: squashed(provider.as_deref(), os) }));
        }
        let why = match provider.as_deref() {
            _ if !self.local() => "a lab on a server or in a cloud account can't reach a folder of this computer".to_owned(),
            Some(p) => format!("{p} can't share a folder of this computer with a VM"),
            None => "the lab's hypervisor isn't known, so sharing a folder with its VM isn't assumed".to_owned(),
        };
        log(format!("The shared folder isn't mounted in the attack box here: {why}."));
        Ok(None)
    }

    /// The box's CPU on this computer ([`box_cpu`]).
    fn cpu(&self) -> Cpu {
        box_cpu(isothrum_runner::this_arch(), self.local(), self.target)
    }

    /// Whether the box runs here, on this machine.
    fn local(&self) -> bool {
        self.host.is_here()
    }
}

/// The screen the lab page offers for the box: the run's (`seen`); a container with a desktop the
/// launcher shows ([`Placed::has_desktop`]) gets its own once it runs; a VM without a desktop
/// (`headless`) none, its screen being a login prompt: its shell is the way in.
fn screen(seen: Option<crate::runtime::Console>, running: bool, desktop: bool, headless: bool) -> Option<crate::runtime::Console> {
    match seen {
        None if running && desktop => Some(crate::runtime::Console::vnc()),
        Some(_) if headless => None,
        seen => seen,
    }
}

/// Whether a machine of a lab of `target` can mount a folder of this computer (`os`, as Rust
/// names it), the lab run here (`local`) on `provider` (its hypervisor, for a VM form): Docker
/// binds it; a local VM shares it with its hypervisor's two-way folder type, which QEMU only has
/// on Linux (virtiofsd) and Hyper-V doesn't have without a password at every start (Isoloom's
/// `host_folders`); a lab on a server or in a cloud account can't reach this computer. The
/// integration tests' `shared_for` (`tests/integration/run.sh`) lists the same hypervisors, as
/// a test here checks.
fn shares_folders(local: bool, target: Target, provider: Option<&str>, os: HostOs) -> bool {
    match target {
        _ if !local => false,
        Target::Docker => true,
        Target::Vagrant => provider.and_then(Provider::from_id).is_some_and(|p| p.shares_folders_on(os)),
        _ => false,
    }
}

/// Whether the shared folder, mounted in a box on `provider` (its hypervisor; none for a
/// container) here on `os`, is written as its owner whichever account writes
/// ([`Provider::squashes_folder_writers_on`]: QEMU on Linux). Docker binds the folder, its ids as
/// they are; the other hypervisors' folders let an account in through the folder's group.
fn squashed(provider: Option<&str>, os: HostOs) -> bool {
    provider.and_then(Provider::from_id).is_some_and(|p| p.squashes_folder_writers_on(os))
}

/// The box's CPU for a lab of `target`, run on this computer (`local`) or not, `arch` being this
/// computer's: this computer's own where the lab runs on it and it is
/// Arm (a lab's machines are amd64 unless they say otherwise), whatever the OS; the lab's on a server or in a cloud account, and
/// on an x86 computer.
fn box_cpu(arch: Arch, local: bool, target: Target) -> Cpu {
    let native = matches!(target, Target::Docker | Target::Vagrant);
    if local && native && arch == Arch::Arm64 { Cpu::Arm } else { Cpu::Lab }
}

/// The address the lab's spec gives machine `name` on `network` in the form it runs in (its
/// Docker address in a container, its own as a VM); none when the spec can't be read.
fn declared_address(dir: &Path, name: &str, network: &str, vm: bool) -> Option<String> {
    let snapshot = lab::resolved(dir).ok()?;
    let key = if vm { "addresses" } else { "docker_addresses" };
    snapshot["machines"][name][key][network].as_str().map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use isothrum_runner::fake::{FakeProcesses, Reply};

    use super::*;
    use crate::runtime::isothrum;
    use crate::testing::Switch;

    /// Every file of the lab's generated module for `cloud` (a container lab, `cloud-docker`), by
    /// its path under it.
    fn module(dir: &Path, cloud: &str) -> Vec<(PathBuf, String)> {
        let root = lab::terraform(dir, Runtime::Docker, cloud).0;
        let mut files = Vec::new();
        let mut todo = vec![root.clone()];
        while let Some(d) = todo.pop() {
            for entry in std::fs::read_dir(&d).unwrap().map(std::result::Result::unwrap) {
                let path = entry.path();
                if path.is_dir() {
                    todo.push(path);
                } else {
                    files.push((path.strip_prefix(&root).unwrap().to_path_buf(), std::fs::read_to_string(&path).unwrap_or_default()));
                }
            }
        }
        files.sort();
        files
    }

    /// A Terraform whose sign-in to AWS runs out once `ran_out` is on: its apply then refuses, as
    /// Terraform's AWS provider says it.
    fn signing_out(ran_out: Switch) -> FakeProcesses {
        FakeProcesses::model(move |call| match call.args.first().map(String::as_str) {
            // The runner's key, which the lab's instances let in.
            _ if call.program.ends_with("ssh-keygen") => {
                if let Some(key) = call.args.iter().skip_while(|a| *a != "-f").nth(1) {
                    std::fs::write(key, "private").unwrap();
                    std::fs::write(format!("{key}.pub"), "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAItest runner").unwrap();
                }
                Reply::ok("")
            }
            Some("version") => Reply::ok(r#"{"terraform_version":"1.10.5"}"#),
            Some("show") => Reply::ok(
                r#"{"values":{"root_module":{"resources":[{"address":"aws_instance.web","mode":"managed","type":"aws_instance","values":{"id":"i-1"}}]}}}"#,
            ),
            Some("output") => Reply::ok("{}"),
            Some("apply") if ran_out.is_on() => Reply::fail(
                1,
                "Error: failed to refresh cached credentials: login session has expired, please reauthenticate\n  with provider[\"registry.terraform.io/hashicorp/aws\"]",
            ),
            Some("apply") => isothrum::scripted_apply(call),
            _ => Reply::ok(""),
        })
    }

    /// An add in a cloud account whose sign-in ran out is refused before the run could change (the
    /// runner's report says it didn't): the box out of the lab's spec again, its files as they were.
    #[tokio::test]
    async fn an_attack_box_refused_for_an_expired_cloud_sign_in_leaves_the_lab_as_published() {
        let dir = crate::runtime::test_support::write_lab(
            "version: 1\nname: t\nnetworks: { lan: { cidr: 10.70.0.0/24 } }\nmachines:\n  web: { app: { image: nginx }, networks: { lan: 10 } }\n",
        );
        let target = lab::terraform(&dir, Runtime::Docker, "aws").1;
        lab::prepare(&dir, target).unwrap();
        let home = dir.join("home");
        let runner_home = crate::runtime::paths::runner_home_in(&home);
        // Terraform, whose sign-in to AWS runs out once the lab is up.
        let expired = Switch::default();
        let fake = Arc::new(signing_out(expired.clone()));
        let mut config = isothrum_runner::RunnerConfig::new(runner_home.clone());
        config.processes = Arc::clone(&fake) as Arc<dyn isothrum_runner::ProcessRunner>;
        let place = isothrum::CloudPlace { region: Some("eu-west-3".into()), allowed_cidr: Some("203.0.113.7/32".into()), ..isothrum::CloudPlace::default() };
        let run = isothrum::Deployment::in_cloud_with(config, &dir, "t", (Runtime::Docker, "aws"), place).unwrap();
        run.up(isothrum::Inputs::default(), None, &mut |_| {}).await.unwrap();
        expired.turn_on();
        let before = module(&dir, "aws");
        let conn = crate::runtime::server::Connection {
            id: String::new(),
            provider: crate::runtime::providers::Provider::Aws,
            name: "aws".into(),
            env: Vec::new(),
            tf_vars: Vec::new(),
            tf_env: Vec::new(),
            region: None,
            auto_stop_hours: None,
        };
        let placed = Placed { host: Host { run, conn: Some(conn) }, dir: dir.to_path_buf(), target, vm: false };
        let dirs = AppDirs::new(Some(home), None);
        let err = placed
            .add(
                &crate::testing::context(),
                &dirs,
                Pick { image: "kalilinux/kali-rolling", desktop: false, network: None, size: super::super::BoxSize::default() },
                &mut |_| {},
            )
            .await
            .unwrap_err();
        assert!(err.to_string().starts_with("Your sign-in to AWS has expired"), "{err}");
        assert!(!super::super::added(&dir).unwrap(), "the box is out of the lab's spec again");
        assert!(!dir.join(lab::overlay::FILE).exists(), "and the launcher's layer gone");
        assert_eq!(module(&dir, "aws"), before, "the lab's files as they were");
        // The runner's store (`state.db` in its home, held by its service until it ends) and the
        // app's (read for the shared folder) are open files in the lab's folder, which Windows
        // won't remove while they are.
        drop(placed);
        isothrum::stop_service(&runner_home).await;
        crate::store::forget(dirs.data().unwrap());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The shell the lab page opens into the box in lab `dir`, generated for `target`, run on
    /// this computer by `run`.
    async fn box_shell(dir: &Path, target: Target, run: Result<isothrum::Deployment>, vm: bool) -> isothrum_runner::ShellCommand {
        lab::prepare(dir, target).unwrap();
        let placed = Placed { host: Host::here(run.unwrap()), dir: dir.to_path_buf(), target, vm };
        placed.shell_command().await.unwrap()
    }

    #[tokio::test]
    async fn the_box_shell_opens_as_the_player_account_on_every_local_form() {
        // Regression: it opened as the account the way in logs in as: root in a container,
        // `vagrant` in a VM (on Windows' Hyper-V as elsewhere).
        use super::super::{NAME, PLAYER};
        let lab = |machine: &str| {
            crate::runtime::test_support::write_lab(&format!(
                "version: 1\nname: t\nnetworks: {{ lan: {{ cidr: 10.70.0.0/24 }} }}\nmachines:\n  web: {{ {machine}, networks: {{ lan: 10 }} }}\n"
            ))
        };
        let dir = lab("app: { image: nginx }");
        super::super::add(
            &dir,
            Kind::Container { image: "kalilinux/kali-rolling" },
            Cpu::Lab,
            None,
            Inside { scripts: &super::super::test_scripts(), shared: None, size: crate::runtime::attack_box::BoxSize::default() },
        )
        .unwrap();
        let home = dir.join("home");
        // A runner that never reaches this host's tools: the shell is worked out, nothing runs.
        crate::testing::service::serve_silent(&home);
        let shell = box_shell(&dir, Target::Docker, isothrum::Deployment::docker(&home, &dir, "t"), false).await;
        let line = shell.args.join(" ");
        assert!(line.contains(&format!(" exec --user {PLAYER} {NAME} sh -c ")), "a container: exec as the account: {line}");
        let compose = std::fs::read_dir(&shell.cwd).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "yml"));
        let compose: String = compose.map(|p| std::fs::read_to_string(p).unwrap()).collect();
        assert!(compose.contains(&format!("account={PLAYER} shared=/shared password_hash=")), "the box makes its account where it starts: {compose}");

        // A container box with a desktop: its screen goes through the same exec, into the box alone.
        let placed = |dir: &Path, home: &Path, vm| Placed {
            host: Host::here(isothrum::Deployment::docker(home, dir, "t").unwrap()),
            dir: dir.to_path_buf(),
            target: Target::Docker,
            vm,
        };
        assert_eq!(placed(&dir, &home, false).desktop_command(NAME).await.unwrap(), None, "a headless box has no screen");
        super::super::remove(&dir).unwrap();
        let desktop = Kind::ContainerDesktop { image: super::super::DESKTOP_IMAGE };
        super::super::add(
            &dir,
            desktop,
            Cpu::Lab,
            None,
            Inside { scripts: &super::super::test_scripts(), shared: None, size: crate::runtime::attack_box::BoxSize::default() },
        )
        .unwrap();
        lab::prepare(&dir, Target::Docker).unwrap();
        let screen = placed(&dir, &home, false).desktop_command(NAME).await.unwrap().expect("the desktop's command");
        assert!(screen.args.join(" ").ends_with(&format!(" exec -T --user {PLAYER} {NAME} cyberctf-desktop connect")), "{:?}", screen.args);
        assert_eq!(placed(&dir, &home, false).desktop_command("web").await.unwrap(), None, "a target has none");
        assert_eq!(placed(&dir, &home, true).desktop_command(NAME).await.unwrap(), None, "a VM box's screen is the run's");

        let dir = lab("os: debian@12");
        super::super::add(
            &dir,
            Kind::Vm { desktop: false },
            Cpu::Lab,
            None,
            Inside { scripts: &super::super::test_scripts(), shared: None, size: crate::runtime::attack_box::BoxSize::default() },
        )
        .unwrap();
        let home = dir.join("home");
        crate::testing::service::serve_silent(&home);
        let shell = box_shell(&dir, Target::Vagrant, isothrum::Deployment::vm(&home, &dir, "t"), true).await;
        assert_eq!(shell.args[..3], ["ssh", NAME, "-c"], "{:?}", shell.args);
        assert!(shell.args[3].contains(&format!("exec sudo -iu {PLAYER}")), "a VM: a sudo login as the account: {:?}", shell.args);
    }

    /// A headless VM box offers no screen (it showed a bare login prompt), only its shell; a VM
    /// box with Kali's desktop keeps the run's, and a container's desktop gets the launcher's.
    #[test]
    fn a_headless_vm_box_offers_no_screen_the_desktop_ones_do() {
        use crate::runtime::Console;
        assert_eq!(screen(Some(Console::vnc()), true, false, true), None, "a headless VM box");
        assert_eq!(screen(Some(Console::vnc()), true, false, false), Some(Console::vnc()), "a VM box with a desktop");
        assert_eq!(screen(None, true, true, false), Some(Console::vnc()), "a container box with a desktop, once it runs");
        assert_eq!(screen(None, false, true, false), None, "not before");
        assert_eq!(screen(None, true, false, false), None, "a container box without one");
    }

    /// Regression: on QEMU under Linux the player (uid 1001) couldn't create a file in the shared
    /// folder ("Operation not permitted"): it joined the folder's group (1000) and wrote through
    /// it, which vagrant-qemu's unprivileged virtiofsd refuses. There alone the folder is squashed
    /// (its group is the player's own); every other form shares it as before.
    #[test]
    fn the_player_joins_the_shared_folders_group_except_where_qemus_virtiofsd_squashes_every_writer() {
        assert!(squashed(Some("qemu"), HostOs::Linux), "QEMU's unprivileged virtiofsd");
        for p in ["virtualbox", "vmware_desktop", "parallels", "utm", "libvirt"] {
            for os in isothrum_machine::host::ALL_OSES {
                assert!(!squashed(Some(p), os), "{p} on {os:?}");
            }
        }
        assert!(!squashed(Some("qemu"), HostOs::Macos) && !squashed(None, HostOs::Linux), "QEMU elsewhere; a container (Docker binds it)");
    }

    #[test]
    fn the_shared_folder_reaches_the_box_wherever_the_lab_runs_on_this_computer_and_can_share_it() {
        assert!(shares_folders(true, Target::Docker, None, HostOs::Macos), "Docker binds it");
        for p in ["virtualbox", "vmware_desktop", "parallels", "utm"] {
            assert!(shares_folders(true, Target::Vagrant, Some(p), HostOs::Macos), "{p}");
        }
        assert!(shares_folders(true, Target::Vagrant, Some("qemu"), HostOs::Linux), "QEMU with virtiofsd");
        assert!(!shares_folders(true, Target::Vagrant, Some("qemu"), HostOs::Macos), "no virtiofsd on macOS");
        assert!(!shares_folders(true, Target::Vagrant, Some("hyperv"), HostOs::Windows), "SMB asks for a password");
        assert!(!shares_folders(true, Target::Vagrant, None, HostOs::Linux), "an unknown hypervisor: not assumed");
        for t in [Target::CloudDocker, Target::CloudVm, Target::Proxmox, Target::Vagrant] {
            assert!(!shares_folders(false, t, Some("virtualbox"), HostOs::Linux), "{t:?} away from this computer");
        }
    }

    /// Whether the integration tests' `shared_for` (`tests/integration/run.sh`) gives a VM
    /// box on `provider` a shared folder on `os`, read from its `case` arms: a plain `echo`
    /// always, one behind `uname -s` = Linux only there, any other arm none.
    fn script_shares(script: &str, provider: &str, os: HostOs) -> bool {
        let body = script.split("shared_for() {").nth(1).and_then(|b| b.split("esac").next()).expect("shared_for's case");
        let arm = body.lines().filter_map(|l| l.split_once(')')).find(|(pattern, _)| pattern.split('|').any(|p| p.trim() == provider));
        match arm {
            Some((_, action)) if action.contains("uname -s") => action.contains("= Linux") && os == HostOs::Linux,
            Some((_, action)) => action.contains("echo"),
            None => false,
        }
    }

    #[test]
    fn the_integration_tests_share_a_folder_on_the_same_hypervisors_as_the_launcher() {
        let script = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/integration/run.sh")).unwrap();
        for provider in crate::runtime::providers::Provider::ALL.map(crate::runtime::providers::Provider::id) {
            for os in isothrum_machine::host::ALL_OSES {
                assert_eq!(
                    script_shares(&script, provider, os),
                    shares_folders(true, Target::Vagrant, Some(provider), os),
                    "{provider} on {os:?}: shared_for and shares_folders disagree"
                );
            }
        }
    }

    /// Every computer the launcher ships for, as Rust names its CPU: Apple Silicon and Intel Macs,
    /// Windows on x64 and Arm, Linux on x64 and Arm.
    const ARM: Arch = Arch::Arm64;
    const X86: Arch = Arch::Amd64;

    #[test]
    fn on_an_arm_computer_the_box_of_a_lab_here_runs_natively_on_every_local_form() {
        for target in [Target::Docker, Target::Vagrant] {
            assert_eq!(box_cpu(ARM, true, target), Cpu::Arm, "{target:?}");
        }
    }

    #[test]
    fn on_an_x86_computer_the_box_takes_the_labs_cpu() {
        for target in [Target::Docker, Target::Vagrant] {
            assert_eq!(box_cpu(X86, true, target), Cpu::Lab, "{target:?}");
        }
    }

    #[test]
    fn on_a_server_or_in_a_cloud_account_the_box_takes_the_labs_cpu_whatever_this_computer_is() {
        for arch in [ARM, X86] {
            for target in [Target::Vagrant, Target::Proxmox, Target::CloudDocker, Target::CloudVm] {
                assert_eq!(box_cpu(arch, false, target), Cpu::Lab, "{arch:?} {target:?}");
            }
        }
    }
}
