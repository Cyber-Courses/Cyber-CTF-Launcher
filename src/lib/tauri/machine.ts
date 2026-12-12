import { invoke } from "@tauri-apps/api/core";
import { invokeStreaming, invokeUnit } from "@/lib/tauri/invoke";
import type {
  Dependency,
  DockerEngine,
  InstalledTool,
  InstallProgress,
  MachineMetrics,
  OvftoolCheck,
  OvftoolPlaced,
  Provider,
  SelfTestEvent,
  SelfTestKind,
  Storage,
  SystemReport,
  WindowsFeature,
  Workload,
} from "@/lib/tauri/generated";

export type {
  AccountLacks,
  Arch,
  CloudClis,
  Dependency,
  DockerEngine,
  EngineOption,
  EngineStatus,
  HypervisorOption,
  InstalledTool,
  InstallProgress,
  Interaction,
  MachineMetrics,
  ManualReason,
  Need,
  Os,
  OvftoolCheck,
  OvftoolLocation,
  OvftoolPlaced,
  OvftoolRefusal,
  PackageManager,
  Prompt,
  Provider,
  ProviderStatus,
  Unavailable,
  SelfTestEvent,
  SelfTestKind,
  SetupAction,
  SetupOptions,
  Storage,
  StoredItem,
  SystemReport,
  Tool,
  UtilityState,
  VagrantProvider,
  WindowsFeature,
  Workload,
  WslReport,
  WslState,
} from "@/lib/tauri/generated";

/** Every Docker-compatible engine the backend names, and each one's name (Rust's `Engine`). */
export { DOCKER_ENGINES, DOCKER_ENGINE_NAMES, DOCKER_ENGINE_URLS } from "@/lib/tauri/generated/DockerEngines";

export const systemCheck = () => invoke<SystemReport>("system_check");
/** Points the Docker CLI at another running engine (`docker context use`). */
export const dockerUseEngine = (engine: DockerEngine) => invokeUnit("docker_use_engine", { engine });
/** Starts an installed engine that isn't running and waits until Docker answers. */
export const dockerStartEngine = (engine: DockerEngine) => invokeUnit("docker_start_engine", { engine });

/** Live machine health (CPU/memory/disk/uptime + running containers). */
export const machineMetrics = () => invoke<MachineMetrics>("machine_metrics");

/** Opens the guided "set up this machine" window, optionally at one step (e.g. "docker", "vm"),
 *  for one hypervisor (a Machine page row's Fix: that one is set up, not another). */
export const machineOpenSetup = (step?: string, provider?: Provider) => invokeUnit("machine_open_setup", { step: step ?? null, provider: provider ?? null });

/** Restarts Windows in a few seconds, to finish turning `feature` on (WSL 2, Hyper-V); `reason` is
 *  the note Windows shows meanwhile. Windows only. */
export const machineRestart = (reason: string, feature: WindowsFeature) => invokeUnit("machine_restart", { reason, feature });
/** Restarts this Linux computer now (`systemctl reboot`), for a group joined since the session started. */
export const machineReboot = () => invokeUnit("machine_reboot");

/** Opens this app once at the next sign-in (Windows' RunOnce, a macOS LaunchAgent, a Linux
 *  autostart entry), while the setup waits for a restart or a new login; whether it was written. */
export const reopenAtNextSignIn = () => invoke<boolean>("reopen_at_next_sign_in");

/** Assisted one-click install of a lab dependency, streaming the installer output. */
/** Installs `dependency`, streaming its log and what each step asks of the player. It accepts
 *  nothing on their behalf. */
export const installDependency = (dependency: Dependency, onProgress: (p: InstallProgress) => void) =>
  invokeStreaming("install_dependency", { dependency }, onProgress, "events");

export const installedTools = () => invoke<InstalledTool[]>("installed_tools");

/** VMware's OVF Tool: its version and where it was found. Only the ESXi server setup asks: the
 *  machine check leaves it out, since running Fusion's Intel-only copy on Apple silicon has macOS
 *  warn about Cyber CTF. */
export const ovftoolCheck = () => invoke<OvftoolCheck>("ovftool_check");

/** Copies the OVF Tool unpacked at `folder` into the app's own tools folder, once it is checked
 *  as VMware's (on macOS, its signature), or says why it wasn't. */
export const ovftoolPlace = (folder: string) => invoke<OvftoolPlaced>("ovftool_place", { folder });

/** Removes a tool Cyber CTF installed, streaming the output. */
export const uninstallDependency = (dependency: Dependency, onLog: (line: string) => void) => invokeStreaming("uninstall_dependency", { dependency }, onLog);

/** Windows: adds this account to Hyper-V Administrators (one administrator prompt), so Vagrant drives Hyper-V for it after the next sign-in. */
export const hypervJoinAdmins = () => invokeUnit("hyperv_join_admins");

/** Installs a Vagrant plugin (userland), streaming the output. */
export const installVagrantPlugin = (plugin: string, onLog: (line: string) => void) => invokeStreaming("install_vagrant_plugin", { plugin }, onLog);

/** Lets VirtualBox share the CPU's virtualization with KVM (Linux), streaming the output. */
export const shareVirtualization = (onProgress: (p: InstallProgress) => void) => invokeStreaming("machine_share_virtualization", {}, onProgress, "events");

/** Runs a setup self-test: `docker` boots a throwaway two-container lab on the Docker CLI
 *  `context` (one engine among several; null for the current one), `vm` a throwaway VM on
 *  `provider` through Vagrant. */
export const machineSelftest = (kind: SelfTestKind, provider: Provider | null, onEvent: (e: SelfTestEvent) => void, context: string | null = null) =>
  invokeStreaming("machine_selftest", { kind, provider, context }, onEvent, "events");

/** Starts a self-test's download (test image / VM box) in the background, so the test itself is
 *  quick: the image on the Docker CLI `context` the test will run on (null for the current one). */
export const machineSelftestPrefetch = (kind: SelfTestKind, provider: Provider | null, context: string | null = null) =>
  invokeUnit("machine_selftest_prefetch", { kind, provider, context });

export const machineWorkloads = () => invoke<Workload[]>("machine_workloads");
export const machineWorkloadStop = (kind: Workload["kind"], id: string) => invokeUnit("machine_workload_stop", { kind, id });

export const machineStorage = (extraImages: string[]) => invoke<Storage>("machine_storage", { extraImages });
/** Removes them (not ones still in use). Resolves to the bytes freed. */
export const machineStorageClean = (extraImages: string[]) => invoke<number>("machine_storage_clean", { extraImages });

/** Compressed download size (bytes) of an image for this machine, from Docker Hub; null if unknown. */
export const imageDownloadSize = (image: string) => invoke<number | null>("image_download_size", { image });
