"use client";

import { useSyncExternalStore } from "react";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { managedSettings } from "@/lib/tauri";
import { ignore, warn } from "@/lib/failure";
import { installAndRestart } from "@/lib/install-update";
import { registerReset } from "@/lib/module-state";

// This window's update check, the banner's on launch and the About section's, in one store: what
// the last check found, its install, and when a check of the About section's last ended. The
// update found is a resource the updater plugin holds for this window (`Update` is one): the one
// it replaces, a newer check's or none, is closed, never left open.

export type UpdateState = { phase: "idle" | "checking" | "none" | "error" } | { phase: "available" | "installing" | "installed"; update: Update };

export type UpdateCheck = {
  upd: UpdateState;
  /** When the About section's last check ended. */
  checkedAt: number | null;
  /** The last install began its download and failed (the banner says so; About offers it again). */
  installFailed: boolean;
};

const FIRST: UpdateCheck = { upd: { phase: "idle" }, checkedAt: null, installFailed: false };
let current: UpdateCheck = FIRST;
const listeners = new Set<() => void>();

function set(next: Partial<UpdateCheck>) {
  const held = "update" in current.upd ? current.upd.update : null;
  current = { ...current, ...next };
  const now = "update" in current.upd ? current.upd.update : null;
  // The plugin's resource behind an update no longer offered is let go (its type says void at
  // times: chained, so a failure is caught).
  if (held && held !== now)
    void Promise.resolve(held)
      .then((u) => u.close())
      .catch(ignore("the update's resource goes with the window"));
  for (const l of listeners) l();
}

/** The About section's check: asks the update server and says how it went. */
export async function checkForUpdate(): Promise<void> {
  set({ upd: { phase: "checking" }, installFailed: false });
  try {
    const u = await check();
    set({ upd: u ? { phase: "available", update: u } : { phase: "none" } });
  } catch (e) {
    warn("checking for an update")(e);
    set({ upd: { phase: "error" } });
  }
  set({ checkedAt: Date.now() });
}

/**
 * The banner's check on launch: silent when up to date, when it fails (offline), in a dev build
 * (it carries its branch's version, so it would always "find" the latest release), and when updates
 * come from elsewhere (the organization or a package manager: `managedSettings`). Asked only while
 * nothing was checked yet: an update found stays offered.
 */
export function checkOnLaunch(): void {
  if (process.env.NODE_ENV === "development" || current.upd.phase !== "idle") return;
  managedSettings()
    .then((m) => (m.updates === "inApp" ? check() : null))
    .then((u) => {
      if (u) set({ upd: { phase: "available", update: u } });
    })
    .catch(ignore("offline, or no update endpoint: the banner stays hidden; Settings' check says why"));
}

/** Downloads and installs the update found ([`installAndRestart`]: not while a lab operation
 *  runs) and reopens the app on it; Restart now stays as the fallback if it can't. */
export async function installUpdate(): Promise<void> {
  if (!("update" in current.upd)) return;
  const { update } = current.upd;
  const installed = await installAndRestart(
    update,
    () => {
      set({ upd: { phase: "installing", update }, installFailed: false });
    },
    () => {
      set({ upd: { phase: "installed", update } });
    },
  );
  // Only a download that began (installing) and failed is a failure; a wait for the lab
  // operations leaves things as they were.
  if (!installed) set({ upd: { phase: "available", update }, installFailed: current.upd.phase === "installing" || current.installFailed });
}

/** The update check as it stands, re-rendering on each change. */
export function useUpdateCheck(): UpdateCheck {
  return useSyncExternalStore(subscribe, now, now);
}

function subscribe(cb: () => void) {
  listeners.add(cb);
  return () => {
    listeners.delete(cb);
  };
}
const now = () => current;

registerReset(() => {
  current = FIRST;
  listeners.clear();
});
