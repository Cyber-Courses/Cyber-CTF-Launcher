"use client";

import { useSyncExternalStore } from "react";
import { readStored, writeStored } from "@/lib/local-store";

// Whether lab pages draw the lab's network: on unless the player turned it off in Settings.
// Saved on this computer; every window follows a change made in another one (Settings is its own
// window) through the `storage` event.

const KEY = "cyberctf.networkDiagram";
const HIDDEN = "hidden";

const listeners = new Set<() => void>();

function subscribe(onChange: () => void) {
  const onStorage = (e: StorageEvent) => {
    if (e.key === KEY) onChange();
  };
  listeners.add(onChange);
  window.addEventListener("storage", onStorage);
  return () => {
    listeners.delete(onChange);
    window.removeEventListener("storage", onStorage);
  };
}

const shown = () => readStored(KEY) !== HIDDEN;

/** Whether lab pages draw the network diagram, and the setter Settings uses. */
export function useShowNetworkDiagram(): [boolean, (show: boolean) => void] {
  const show = useSyncExternalStore(subscribe, shown, () => true);
  return [
    show,
    (next) => {
      writeStored(KEY, next ? null : HIDDEN);
      listeners.forEach((l) => {
        l();
      });
    },
  ];
}
