// What the desktop end-to-end's runner and specs read of this machine. The app's WebDriver port:
// whether it is free to bind, what holds it, and a wait for it to be freed. One app answers on it
// at a time (TAURI_WEBDRIVER_PORT); an app that can't bind it runs on without its server, so a
// spec would drive whatever still answers there (an earlier app, another copy of the app) without
// the knobs it started its own with. The runner (run.mjs) and the specs' launches (app.mjs)
// wait for it before each app instead, and stop with what holds it. And where the Docker CLI finds
// its plugins (Compose), which a spec's Docker config of its own must keep. And a program run with
// a bound, ended with what it started past it (`runBounded`), and whether `docker info` says an
// engine answers. And whether this session can drive UTM (`utmUnreachable`). And where cargo builds
// the app (`builtApp`) and where the runner keeps its wdio build (`wdioApp`). No dependency of its own, so the runner loads it before webdriverio.
import { execFileSync, spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readFileSync, renameSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { createServer } from "node:net";
import { setTimeout as sleep } from "node:timers/promises";
import { fileURLToPath, pathToFileURL } from "node:url";

/** The supervisor `runBounded` runs a program under (resolved when asked: a page's test loads this
 *  module in jsdom, where the module's URL isn't a file's). */
const bounded = () => fileURLToPath(new URL("./bounded.mjs", import.meta.url));

/**
 * `program args`, without a shell, stdin the null device, for at most `timeoutMs`: past it, the
 * program is ended with everything it started (support/bounded.mjs: taskkill /T on Windows, each
 * process under it elsewhere), so neither it nor a helper of its (a Docker CLI plugin) outlives
 * the call or holds its output open. `{ out, code, timedOut, missing }`: its output, its exit code
 * (null when it was ended or never ran), whether it ran past the bound, whether it isn't installed.
 * @param {string} program
 * @param {string[]} args
 * @param {number} timeoutMs
 * @returns {{ out: string, code: number | null, timedOut: boolean, missing: boolean }}
 */
export function runBounded(program, args, timeoutMs) {
  const r = spawnSync(process.execPath, [bounded(), String(timeoutMs), program, ...args], {
    encoding: "utf8",
    stdio: ["ignore", "pipe", "ignore"],
    // The supervisor's own bound, should it hang: its answer is then a time-out.
    timeout: timeoutMs + 20000,
    killSignal: "SIGKILL",
    windowsHide: true,
  });
  try {
    return JSON.parse(r.stdout);
  } catch {
    return { out: "", code: null, timedOut: true, missing: false };
  }
}

/**
 * Why `docker info --format …` (`runBounded`'s answer, bounded at `seconds`) says no Docker engine
 * answers here; null when one does, naming something. Docker 26 and older exit 0 with an empty
 * line when the daemon doesn't answer (#291), so an exit 0 alone isn't an answer.
 * @param {{ out: string, code: number | null, timedOut: boolean, missing: boolean }} info
 * @param {number} seconds
 * @returns {string | null}
 */
export function engineSilence({ out, code, timedOut, missing }, seconds) {
  if (code === 0 && out.trim() !== "") return null;
  if (missing) return "not installed";
  if (timedOut) return `no answer in ${seconds} s`;
  if (code === 0) return "an empty answer: its daemon doesn't answer";
  return code === null ? "ended" : `exit ${code}`;
}

/** launchd's name for this process's session on a Mac (`launchctl managername`): `Aqua` for the
 *  user's GUI one, `Background` for an SSH session's; "" when it can't be read. */
export function launchdSession() {
  try {
    return execFileSync("launchctl", ["managername"], { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"], timeout: 10000 }).trim();
  } catch {
    return "";
  }
}

/** Why this session can't drive UTM, or null when it can (or it isn't a Mac). The app drives UTM
 *  with Apple events, which only the GUI session's processes can send: from an SSH session each
 *  one returns -600 ("Application isn't running") or hangs, and a VM spec on UTM never ended (the
 *  test rig's studio over SSH). Nothing is sent to UTM to tell. */
export function utmUnreachable(platform = process.platform, session = platform === "darwin" ? launchdSession() : "") {
  if (platform !== "darwin" || !session || session === "Aqua") return null;
  return `can't run here over SSH: no Apple events to UTM (-600): this session isn't the Mac's GUI one (launchctl: ${session})`;
}

/** How long the port may stay held after an app is ended, before the next app (seconds). */
export const PORT_FREE_S = 10;

/** Whether `port` on 127.0.0.1 (where the app's server listens) can be bound now. */
export function portFree(port) {
  return new Promise((done) => {
    const probe = createServer();
    probe.once("error", () => done(false));
    probe.listen({ port, host: "127.0.0.1", exclusive: true }, () => probe.close(() => done(true)));
  });
}

/** Waits until `port` can be bound, polling, at most `seconds`; whether it could. */
export async function waitPortFree(port, seconds = PORT_FREE_S) {
  const deadline = Date.now() + seconds * 1000;
  for (;;) {
    if (await portFree(port)) return true;
    if (Date.now() >= deadline) return false;
    await sleep(250);
  }
}

/** What listens on `port`, as `pid <pid>: <its command>`, when the system says; "" otherwise. */
export function portHolder(port, platform = process.platform) {
  const run = (program, args) => {
    try {
      return execFileSync(program, args, { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"], timeout: 10000, windowsHide: true });
    } catch {
      return "";
    }
  };
  const pid =
    platform === "win32"
      ? run("powershell.exe", [
          "-NoProfile",
          "-Command",
          `(Get-NetTCPConnection -LocalPort ${port} -State Listen -ErrorAction SilentlyContinue | Select-Object -First 1).OwningProcess`,
        ]).trim()
      : (run("lsof", ["-nP", `-iTCP:${port}`, "-sTCP:LISTEN", "-Fp"]).match(/^p(\d+)$/m) ?? [])[1];
  if (!pid || !/^\d+$/.test(pid)) return "";
  const command =
    platform === "win32"
      ? run("powershell.exe", ["-NoProfile", "-Command", `(Get-Process -Id ${pid} -ErrorAction SilentlyContinue).Path`])
      : run("ps", ["-p", pid, "-o", "command="]);
  return `pid ${pid}${command.trim() ? `: ${command.trim()}` : ""}`;
}

/** Why the next app can't be started: `port` is still held after the wait; who holds it, when
 *  the system says. */
export const portStillHeld = (port, holder = portHolder(port)) => `the previous app still holds port ${port}${holder ? ` (${holder})` : ""}`;

/**
 * The folders the Docker CLI finds its plugins in through its config folder, which a
 * `DOCKER_CONFIG` of a spec's own hides: `<config>/cli-plugins` (`$DOCKER_CONFIG`, else
 * `~/.docker`) and the config's own `cliPluginsExtraDirs`, the ones there. Docker Desktop on macOS
 * keeps Compose there alone; without it `docker compose --project-name x ps` is the Docker CLI's
 * `unknown flag: --project-name`, a missing Compose rather than the engine the spec stops.
 * @param {Record<string, string | undefined>} env
 * @param {string} home
 * @returns {string[]}
 */
export function dockerPluginDirs(env = process.env, home = homedir()) {
  const config = env.DOCKER_CONFIG || (home ? join(home, ".docker") : "");
  if (!config) return [];
  let extra = [];
  try {
    const listed = JSON.parse(readFileSync(join(config, "config.json"), "utf8")).cliPluginsExtraDirs;
    if (Array.isArray(listed)) extra = listed.filter((d) => typeof d === "string");
  } catch {
    /* no config, or one that doesn't read: its plugin folder alone */
  }
  return [...new Set([join(config, "cli-plugins"), ...extra])].filter((d) => existsSync(d));
}

/**
 * The folder a run's own folder is made in: the system's temporary folder, but on Linux, unless
 * `TMPDIR` names one, `$XDG_CACHE_HOME/cyberctf-e2e` (else `~/.cache/cyberctf-e2e`). Docker
 * Desktop for Linux runs its engine in a VM that sees only the home folder: a lab's files under
 * `/tmp` were "not shared from the host and is not known to Docker", and every lab start of the
 * run failed on it (2026-12-10). Docker Engine sees both.
 * @param {Record<string, string | undefined>} env
 * @param {NodeJS.Platform} platform
 * @param {string} home
 * @returns {string}
 */
export function runParent(env = process.env, platform = process.platform, home = homedir()) {
  if (platform !== "linux" || env.TMPDIR || !home) return tmpdir();
  return join(env.XDG_CACHE_HOME || join(home, ".cache"), "cyberctf-e2e");
}

/** The checkout this file is in (read when asked: in jsdom, where the unit tests load this file,
 *  its URL isn't a file's). */
const repo = () => fileURLToPath(new URL("../../../../", import.meta.url));

/**
 * Where cargo builds the app: the target directory cargo itself reports (`cargo metadata`), which
 * follows CARGO_TARGET_DIR and a config's `build.target-dir`; when cargo can't say, CARGO_TARGET_DIR
 * (relative to the working directory, as cargo reads it), else src-tauri/target. A test machine
 * builds into a target directory of its own: the app is never under src-tauri/target there.
 */
/** @param {Record<string, string | undefined>} [env] */
export function cargoTargetDir(env = process.env) {
  try {
    const out = execFileSync("cargo", ["metadata", "--format-version", "1", "--no-deps", "--manifest-path", join(repo(), "src-tauri", "Cargo.toml")], {
      encoding: "utf8",
      env,
      stdio: ["ignore", "pipe", "ignore"],
      timeout: 60000,
      maxBuffer: 64 * 1024 * 1024,
      windowsHide: true,
    });
    const dir = JSON.parse(out).target_directory;
    if (typeof dir === "string" && dir) return dir;
  } catch {
    /* no cargo here, or it failed: the environment says */
  }
  return env.CARGO_TARGET_DIR ? resolve(env.CARGO_TARGET_DIR) : join(repo(), "src-tauri", "target");
}

const appName = (platform = process.platform) => `cyberctf-desktop${platform === "win32" ? ".exe" : ""}`;

/**
 * The app cargo's debug build makes, `<target dir>/debug/cyberctf-desktop[.exe]`: whichever build
 * ran last, with the `wdio` feature or without (a `cargo test`, a `cargo build`, relinking it).
 * @param {Record<string, string | undefined>} [env]
 * @param {string} [platform]
 */
export function builtApp(env = process.env, platform = process.platform) {
  return join(cargoTargetDir(env), "debug", appName(platform));
}

/**
 * The runner's own copy of the `wdio` build, `<target dir>/debug/wdio/cyberctf-desktop[.exe]`:
 * kept by run.sh and run.ps1 right after their `cargo build --features wdio` (`keepWdioBuild`),
 * written by nothing else, so a `cargo test` or a build without the feature, which relink
 * `builtApp`, never put an app that ignores the run's folder in its place. The same file name
 * (macOS names a bare binary's WebKit folders after it), in a debug folder (the run serves it
 * devUrl's frontend); a debug build reads nothing beside itself.
 * @param {Record<string, string | undefined>} [env]
 * @param {string} [platform]
 */
export function wdioApp(env = process.env, platform = process.platform) {
  return join(cargoTargetDir(env), "debug", "wdio", appName(platform));
}

/**
 * The `wdio` build cargo just made (`builtApp`) copied to the runner's own (`wdioApp`): written
 * beside it, then renamed over it, so an app still running from the old file keeps it and macOS
 * never sees a signed binary change in place. Its path.
 * @param {Record<string, string | undefined>} [env]
 * @param {string} [platform]
 */
export function keepWdioBuild(env = process.env, platform = process.platform) {
  const [from, to] = [builtApp(env, platform), wdioApp(env, platform)];
  mkdirSync(dirname(to), { recursive: true });
  const part = `${to}.${process.pid}.part`;
  copyFileSync(from, part);
  renameSync(part, to);
  return to;
}

// `node support/host.mjs --wdio-app`: the runner's copy of the wdio build, for run.sh and run.ps1;
// `--keep-wdio-build`: that copy made from the build cargo just made, and its path.
if (process.argv[1] && pathToFileURL(resolve(process.argv[1])).href === import.meta.url) {
  if (process.argv[2] === "--wdio-app") console.log(wdioApp());
  if (process.argv[2] === "--keep-wdio-build") console.log(keepWdioBuild());
}
