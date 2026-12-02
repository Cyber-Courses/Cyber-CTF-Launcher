// The integrated title bar on Linux and Windows, where the app's windows have no system frame and
// each page draws its own (src/components/window-title-bar.tsx): the main window's Minimize,
// Maximize/Restore and Close, a double-click on the header, and a secondary window's (Settings)
// own bar and Close. Each button is checked by what the window then is (`is_maximized`,
// `is_minimized`, the window gone, the app quit), not by the button's look. macOS keeps the
// system's frame and traffic lights: skipped there.
import { appEnds, clickThatMayQuit, closeWindow, finish, goTo, invokeCmd, openApp, ownFrame, results, switchToWindow } from "../support/app.mjs";
import { doubleClickPress, TITLE_BAR } from "../support/page.mjs";
import { NO_WINDOW_MANAGER } from "../runner/display.mjs";

export const needs = ["own-frame"];
const r = results();
if (!ownFrame) r.skipAll("macOS keeps the system's window frame: the app draws no window controls there");
/** Why the checks a window manager carries out (a maximize, a minimize) are skipped: the runner's
 *  own Xvfb has none on it, so nothing acts on the window's request. Null with one. */
const unmanaged = process.env[NO_WINDOW_MANAGER]
  ? `no window manager on the runner's Xvfb to act on it (${process.env[NO_WINDOW_MANAGER]}): install xfwm4, openbox or fluxbox`
  : null;

const state = (b, what, label = "main") => invokeCmd(b, `plugin:window|is_${what}`, { label }, { timeoutMs: 15000 });
const control = (b, name) => b.$(`[data-window-controls] button[aria-label=${JSON.stringify(name)}]`);
/** Waits until window `label` is (or isn't) `what`; true when it got there. */
const becomes = (b, what, want, label = "main") =>
  b
    .waitUntil(async () => (await state(b, what, label).catch(() => null)) === want, { timeout: 15000, interval: 500 })
    .then(() => true)
    .catch(() => false);

let proc;
let b;
try {
  ({ proc, b } = await openApp());

  await r.step("controls", "the main window's header ends with Minimize, Maximize and Close", async () => {
    for (const name of ["Minimize", "Maximize", "Close"]) {
      if (!(await (await control(b, name)).isExisting())) throw new Error(`no ${name} button in [data-window-controls]`);
    }
    if ((await b.$$(TITLE_BAR)).length !== 1) throw new Error(`the main column's header isn't a drag region (${TITLE_BAR})`);
  });

  if (unmanaged) {
    for (const id of ["maximize", "restore-label", "restore", "double-click"]) r.skip(id, unmanaged);
  } else {
    await (await control(b, "Maximize")).click();
    r.check("maximize", await becomes(b, "maximized", true), "Maximize maximizes the window");
    r.check("restore-label", await (await control(b, "Restore")).isExisting(), "the button then reads Restore");
    await (await control(b, "Restore")).click();
    r.check("restore", await becomes(b, "maximized", false), "Restore brings the window back to its size");

    // Tauri's own handler on a `data-tauri-drag-region` (its drag.js) toggles the maximize on a
    // double-click's second press, `detail` 2. The embedded WebDriver gives every press `detail` 1,
    // so its doubleClick reads as two drags: the second press is sent in the page instead, at a
    // point of the header with nothing clickable over it (doubleClickPress).
    const pressed = await b.execute(doubleClickPress, TITLE_BAR).catch(() => null);
    const doubled = pressed !== null && (await becomes(b, "maximized", true));
    r.check(
      "double-click",
      doubled,
      pressed ? "a double-click on the header maximizes the window" : `no point of the header (${TITLE_BAR}) is a drag region with nothing clickable over it`,
    );
    if (doubled) {
      await (await control(b, "Restore")).click();
      await becomes(b, "maximized", false);
    }
  }

  // A secondary window draws the same bar, with its title.
  await goTo(b, "Settings");
  await switchToWindow(b, "settings");
  await r.step("settings-bar", "the Settings window has its own title bar and controls", async () => {
    await b.$("[data-window-controls]").waitForExist({ timeout: 15000 });
    const text = await b.$("body").getText();
    if (!/Settings/.test(text)) throw new Error("its bar doesn't say Settings");
  });
  // The window closes while the embedded server answers the click, so the click's own request can
  // fail (the Gate's Ubuntu run: "Unsupported result type", the window gone all the same). Whether
  // the window is gone is the verdict, just below.
  await (await control(b, "Close")).click().catch((e) => {
    console.log(`the Settings window's Close click didn't answer (${e.message}): judged by whether the window is gone`);
  });
  await b.switchToWindow("main");
  const closed = await b
    .waitUntil(async () => !(await b.getWindowHandles()).includes("settings"), { timeout: 15000, interval: 500 })
    .then(() => true)
    .catch(() => false);
  r.check("settings-close", closed, "Close on the Settings window closes it, the main window stays");
  if (!closed) await closeWindow(b, "settings");

  if (unmanaged) r.skip("minimize", unmanaged);
  else {
    await (await control(b, "Minimize")).click();
    r.check("minimize", await becomes(b, "minimized", true), "Minimize minimizes the window");
    // Back up before the last check, so Close is pressed on a window that shows: WebDriver's Set
    // Window Rect restores a minimized window.
    await b.setWindowRect(null, null, 1280, 820).catch(() => {});
    if (!(await becomes(b, "minimized", false))) console.log("the window still reads minimized after Set Window Rect: Close is pressed on it as it is");
  }
  await (await control(b, "Close")).waitForClickable({ timeout: 10000, timeoutMsg: "the window's Close never became clickable" });

  // Close on the main window quits the app when nothing is deploying (the quit guard holds it
  // otherwise: src-tauri/src/app/quit.rs). The app quits while the embedded server answers the
  // click, so the click's own request can fail (ECONNREFUSED: the rig's Ubuntu run took that for
  // the spec's error, the app gone with code 0): the app's end is the verdict.
  await clickThatMayQuit(await control(b, "Close"), proc);
  const quit = await appEnds(proc, 20000);
  r.check("main-close", quit, "Close on the main window quits the app (nothing deploying)");
  if (quit) {
    // Ended on purpose: no session left to end, and no app that "died under the spec".
    b = null;
    proc = null;
  }
} catch (e) {
  r.fail("error", e.message);
  if (proc) console.log("app out tail:", proc.output().slice(-600));
} finally {
  await finish(b, proc);
}
r.exit();
