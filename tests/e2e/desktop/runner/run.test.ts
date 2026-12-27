import { spawn, spawnSync } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import {
  DEAD_APP,
  checkLines,
  declarationsOf,
  failureTail,
  groupsOf,
  jsonRecord,
  needsState,
  planProblems,
  providersOf,
  readPlan,
  selectCases,
  skipReason,
  withoutSecrets,
} from "./plan.mjs";
import { WDIO_BUILD_MARK } from "./preflight.mjs";

// The desktop end-to-end's plan (cases.tsv, the specs' declared needs, the groups; runner/plan.mjs)
// held to the specs, and its runner (run.mjs) run for real on a fake plan: fake specs, a fake
// app answering (or not) on the WebDriver port, a fake docker. No real app is started.

const HERE = import.meta.dirname;
const RUNNER = join(HERE, "run.mjs");
/** The plan the runner runs: cases.tsv and specs/, beside runner/. */
const DESKTOP = join(HERE, "..");
const unix = process.platform !== "win32";
const dirs: string[] = [];
/** Folders the fake apps write their pids in (`FAKE_PIDS`): whatever a test left running ends. */
const pidDirs: string[] = [];

/** Whether process `pid` is alive. */
const alive = (pid: number) => {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
};

afterEach(() => {
  for (const d of pidDirs.splice(0))
    for (const pid of existsSync(d) ? readdirSync(d).map(Number) : [])
      try {
        process.kill(pid, "SIGKILL");
      } catch {
        /* gone */
      }
  for (const d of dirs.splice(0)) rmSync(d, { recursive: true, force: true });
});

interface Case {
  case: string;
  spec: string;
  form: string;
  knobs: string[];
  groups: string[];
  needs: string[];
  provides: string[];
}

/** The knobs a spec reads: from the environment, or through app.mjs's `localLab` and `CATALOGUE_LAB`. */
function knobsOf(spec: string): string[] {
  const code = readFileSync(join(DESKTOP, "specs", `${spec}.mjs`), "utf8");
  const knobs = new Set([...code.matchAll(/\benv\.(CYBERCTF_TEST_[A-Z0-9_]+)/g)].map((m) => m[1]));
  if (code.includes("localLab(")) knobs.add("CYBERCTF_TEST_LOCAL_LAB");
  if (/\bCATALOGUE_LAB\b/.test(code)) knobs.add("CYBERCTF_TEST_CATALOGUE_LAB");
  return [...knobs].sort();
}

const plan = () => readPlan(DESKTOP);

describe("the desktop cases", () => {
  it("name each spec once by its file, and each lab-form case its form", () => {
    const specs = readdirSync(join(DESKTOP, "specs")).map((f) => f.replace(/\.mjs$/, ""));
    const all = plan().cases;
    expect(new Set(all.map((c) => c.spec))).toEqual(new Set(specs));
    expect(new Set(all.map((c) => c.case)).size).toBe(all.length);
    for (const c of all) expect(c.case === c.spec || c.case === `${c.spec}-${c.form}`, c.case).toBe(true);
  });

  it("are specs Node can load, each of them", () => {
    // Nothing else reads them before the runner starts one (ESLint takes the TypeScript tests
    // only): cleanup.mjs declared `listed` twice and never ran.
    for (const spec of readdirSync(join(DESKTOP, "specs"))) {
      const check = spawnSync(process.execPath, ["--check", join(DESKTOP, "specs", spec)], { encoding: "utf8" });
      expect(check.status, `${spec}: ${check.stderr}`).toBe(0);
    }
  });

  it("list the knobs each spec reads", () => {
    for (const c of plan().cases) expect([...c.knobs].sort(), c.case).toEqual(knobsOf(c.spec));
  });

  it("each declare their needs, in a plan that holds together", () => {
    const p = plan();
    expect(planProblems(p)).toEqual([]);
    for (const spec of readdirSync(join(DESKTOP, "specs"))) expect(readFileSync(join(DESKTOP, "specs", spec), "utf8"), spec).toMatch(/^export const needs = /m);
    // The fixture lab's start is proven once: by launch, which the specs starting it again need.
    expect(p.providers.get("running-lab:fixture")).toBe("launch");
    for (const name of ["restart", "stop", "attack-box", "stop-during-start", "park-resume"])
      expect(p.cases.find((c) => c.case === name)?.needs, name).toContain("running-lab:fixture");
    // One VM lab start on the hypervisor proves the others can try.
    expect(p.providers.get("vm-start")).toBe("lab-form-per-machine");
    for (const name of ["lab-form-vm", "screens"]) expect(p.cases.find((c) => c.case === name)?.needs, name).toContain("vm-start");
    expect(p.cases.find((c) => c.case === "lab-form-per-machine")?.needs).toEqual(["session", "hypervisor"]);
  });

  it("fall into four groups, each holding the providers its cases need, cleanup last", () => {
    const p = plan();
    expect(groupsOf(p.cases)).toEqual(["shell", "lab", "resilience", "vm"]);
    expect(p.cases.at(-1)?.case).toBe("cleanup");
    expect(selectCases(p.cases, { group: "resilience" }).map((c) => c.case)).toEqual([
      "launch",
      "kill-mid-deploy",
      "stop-during-start",
      "double-start",
      "close-mid-deploy",
      "kill-runner-service",
      "park-resume",
      "reimport-running",
    ]);
    expect(selectCases(p.cases, { only: ["smoke", "stop"] }).map((c) => c.case)).toEqual(["smoke", "stop"]);
  });

  it.runIf(unix)("drive the app cargo built into CARGO_TARGET_DIR, not one under src-tauri/target", () => {
    const target = mkdtempSync(join(tmpdir(), "cyberctf-target-"));
    dirs.push(target);
    const sh = spawnSync("bash", [join(HERE, "run.sh"), "--skip-build"], {
      encoding: "utf8",
      env: { ...process.env, CARGO_TARGET_DIR: target },
      timeout: 60000,
    });
    // Nothing built there yet: the runner stops on the app it looked for, its own copy of the wdio
    // build in that folder, never the cargo build a `cargo test` relinks without the feature.
    expect(sh.status).toBe(2);
    expect(sh.stderr).toContain(`app binary not found or not executable: ${join(target, "debug", "wdio", "cyberctf-desktop")}`);
  });

  it("are the cases run.sh and run.ps1 list through run.mjs, with their groups and needs", () => {
    const sh = spawnSync("bash", [join(HERE, "run.sh"), "--list"], { encoding: "utf8" });
    expect(sh.status, sh.stderr).toBe(0);
    const listed = sh.stdout
      .trim()
      .split("\n")
      .map((l) => JSON.parse(l) as Case & { suite: string });
    expect(listed).toEqual(plan().cases.map((c) => ({ suite: "desktop", ...c })));
    const group = spawnSync("bash", [join(HERE, "run.sh"), "--group", "shell", "--list"], { encoding: "utf8" });
    expect(group.stdout.trim().split("\n").length).toBe(12);
    for (const runner of [readFileSync(join(HERE, "run.sh"), "utf8"), readFileSync(join(HERE, "run.ps1"), "utf8")]) {
      expect(runner).toMatch(/run\.mjs/);
      // The app is the runner's copy of the wdio build it just made, where cargo builds
      // (support/host.mjs wdioApp, keepWdioBuild), never a fixed path.
      expect(runner).toMatch(/node "?\$(HOST|HostJs)"? --keep-wdio-build/);
      expect(runner).toMatch(/node "?\$(HOST|HostJs)"? --wdio-app/);
      expect(runner).not.toMatch(/src-tauri[\\/]target[\\/]debug/);
      // Nothing of the user's: their data folder, their session file, a clean-up by name.
      expect(runner).not.toMatch(/Application Support|XDG_DATA_HOME|USERPROFILE|\$HOME\/\.cyberctf|--filter "name=/);
    }
  });
});

describe("the plan's pieces", () => {
  it("read a spec's declarations, by form when it runs once per form", () => {
    expect(declarationsOf('export const needs = ["engine"];\nexport const provides = ["x"];')).toEqual({ needs: ["engine"], provides: ["x"] });
    expect(declarationsOf("const r = 1;")).toEqual({ needs: [], provides: [] });
    const byForm = 'export const needs = { container: ["session"], vm: ["vm-start"] };\nexport const provides = { container: ["catalogue-lab"] };';
    expect(declarationsOf(byForm, "container")).toEqual({ needs: ["session"], provides: ["catalogue-lab"] });
    expect(declarationsOf(byForm, "vm")).toEqual({ needs: ["vm-start"], provides: [] });
  });

  it("name what is wrong with a plan", () => {
    const c = (name: string, needs: string[], provides: string[] = [], groups = ["g"]) => ({
      case: name,
      spec: name,
      form: "",
      knobs: [],
      needs,
      provides,
      groups,
    });
    const cases = [c("b", ["x"]), c("a", [], ["x"]), c("d", ["nothing"]), c("e", ["y"], ["y"]), c("f", ["x"], [], ["h"]), c("i", [], [], [])];
    expect(planProblems({ cases, providers: providersOf(cases) })).toEqual([
      "b needs x, but its provider a comes after it",
      "d needs nothing, which nothing provides",
      "e needs y, which it provides itself",
      "group h has f, which needs x, but not its provider a",
      "i is in no group",
    ]);
  });

  it("follow a need through its provider's verdict, and take an absent provider as met", () => {
    const state = needsState(new Map([["running-lab:fixture", "launch"]]));
    expect(state.unmet("running-lab:fixture")).toBeNull();
    state.verdict("launch", "FAIL", "the seeded lab never showed as running on Overview");
    expect(state.unmet("running-lab:fixture")).toBe(
      "needs running-lab:fixture, which launch didn't provide (failed: the seeded lab never showed as running on Overview)",
    );
    state.verdict("launch", "skip", "needs engine: no Docker engine answers here");
    expect(state.unmet("running-lab:fixture")).toBe(
      "needs running-lab:fixture, which launch didn't provide (skipped: needs engine: no Docker engine answers here)",
    );
    state.verdict("launch", "ok", "");
    expect(state.unmet("running-lab:fixture")).toBeNull();
    expect(state.checked("engine")).toBe(false);
    state.provided("engine", "no Docker engine answers here");
    expect(state.checked("engine")).toBe(true);
    expect(state.unmet("engine")).toBe("needs engine: no Docker engine answers here");
    expect(state.blocked({ needs: ["session", "engine"] })).toBe("needs engine: no Docker engine answers here");
    state.provided("engine", null);
    expect(state.blocked({ needs: ["engine"] })).toBeNull();
  });

  it("read a spec's check lines, a whole skip's reason, a dead app, a failure's tail", () => {
    const log = "noise\nok: start (3s) it runs\nFAILED: stop (9s) left a VM\r\nskipped: spec (0s) no lab folder\n";
    expect(checkLines(log)).toEqual([
      { status: "ok", id: "start", seconds: 3, text: "it runs" },
      { status: "FAIL", id: "stop", seconds: 9, text: "left a VM" },
      { status: "skip", id: "spec", seconds: 0, text: "no lab folder" },
    ]);
    expect(skipReason(log)).toBe("no lab folder");
    expect(skipReason("ok: a (1s) b")).toBeNull();
    expect(DEAD_APP.test("Error: connect ECONNREFUSED 127.0.0.1:4445")).toBe(true);
    expect(DEAD_APP.test("app exited (code 1) before the server came up:")).toBe(true);
    expect(DEAD_APP.test("FAILED: launch (3s) lab never ran")).toBe(false);
    expect(failureTail("a\nb\n\napp out tail: thread 'main' panicked\n  at x\n")).toBe("thread 'main' panicked | at x");
    expect(failureTail("one\ntwo\nthree", 2)).toBe("two | three");
  });

  it("write the record every runner writes", () => {
    expect(
      JSON.parse(jsonRecord({ name: "lab-form-vm", status: "FAIL", seconds: 12, reason: "vm.log (exit 1)", form: "vm", provider: "hyperv", log: "vm.log" })),
    ).toEqual({
      suite: "desktop",
      case: "lab-form-vm",
      provider: "hyperv",
      form: "vm",
      result: "fail",
      reason: "vm.log (exit 1)",
      seconds: 12,
      log: "vm.log",
    });
    expect(JSON.parse(jsonRecord({ name: "smoke", status: "ok", seconds: 3, reason: "the log" }))).toMatchObject({
      result: "pass",
      reason: "",
      provider: "",
      form: "",
    });
  });
});

/**
 * A fake plan: `specs` as `{ name: { needs, provides, groups, body } }`, each spec a script that
 * prints its check lines and exits as `body` says (`FAKE_SPEC_*` in the environment steers it).
 */
function fakePlan(specs: Record<string, { needs?: string[]; provides?: string[]; groups?: string[]; body: string }>): string {
  const dir = mkdtempSync(join(tmpdir(), "desktop-plan-"));
  dirs.push(dir);
  mkdirSync(join(dir, "specs"));
  const rows = Object.entries(specs).map(([name, s]) => {
    writeFileSync(
      join(dir, "specs", `${name}.mjs`),
      `export const needs = ${JSON.stringify(s.needs ?? [])};\nexport const provides = ${JSON.stringify(s.provides ?? [])};\n${s.body}\n`,
    );
    return `${name}\t${name}\t-\t-\t${(s.groups ?? ["all"]).join(" ")}`;
  });
  writeFileSync(join(dir, "cases.tsv"), `${rows.join("\n")}\n`);
  return dir;
}

/**
 * A fake app: a script that serves /status on TAURI_WEBDRIVER_PORT, unless the `dead` file is
 * there, each start counted in the `started` file beside it. A wdio build's, holding its mark,
 * unless `wdio` is false: a build without the feature, which the runner must never start.
 */
function fakeApp(dir: string, { wdio = true }: { wdio?: boolean } = {}): string {
  const server = join(dir, "app.mjs");
  writeFileSync(
    server,
    `import { createServer } from "node:http";
import { appendFileSync, existsSync } from "node:fs";
appendFileSync(${JSON.stringify(join(dir, "started"))}, "started\\n");
if (existsSync(${JSON.stringify(join(dir, "dead"))})) process.exit(3);
createServer((req, res) => { res.end("{}"); }).listen(Number(process.env.TAURI_WEBDRIVER_PORT), "127.0.0.1");
setInterval(() => {}, 1000);`,
  );
  const bin = join(dir, "cyberctf-desktop");
  writeFileSync(bin, `#!/bin/sh\n${wdio ? `# ${WDIO_BUILD_MARK}\n` : ""}exec "${process.execPath}" "${server}"\n`);
  chmodSync(bin, 0o755);
  return bin;
}

/** How many times the fake app in `dir` started. */
const startsOf = (dir: string) => (existsSync(join(dir, "started")) ? readFileSync(join(dir, "started"), "utf8").trim().split("\n").length : 0);

/**
 * An app that won't go when asked: it ignores SIGTERM, serves WebDriver's /status on
 * TAURI_WEBDRIVER_PORT and, once listening, writes its pid in FAKE_PIDS. Started by a spec (the
 * snippet `launches`), or by a test as another app holding the port.
 */
function stubbornApp(): { script: string; pids: string } {
  const dir = mkdtempSync(join(tmpdir(), "desktop-stubborn-"));
  dirs.push(dir);
  const pids = join(dir, "pids");
  mkdirSync(pids);
  pidDirs.push(pids);
  const script = join(dir, "stubborn.mjs");
  writeFileSync(
    script,
    `import { createServer } from "node:http";
import { writeFileSync } from "node:fs";
import { join } from "node:path";
process.on("SIGTERM", () => {});
createServer((req, res) => res.end("{}")).listen(Number(process.env.TAURI_WEBDRIVER_PORT), "127.0.0.1", () =>
  writeFileSync(join(process.env.FAKE_PIDS, String(process.pid)), ""),
);
setInterval(() => {}, 1000);`,
  );
  return { script, pids };
}

/** A spec's lines that start the stubborn app (FAKE_APP) and wait for it to answer: in the spec's
 *  process group, or `detached` in one of its own (out of the runner's reach). */
const launches = (detached = false) => `{
  const { spawn } = await import("node:child_process");
  const app = spawn(process.execPath, [process.env.FAKE_APP], { stdio: "ignore", detached: ${detached ? "true" : "false"} });
  ${detached ? "app.unref();" : ""}
  for (let i = 0; i < 100; i++) {
    if (await fetch("http://127.0.0.1:" + process.env.TAURI_WEBDRIVER_PORT + "/status").then(() => true, () => false)) break;
    await new Promise((r) => setTimeout(r, 100));
  }
  console.log("ok: app (0s) up");
}`;

/** A spec's lines that bind the WebDriver port, as the next app would: a failed check if they can't. */
const binds = `{
  const { createServer } = await import("node:net");
  const free = await new Promise((done) => {
    const s = createServer();
    s.once("error", () => done(false));
    s.listen(Number(process.env.TAURI_WEBDRIVER_PORT), "127.0.0.1", () => s.close(() => done(true)));
  });
  if (!free) {
    console.log("FAILED: bind (0s) the port is still held");
    process.exit(1);
  }
  console.log("ok: bind (0s) the port is free");
}`;

/** The pids the stubborn apps wrote in `pids`. */
const pidsIn = (pids: string) => readdirSync(pids).map(Number);

/** A TCP port free on 127.0.0.1, which the system picked (listening on port 0) and let go: a port
 *  drawn at random could be one the system had already handed out as a connection's own (Linux's
 *  ephemeral ports reach 60999), and an app the test starts on it couldn't listen there. Picked by
 *  a process of its own so a synchronous setup can ask for one. */
function freePort(): string {
  const r = spawnSync(
    process.execPath,
    ["-e", 'const s = require("node:net").createServer(); s.listen(0, "127.0.0.1", () => { console.log(s.address().port); s.close(); });'],
    { encoding: "utf8" },
  );
  const port = r.stdout.trim();
  if (!/^\d+$/.test(port)) throw new Error(`no free port: ${r.stderr}`);
  return port;
}

/** The runner on a fake plan with a fake app and a fake docker (`dockerUp`: whether it answers). */
function runRunner(
  planDir: string,
  args: string[],
  { dockerUp = true, env = {}, docker }: { dockerUp?: boolean; env?: Record<string, string>; docker?: string } = {},
) {
  const { dir, clean, results } = runnerSetup({ dockerUp, env, docker });
  const r = spawnSync(process.execPath, [RUNNER, "--plan", planDir, "--results", results, "--x-root", join(dir, "x"), ...args], {
    env: clean,
    encoding: "utf8",
    timeout: 60000,
  });
  return { status: r.status, out: r.stdout + r.stderr, records: readRecords(results), dir };
}

/** The records the runner wrote in `results`. */
function readRecords(results: string): Record<string, unknown>[] {
  return existsSync(results)
    ? readFileSync(results, "utf8")
        .trim()
        .split("\n")
        .filter(Boolean)
        .map((l) => JSON.parse(l) as Record<string, unknown>)
    : [];
}

/** A folder for one run of the runner: its fake app, docker and vagrant, its lab and its environment. */
function runnerSetup({ dockerUp = true, env = {}, docker }: { dockerUp?: boolean; env?: Record<string, string>; docker?: string } = {}) {
  const dir = mkdtempSync(join(tmpdir(), "desktop-run-"));
  dirs.push(dir);
  const app = fakeApp(dir);
  if (env.FAKE_APP_DEAD) writeFileSync(join(dir, "dead"), "");
  // A docker that answers `info` as asked (its version, or Docker 26's empty line for a daemon
  // that doesn't answer) and knows no Compose project; a vagrant with no boxes.
  writeFileSync(join(dir, "docker"), docker ?? `#!/bin/sh\ncase "$1" in info) echo ${dockerUp ? "29.0.0" : ""} ;; compose) echo '[]' ;; *) exit 0 ;; esac\n`);
  writeFileSync(join(dir, "vagrant"), "#!/bin/sh\nexit 0\n");
  // An Xvfb (started on a Linux without a display, the X servers' files under x/: --x-root) that
  // makes its display's lock and socket there, its pid in xvfb.pid, and removes them when stopped.
  mkdirSync(join(dir, "x", ".X11-unix"), { recursive: true });
  writeFileSync(
    join(dir, "Xvfb"),
    `#!/bin/sh\nn=\${1#:}; x="${join(dir, "x")}"\necho $$ > "${join(dir, "xvfb.pid")}"\necho "$1" > "${join(dir, "xvfb.display")}"\ntrap 'rm -f "$x/.X$n-lock" "$x/.X11-unix/X$n"; exit 0' TERM\ntouch "$x/.X$n-lock" "$x/.X11-unix/X$n"\nwhile :; do sleep 0.1; done\n`,
  );
  // A window manager (the first the runner tries) that keeps running on its display, its pid in
  // wm.pid and its DISPLAY in wm.display, until stopped.
  writeFileSync(
    join(dir, "xfwm4"),
    `#!/bin/sh\necho $$ > "${join(dir, "wm.pid")}"\necho "$DISPLAY" > "${join(dir, "wm.display")}"\ntrap 'exit 0' TERM\nwhile :; do sleep 0.1; done\n`,
  );
  // A session bus that makes its socket (--address=unix:path=<socket>), its pid in bus.pid, and
  // removes the socket when stopped: never the machine's own dbus-daemon.
  writeFileSync(
    join(dir, "dbus-daemon"),
    `#!/bin/sh\nfor a; do case $a in --address=unix:path=*) s=\${a#--address=unix:path=} ;; esac; done\necho $$ > "${join(dir, "bus.pid")}"\ntrap 'rm -f "$s"; exit 0' TERM\ntouch "$s"\nwhile :; do sleep 0.1; done\n`,
  );
  chmodSync(join(dir, "docker"), 0o755);
  chmodSync(join(dir, "vagrant"), 0o755);
  chmodSync(join(dir, "Xvfb"), 0o755);
  chmodSync(join(dir, "xfwm4"), 0o755);
  chmodSync(join(dir, "dbus-daemon"), 0o755);
  const results = join(dir, "out", "results.jsonl");
  const lab = join(dir, "lab");
  mkdirSync(lab);
  writeFileSync(join(lab, "isoloom.yml"), "name: Fixture Lab\n");
  const clean = {
    ...process.env,
    PATH: `${dir}:${process.env.PATH ?? ""}`,
    ONLY: "",
    SKIP: "",
    STRICT: "",
    CYBERCTF_TEST_DESKTOP_APP: app,
    CYBERCTF_TEST_DESKTOP_LOGS: join(dir, "logs"),
    CYBERCTF_TEST_DESKTOP_TIMEOUT: "4",
    CYBERCTF_TEST_LOCAL_LAB: lab,
    CYBERCTF_TEST_ACCOUNT_SESSION: "",
    CYBERCTF_TEST_VM_PROVIDER: "",
    TAURI_WEBDRIVER_PORT: freePort(),
    TMPDIR: dir,
    ...env,
  };
  return { dir, clean, results };
}

const verdicts = (records: Record<string, unknown>[]): Record<string, [unknown, unknown]> =>
  Object.fromEntries(records.filter((r) => !String(r.case).includes("/")).map((r): [string, [unknown, unknown]] => [String(r.case), [r.result, r.reason]]));

describe.skipIf(!unix)("run.mjs on a fake plan", () => {
  const ok = 'console.log("ok: it (1s) fine"); process.exit(0);';

  it("runs each case once, a need the runner can't provide skipping its cases with why, at once", () => {
    const planDir = fakePlan({
      a: { body: ok },
      b: { needs: ["engine"], body: ok },
      c: { needs: ["session"], body: ok },
      d: { needs: ["fixture-lab"], body: ok },
    });
    const r = runRunner(planDir, ["--all"], { dockerUp: false });
    expect(r.status, r.out).toBe(0);
    expect(verdicts(r.records)).toEqual({
      a: ["pass", ""],
      b: ["skip", expect.stringMatching(/^needs engine: no Docker engine answers here/) as unknown],
      c: ["skip", "needs session: no session file: give CYBERCTF_TEST_ACCOUNT_SESSION to the runner (a catalogue lab starts only signed in)"],
      d: ["pass", ""],
    });
    expect(r.records.find((x) => x.case === "a/it")).toMatchObject({ result: "pass", seconds: 1 });
    expect(r.records.find((x) => x.case === "b")).toMatchObject({ seconds: 0 });
    expect(r.out).toContain("==== b: skipped (needs engine");
    expect(r.out).toMatch(/\n1 failed, 2 skipped|\n0 failed, 2 skipped/);
    expect(existsSync(join(r.dir, "logs", "a.log"))).toBe(true);
    // The run's folder went with the run.
    expect(readdirSync(r.dir).filter((f) => f.startsWith("cyberctf-e2e."))).toEqual([]);
  });

  it("a need a case provides: its failure skips every case needing it, naming the failure; a pass meets it", () => {
    const planDir = fakePlan({
      launch: {
        needs: ["engine"],
        provides: ["running-lab:fixture"],
        body: 'console.log("FAILED: launch (2s) the seeded lab never showed as running on Overview"); console.log("app out tail: thread main panicked"); process.exit(1);',
      },
      restart: { needs: ["running-lab:fixture"], body: ok },
      stop: { needs: ["running-lab:fixture"], body: ok },
      other: { body: ok },
    });
    const failed = runRunner(planDir, ["--all"]);
    expect(failed.status).toBe(1);
    expect(verdicts(failed.records)).toEqual({
      launch: ["fail", "the seeded lab never showed as running on Overview (exit 1)"],
      restart: ["skip", "needs running-lab:fixture, which launch didn't provide (failed: the seeded lab never showed as running on Overview (exit 1))"],
      stop: ["skip", "needs running-lab:fixture, which launch didn't provide (failed: the seeded lab never showed as running on Overview (exit 1))"],
      other: ["pass", ""],
    });
    writeFileSync(join(planDir, "specs", "launch.mjs"), `export const needs = ["engine"];\nexport const provides = ["running-lab:fixture"];\n${ok}`);
    const passed = runRunner(planDir, ["--all"]);
    expect(passed.status, passed.out).toBe(0);
    expect(Object.values(verdicts(passed.records)).map((v) => v[0])).toEqual(["pass", "pass", "pass", "pass"]);
  });

  it("takes a group, --specs as ONLY, SKIP, and a whole spec's skip", () => {
    const planDir = fakePlan({
      a: { groups: ["one"], body: ok },
      b: { groups: ["one", "two"], body: 'console.log("skipped: spec (0s) no hypervisor named"); process.exit(2);' },
      c: { groups: ["two"], body: ok },
    });
    const two = runRunner(planDir, ["--group", "two"]);
    expect(Object.keys(verdicts(two.records))).toEqual(["b", "c"]);
    expect(verdicts(two.records).b).toEqual(["skip", "no hypervisor named"]);
    const only = runRunner(planDir, ["--specs", "a c"], { env: { SKIP: "c" } });
    expect(Object.keys(verdicts(only.records))).toEqual(["a"]);
    const strict = runRunner(planDir, ["--all"], { env: { STRICT: "1" } });
    expect(strict.status).toBe(1);
    expect(runRunner(planDir, ["--group", "nine"]).status).toBe(2);
  });

  it("kills a spec past its cap, the verdict saying so", () => {
    const planDir = fakePlan({ slow: { body: 'console.log("ok: first (1s) done"); setTimeout(() => {}, 60000);' }, next: { body: ok } });
    const r = runRunner(planDir, ["--all"]);
    expect(r.status).toBe(1);
    expect(verdicts(r.records).slow).toEqual(["fail", expect.stringMatching(/^exceeded its 4 s: /) as unknown]);
    expect(verdicts(r.records).next).toEqual(["pass", ""]);
  });

  it("starts a dead app again once, and ends the run with the reason when it dies again", () => {
    // The spec kills the app it was given (the fake's `dead` file), then reports WebDriver refused.
    const dies = `import { writeFileSync } from "node:fs"; writeFileSync(process.env.FAKE_DEAD_FILE, ""); console.log("FAILED: it (1s) Error: connect ECONNREFUSED 127.0.0.1:4445"); process.exit(1);`;
    const planDir = fakePlan({ a: { body: ok }, b: { body: dies }, c: { body: ok }, d: { body: dies }, e: { body: ok } });
    // Dead for good after b: the restart attempt fails, and c, d, e are skipped with why.
    const dir = mkdtempSync(join(tmpdir(), "desktop-dead-"));
    dirs.push(dir);
    const r = runRunner(planDir, ["--all"], { env: { FAKE_DEAD_FILE: join(dir, "never-read") } });
    expect(r.status).toBe(1);
    expect(verdicts(r.records).a).toEqual(["pass", ""]);
    expect(verdicts(r.records).b[0]).toBe("fail");
    expect(r.out).toContain("==== b: the app died (");
    expect(r.out).toContain("starting it again once");
  });

  it("ends the run at once when the app can't come up again after it died", () => {
    const planDir = fakePlan({
      a: { body: ok },
      b: {
        body: 'import { writeFileSync } from "node:fs"; writeFileSync(process.env.FAKE_DEAD_FILE, ""); console.log("FAILED: it (1s) connect ECONNREFUSED"); process.exit(1);',
      },
      c: { body: ok },
    });
    // The fake app reads `dead` beside itself: the spec writes it, so the restart attempt fails.
    const dir = mkdtempSync(join(tmpdir(), "desktop-run-"));
    dirs.push(dir);
    const app = fakeApp(dir);
    const r = runRunner(planDir, ["--all"], { env: { CYBERCTF_TEST_DESKTOP_APP: app, FAKE_DEAD_FILE: join(dir, "dead") } });
    expect(r.status).toBe(1);
    expect(verdicts(r.records).b[0]).toBe("fail");
    expect(verdicts(r.records).c).toEqual([
      "skip",
      expect.stringMatching(/^the app died \(.*\) and didn't come up again: the app exited \(code 3\)/) as unknown,
    ]);
  });

  it("refuses to run when the app has no WebDriver server", () => {
    const planDir = fakePlan({ a: { body: ok } });
    const r = runRunner(planDir, ["--all"], { env: { FAKE_APP_DEAD: "1" } });
    expect(r.status).toBe(2);
    expect(r.out).toContain("the app exited (code 3) before its WebDriver server answered");
    // An exit isn't a build without wdio (that one runs): the app's own message is pointed at.
    expect(r.out).toContain("its own message above says why it stopped");
    expect(r.out).not.toContain("the app must be built with --features wdio");
    expect(r.records).toEqual([]);
  });

  it("refuses an app that isn't a wdio build before it starts it, making nothing of the run", () => {
    const planDir = fakePlan({ a: { body: ok } });
    const dir = mkdtempSync(join(tmpdir(), "desktop-plain-"));
    dirs.push(dir);
    const app = fakeApp(dir, { wdio: false });
    const r = runRunner(planDir, ["--all"], { env: { CYBERCTF_TEST_DESKTOP_APP: app } });
    expect(r.status).toBe(2);
    expect(r.out).toContain(`run.mjs: ${app} isn't a wdio build (it doesn't hold "${WDIO_BUILD_MARK}")`);
    expect(r.out).toContain("it would ignore the run's folder and use your own data folder and runner service, so it isn't started");
    expect(r.out).toContain("rebuild it with --features wdio: tests/e2e/desktop/runner/run.sh (run.ps1) without --skip-build or --app");
    // Never started, not even for the preflight; no run's folder made, no spec run.
    expect(startsOf(dir)).toBe(0);
    expect(readdirSync(r.dir).filter((f) => f.startsWith("cyberctf-e2e."))).toEqual([]);
    expect(r.records).toEqual([]);
  });

  it("checks the binary a wrapper runs when it is named apart (an AppImage's), naming both", () => {
    const planDir = fakePlan({ a: { body: ok } });
    const dir = mkdtempSync(join(tmpdir(), "desktop-plain-"));
    dirs.push(dir);
    const binary = fakeApp(dir, { wdio: false });
    const r = runRunner(planDir, ["--all"], { env: { CYBERCTF_TEST_DESKTOP_BINARY: binary } });
    expect(r.status).toBe(2);
    expect(r.out).toContain(`cyberctf-desktop (its binary ${binary}) isn't a wdio build`);
    expect(r.records).toEqual([]);
    const marked = runRunner(planDir, ["--all"], { env: { CYBERCTF_TEST_DESKTOP_BINARY: fakeApp(dir) } });
    expect(marked.status, marked.out).toBe(0);
  });

  it("reads the app's file again when it changes under the run: relinked without wdio, it ends the run unstarted", () => {
    // A spec standing for a `cargo test` relinking the binary given as --app: a new file, no mark.
    const dir = mkdtempSync(join(tmpdir(), "desktop-relinked-"));
    dirs.push(dir);
    const app = fakeApp(dir);
    const relinks = `import { renameSync, writeFileSync } from "node:fs"; writeFileSync(${JSON.stringify(`${app}.new`)}, "#!/bin/sh\\nexit 0\\n", { mode: 0o755 }); renameSync(${JSON.stringify(`${app}.new`)}, ${JSON.stringify(app)}); ${ok}`;
    const planDir = fakePlan({ a: { body: ok }, relink: { body: relinks }, b: { body: ok }, c: { body: ok } });
    const r = runRunner(planDir, ["--all"], { env: { CYBERCTF_TEST_DESKTOP_APP: app } });
    expect(r.status).toBe(1);
    const v = verdicts(r.records);
    expect([v.a, v.relink]).toEqual([
      ["pass", ""],
      ["pass", ""],
    ]);
    expect(v.b).toEqual(["fail", expect.stringMatching(/isn't a wdio build .* so it isn't started/) as unknown]);
    expect(v.c).toEqual(["skip", expect.stringMatching(/isn't a wdio build .*: the run ended$/) as unknown]);
    // Started once, by the preflight; never after the relink.
    expect(startsOf(dir)).toBe(1);
  });

  it("places the session where the run's app reads it, and keeps the folder when asked", () => {
    const planDir = fakePlan({
      a: {
        body: 'import { readFileSync, statSync } from "node:fs"; const f = process.env.CYBERCTF_WDIO_ROOT + "/home/.cyberctf/dev-session.json"; console.log("ok: session (0s) " + readFileSync(f, "utf8") + " mode " + (statSync(f).mode & 0o077)); process.exit(0);',
      },
    });
    const dir = mkdtempSync(join(tmpdir(), "desktop-session-"));
    dirs.push(dir);
    writeFileSync(join(dir, "session.json"), '{"accessToken":"t"}');
    const r = runRunner(planDir, ["--all"], { env: { CYBERCTF_TEST_ACCOUNT_SESSION: join(dir, "session.json"), CYBERCTF_TEST_DESKTOP_KEEP: "1" } });
    expect(r.status, r.out).toBe(0);
    expect(r.records.find((x) => x.case === "a/session")?.reason).toBe("");
    expect(r.out).toContain('ok: session (0s) {"accessToken":"t"} mode 0');
    const kept = readdirSync(r.dir).filter((f) => f.startsWith("cyberctf-e2e."));
    expect(kept.length).toBe(1);
    expect(r.out).toContain(`kept: the run's folder`);
  });
});

describe.runIf(process.platform === "linux")("run.mjs on Linux, its own display whatever the shell has", () => {
  const headless = { DISPLAY: "", WAYLAND_DISPLAY: "" };
  const xvfbPid = (dir: string) => Number(readFileSync(join(dir, "xvfb.pid"), "utf8"));
  const wmPid = (dir: string) => Number(readFileSync(join(dir, "wm.pid"), "utf8"));
  /** Whether process `pid` ends within 3 s (the fake Xvfb ends at its next tick once stopped). */
  const ends = (pid: number) => {
    for (let i = 0; i < 30 && alive(pid); i++) Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 100);
    return !alive(pid);
  };
  const shows =
    'console.log("ok: display (0s) " + process.env.DISPLAY + " " + (process.env.CYBERCTF_TEST_DESKTOP_NO_WINDOW_MANAGER ?? "managed")); process.exit(0);';

  it("starts Xvfb for the run on a free number with a window manager on it, its display the specs', and stops both at the end", () => {
    const planDir = fakePlan({ a: { body: shows } });
    const { dir, clean, results } = runnerSetup({ env: headless });
    // :99's lock is there (a server whose socket went): passed over.
    writeFileSync(join(dir, "x", ".X99-lock"), "");
    const r = spawnSync(process.execPath, [RUNNER, "--plan", planDir, "--results", results, "--x-root", join(dir, "x"), "--all"], {
      env: clean,
      encoding: "utf8",
      timeout: 60000,
    });
    const out = r.stdout + r.stderr;
    expect(r.status, out).toBe(0);
    expect(out).toContain("display: Xvfb on :100, xfwm4 its window manager");
    expect(out).toContain("ok: display (0s) :100 managed");
    expect(readFileSync(join(dir, "wm.display"), "utf8").trim()).toBe(":100");
    expect(ends(wmPid(dir))).toBe(true);
    expect(ends(xvfbPid(dir))).toBe(true);
    expect(existsSync(join(dir, "x", ".X11-unix", "X100"))).toBe(false);
  });

  it("stops both too when the run ends early", () => {
    const planDir = fakePlan({ a: { body: shows } });
    const r = runRunner(planDir, ["--all"], { env: { ...headless, FAKE_APP_DEAD: "1" } });
    expect(r.status).toBe(2);
    expect(ends(wmPid(r.dir))).toBe(true);
    expect(ends(xvfbPid(r.dir))).toBe(true);
  });

  it("starts its own all the same from a desktop or a VNC session: their display, Wayland's and their bus never reach the specs", () => {
    const body =
      'console.log("ok: env (0s) " + [process.env.DISPLAY, process.env.WAYLAND_DISPLAY ?? "-", process.env.AT_SPI_BUS_ADDRESS ?? "-", process.env.DBUS_SESSION_BUS_ADDRESS].join(" ")); process.exit(0);';
    const planDir = fakePlan({ a: { body } });
    const session = {
      DISPLAY: ":1",
      WAYLAND_DISPLAY: "wayland-0",
      AT_SPI_BUS_ADDRESS: "unix:path=/run/user/1000/at-spi/bus",
      DBUS_SESSION_BUS_ADDRESS: "unix:path=/run/user/1000/bus",
    };
    const r = runRunner(planDir, ["--all"], { env: session });
    expect(r.status, r.out).toBe(0);
    expect(r.out).toContain("display: Xvfb on :99, xfwm4 its window manager, a session bus of its own");
    expect(r.out).toMatch(/ok: env \(0s\) :99 - - unix:path=\S+\/\.cyberctf-e2e-bus-99-\d+/);
    expect(readFileSync(join(r.dir, "wm.display"), "utf8").trim()).toBe(":99");
    expect(ends(wmPid(r.dir))).toBe(true);
    expect(ends(Number(readFileSync(join(r.dir, "bus.pid"), "utf8")))).toBe(true);
    expect(ends(xvfbPid(r.dir))).toBe(true);
  });
});

describe.skipIf(!unix)("run.mjs between two specs that start the fixture lab", () => {
  it("takes the lab down with its volumes and drops the app's record of it, so the next seed starts it again", () => {
    const state = mkdtempSync(join(tmpdir(), "desktop-docker-"));
    dirs.push(state);
    // A docker that lists the project the first spec "started" until it is taken down, every call logged.
    const docker = `#!/bin/sh
echo "$*" >> "${state}/calls"
case "$1 $2" in
  "compose ls") cat "${state}/ls.json" 2>/dev/null || echo '[]' ;;
  "compose -p") [ "$4" = down ] && rm -f "${state}/ls.json" ;;
esac
exit 0
`;
    const starts = `{
  const { mkdirSync, writeFileSync } = await import("node:fs");
  const root = process.env.CYBERCTF_WDIO_ROOT;
  for (const [id, record] of [["local-lab", { target: "docker", driver: "compose" }], ["vm-lab", { target: "vagrant", driver: "vagrant" }]]) {
    mkdirSync(root + "/app/labs/" + id, { recursive: true });
    mkdirSync(root + "/app/runs/cyberctf-" + id, { recursive: true });
    writeFileSync(root + "/app/runs/cyberctf-" + id + "/record.json", JSON.stringify({ version: 0, name: "cyberctf-" + id, state: "ready", ...record }));
  }
  writeFileSync(process.env.FAKE_DOCKER_STATE + "/ls.json", JSON.stringify([{ Name: "cyberctf-local-lab", ConfigFiles: root + "/app/runs/cyberctf-local-lab/compose.yml" }]));
  console.log("ok: start (0s) the lab runs");
}`;
    // What the app's seed checks before importing the lab again (runtime::status::refuse_replace).
    const seeds = `{
  const { existsSync, readFileSync } = await import("node:fs");
  const record = process.env.CYBERCTF_WDIO_ROOT + "/app/runs/cyberctf-local-lab/record.json";
  if (existsSync(record) && JSON.parse(readFileSync(record, "utf8")).state !== "absent") {
    console.log("FAILED: seed (0s) This lab is still running on this machine");
    process.exit(1);
  }
  console.log("ok: seed (0s) nothing of the lab up");
}`;
    const planDir = fakePlan({ launch: { body: `${starts}\nprocess.exit(0);` }, restart: { body: `${seeds}\nprocess.exit(0);` } });
    const r = runRunner(planDir, ["--all"], { docker, env: { FAKE_DOCKER_STATE: state, CYBERCTF_TEST_DESKTOP_KEEP: "1" } });
    expect(verdicts(r.records), r.out).toEqual({ launch: ["pass", ""], restart: ["pass", ""] });
    expect(readFileSync(join(state, "calls"), "utf8")).toContain("compose -p cyberctf-local-lab down --volumes --remove-orphans");
    expect(r.out).toContain("cleanup: the app's record of cyberctf-local-lab dropped (taken down)");
    // The lab stays installed (its project is the run's by it); the VM lab's run keeps its record.
    const [kept] = readdirSync(r.dir).filter((f) => f.startsWith("cyberctf-e2e."));
    expect(existsSync(join(r.dir, kept, "app", "labs", "local-lab"))).toBe(true);
    expect(existsSync(join(r.dir, kept, "app", "runs", "cyberctf-vm-lab", "record.json"))).toBe(true);
  });
});

describe.skipIf(!unix)("run.mjs and the apps a spec leaves", () => {
  it("ends a spec's app with the spec, at its cap or when it exits, though it ignores SIGTERM", () => {
    const app = stubbornApp();
    const planDir = fakePlan({
      capped: { body: `${launches()}\nsetTimeout(() => {}, 60000);` },
      left: { body: `${binds}\n${launches()}\nprocess.exit(0);` },
      after: { body: `${binds}\nprocess.exit(0);` },
    });
    const r = runRunner(planDir, ["--all"], { env: { FAKE_APP: app.script, FAKE_PIDS: app.pids } });
    expect(verdicts(r.records), r.out).toEqual({
      capped: ["fail", expect.stringMatching(/^exceeded its 4 s: /) as unknown],
      left: ["pass", ""],
      after: ["pass", ""],
    });
    expect(pidsIn(app.pids).length).toBe(2);
    expect(pidsIn(app.pids).filter(alive)).toEqual([]);
  });

  it("fails the case and ends the run when the port stays held, rather than driving that app", () => {
    const app = stubbornApp();
    const planDir = fakePlan({
      escapes: { body: `${launches(true)}\nprocess.exit(0);` },
      next: { body: `${binds}\nprocess.exit(0);` },
      last: { body: 'console.log("ok: it (0s) fine"); process.exit(0);' },
    });
    const port = freePort();
    const r = runRunner(planDir, ["--all", "--port-wait", "1"], { env: { FAKE_APP: app.script, FAKE_PIDS: app.pids, TAURI_WEBDRIVER_PORT: port } });
    expect(r.status, r.out).toBe(1);
    const held = new RegExp(`^the previous app still holds port ${port}( \\(pid \\d+.*\\))?$`);
    expect(verdicts(r.records)).toEqual({
      escapes: ["pass", ""],
      next: ["fail", expect.stringMatching(held) as unknown],
      last: ["skip", expect.stringMatching(new RegExp(`^the previous app still holds port ${port}.*: the run ended$`)) as unknown],
    });
    expect(r.out).not.toContain("ok: bind");
  });

  it("refuses to run while another app answers on the port", async () => {
    const app = stubbornApp();
    const port = freePort();
    const other = spawn(process.execPath, [app.script], { stdio: "ignore", env: { ...process.env, TAURI_WEBDRIVER_PORT: port, FAKE_PIDS: app.pids } });
    for (let i = 0; i < 100 && pidsIn(app.pids).length === 0; i++) await new Promise((res) => setTimeout(res, 100));
    try {
      // The other app answers on the port before the run starts: else the run finds the port free.
      expect(pidsIn(app.pids), "the other app never listened on the port").toHaveLength(1);
      const r = runRunner(fakePlan({ a: { body: 'console.log("ok: it (0s) fine"); process.exit(0);' } }), ["--all", "--port-wait", "1"], {
        env: { TAURI_WEBDRIVER_PORT: port },
      });
      expect(r.status, r.out).toBe(2);
      expect(r.out).toContain(`the previous app still holds port ${port}`);
      expect(r.out).toContain("the run would drive that app instead of its own");
      expect(r.records).toEqual([]);
    } finally {
      other.kill("SIGKILL");
    }
  });

  it("ends the running spec's app when the run is stopped from outside", async () => {
    const app = stubbornApp();
    const planDir = fakePlan({ hangs: { body: `${launches()}\nsetTimeout(() => {}, 60000);` } });
    const { dir, clean, results } = runnerSetup({ env: { FAKE_APP: app.script, FAKE_PIDS: app.pids, CYBERCTF_TEST_DESKTOP_TIMEOUT: "30" } });
    const runner = spawn(process.execPath, [RUNNER, "--plan", planDir, "--results", results, "--x-root", join(dir, "x"), "--all"], {
      env: clean,
      stdio: "ignore",
    });
    const exited = new Promise<number | null>((res) => {
      runner.on("exit", (code) => {
        res(code);
      });
    });
    for (let i = 0; i < 150 && pidsIn(app.pids).length === 0; i++) await new Promise((res) => setTimeout(res, 100));
    expect(pidsIn(app.pids).length).toBe(1);
    runner.kill("SIGTERM");
    expect(await exited).toBe(143);
    const [pid] = pidsIn(app.pids);
    for (let i = 0; i < 30 && alive(pid); i++) await new Promise((res) => setTimeout(res, 100));
    expect(alive(pid)).toBe(false);
  });
});

describe.skipIf(!unix)("run.mjs and the runner services the apps leave", () => {
  it("stops the services whose home is in the run's folder before it goes, one that ignores SIGTERM too, never another's", () => {
    const other = mkdtempSync(join(tmpdir(), "desktop-other-"));
    dirs.push(other);
    const pids = join(other, "pids");
    mkdirSync(pids);
    pidDirs.push(pids);
    // A spec whose app left three detached services: its own (one deaf to SIGTERM), the signed-out
    // run's, and one of another home that must outlive the run.
    const leaves = `import { spawn } from "node:child_process";
import { existsSync, writeFileSync } from "node:fs";
const root = process.env.CYBERCTF_WDIO_ROOT;
const serve = (name, home, deaf) => {
  // Ready (its SIGTERM handler in place) once it has written ready-<name>.
  const ready = JSON.stringify(${JSON.stringify(pids)} + "/ready-" + name);
  const keep = (deaf ? 'process.on("SIGTERM", () => {});' : "") + "require('fs').writeFileSync(" + ready + ", ''); setInterval(() => {}, 1000);";
  const p = spawn(process.execPath, ["-e", keep, "serve", "--home", home, "--detach"], { detached: true, stdio: "ignore" });
  p.unref();
  writeFileSync(${JSON.stringify(pids)} + "/" + name, String(p.pid));
  writeFileSync(${JSON.stringify(pids)} + "/" + p.pid, "");
};
serve("own", root + "/app/isothrum", true);
serve("signed-out", root + "/signed-out/app/isothrum", false);
serve("other", ${JSON.stringify(join(other, "isothrum"))}, false);
// The three up, each with its handler in place: a bounded look for their ready files.
const up = () => ["own", "signed-out", "other"].every((n) => existsSync(${JSON.stringify(pids)} + "/ready-" + n));
for (let i = 0; i < 200 && !up(); i++) Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 50);
if (!up()) { console.log("FAILED: left (10s) the services never said they were up"); process.exit(1); }
console.log("ok: left (0s) three services"); process.exit(0);`;
    const r = runRunner(fakePlan({ a: { body: leaves } }), ["--all"]);
    expect(r.status, r.out).toBe(0);
    const pid = (name: string) => Number(readFileSync(join(pids, name), "utf8"));
    expect(alive(pid("own"))).toBe(false);
    expect(alive(pid("signed-out"))).toBe(false);
    expect(alive(pid("other"))).toBe(true);
    expect(r.out).toMatch(/cleanup: the run's runner services stopped \(\d+, \d+\)/);
    process.kill(pid("other"), "SIGKILL");
  });
});

describe("the apps' logs", () => {
  it("are kept without the lines that may name a secret", () => {
    expect(withoutSecrets("started\nthe launch token is abc\nPassword: x\nfailed: no engine\n")).toBe("started\nfailed: no engine\n");
    expect(withoutSecrets("")).toBe("");
  });

  it.skipIf(!unix)("are copied beside the specs' logs before the run's folder goes, the signed-out run's too, never home/", () => {
    const writes = `import { mkdirSync, writeFileSync } from "node:fs";
const root = process.env.CYBERCTF_WDIO_ROOT;
for (const dir of ["app/logs", "app/isothrum", "signed-out/app/logs", "home/.cyberctf"]) mkdirSync(root + "/" + dir, { recursive: true });
writeFileSync(root + "/app/logs/cyberctf.log", "the app started\\nsession token t\\nthe lab failed\\n");
writeFileSync(root + "/app/isothrum/service.log", "starting cyberctf-local-lab\\n");
writeFileSync(root + "/signed-out/app/logs/cyberctf.log", "signed out\\n");
writeFileSync(root + "/home/.cyberctf/secrets.log", "never copied\\n");
console.log("FAILED: it (1s) the lab failed"); process.exit(1);`;
    const r = runRunner(fakePlan({ a: { body: writes } }), ["--all"]);
    expect(r.status).toBe(1);
    const app = join(r.dir, "logs", "app");
    expect(readFileSync(join(app, "logs", "cyberctf.log"), "utf8")).toBe("the app started\nthe lab failed\n");
    expect(readFileSync(join(app, "isothrum", "service.log"), "utf8")).toBe("starting cyberctf-local-lab\n");
    expect(readFileSync(join(app, "signed-out", "logs", "cyberctf.log"), "utf8")).toBe("signed out\n");
    expect(existsSync(join(r.dir, "logs", "home"))).toBe(false);
    expect(existsSync(join(app, "home"))).toBe(false);
    expect(r.out).toContain(`the apps' logs: 3 under ${app}`);
    // The run's folder went all the same.
    expect(readdirSync(r.dir).filter((f) => f.startsWith("cyberctf-e2e."))).toEqual([]);
  });
});
