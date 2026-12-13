//! This machine's commands: its report and metrics, the setup self-tests, the engines, the
//! workloads and storage the Machine page shows, and the tools Cyber CTF installs.

use tauri::ipc::Channel;

use crate::AppHandle;
use crate::app::setup_window;
use crate::error::{Error, Result};
use crate::machine::images;
use crate::machine::selftest::{self, Kind};
use crate::machine::setup::WindowsFeature;
use crate::machine::storage::{self, Storage};
use crate::machine::system::metrics::{self, MachineMetrics};
use crate::machine::system::reopen;
use crate::machine::system::{self, SystemReport, docker, restart};
use crate::machine::tools::install::{self, Dependency};
use crate::machine::tools::ovftool;
use crate::machine::tools::steps::Progress;
use crate::machine::tools::uninstall::{self, Installed};
use crate::machine::workloads::{self, Workload};
use crate::platform::AppDirs;
use crate::runtime::providers::Provider;
use crate::runtime::selftest_report::Event;

use super::lines;

/// What this machine has installed and can run (see [`system::system_check`]).
#[tauri::command]
pub async fn system_check(app: AppHandle) -> SystemReport {
    let rt = super::runtime_of(&app);
    system::system_check(&rt, AppDirs::from(&app)).await
}

/// This machine's CPU, memory and disk use now.
#[tauri::command]
pub async fn machine_metrics(app: AppHandle) -> MachineMetrics {
    let rt = super::runtime_of(&app);
    metrics::machine_metrics(&rt).await
}

/// Opens the machine setup window, at `step` when given, for the hypervisor `provider` when
/// given (a Machine page row's Fix).
#[tauri::command]
pub async fn machine_open_setup(app: AppHandle, step: Option<String>, provider: Option<crate::runtime::providers::Provider>) -> Result<()> {
    setup_window::open(&app, step.as_deref(), provider)
}

/// Restarts the computer, for `reason`: turning `feature` on finishes (WSL 2, Hyper-V).
#[tauri::command]
pub async fn machine_restart(app: AppHandle, reason: String, feature: WindowsFeature) -> Result<()> {
    let rt = super::runtime_of(&app);
    restart::machine_restart(&rt, AppDirs::from(&app), tauri::Manager::state::<restart::Restart>(&app).inner(), reason, feature).await
}

/// Restarts this Linux computer now, for a group joined since the session started (kvm).
#[tauri::command]
pub async fn machine_reboot(app: AppHandle) -> Result<()> {
    let rt = super::runtime_of(&app);
    crate::machine::system::reboot::machine_reboot(&rt).await
}

/// Opens this app once at the next sign-in, while the setup waits for a restart or a new login
/// (see [`reopen::register`]); whether it was written.
#[tauri::command]
pub fn reopen_at_next_sign_in(app: AppHandle) -> bool {
    let rt = super::runtime_of(&app);
    reopen::register(&rt)
}

/// Makes `engine` Docker's current context.
#[tauri::command]
pub async fn docker_use_engine(app: AppHandle, engine: String) -> Result<()> {
    let rt = super::runtime_of(&app);
    docker::docker_use_engine(&rt, engine).await
}

/// Starts the Docker engine `engine`.
#[tauri::command]
pub async fn docker_start_engine(app: AppHandle, engine: String) -> Result<()> {
    let rt = super::runtime_of(&app);
    docker::docker_start_engine(&rt, engine).await
}

/// How much `image` would download, when the registry says.
#[tauri::command]
pub async fn image_download_size(image: String) -> Option<u64> {
    images::image_download_size(image).await
}

/// Runs the setup self-test of `kind`, its steps sent on `events` (see [`selftest::machine_selftest`]):
/// on `provider` for a VM, on the Docker CLI `context` (one engine among several) for containers.
#[tauri::command]
pub async fn machine_selftest(app: AppHandle, kind: Kind, provider: Option<Provider>, context: Option<String>, events: Channel<Event>) -> Result<()> {
    let rt = super::runtime_of(&app);
    selftest::machine_selftest((&rt, AppDirs::from(&app)), kind, provider, context, move |e| {
        let _ = events.send(e);
    })
    .await
}

/// Downloads what the self-test of `kind` needs ahead of it: on `provider` for a VM, on the
/// Docker CLI `context` the container test will run on.
#[tauri::command]
pub async fn machine_selftest_prefetch(app: AppHandle, kind: Kind, provider: Option<Provider>, context: Option<String>) -> Result<()> {
    let rt = super::runtime_of(&app);
    selftest::machine_selftest_prefetch(&rt, AppDirs::from(&app), kind, provider, context.as_deref()).await
}

/// The labs running on this machine.
#[tauri::command]
pub async fn machine_workloads(app: AppHandle) -> Result<Vec<Workload>> {
    workloads::machine_workloads(AppDirs::from(&app)).await
}

/// Stops the workload `id` of `kind`.
#[tauri::command]
pub async fn machine_workload_stop(app: AppHandle, kind: workloads::WorkloadKind, id: String) -> Result<()> {
    workloads::machine_workload_stop(&app, kind, id).await
}

/// What Cyber CTF's labs and images take on disk.
#[tauri::command]
pub async fn machine_storage(app: AppHandle, extra_images: Vec<String>) -> Result<Storage> {
    storage::machine_storage(AppDirs::from(&app), extra_images).await
}

/// Removes what Cyber CTF stored that no lab needs now; the bytes freed.
#[tauri::command]
pub async fn machine_storage_clean(app: AppHandle, extra_images: Vec<String>) -> Result<u64> {
    storage::machine_storage_clean(AppDirs::from(&app), extra_images).await
}

/// Installs `dependency`, each command, its output and what each step asks of the player sent on
/// `events`. It accepts nothing on their behalf.
#[tauri::command]
pub async fn install_dependency(app: AppHandle, dependency: Dependency, events: Channel<Progress>) -> Result<()> {
    let rt = super::runtime_of(&app);
    install::install_dependency(&rt, AppDirs::from(&app), dependency, progress(events)).await
}

/// Installs the Vagrant plugin `plugin`, its output sent on `logs`.
#[tauri::command]
pub async fn install_vagrant_plugin(app: AppHandle, plugin: String, logs: Channel<String>) -> Result<()> {
    let rt = super::runtime_of(&app);
    install::install_vagrant_plugin(&rt, plugin, lines(logs)).await
}

/// Lets VirtualBox share the CPU's virtualization with KVM (Linux), each command, its output and
/// its password prompt sent on `events`.
#[tauri::command]
pub async fn machine_share_virtualization(app: AppHandle, events: Channel<Progress>) -> Result<()> {
    let rt = super::runtime_of(&app);
    install::share_virtualization(&rt, progress(events)).await.map(drop)
}

/// An install's progress sent on `events`.
fn progress(events: Channel<Progress>) -> impl FnMut(Progress) + Send {
    move |p| {
        let _ = events.send(p);
    }
}

/// The tools Cyber CTF installed, which Cleanup may remove.
#[tauri::command]
pub async fn installed_tools(app: AppHandle) -> Vec<Installed> {
    let rt = super::runtime_of(&app);
    uninstall::installed_tools(&rt, AppDirs::from(&app)).await
}

/// Removes `dependency`, which Cyber CTF installed, its output sent on `logs`.
#[tauri::command]
pub async fn uninstall_dependency(app: AppHandle, dependency: Dependency, logs: Channel<String>) -> Result<()> {
    let rt = super::runtime_of(&app);
    uninstall::uninstall_dependency(&rt, AppDirs::from(&app), dependency, lines(logs)).await
}

/// The OVF Tool's version and where it was found, for the ESXi server setup (see
/// [`ovftool::check`]): the machine check leaves it out.
#[tauri::command]
pub async fn ovftool_check(app: AppHandle) -> ovftool::OvftoolCheck {
    let rt = super::runtime_of(&app);
    ovftool::check(&rt, &AppDirs::from(&app)).await
}

/// Places the OVF Tool unpacked at `folder` (which the player picked) in the app's own folder,
/// once verified as VMware's (see [`ovftool::place`]).
#[tauri::command]
pub async fn ovftool_place(app: AppHandle, folder: String) -> Result<ovftool::Outcome> {
    let rt = super::runtime_of(&app);
    ovftool::place(&rt, &AppDirs::from(&app), std::path::Path::new(&folder)).await
}

/// Adds this Windows account to "Hyper-V Administrators" (one administrator prompt), so Vagrant
/// can drive Hyper-V for it from the next sign-in on (#185): isothrum-machine's
/// [`join_hyperv_admins`](isothrum_machine::setup::join_hyperv_admins). Refused off Windows.
#[tauri::command]
pub async fn hyperv_join_admins(app: AppHandle) -> Result<()> {
    use isothrum_machine::install::{StepFailed, exit_codes::Known};
    let rt = super::runtime_of(&app);
    let cx = rt.machine();
    if cx.host.os != isothrum_machine::HostOs::Windows {
        return Err(Error::Invalid("Hyper-V is only on Windows.".into()));
    }
    isothrum_machine::setup::join_hyperv_admins(&cx, &mut |_| {}).await.map_err(|failed| match failed {
        StepFailed::Exited { known: Some(Known::Cancelled), .. } => {
            Error::Invalid("The Windows permission prompt was declined, so nothing was changed. Try again and choose Yes.".into())
        }
        failed => Error::Invalid(format!("Windows couldn't add your account to Hyper-V Administrators ({failed}).")),
    })
}

#[cfg(test)]
mod tests {
    use tauri::Manager;

    use super::*;
    use crate::testing::test_app::TestApp;

    /// Nothing downloaded yet: nothing listed and nothing removed; Docker and Vagrant are asked
    /// only what they hold (an unscripted call fails the test).
    #[tokio::test]
    async fn nothing_downloaded_is_listed_nor_removed_through_the_commands() {
        use isothrum_runner::fake::{FakeProcesses, Reply};
        let tools = crate::runtime::providers::testing::fake(
            FakeProcesses::script().allow("docker image ls -q --no-trunc", Reply::ok("")).allow("vagrant box list", Reply::ok("")).build(),
        );
        let t = TestApp::on(tools.context().clone());
        let stored = machine_storage(t.handle().clone(), Vec::new()).await.unwrap();
        assert!(stored.images.is_empty() && stored.boxes.is_empty());
        assert_eq!(machine_storage_clean(t.handle().clone(), Vec::new()).await.unwrap(), 0);
        assert!(tools.lines().iter().all(|c| c.starts_with("docker image ls") || c.starts_with("vagrant box list")), "nothing removed: {:?}", tools.lines());
    }

    /// Opening a new window sizes it to the screen, which Tauri's mock runtime can't tell: the
    /// open one is driven here.
    #[tokio::test]
    async fn the_open_setup_window_is_brought_forward() {
        let t = TestApp::new();
        crate::app::window::builder(t.handle(), "machine-setup", "machine-setup").unwrap().build().unwrap();
        machine_open_setup(t.handle().clone(), Some("docker".into()), None).await.unwrap();
        assert_eq!(t.handle().webview_windows().len(), 1);
    }

    /// A unit test never reaches the machine's sign-in: the command answers that nothing was
    /// written, and writes nothing.
    #[test]
    fn reopening_at_the_next_sign_in_writes_nothing_from_a_test() {
        assert!(!reopen_at_next_sign_in(TestApp::new().handle().clone()));
    }

    /// The ESXi setup's OVF Tool check, before any copy is placed: none found, and none run (its
    /// finding and asking are `tools::ovftool`'s tests).
    #[tokio::test]
    async fn the_ovf_tool_check_finds_none_before_a_copy_is_placed() {
        use isothrum_runner::fake::{FakeProcesses, Reply};
        let tools = crate::runtime::providers::testing::fake(FakeProcesses::model(|_| Reply::missing()));
        let t = TestApp::on(tools.context().clone());
        let found = ovftool_check(t.handle().clone()).await;
        assert!(found.location.is_none() && !found.tool.installed, "{found:?}");
    }

    /// A picked folder that isn't the OVF Tool is refused, said as such, and nothing is placed.
    #[tokio::test]
    async fn placing_a_folder_without_the_ovf_tool_is_refused() {
        let t = TestApp::new();
        let picked = t.data().join("not-the-tool");
        std::fs::create_dir_all(&picked).unwrap();
        let outcome = ovftool_place(t.handle().clone(), picked.display().to_string()).await.unwrap();
        assert_eq!(outcome, ovftool::Outcome::Refused { reason: isothrum_machine::tools::ovftool::Refusal::NoTool, detail: None });
        assert!(!ovftool::managed_dir(t.data()).exists());
    }

    #[tokio::test]
    async fn sharing_the_cpus_virtualization_with_kvm_is_linux_only() {
        // On Linux it would change this computer (a modprobe option, KVM loaded again): the
        // core's own tests run it against a model of the host.
        if !cfg!(target_os = "linux") {
            let logs = Channel::new(|_| Ok(()));
            let err = machine_share_virtualization(TestApp::new().handle().clone(), logs).await.unwrap_err();
            assert!(err.to_string().contains("only on Linux"), "{err}");
        }
    }

    #[tokio::test]
    async fn joining_hyperv_administrators_is_windows_only() {
        if !cfg!(windows) {
            let err = hyperv_join_admins(TestApp::new().handle().clone()).await.unwrap_err();
            assert!(err.to_string().contains("only on Windows"), "{err}");
        }
    }

    /// Each machine command reaches its tools through the test's machine: none answering, the
    /// reads find nothing and the changes fail saying why (nothing on this computer is touched).
    #[tokio::test]
    async fn each_machine_command_goes_through_the_machines_tools() {
        use isothrum_runner::fake::{FakeProcesses, Reply};
        let tools = crate::runtime::providers::testing::fake(FakeProcesses::model(|_| Reply::fail(1, "refused")));
        let t = TestApp::on(tools.context().clone());
        let app = || t.handle().clone();
        let report = system_check(app()).await;
        assert!(serde_json::to_value(&report).unwrap().is_object());
        let _ = machine_metrics(app()).await;
        assert!(machine_restart(app(), "WSL 2".into(), WindowsFeature::Wsl).await.is_err() || cfg!(windows));
        assert!(!reopen_at_next_sign_in(app()), "a unit test never registers a reopen");
        assert!(docker_use_engine(app(), "colima".into()).await.is_err());
        assert!(docker_start_engine(app(), "colima".into()).await.is_err());
        assert_eq!(image_download_size("not an image!".into()).await, None, "refused before any registry is asked");
        let events = Channel::new(|_| Ok(()));
        assert!(machine_selftest(app(), Kind::Docker, None, None, events).await.is_err());
        let _ = machine_selftest_prefetch(app(), Kind::Docker, None, None).await;
        assert!(machine_workloads(app()).await.unwrap_or_default().is_empty());
        let _ = machine_workload_stop(app(), workloads::WorkloadKind::Docker, "nope".into()).await;
        assert!(install_dependency(app(), Dependency::Vagrant, Channel::new(|_| Ok(()))).await.is_err());
        assert!(install_vagrant_plugin(app(), "vagrant-qemu".into(), Channel::new(|_| Ok(()))).await.is_err());
        assert!(installed_tools(app()).await.is_empty());
        assert!(uninstall_dependency(app(), Dependency::Vagrant, Channel::new(|_| Ok(()))).await.is_err());
    }
}
