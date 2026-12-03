import { confirmDestructive } from "@/lib/confirm";
import type { T } from "@/lib/i18n";

// Delete deletes a lab's machines (or, on a cloud, its services): asked first, in the
// system's dialog, from the lab's page and from a list row alike. Removing a stopped lab from this
// computer (its files, not its machines: there are none by then) is asked the same way.

/** What keeps a lab's machines instead of deleting them, where it runs (null: nothing does). */
type Keep = "pause" | "shutdown" | null;

/** Which one a lab's controls offer: Pause first, as the lab's page does. */
export const keepOf = (can: { pause: boolean; shutdown: boolean }): Keep => (can.pause ? "pause" : can.shutdown ? "shutdown" : null);

/** From the lab's page. `keep`: the page's way to set the lab aside instead (Pause, else Shut
 *  down), which the question names. */
export function confirmRemoveOnPage(t: T, { title, keep, cloud }: { title: string; keep: Keep; cloud: boolean }) {
  return confirmDestructive({
    title: t("labs.detail.removeTitle", { title }),
    message:
      t(cloud ? "labs.detail.removeBodyCloud" : "labs.detail.removeBody") +
      (keep ? t(keep === "pause" ? "labs.detail.removeKeepPause" : "labs.detail.removeKeep") : ""),
    confirm: t("labs.detail.remove"),
  });
}

/** From a list row. `keep`: what the lab's page offers instead, as above. */
export function confirmRemoveOnRow(t: T, { title, keep, cloud }: { title: string; keep: Keep; cloud: boolean }) {
  return confirmDestructive({
    title: t("labs.row.removeTitle", { title }),
    message:
      t(cloud ? "labs.row.removeBodyCloud" : "labs.row.removeBody") + (keep ? t(keep === "pause" ? "labs.row.removeKeepPause" : "labs.row.removeKeep") : ""),
    confirm: t("labs.row.remove"),
  });
}

/** Removing a stopped lab from this computer. `imported`: says the folder it came from is kept;
 *  a catalogue lab's says the account keeps its progress. */
export function confirmRemoveLab(t: T, { title, imported }: { title: string; imported: boolean }) {
  return confirmDestructive({
    title: t("labs.uninstall.confirmTitle", { title }),
    message: t(imported ? "labs.uninstall.confirmBodyImported" : "labs.uninstall.confirmBodyCatalogue"),
    confirm: t("labs.uninstall.confirm"),
  });
}
