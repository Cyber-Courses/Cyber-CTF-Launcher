"use client";

import { useEffect, useRef, useState } from "react";
import { labRemove, type LabRemoval } from "@/lib/tauri";
import { confirmRemoveLab } from "@/features/labs/confirm-remove";
import { refreshImported } from "@/features/labs/imported-labs";
import { refreshStatus } from "@/features/labs/lab-store";
import { forgetLastRun } from "@/features/labs/runs/last-run";
import type { Lab } from "@/features/labs/use-labs";
import { warnInDialog } from "@/lib/confirm";
import { tell } from "@/lib/failure";
import { toast } from "@/lib/toast";
import { useT, type T } from "@/lib/i18n";
import { useAction } from "@/lib/use-action";

// Removing a lab from this computer, from its page: the app's copy of it and what the app keeps
// for it (the core's `lab_remove`), once the player confirmed it, never while it is up.

/** What the removal says once done: removed (a toast), or removed with files left behind (the
 *  system dialog, which stays until read, naming each one). */
function sayRemoved(t: T, lab: Lab, { left }: LabRemoval) {
  if (!left.length) {
    toast(t("labs.uninstall.removed", { title: lab.title }), lab.imported ? t("labs.uninstall.removedImported") : undefined);
    return Promise.resolve();
  }
  const paths = left.map((l) => `${l.path}: ${l.error}`).join("\n");
  return warnInDialog({ title: t("labs.uninstall.partialTitle", { title: lab.title }), message: t("labs.uninstall.partialBody", { paths }) });
}

/** Deletes `lab`'s files from this computer, after its machines went (Delete's second half):
 *  its rows and status are read again; files that couldn't be deleted are named in a dialog, a
 *  refusal or a failure in a toast. No question: Delete already asked. */
export async function removeLabFiles(t: T, lab: Lab) {
  try {
    const removed = await labRemove(lab.id);
    forgetLastRun(lab.id);
    void (lab.imported ? refreshImported({ fresh: true }) : refreshStatus(lab, { fresh: true }));
    if (removed.left.length) await sayRemoved(t, lab, removed);
  } catch (e) {
    tell(t("labs.uninstall.failed"))(e);
  }
}

/**
 * An imported lab's Delete while it isn't up (its page offers it): the removal, which asks first
 * and, once done, tells the player and goes back to the list (`onRemoved`).
 */
export function useRemoveLab(lab: Lab, onRemoved: () => void) {
  const t = useT();
  const [removing, setRemoving] = useState(false);
  // The lab whose page this is now (none once it is left): a removal that ends after the player
  // opened another lab doesn't close that one's page.
  const open = useRef<string | null>(null);
  useEffect(() => {
    open.current = lab.id;
    return () => {
      open.current = null;
    };
  }, [lab.id]);
  // One removal at a time, whoever starts it: started again while it runs, it asks and removes
  // nothing more (the page's button is off by then, the hook doesn't rely on it).
  const removal = useAction(async () => {
    if (!(await confirmRemoveLab(t, { title: lab.title }))) return;
    setRemoving(true);
    try {
      const removed = await labRemove(lab.id);
      forgetLastRun(lab.id);
      // Its row goes from the lists.
      void refreshImported({ fresh: true });
      await sayRemoved(t, lab, removed);
      if (open.current === lab.id) onRemoved();
    } catch (e) {
      tell(t("labs.uninstall.failed"))(e);
      setRemoving(false);
    }
  });
  // A click handler hands its event on: the removal takes nothing.
  const remove = () => {
    removal.run();
  };
  return { removing, remove };
}
