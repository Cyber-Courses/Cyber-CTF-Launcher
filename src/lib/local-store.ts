import { ignore, warn } from "@/lib/failure-log";

// This machine's preferences in the webview's localStorage, and what a window keeps for its
// session in sessionStorage. Storage can be unavailable (a private window, blocked site data): a
// read then finds nothing, and a write lasts only as long as the value it set is kept in memory by
// its caller.

/** The value under `key` in `storage` (read inside the guard: the global itself can throw); null
 *  when there is none, `unreadable` when storage can't be read. */
function readFrom(storage: () => Storage, key: string, unreadable: string | null): string | null {
  try {
    return storage().getItem(key);
  } catch (e) {
    return ignore("no storage here: nothing saved", () => unreadable)(e);
  }
}

/** The value saved under `key`; null when there is none, `unreadable` when storage can't be
 *  read (none either, unless the caller says what that means). */
export function readStored(key: string, unreadable: string | null = null): string | null {
  return readFrom(() => localStorage, key, unreadable);
}

/** The value this window keeps under `key` for its session (it survives a reload); null when there
 *  is none, or session storage can't be read. */
export function readSession(key: string): string | null {
  return readFrom(() => sessionStorage, key, null);
}

/** Keeps `value` under `key` for this window's session. Storage that refuses is no failure: the
 *  caller keeps the value in memory, for this page. */
export function writeSession(key: string, value: string) {
  try {
    sessionStorage.setItem(key, value);
  } catch (e) {
    ignore("no session storage: kept in memory for this page")(e);
  }
}

/** The value saved under `key` when it is one of `allowed`; null otherwise (none, or one a
 *  later or earlier version saved, or a hand edit). */
export function readStoredOneOf<T extends string>(key: string, allowed: readonly T[]): T | null {
  return oneOf(readStored(key), allowed);
}

/** `value` (a stored one, or one another window just stored) when it is one of `allowed`; null
 *  otherwise. */
export function oneOf<T extends string>(value: string | null, allowed: readonly T[]): T | null {
  return value !== null && (allowed as readonly string[]).includes(value) ? (value as T) : null;
}

/** Saves `value` under `key`; null removes it. Whether it was saved: storage that refuses is
 *  logged, and the choice then isn't kept for the next start. */
export function writeStored(key: string, value: string | null): boolean {
  try {
    if (value === null) localStorage.removeItem(key);
    else localStorage.setItem(key, value);
    return true;
  } catch (e) {
    warn(`saving ${key}`)(e);
    return false;
  }
}

/** What `useSyncExternalStore` needs to follow the value saved under `key`: `subscribe`, told
 *  when another window saves it (the `storage` event) and when this one does (`save`, or
 *  `changed` after a write of the caller's own: a window gets no `storage` event for its own
 *  writes), and `read`, the value. One `storage` listener however many subscribe, while any does;
 *  `onStored` (applying the new value) runs once per other window's save, before the subscribers
 *  are told. A value storage refused to save is kept in memory and read until the next save or
 *  another window's: without storage, a choice lasts the page's session. */
export function storedValueWatch(key: string, onStored?: (value: string | null) => void) {
  const listeners = new Set<() => void>();
  let unsaved: { value: string | null } | null = null;
  const changed = () => {
    listeners.forEach((l) => {
      l();
    });
  };
  const read = (): string | null => (unsaved ? unsaved.value : readStored(key));
  const save = (value: string | null) => {
    unsaved = writeStored(key, value) ? null : { value };
    changed();
  };
  const onStorage = (e: StorageEvent) => {
    if (e.key !== key) return;
    unsaved = null;
    onStored?.(e.newValue);
    changed();
  };
  const subscribe = (onChange: () => void) => {
    if (listeners.size === 0) window.addEventListener("storage", onStorage);
    listeners.add(onChange);
    return () => {
      listeners.delete(onChange);
      if (listeners.size === 0) window.removeEventListener("storage", onStorage);
    };
  };
  return { subscribe, changed, read, save };
}
