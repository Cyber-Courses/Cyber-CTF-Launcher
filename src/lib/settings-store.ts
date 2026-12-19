import { listen } from "@tauri-apps/api/event";
import { ignore, warn } from "@/lib/failure-log";
import { registerReset } from "@/lib/module-state";
import { settingsChange, settingsGet, type Change, type Settings } from "@/lib/tauri/settings";
import { EVENTS } from "@/lib/tauri/generated/Events";
import { SETTINGS_DEFAULTS } from "@/lib/tauri/generated/SettingsDefaults";

// The player's settings, as the core keeps them (src-tauri/src/settings.rs): this window's copy,
// read synchronously. It starts at the core's defaults, is filled once per window
// (`loadSettings`, which the pages await before they render: `SettingsGate`) and follows every
// change, this window's at once and another window's through the core's `settings-changed`
// event. A change goes to the core, which answers the settings after it; one the core couldn't
// save is logged and lasts as long as this window, as one localStorage refused did before.

let current: Settings = SETTINGS_DEFAULTS;
const listeners = new Set<() => void>();
/** The changes sent and not answered yet: until they are, another window's event isn't taken
 *  over them (it would undo this window's change for a moment). */
let pending = 0;
/** Another window's change came while this one's were pending, and wasn't taken: read once they
 *  are answered. */
let missed = false;
/** The latest change sent: only its answer replaces the copy (an earlier answer is older). */
let sent = 0;
/** Bumped when the copy is put back to its first value (between tests): an answer to a request
 *  made before is dropped. */
let epoch = 0;
let loading: Promise<void> | null = null;

/** The settings now. */
export const settingsNow = (): Settings => current;

/** Calls `listener` after each change of the settings; answers how to stop. */
export function subscribeSettings(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

/** Takes `next` as the settings: the core's answer, or a test's starting point. */
export function replace(next: Settings) {
  current = next;
  for (const listener of listeners) listener();
}

/** `settings` with `change` applied as it reads here until the core answers (the core applies
 *  its own rules too: an earlier default image isn't kept, a server is no hypervisor). */
export function applyChange(settings: Settings, change: Change): Settings {
  switch (change.setting) {
    case "selfTest":
      return { ...settings, selfTests: { ...settings.selfTests, [change.value.key]: change.value.record } };
    case "serverTest":
      return { ...settings, serverTests: { ...settings.serverTests, [change.value.host]: change.value.record } };
    case "lastRun": {
      const { lab, at, place } = change.value;
      const without = <T>(map: Partial<Record<string, T>>) => Object.fromEntries(Object.entries(map).filter(([id]) => id !== lab)) as Record<string, T>;
      const lastRuns = without(settings.lastRuns);
      const lastPlaces = without(settings.lastPlaces);
      // The lab removed: its start times go with it.
      if (at === null) return { ...settings, lastRuns, lastPlaces, startTimes: without(settings.startTimes) };
      // No place: a resume, the lab back where it was.
      return { ...settings, lastRuns: { ...lastRuns, [lab]: at }, lastPlaces: place === null ? settings.lastPlaces : { ...lastPlaces, [lab]: place } };
    }
    case "startTook": {
      // Kept by the kind of place, as the core keeps it (`Placement::kind`).
      const { lab, place, ms } = change.value;
      return { ...settings, startTimes: { ...settings.startTimes, [lab]: { ...settings.startTimes[lab], [place.kind]: ms } } };
    }
    case "attackImage":
      return { ...settings, attackImage: change.value?.trim() || null };
    case "attackAuto":
      return { ...settings, attackAuto: change.value };
    case "attackDesktop":
      return { ...settings, attackDesktop: change.value };
    case "attackShell":
      return { ...settings, attackShell: change.value };
    case "attackSize":
      return { ...settings, attackSize: change.value };
    // Asking and a saved hypervisor are one choice (as the core keeps them).
    case "vmProvider":
      return { ...settings, vmProvider: change.value, vmProviderAsk: false };
    case "vmProviderAsk":
      return { ...settings, vmProviderAsk: change.value, vmProvider: change.value ? null : settings.vmProvider };
    case "dockerEngine":
      return { ...settings, dockerEngine: change.value };
    case "portMode":
      return { ...settings, portMode: change.value };
    case "vmForm":
      return { ...settings, vmForm: change.value };
  }
}

/** Applies `changes` here at once, then has the core keep them. */
export function changeSettings(...changes: Change[]) {
  replace(changes.reduce(applyChange, current));
  const mine = ++sent;
  const at = epoch;
  pending++;
  settingsChange(changes)
    .then((after) => {
      if (mine === sent && at === epoch) replace(after);
    })
    .catch(warn("saving a setting"))
    .finally(() => {
      if (at !== epoch) return;
      pending--;
      if (pending === 0 && missed) rereadMissed();
    });
}

/** Reads the settings again for another window's change not taken meanwhile; a change sent
 *  after the read was asked answers newer, so it isn't replaced. */
function rereadMissed() {
  missed = false;
  const asked = sent;
  const at = epoch;
  settingsGet()
    .then((settings) => {
      if (at === epoch && asked === sent && pending === 0) replace(settings);
    })
    .catch(warn("reading the settings another window changed"));
}

/** Fills this window's copy, once, and follows other windows' changes from then on. The copy
 *  keeps the defaults when the core can't answer (logged). */
export function loadSettings(): Promise<void> {
  const at = epoch;
  loading ??= (async () => {
    listen<Settings>(EVENTS.settingsChanged, (e) => {
      if (at !== epoch) return;
      if (pending === 0) replace(e.payload);
      else missed = true;
    }).catch(ignore("no events outside the app"));
    const settings = await settingsGet();
    if (at === epoch) replace(settings);
  })().catch(warn("reading the settings"));
  return loading;
}

registerReset(() => {
  current = SETTINGS_DEFAULTS;
  listeners.clear();
  pending = 0;
  missed = false;
  sent = 0;
  epoch++;
  loading = null;
});
