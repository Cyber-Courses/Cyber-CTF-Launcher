// Shared helpers for the native GUI e2e: launch the real app (built with `--features wdio`) so its
// embedded WebDriver server comes up, connect a WebdriverIO session to it, drive the shell, and
// tear everything down. macOS, Linux and Windows. Every script goes through here, so every script
// honours CYBERCTF_TEST_DESKTOP_APP and TAURI_WEBDRIVER_PORT; tests/e2e/desktop/runner/run.sh sets both.
import { remote } from "webdriverio";
import { execFileSync, spawn } from "node:child_process";
import { setTimeout as sleep } from "node:timers/promises";
import { createWriteStream, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { basename, join } from "node:path";
import { leftoverIsTheRuns, runFolders, runRoot } from "./owned.mjs";
import { appExit, boxReport, fromRunEvents, isOperationId, operationEnd, startEnded, stuckLabReport } from "./diagnose.mjs";
import { dockerPluginDirs, engineSilence, portStillHeld, runBounded, waitPortFree, wdioApp } from "./host.mjs";

export { runContainers } from "./owned.mjs";

/** Path to the app binary: CYBERCTF_TEST_DESKTOP_APP, else the runner's copy of the wdio build. */
export function appBinary() {
  return process.env.CYBERCTF_TEST_DESKTOP_APP || wdioApp();
}

/** The port the embedded WebDriver server listens on (override with TAURI_WEBDRIVER_PORT). */
export const PORT = Number(process.env.TAURI_WEBDRIVER_PORT || 4445);

/**
 * The caps the specs keep to, scaled from the seconds the runner gives a spec
 * (CYBERCTF_TEST_DESKTOP_TIMEOUT: 300 by default, the Machine page's 480; tests/e2e/desktop/runner/run.mjs),
 * so a wait that runs out fails with its own reason before the runner kills the spec: `capMs(f)`
 * is that fraction of it; LAB_START_MS a lab's start here (0.6: 3 min), VM_START_MS a VM lab's
 * (0.8: 4 min), STOP_MS a stop or a command (0.4: 2 min).
 */
export const CAP_S = Number(process.env.CYBERCTF_TEST_DESKTOP_TIMEOUT) || 300;
export const capMs = (fraction) => Math.round(CAP_S * fraction) * 1000;
export const LAB_START_MS = capMs(0.6);
export const VM_START_MS = capMs(0.8);
export const STOP_MS = capMs(0.4);

/**
 * An environment in which the app cannot reach any Docker engine: a dead `DOCKER_HOST` and a
 * `DOCKER_CONFIG` whose config.json names no current context. The second half matters: the app
 * deliberately follows the user's Docker context (`docker context use`, what Docker Desktop sets)
 * over an inherited `DOCKER_HOST`, so on a machine with a context the dead socket alone is ignored
 * and the real engine answers. The config keeps the user's plugin folders (`cliPluginsExtraDirs`,
 * host.mjs `dockerPluginDirs`): an engine down leaves Compose installed, and without them Docker
 * Desktop's Compose isn't found and a lab's `docker compose` reads as the Docker CLI's unknown
 * flag. Fresh folder per call, under the run's folder (`CYBERCTF_WDIO_ROOT`, which the runner
 * removes at the end) when there is one, so it never stays in the temp folder.
 */
export function deadDockerEnv() {
  const parent = process.env.CYBERCTF_WDIO_ROOT || tmpdir();
  mkdirSync(parent, { recursive: true });
  const plugins = dockerPluginDirs();
  const dir = mkdtempSync(join(parent, "cyberctf-nodocker-"));
  writeFileSync(join(dir, "config.json"), `${JSON.stringify(plugins.length ? { cliPluginsExtraDirs: plugins } : {})}\n`);
  return { DOCKER_HOST: "unix:///nonexistent/docker.sock", DOCKER_CONFIG: dir };
}

/** A lab shows as up on the Overview: its count line, "1 lab active on this machine." (home.json
 *  `running`, "active" since the lists became "Active now"; not the Labs header's "0 running on
 *  this machine", which has no "lab"). */
export const LAB_RUNNING = /\blabs? active on this machine\b/i;

/** Every app this process launched, killed when a spec skips mid-way (`results().skipAll`). */
const launched = new Set();

/**
 * Launch the app and wait for its embedded WebDriver server to accept connections. `env` is added
 * to the app's environment (a seed lab, a dead Docker socket, a dead backend), `args` to its
 * command line (a `cyberctf://` link, as the system opens one). The returned child carries
 * `output()`, the app's stdout and stderr so far, for a failure report. The port is waited for
 * first (an app just stopped lets it go): one still held, or an app that couldn't bind it, fails
 * the launch rather than leaving the spec to drive whatever answers there.
 */
export async function launchApp({ env = {}, args = [], storage = {} } = {}) {
  const bin = appBinary();
  if (!existsSync(bin)) throw new Error(`app binary not found (build with --features wdio): ${bin}`);
  if (!(await waitPortFree(PORT))) throw new Error(portStillHeld(PORT));
  const proc = spawn(bin, args, {
    env: { ...process.env, TAURI_WEBDRIVER_PORT: String(PORT), CYBERCTF_WDIO_STORAGE: JSON.stringify(storageItems(storage)), ...env },
    stdio: ["ignore", "pipe", "pipe"],
  });
  launched.add(proc);
  recordApp(proc.pid, bin);
  let out = "";
  const record = appOutputFile(proc.pid);
  proc.stdout.on("data", (d) => ((out += d), record?.write(d)));
  proc.stderr.on("data", (d) => ((out += d), record?.write(d)));
  proc.on("exit", (code, signal) => {
    const hex = code !== null && code > 255 ? ` (0x${(code >>> 0).toString(16).toUpperCase()})` : "";
    record?.end(`\n[app ${proc.pid} exit code=${code}${hex} signal=${signal} at ${new Date().toISOString()}]\n`);
  });
  proc.output = () => out;
  for (let i = 0; i < 60; i++) {
    if (proc.exitCode !== null) throw new Error(`app exited (code ${proc.exitCode}) before the server came up:\n${out.slice(-800)}`);
    if (/Failed to bind WebDriver server/.test(out)) {
      stopApp(proc);
      throw new Error(`the app couldn't bind its WebDriver port ${PORT}: ${out.slice(-800)}`);
    }
    try {
      const r = await fetch(`http://127.0.0.1:${PORT}/status`);
      if (r.ok) return proc;
    } catch {
      /* not up yet */
    }
    await sleep(1000);
  }
  stopApp(proc);
  throw new Error(`embedded WebDriver server never came up on ${PORT}:\n${out.slice(-800)}`);
}

/** Where the app's stdout and stderr go as they come, when the runner gives a logs folder
 *  (CYBERCTF_TEST_DESKTOP_LOGS): `app-output/<spec>-<pid>.txt`, its exit code appended. What a
 *  Rust abort or stack overflow says reaches stderr alone, and the app's log file never has it. */
function appOutputFile(pid) {
  const logs = process.env.CYBERCTF_TEST_DESKTOP_LOGS;
  if (!logs || !pid) return null;
  try {
    const dir = join(logs, "app-output");
    mkdirSync(dir, { recursive: true });
    const spec = basename(process.argv[1] || "spec").replace(/\.[cm]?js$/, "");
    return createWriteStream(join(dir, `${spec}-${pid}.txt`), { flags: "a" });
  } catch {
    return null;
  }
}

/** Records an app this run launched (`<root>/records/apps/<pid>`, its binary inside), so the
 *  runner stops the run's own apps and never another copy of the same binary. */
function recordApp(pid, bin) {
  const root = runRoot();
  if (!root || !pid) return;
  const dir = join(runFolders(root).records, "apps");
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, String(pid)), bin);
}

/** Connect a WebdriverIO session to the running app's embedded server. */
export async function connect() {
  return remote({
    hostname: "127.0.0.1",
    port: PORT,
    path: "/",
    logLevel: "error",
    capabilities: { browserName: "wry", "wdio:enforceWebDriverClassic": true },
  });
}

/** The localStorage items a spec's app starts with: onboarded, English, and the spec's own. The
 *  app's wdio build writes them before the page's scripts run (CYBERCTF_WDIO_STORAGE, once per
 *  launch, the `__wdio_` hooks of an earlier run cleared first). No reload: on Windows, reloading
 *  the page right after the app opened ended it by fast fail in about two specs of five. */
export function storageItems(items = {}) {
  return { "cyberctf.onboarded": "1", "cyberctf.locale": "en", ...items };
}

/** The shell up, and the page believing its window visible. */
async function prepare(b) {
  await b.$("aside nav").waitForExist({ timeout: 25000 });
  await forceVisible(b);
}

/**
 * Make the page believe its window is visible, and say whether that was needed. The status
 * polls pause while the document is hidden (src/lib/visibility.ts), and a window another one
 * covers, or a headless one, reports hidden on macOS, so without this the Overview never learns
 * that a lab came up. A reload (the app's own, or the dev server's) drops it, so `waitForLab`
 * calls this on every tick.
 */
export async function forceVisible(b) {
  return b.execute(() => {
    try {
      if (window.__wdioVisible && document.visibilityState === "visible") return false;
      Object.defineProperty(document, "visibilityState", { configurable: true, get: () => "visible" });
      Object.defineProperty(document, "hidden", { configurable: true, get: () => false });
      window.__wdioVisible = true;
      document.dispatchEvent(new Event("visibilitychange"));
      window.dispatchEvent(new Event("focus"));
      return true;
    } catch {
      return false;
    }
  });
}

/** Launch, connect and prepare in one go; the app is stopped again if the session can't open. */
export async function openApp({ env = {}, storage = {}, args = [] } = {}) {
  const proc = await launchApp({ env, args, storage });
  try {
    const b = await connect();
    await prepare(b);
    return { proc, b };
  } catch (e) {
    stopApp(proc);
    const ended = proc.exitCode !== null ? `app ${proc.pid} exited with code ${proc.exitCode}` : `app ${proc.pid} still up`;
    e.message = `${e.message}\n${ended}; its output tail:\n${proc.output().slice(-800)}`;
    throw e;
  }
}

/** Click a sidebar tab by its label (`Overview`, `Labs`, `Machine`). */
export async function goTo(b, tab) {
  await (await b.$("aside nav").$(`button*=${tab}`)).click();
}

/** The main pane's text, empty when it can't be read. */
export const mainText = (b) =>
  b
    .$("main")
    .getText()
    .catch(() => "");

/** Whether the Overview says a lab runs on this machine (and not "Nothing running"). */
export async function labRunning(b) {
  const t = await mainText(b);
  return LAB_RUNNING.test(t) && !/Nothing running/i.test(t);
}

/** `b.waitUntil(cond)` that keeps the page's polls awake: the visibility override is re-applied on
 *  every tick, since a reload drops it and a covered window reports hidden again. */
export function waitAwake(b, cond, { timeout, interval = 4000, timeoutMsg }) {
  let ticks = 0;
  return b.waitUntil(
    async () => {
      if ((await forceVisible(b)) && ticks > 0) console.log("visibility override re-applied (the page reloaded)");
      ticks += 1;
      return cond();
    },
    { timeout, interval, timeoutMsg },
  );
}

/** How often `waitForLab` looks at the Overview, and how often it asks the app about the lab. */
const LAB_TICK_MS = 4000;
const DIAGNOSE_EVERY = 5;

/**
 * Lab `id` as the app knows it (its run events, `run_events`, and `lab_status`), each read on its
 * own and a read that fails noted, for `stuckLabReport`.
 */
export async function labDiagnosis(b, id) {
  const errors = [];
  const read = (cmd, args) =>
    invokeCmd(b, cmd, args, { timeoutMs: 10000 }).catch((e) => {
      errors.push(e?.message ?? String(e));
      return null;
    });
  const frames = await read("run_events", { after: null });
  const status = await read("lab_status", { id, runtime: "DOCKER" });
  const { operations, last } = fromRunEvents(id, frames);
  return { status, operations: frames ? operations : null, log: last ? last.log : frames ? "" : null, error: errors.length ? errors.join("; ") : null };
}

/**
 * Lab `id`'s attack box as the app knows it (`attack_box_status`, its run events), for
 * `boxReport`: what a spec says when the box never came up.
 */
export async function boxDiagnosis(b, id, runtime = "DOCKER") {
  const errors = [];
  const read = (cmd, args) =>
    invokeCmd(b, cmd, args, { timeoutMs: 10000 }).catch((e) => {
      errors.push(e?.message ?? String(e));
      return null;
    });
  const box = await read("attack_box_status", { id, runtime });
  const frames = await read("run_events", { after: null });
  return boxReport(id, { box, frames, error: errors.length ? errors.join("; ") : null });
}

/**
 * Wait until a lab shows as running on the Overview (the page's polls kept awake, as `waitAwake`
 * does). The wait says what the lab was doing when it fails: every `DIAGNOSE_EVERY` ticks the
 * app is asked about lab `id` (the fixture lab, by default), and once its start has ended with
 * the lab not running (nothing in flight on it, twice in a row) the wait fails at once with that
 * report rather than at its timeout; a timeout carries the report too.
 */
export async function waitForLab(b, timeout = LAB_START_MS, timeoutMsg = "lab not shown running", { id = defaultLabId() } = {}) {
  const deadline = Date.now() + timeout;
  let ticks = 0;
  let ended = 0;
  let report = null;
  while (Date.now() < deadline) {
    if ((await forceVisible(b)) && ticks > 0) console.log("visibility override re-applied (the page reloaded)");
    if (await labRunning(b)) return;
    ticks += 1;
    if (id && ticks % DIAGNOSE_EVERY === 0) {
      const seen = await labDiagnosis(b, id);
      report = stuckLabReport(id, seen);
      ended = startEnded(id, seen) ? ended + 1 : 0;
      if (ended >= 2) throw new Error(`${timeoutMsg}: the start ended without the lab running (${report})`);
    }
    await sleep(LAB_TICK_MS);
  }
  if (id && report === null) report = stuckLabReport(id, await labDiagnosis(b, id));
  throw new Error(`${timeoutMsg} after ${Math.round(timeout / 1000)} s${report ? ` (${report})` : ""}`);
}

/** The lab `waitForLab` asks about: the fixture lab's id, when one is named. */
function defaultLabId() {
  const lab = localLab();
  return lab ? localLabId(lab) : null;
}

/**
 * The slug a local lab folder is imported under (`local-<slug>`, see `labs::local_id`): the
 * lab's isoloom name, lower-cased, anything but `[a-z0-9_-]` turned into `-`.
 */
export function localLabName(lab) {
  const yaml = readFileSync(`${lab}/isoloom.yml`, "utf8");
  const name = (yaml.match(/^name:\s*["']?([^"'\n]+)/m) || [])[1] || lab.split(/[\\/]/).filter(Boolean).pop();
  return name
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9_-]/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 56);
}

/**
 * Answers the app's destructive confirmations (`confirmDestructive`, src/lib/confirm.ts) from now
 * on, in every window, with their confirm button (`answer` "cancel": with Cancel): they open the
 * system's own dialog, which WebDriver can't press, so a build with the e2e hooks reads the
 * answer from the `__wdio_confirm__` key instead of asking. Called again, it answers the new
 * way; `prepare` drops it when the next app starts.
 */
export async function confirmSystemDialogs(b, answer = "confirm") {
  await b.execute((a) => {
    localStorage.setItem("__wdio_confirm__", a);
  }, answer);
}

/**
 * Invoke a Tauri command directly, the way the UI does, and resolve with its result. Needed for
 * paths with no local-lab UI button (park/resume, re-import): the webview's `invoke` returns a
 * promise, which the classic wry WebDriver cannot await, so the call parks its outcome on a window
 * global that we poll. `streaming` adds the `logs: __CHANNEL__:<cb>` argument that the streaming
 * commands (lab_stop/park/resume/launch…) require; a plain command (lab_status) omits it.
 * An operation command answers with the operation's id once it began, not once it ended: the call
 * then waits for the operation's end (its run event, `operationEnd`) and fails with its error, as
 * a button's caller sees it end. Within `timeoutMs` in all.
 */
export async function invokeCmd(b, cmd, args = {}, { streaming = false, timeoutMs = STOP_MS } = {}) {
  await b.execute(
    (c, a, stream) => {
      window.__inv = "pending";
      const internals = window.__TAURI_INTERNALS__;
      const full = stream ? { ...a, logs: `__CHANNEL__:${internals.transformCallback(() => {})}` } : a;
      internals.invoke(c, full).then(
        (v) => (window.__inv = { ok: v === undefined ? null : v }),
        (e) => {
          let m;
          try {
            m = typeof e === "string" ? e : e && e.message ? e.message : JSON.stringify(e);
          } catch {
            m = String(e);
          }
          window.__inv = { err: m };
        },
      );
    },
    cmd,
    args,
    streaming,
  );
  const deadline = Date.now() + timeoutMs;
  let r = "pending";
  while (r === "pending" && Date.now() < deadline) {
    await sleep(1000);
    r = await b.execute(() => window.__inv).catch(() => "pending");
  }
  if (r === "pending") throw new Error(`${cmd}: timed out after ${timeoutMs}ms`);
  if (r && r.err) throw new Error(`${cmd}: ${r.err}`);
  const answer = r ? r.ok : null;
  if (isOperationId(answer)) {
    const end = await waitOperationEnd(b, answer, deadline - Date.now());
    if (!end) throw new Error(`${cmd}: its operation ${answer} was still running after ${timeoutMs}ms`);
    if ("err" in end) throw new Error(`${cmd}: ${end.err}`);
  }
  return answer;
}

/**
 * Wait for the end of operation `operation` (`operationEnd`), reading the app's run events
 * (`run_events`) from where the last read stopped: `{ ok: true }`, `{ err }`, or null when it
 * hadn't ended after `timeoutMs`. A read that fails is tried again.
 */
async function waitOperationEnd(b, operation, timeoutMs) {
  const deadline = Date.now() + timeoutMs;
  let after = null;
  for (;;) {
    const frames = await invokeCmd(b, "run_events", { after }, { timeoutMs: 15000 }).catch(() => null);
    const end = operationEnd(operation, frames);
    if (end) return end;
    if (Array.isArray(frames) && frames.length) after = frames.at(-1).cursor;
    if (Date.now() >= deadline) return null;
    await sleep(1000);
  }
}

/**
 * Start streaming command `cmd` (`lab_launch_local`, `lab_stop`…) without waiting for it, as a
 * click does: its answer is parked on `window.__bg[key]` (the operation's id, or its refusal), and
 * `outcomeOf` reads how it ended. Several can run at once (a double click), each under its own key.
 */
export async function invokeInBackground(b, key, cmd, args = {}) {
  await b.execute(
    (k, c, a) => {
      window.__bg = window.__bg || {};
      window.__bg[k] = "pending";
      const internals = window.__TAURI_INTERNALS__;
      const full = { ...a, logs: `__CHANNEL__:${internals.transformCallback(() => {})}` };
      internals.invoke(c, full).then(
        (v) => (window.__bg[k] = { ok: v === undefined ? null : v }),
        (e) => (window.__bg[k] = { err: typeof e === "string" ? e : e && e.message ? e.message : JSON.stringify(e) }),
      );
    },
    key,
    cmd,
    args,
  );
}

/** The outcome of the command `invokeInBackground` started under `key` once it ended (an
 *  operation it began, once that ended): `{ ok }` or `{ err }` (its message); null when it was
 *  still running after `timeoutMs`. */
export async function outcomeOf(b, key, timeoutMs = LAB_START_MS) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const r = await b.execute((k) => (window.__bg || {})[k], key).catch(() => "pending");
    if (r && r !== "pending") return isOperationId(r.ok) ? waitOperationEnd(b, r.ok, deadline - Date.now()) : r;
    await sleep(1000);
  }
  return null;
}

/** How the command `invokeInBackground` started under `key` stands now: "pending" while it, or
 *  the operation it began, runs; else its outcome (`outcomeOf`). One look. */
async function outcomeNow(b, key) {
  const r = await b.execute((k) => (window.__bg || {})[k], key).catch(() => "pending");
  if (!r || r === "pending" || !isOperationId(r.ok)) return r || "pending";
  const frames = await invokeCmd(b, "run_events", { after: null }, { timeoutMs: 15000 }).catch(() => null);
  return operationEnd(r.ok, frames) ?? "pending";
}

/** Whether the start `invokeInBackground` began under `start` made a container of lab `id`
 *  (it is under way) before it ended or the lab-start cap went by: a start refused or failed at once
 *  never makes one, and its outcome says why. */
export async function startMade(b, id, key = "start") {
  return eventually(async () => {
    if (labContainers(id).length > 0) return true;
    const ended = await outcomeNow(b, key);
    if (ended !== "pending") throw new Error(`the start ended before it made anything: ${JSON.stringify(ended)}`);
    return false;
  }, LAB_START_MS);
}

/** The id the app imports a local lab folder under (`labs::local_id`): `local-<slug>`. */
export const localLabId = (lab) => `local-${localLabName(lab) || "lab"}`;

/** Wait until `cond()` holds, polling every `interval` ms; whether it did within `timeoutMs`. */
export async function eventually(cond, timeoutMs, interval = 500) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (await cond()) return true;
    await sleep(interval);
  }
  return false;
}

/**
 * Whether `cond()` holds on every look for `ms` (polled every `interval` ms), false from the
 * first look it fails. For what must not happen (a Cancel that must leave the lab up, a link that
 * must change nothing): no event says the app had its chance to do it, so the check watches the
 * whole window, where a wait-then-look saw one instant of it.
 */
export async function holdsFor(cond, ms, interval = 500) {
  const deadline = Date.now() + ms;
  do {
    if (!(await cond())) return false;
    await sleep(interval);
  } while (Date.now() < deadline);
  return cond();
}

/**
 * Invoke a streaming lab command, retrying while the per-lab lock is still held by another
 * operation (the "another operation … is already in progress" refusal): a launch holds the lock
 * briefly after the lab already shows running, and the real UI gates its buttons on that, so a
 * direct invoke waits the same way instead of racing it.
 */
export async function invokeWhenIdle(b, cmd, args, timeoutMs = LAB_START_MS) {
  const deadline = Date.now() + timeoutMs;
  for (;;) {
    try {
      return await invokeCmd(b, cmd, args, { streaming: true, timeoutMs: Math.max(deadline - Date.now(), 1000) });
    } catch (e) {
      if (Date.now() < deadline && /already in progress/i.test(e.message)) {
        await sleep(2000);
        continue;
      }
      throw e;
    }
  }
}

/** Wait until lab `id` has no operation in flight (its launch has finished), so a lifecycle
 *  command won't race the launch for the lab. Polls the app's own `busy_labs`;
 *  a failed read is tried again, never taken for "settled", and a lab still busy at the deadline
 *  fails the scenario. */
export async function waitSettled(b, id, timeoutMs = STOP_MS) {
  const deadline = Date.now() + timeoutMs;
  let failure = null;
  while (Date.now() < deadline) {
    let busy;
    try {
      busy = await invokeCmd(b, "busy_labs");
      failure = null;
    } catch (e) {
      failure = e;
      await sleep(2000);
      continue;
    }
    if (!Array.isArray(busy)) throw new Error(`busy_labs answered ${JSON.stringify(busy)}, not a list of labs`);
    if (!busy.includes(id)) return;
    await sleep(2000);
  }
  const why = failure ? ` (busy_labs last failed: ${failure instanceof Error ? failure.message : String(failure)})` : "";
  throw new Error(`${id} still had an operation in flight after ${String(timeoutMs / 1000)} s${why}`);
}

/**
 * Waits until lab `id` (run as `runtime`) is as its launch leaves it: the launch's operation done,
 * then the attack box "Start it with each lab" (Settings, on by default) adds up, or none to add
 * (the setting off, or no run the launcher reaches), then nothing in flight on the lab. The box is
 * added by the page once the launch's operation is gone (src/features/labs/attack-box-auto.ts), so
 * `waitSettled` alone can return before its add begins, and a container joins the lab after it. A
 * box that never comes up fails the wait, saying so.
 */
export async function waitLaunchSettled(b, id, { runtime = "DOCKER", timeoutMs = LAB_START_MS } = {}) {
  const deadline = Date.now() + timeoutMs;
  const left = () => Math.max(deadline - Date.now(), 1000);
  await waitSettled(b, id, left());
  const auto = await invokeCmd(b, "settings_get").then(
    (s) => s.attackAuto !== false,
    () => true,
  );
  if (auto) {
    let seen = null;
    const done = await eventually(
      async () => {
        seen = await invokeCmd(b, "attack_box_status", { id, runtime }, { timeoutMs: 15000 }).catch(() => null);
        return seen !== null && (seen.running || !seen.reachable);
      },
      left(),
      3000,
    );
    if (!done) throw new Error(`the attack box "Start it with each lab" adds to ${id} never came up (its status: ${JSON.stringify(seen)})`);
  }
  await waitSettled(b, id, left());
}

/** What changed of a lab's containers (`labContainers`) from one read to the next, in words
 *  ("…-web-1 running → exited", "…-attackbox-1 added (running)", "…-web-1 gone (was running)");
 *  null when nothing did. */
export function containersChanged(before, after) {
  const was = new Map(before.map((c) => [c.name, c.state]));
  const now = new Map(after.map((c) => [c.name, c.state]));
  const changes = [];
  for (const [name, state] of was) {
    if (!now.has(name)) changes.push(`${name} gone (was ${state})`);
    else if (now.get(name) !== state) changes.push(`${name} ${state} → ${now.get(name)}`);
  }
  for (const [name, state] of now) if (!was.has(name)) changes.push(`${name} added (${state})`);
  return changes.length ? changes.join(", ") : null;
}

/** Stop the app process. */
export function stopApp(proc) {
  if (proc && proc.exitCode === null) {
    try {
      proc.kill("SIGKILL");
    } catch {
      /* already gone */
    }
  }
}

/** Whether app `proc` has ended, or ends within `ms`. */
export function appEnds(proc, ms) {
  return new Promise((resolve) => {
    if (proc.exitCode !== null || proc.signalCode) {
      resolve(true);
      return;
    }
    const ended = () => {
      clearTimeout(timer);
      resolve(true);
    };
    const timer = setTimeout(() => {
      proc.off("exit", ended);
      resolve(proc.exitCode !== null);
    }, ms);
    proc.once("exit", ended);
  });
}

/**
 * Clicks `el`, a button that may end the app (Close on the main window): the app can quit while
 * the embedded server answers the click, whose request then fails (ECONNREFUSED, the connection
 * reset). That failure is the click done when the app (`proc`) ends within `ms`; otherwise it is
 * thrown.
 */
export async function clickThatMayQuit(el, proc, ms = 5000) {
  try {
    await el.click();
  } catch (e) {
    if (!(await appEnds(proc, ms))) throw e;
  }
}

/**
 * End the session and stop the app; safe when either never came up. An app that had already
 * ended is said, with the tail of what it printed: the spec's own failure (`ECONNREFUSED`) only
 * says the app was gone, never why.
 */
export async function finish(b, proc) {
  const exit = appExit(proc);
  if (exit) console.log(`${exit} before the spec ended; its output tail:`, typeof proc.output === "function" ? proc.output().slice(-800) : "(not kept)");
  if (b) await b.deleteSession().catch(() => {});
  stopApp(proc);
}

// --- Results ---------------------------------------------------------------------------------
// A spec's checks, one line each, as the integration tests print theirs (`ok:` / `FAILED:`, see
// src-tauri/src/integration_tests/support.rs), with a stable id and the seconds since the line
// before, so the runner can put a line per check in its summary:
//
//   ok: <id> (<seconds>s) <what was seen>
//   FAILED: <id> (<seconds>s) <what was seen>
//   skipped: <id> (0s) <why>
//
// The spec's exit status is its verdict: 0 every check passed (or was skipped), 1 one failed,
// 2 the whole spec was skipped (`skipAll`), a knob it needs missing.

/** Exit status of a spec skipped as a whole. */
export const SKIPPED = 2;

/** The result lines of one spec. */
export function results() {
  let failed = 0;
  let mark = Date.now();
  let showing = null;
  const line = (status, id, text) => {
    const secs = Math.round((Date.now() - mark) / 1000);
    mark = Date.now();
    console.log(`${status}: ${id} (${status === "skipped" ? 0 : secs}s) ${String(text).replace(/\s+/g, " ").trim()}`);
  };
  const r = {
    pass: (id, what) => line("ok", id, what),
    fail: (id, what) => {
      failed += 1;
      line("FAILED", id, what);
    },
    /** A check: `ok` decides which line; returns `ok`. */
    check: (id, ok, what) => {
      if (ok) r.pass(id, what);
      else r.fail(id, what);
      return ok;
    },
    skip: (id, why) => line("skipped", id, why),
    /** Runs `fn`; its answer (or `what`) is the ok line, what it throws the FAILED one, followed,
     *  once `showing` is given, by what the page showed then. */
    step: async (id, what, fn) => {
      try {
        const seen = await fn();
        r.pass(id, typeof seen === "string" && seen ? seen : what);
        return true;
      } catch (e) {
        r.fail(id, `${what}: ${e?.message ?? e}`);
        if (showing) {
          const shown = await Promise.resolve()
            .then(showing)
            .catch((x) => `(unreadable: ${x?.message ?? x})`);
          console.log(`${id}: the page showed: ${shown}`);
        }
        return false;
      }
    },
    /** From now on, a failed step is followed in the log by `read()`'s answer: what the page
     *  showed (the main pane's text, say), so a failure says what was on the screen. */
    showing: (read) => {
      showing = read;
    },
    /** The whole spec skipped: one line, the apps it launched stopped, and exit. */
    skipAll: (why) => {
      line("skipped", "spec", why);
      for (const p of launched) stopApp(p);
      exitDrained(SKIPPED);
    },
    get failed() {
      return failed;
    },
    /** Exit with the verdict. */
    exit: () => exitDrained(failed > 0 ? 1 : 0),
  };
  return r;
}

/** `process.exit(code)` once stdout and stderr have drained. On Windows a pipe is written
 *  asynchronously, and an exit right after `console.log` dropped a spec's last lines: the app's
 *  output tail after it died (an x64 desktop E2E run: `app out tail:` never reached
 *  the spec's log, so an abort left no trace but its exit status). */
export function exitDrained(code) {
  process.exitCode = code;
  let left = 2;
  const done = () => {
    if (--left === 0) process.exit(code);
  };
  process.stdout.write("", done);
  process.stderr.write("", done);
}

// --- Knobs and the machine --------------------------------------------------------------------

/** The lab folder the local scenarios import, when it is one. */
export function localLab() {
  const lab = process.env.CYBERCTF_TEST_LOCAL_LAB;
  return lab && existsSync(join(lab, "isoloom.yml")) ? lab : null;
}

/** The catalogue lab the signed-in scenarios start (its title in the Labs list). */
export const CATALOGUE_LAB = process.env.CYBERCTF_TEST_CATALOGUE_LAB || "Supplier portal API";

/** The longest a docker call may take: an engine that answers does in a second or two, while
 *  Docker Desktop still starting fails each call with a 500 only after ~47 s. */
const DOCKER_CALL_MS = 20000;

/** `docker <args>`, without a shell (so `{{.Names}}` and `^` reach Docker as written on every
 *  system), stdin the null device, for at most DOCKER_CALL_MS: past it the CLI is ended with what
 *  it started, a plugin such as Compose included (runBounded, host.mjs). Its output, or null when
 *  Docker failed or didn't answer in time. */
export function docker(...args) {
  const r = runBounded("docker", args, DOCKER_CALL_MS);
  return r.code === 0 ? r.out : null;
}

/** Whether a Docker engine answers here: `docker info` names its version (an exit 0 with an empty
 *  line is Docker 26's for a daemon that doesn't answer: engineSilence, host.mjs). */
export const dockerUp = () => engineSilence(runBounded("docker", ["info", "--format", "{{.ServerVersion}}"], DOCKER_CALL_MS), DOCKER_CALL_MS / 1000) === null;

/** Why lab containers `cs` (`labContainers`) say the lab is down: none of its services runs (its
 *  one-shot jobs, `isoloom-init-*` and `isoloom-probe`, exit by design, and the attack box isn't
 *  one of the lab's); null while one does. */
export function labDown(cs) {
  const services = cs.filter((c) => !/-isoloom-|-attackbox-/.test(c.name));
  if (services.some((c) => c.state === "running")) return null;
  return services.length ? `none of its services runs: ${services.map((c) => `${c.name} ${c.state}`).join(", ")}` : "no container of its services is left";
}

/** The containers of lab `id` (its Compose project, `cyberctf-<id>`): name and state each. */
export function labContainers(id) {
  const out = docker("ps", "-a", "--format", "{{.Names}}\t{{.State}}", "--filter", `name=^cyberctf-${id}`) ?? "";
  return out
    .split("\n")
    .filter(Boolean)
    .map((l) => {
      const [name, state] = l.split("\t");
      return { name, state };
    });
}

/** Lab `id`'s running containers (its Compose project, `cyberctf-<id>`, and any whose name starts
 *  so: the lab under another id), each with its Compose project and service, Docker's labels. */
export function labServices(id) {
  const format = '{{.Names}}\t{{.Label "com.docker.compose.project"}}\t{{.Label "com.docker.compose.service"}}';
  const out = docker("ps", "--format", format, "--filter", `name=^cyberctf-${id}`) ?? "";
  return out
    .split("\n")
    .filter(Boolean)
    .map((l) => {
      const [name, project, service] = l.split("\t");
      return { name, project, service };
    });
}

/**
 * Why `containers` (`labServices`) are more than one copy of a lab, or null when they are one: a
 * second Compose project (the lab started again under another id) or a service running twice.
 * A service the copy gains is still that copy: "Start it with each lab" attaches the attack box
 * (`attackbox`) once the launch ends, so a copy goes from its own services to those and the box.
 */
export function secondCopy(containers) {
  const projects = [...new Set(containers.map((c) => c.project))];
  if (projects.length > 1) return `${projects.length} Compose projects: ${projects.join(", ")}`;
  const seen = new Map();
  for (const c of containers) seen.set(c.service, (seen.get(c.service) ?? 0) + 1);
  const twice = [...seen].filter(([, n]) => n > 1).map(([service, n]) => `${service} ×${n}`);
  return twice.length ? `a service runs more than once: ${twice.join(", ")}` : null;
}

/**
 * The labs the deep-link spec links to, from the Labs list's rows (`labRows`, support/page.mjs) and
 * the labs imported here (`importedLabs`): the catalogue's first lab whose title no imported lab
 * shares, then the first imported lab. A row "Open <title>, imported from a folder" is an imported
 * lab's, listed before the catalogue's; and a lab imported from a catalogue lab's folder (the
 * fixture, Supplier portal API) keeps its title, so a catalogue lab of the same title would leave
 * the page's title unable to say which of the two a link showed.
 */
export function linkTargets(rows, imported) {
  const importedTitles = new Set(imported.map((l) => l.title));
  const catalogue = rows.find((r) => !r.label.endsWith(", imported from a folder") && !importedTitles.has(r.title));
  const targets = [];
  if (catalogue) targets.push({ kind: "catalogue", title: catalogue.title, slug: catalogue.slug });
  if (imported.length > 0) targets.push({ kind: "imported", title: imported[0].title, slug: imported[0].id });
  return targets;
}

/** The VMs a hypervisor lists here, by name; null when this one can't be asked. */
export function hypervisorVms(provider) {
  const run = (cmd, args) => {
    try {
      return execFileSync(cmd, args, { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"], timeout: 60000 });
    } catch {
      return null;
    }
  };
  const lines = (out) =>
    out === null
      ? null
      : out
          .split(/\r?\n/)
          .map((l) => l.trim())
          .filter(Boolean);
  switch (provider) {
    case "libvirt":
    case "qemu":
      return lines(run("virsh", ["-c", "qemu:///system", "list", "--all", "--name"]));
    case "virtualbox":
      return lines(run("VBoxManage", ["list", "vms"]))?.map((l) => l.replace(/^"(.*)".*$/, "$1")) ?? null;
    case "hyperv":
      return lines(run("powershell.exe", ["-NoProfile", "-Command", "Get-VM | ForEach-Object { $_.Name }"]));
    case "utm":
      return lines(run("/Applications/UTM.app/Contents/MacOS/utmctl", ["list"]))?.slice(1) ?? null;
    default:
      return null;
  }
}

/** The app's data folder, where it installs labs (`<data>/labs/<id>`): the run's (`<root>/app`,
 *  see owned.mjs) under the runner, else as Tauri resolves it for `org.cyberctf.desktop`. */
export function appDataDir() {
  const root = runRoot();
  if (root) return runFolders(root).app;
  const id = "org.cyberctf.desktop";
  if (process.platform === "darwin") return join(homedir(), "Library", "Application Support", id);
  if (process.platform === "win32") return join(process.env.APPDATA || join(homedir(), "AppData", "Roaming"), id);
  return join(process.env.XDG_DATA_HOME || join(homedir(), ".local", "share"), id);
}

/** Whether the app has its own window frame (Linux and Windows), where the page draws the window
 *  controls; macOS keeps the system's. */
export const ownFrame = process.platform === "linux" || process.platform === "win32";

// --- The app's state, asked through its own commands -----------------------------------------

/** Whether the app is signed in to Cyber CTF (`auth_status`). */
export async function signedIn(b) {
  const status = await invokeCmd(b, "auth_status", {}, { timeoutMs: 30000 }).catch(() => null);
  return !!status?.loggedIn;
}

/** The labs imported from a folder installed here (`imported_labs`): id and title each. */
export async function importedLabs(b) {
  const list = await invokeCmd(b, "imported_labs", {}, { timeoutMs: 30000 }).catch(() => []);
  return (Array.isArray(list) ? list : []).map((l) => ({ id: l.id, title: l.metadata?.title ?? l.name }));
}

// --- System dialogs and windows ---------------------------------------------------------------

/**
 * Answers the app's folder and file pickers (`pickFolder`, `pickFile`: src/lib/pickers.ts) with
 * `path` from now on, in every window: the system's picker is a window WebDriver can't drive,
 * so a build with the e2e hooks reads the answer from the `__wdio_pick__` key instead of opening
 * one, as `confirmSystemDialogs` answers confirmations. (The webview's `invoke` can't be patched
 * from here: Tauri defines it read-only, and an assignment to it silently did nothing.) Called
 * again, it answers with the new path; `prepare` drops it when the next app starts.
 */
export async function answerPickers(b, path) {
  await b.execute((p) => {
    localStorage.setItem("__wdio_pick__", p);
  }, path);
}

/** Waits for the window labelled `label` (`settings`, `machine-setup`, `server-setup`,
 *  `shell-<lab id>`) to exist, and switches the session to it. */
export async function switchToWindow(b, label, timeout = 30000) {
  await b.waitUntil(async () => (await b.getWindowHandles()).includes(label), {
    timeout,
    interval: 500,
    timeoutMsg: `no window "${label}" opened (windows: ${(await b.getWindowHandles().catch(() => [])).join(", ")})`,
  });
  await b.switchToWindow(label);
  await b.$("body").waitForExist({ timeout: 20000 });
  await forceVisible(b);
}

/** Closes window `label` if it is open, and goes back to the main window. */
export async function closeWindow(b, label) {
  if ((await b.getWindowHandles().catch(() => [])).includes(label)) {
    await b.switchToWindow(label).catch(() => {});
    await b.closeWindow().catch(() => {});
  }
  await b.switchToWindow("main").catch(() => {});
}

/** A button in the main pane named exactly one of `labels` (its text, trimmed): the first in the
 *  page's order when several are there, since WebdriverIO's `$` refuses a selector that matches
 *  more than one element (its strict selectors). */
export const mainButton = (b, ...labels) => b.$(`(//main//button[${labels.map((l) => `normalize-space()=${JSON.stringify(l)}`).join(" or ")}])[1]`);

/** What a lab's page offers while the lab isn't up. An imported lab keeps a quiet Delete beside
 *  them, which deletes its files here (`useRemoveLab`): not the Delete of a lab that is up. */
const START_LABELS = ["Start lab", "Retry", "Sign in to start"];

/**
 * The lab page's Delete of a lab that is up, running or parked (the header's: it stops the lab,
 * then deletes its files here), and with `cleanUp` its Stop & clean up (a run left half up). A
 * Delete counts only while the page offers no start (`START_LABELS`), so an imported lab's quiet
 * Delete beside its Start lab is never taken for it. One selector, which WebdriverIO's waits ask
 * again until it matches.
 */
export function endButton(b, { cleanUp = false } = {}) {
  const starts = START_LABELS.map((l) => `normalize-space()=${JSON.stringify(l)}`).join(" or ");
  const clean = cleanUp ? ' or normalize-space()="Stop & clean up"' : "";
  return b.$(`(//main//button[(normalize-space()="Delete" and not(ancestor::main//button[${starts}]))${clean}])[1]`);
}

/** The Test button of the Machine page's provider row whose name holds `name` ("libvirt",
 *  "VirtualBox"): the row picked by its name cell alone. Any element mentioning the name took a
 *  button of the nearest div holding one, which for Machine details' "installed · vagrant-libvirt"
 *  is the whole page, so the libvirt test clicked VirtualBox's (jarvis debian13-quick e2e:vm). */
export const providerTestButton = (b, name) =>
  b.$(`(//main//*[@role="listitem"][.//*[@data-slot="name"][contains(normalize-space(), ${JSON.stringify(name)})]]//button[normalize-space()="Test"])[1]`);

/** The self-test panel titled `title` (the Container or VM lab test). */
export const selfTestPanel = (b, title) => b.$(`(//main//*[@data-selftest-result][.//*[normalize-space()=${JSON.stringify(title)}]])[1]`);

/** How the self-test panel titled `title` ended, `{ ok, text }`, else null: while it runs, or with
 *  no panel. Read from the panel's `data-selftest-result`, not its words: "Passed" and "Failed"
 *  share their element with the run's time ("Failed1m 27s"), so no element reads them alone. */
export async function selfTestOutcome(b, title) {
  const panel = await selfTestPanel(b, title);
  if (!(await panel.isExisting())) return null;
  const result = await panel.getAttribute("data-selftest-result");
  if (result !== "ok" && result !== "fail") return null;
  return { ok: result === "ok", text: await panel.getText() };
}

/** A radio row (`role="radio"`) under `scope` whose text holds `text`. */
export const radioRow = (scope, text) => scope.$(`.//*[@role="radio"][contains(normalize-space(), ${JSON.stringify(text)})]`);

/**
 * Chooses `value` in the `<select>` at `selector` the way the page sees a player's choice: the
 * element's value set and a `change` event sent, which React's `onChange` takes. WebdriverIO's
 * `selectByAttribute` clicks the option instead, which the macOS webview's native popup menu
 * swallows (nothing changed, no event), while Linux's WebKitGTK popup takes it: the settings
 * spec's Français never applied on the rig's Mac.
 */
export async function selectValue(b, selector, value) {
  const changed = await b.execute(
    (sel, v) => {
      const el = document.querySelector(sel);
      if (!el || !Array.from(el.options).some((o) => o.value === v)) return false;
      el.value = v;
      el.dispatchEvent(new Event("input", { bubbles: true }));
      el.dispatchEvent(new Event("change", { bubbles: true }));
      return true;
    },
    selector,
    value,
  );
  if (!changed) throw new Error(`no <select> at ${selector} with an option ${JSON.stringify(value)}`);
}

// --- Lab pages --------------------------------------------------------------------------------

/** Opens the lab titled `title` from the Labs screen (the search narrows the list first);
 *  false when the list has no such lab. */
export async function openLabFromList(b, title) {
  await goTo(b, "Labs");
  const search = await b.$('main input[aria-label="Search labs and skills"]');
  if (await search.waitForExist({ timeout: 20000 }).catch(() => false)) await search.setValue(title);
  const open = await b.$(`main button[aria-label=${JSON.stringify(`Open ${title}`)}]`);
  if (!(await open.waitForClickable({ timeout: 30000 }).catch(() => false))) return false;
  await open.click();
  await b.waitUntil(
    async () =>
      (
        await b
          .$("main h1")
          .getText()
          .catch(() => "")
      ).includes(title),
    {
      timeout: 30000,
      timeoutMsg: `the page of ${title} never opened`,
    },
  );
  return true;
}

/**
 * Opens the lab titled `title` from the "Imported from a folder" list of the Labs screen (the
 * row's own name, "Open <title>, imported from a folder": the catalogue may list a lab of the
 * same title, whose row is named "Open <title>"), and waits for its page.
 */
export async function openImportedLab(b, title, timeout = 60000) {
  await goTo(b, "Labs");
  const open = await b.$(`main button[aria-label=${JSON.stringify(`Open ${title}, imported from a folder`)}]`);
  await open.waitForClickable({ timeout, timeoutMsg: `no imported lab ${JSON.stringify(title)} to open on the Labs screen` });
  await open.click();
  await b.waitUntil(
    async () =>
      (
        await b
          .$("main h1")
          .getText()
          .catch(() => "")
      ).includes(title),
    { timeout: 30000, timeoutMsg: `the page of the imported ${title} never opened` },
  );
}

/** Whether the lab page says the lab runs: its header offers Delete (`endButton`), enabled
 *  (nothing in flight: a start, a stop, a park), and no Resume (a parked lab offers both).
 *  Throws the page's failure when its start failed. */
export async function labPageRunning(b) {
  const t = await mainText(b);
  if (/Couldn.t start/.test(t)) throw new Error(`the start failed: ${t.slice(0, 1200)}`);
  const remove = await endButton(b);
  return (await remove.isExisting()) && (await remove.isEnabled()) && !(await (await mainButton(b, "Resume")).isExisting());
}

/** Waits until the lab page shows the lab running. */
export async function waitLabPageRunning(b, timeout) {
  try {
    return await waitAwake(b, () => labPageRunning(b), { timeout, interval: 5000, timeoutMsg: "the lab never showed as running on its page" });
  } catch (e) {
    // What the page offered instead, so a header that never offers an enabled Delete says why.
    const buttons = [];
    for (const x of await b.$$("//main//button").catch(() => [])) {
      const label = (await x.getText().catch(() => "")).trim();
      if (label) buttons.push((await x.isEnabled().catch(() => true)) ? label : `${label} (disabled)`);
    }
    throw new Error(`${e.message} (buttons: ${JSON.stringify(buttons)}; page: ${JSON.stringify((await mainText(b)).slice(0, 800))})`);
  }
}

/**
 * Before a spec starts its lab: a lab the page already shows up is deleted (Delete, or Stop &
 * clean up) only when the run started it, an earlier spec's; otherwise (the player's own copy,
 * which the app's running-labs scan shows too) the spec skips, leaving it as it is (owned.mjs
 * says whose).
 */
export async function stopLeftover(b, r) {
  if (!(await (await endButton(b, { cleanUp: true })).isExisting())) return;
  const leftover = leftoverIsTheRuns(runRoot());
  if (!leftover.ok) r.skipAll(`the lab already runs here: ${leftover.why}`);
  console.log("the lab is up (or half up) from an earlier spec: stopping it first");
  await stopAndRemoveOnPage(b);
}

/**
 * Keeps, from now on in this window, the last answer the page got to command `cmd`, for
 * `answerOf`: what a panel read, as it read it (its arguments are the page's own).
 */
export async function recordAnswers(b, cmd) {
  // A page mid-load (Next's dev server reloads it on a route's first compile) has no Tauri
  // internals yet: wait for them, or the hook would throw (2026-12-12, the cleanup spec).
  await b.waitUntil(() => b.execute(() => typeof window.__TAURI_INTERNALS__?.invoke === "function"), {
    timeout: 30000,
    timeoutMsg: "the page never had Tauri's internals to record answers from",
  });
  await b.execute((c) => {
    const internals = window.__TAURI_INTERNALS__;
    internals.__recorded = { ...internals.__recorded, [c]: true };
    if (internals.__recording) return;
    const invoke = internals.invoke.bind(internals);
    internals.invoke = (name, args, options) => {
      const answer = invoke(name, args, options);
      if (internals.__recorded[name])
        answer.then(
          (v) => (window.__wdioAnswers = { ...window.__wdioAnswers, [name]: v }),
          () => {},
        );
      return answer;
    };
    internals.__recording = true;
  }, cmd);
}

/** The last answer to `cmd` `recordAnswers` kept (undefined before one came). */
export const answerOf = (b, cmd) => b.execute((c) => window.__wdioAnswers?.[c], cmd);

/** Delete (or Stop & clean up) from the lab page, its system confirmation answered yes, then
 *  waits until the page offers a start again: Start lab, or for an imported lab, which Delete
 *  takes off this computer, the Labs screen's Import a lab, where its page goes back to. */
export async function stopAndRemoveOnPage(b, timeout = STOP_MS) {
  const stop = await endButton(b, { cleanUp: true });
  await stop.waitForClickable({ timeout: 60000 });
  await confirmSystemDialogs(b);
  await stop.click();
  await waitAwake(b, () => mainButton(b, "Start lab", "Retry", "Import a lab").isExisting(), {
    timeout,
    timeoutMsg: "the lab never stopped",
  });
}

/** The provider names the hypervisor rows show (src/lib/tauri/generated/ProviderNames.ts). */
const PROVIDER_LABELS = {
  utm: "UTM",
  qemu: "QEMU",
  virtualbox: "VirtualBox",
  vmware_desktop: "VMware",
  parallels: "Parallels",
  libvirt: "libvirt",
  hyperv: "Hyper-V",
};

/**
 * Start lab, then the "Where should the lab run?" dialog answered as asked: `place` is
 * `container`, `vm` (`form` `one` or `per-machine`, on `provider`) or `host` (the saved server
 * named `host`); an engine step takes the default engine, a ports step random ports. Returns
 * what the dialog showed, for the log. Throws, saying why, when the place is refused here.
 */
export async function startFromDialog(b, { place, form = "one", provider = null, host = null }) {
  const start = await mainButton(b, "Start lab", "Retry");
  await start.waitForClickable({ timeout: 60000 });
  await start.click();
  const dialog = await b.$('[role="dialog"][aria-label="Where should the lab run?"]');
  await dialog.waitForExist({ timeout: 20000 });
  const pick = async (text) => {
    const row = await radioRow(dialog, text);
    if (!(await row.waitForExist({ timeout: 20000 }).catch(() => false))) throw new Error(`the dialog offers no "${text}":\n${await dialog.getText()}`);
    if ((await row.getAttribute("aria-disabled")) === "true") throw new Error(`"${text}" is refused here: ${(await row.getText()).replace(/\s+/g, " ")}`);
    await row.click();
    await sleep(800);
  };
  const seen = [];
  await pick(place === "container" ? "Container" : place === "vm" ? "VM" : host);
  seen.push(place === "host" ? host : place);
  const answered = new Set();
  for (let i = 0; i < 6; i++) {
    const text = await dialog.getText();
    if (/How should it run\?/.test(text) && !answered.has("form")) {
      answered.add("form");
      await pick(form === "per-machine" ? "One VM per machine" : "One VM");
      seen.push(form);
    } else if (/Which hypervisor\?/.test(text) && !answered.has("hypervisor")) {
      answered.add("hypervisor");
      if (!provider) throw new Error("the dialog asks which hypervisor: set CYBERCTF_TEST_VM_PROVIDER");
      await pick(PROVIDER_LABELS[provider] ?? provider);
      seen.push(provider);
    } else if (/Which engine\?/.test(text) && !answered.has("engine")) {
      answered.add("engine");
      const current = await dialog.$('.//*[@role="radio"][@aria-checked="true"]');
      await ((await current.isExisting()) ? current : await dialog.$('.//*[@role="radio"]')).click();
      await sleep(800);
      seen.push("default engine");
    } else if (/Which ports should/.test(text) && !answered.has("ports")) {
      answered.add("ports");
      await pick("Random ports");
      seen.push("random ports");
    } else break;
  }
  await (await dialog.$('.//button[normalize-space()="Start"]')).click();
  return seen.join(" > ");
}
