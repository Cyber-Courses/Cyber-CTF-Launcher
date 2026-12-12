"use client";

import { useSyncExternalStore } from "react";
import { subscribeSettings } from "@/lib/settings-store";

/** A setting as `read` reads it (one of `lib/settings`' getters), kept current as it changes
 *  anywhere in the app: in this window, by another row (Reset on Launch defaults), or in another
 *  window (the core tells each one, `settings-store`). A row that kept its own copy went stale. */
export function useSetting<T>(read: () => T): T {
  return useSyncExternalStore(subscribeSettings, read, read);
}
