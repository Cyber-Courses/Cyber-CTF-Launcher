"use client";

import { useSyncExternalStore } from "react";
import { storedValueWatch } from "@/lib/local-store";

// Whether lab pages draw the lab's network: on unless the player turned it off in Settings.
// Saved on this computer; every window follows a change made in another one (Settings is its own
// window) through the `storage` event.

const KEY = "cyberctf.networkDiagram";
const HIDDEN = "hidden";

const { subscribe, read, save } = storedValueWatch(KEY);

const shown = () => read() !== HIDDEN;

/** Whether lab pages draw the network diagram, and the setter Settings uses. */
export function useShowNetworkDiagram(): [boolean, (show: boolean) => void] {
  const show = useSyncExternalStore(subscribe, shown, () => true);
  return [
    show,
    (next) => {
      save(next ? null : HIDDEN);
    },
  ];
}
