"use client";

import { useEffect, useState } from "react";
import { FolderOpen } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import { sharedFolderGet, sharedFolderOpen, sharedFolderSet, type SharedFolder } from "@/lib/tauri";
import { useT } from "@/lib/i18n";
import { warn } from "@/lib/failure";
import { pickFolder } from "@/lib/pickers";
import { describeError } from "@/lib/errors";

/** The shared folder setting: read once, saved on each change, its folder picked or opened; a
 *  failure (a denied permission, a path refused) is kept to show. */
function useSharedFolder(onSaved?: () => void) {
  const t = useT();
  const [state, setState] = useState<SharedFolder | null>(null);
  const [error, setError] = useState<string | null>(null);
  const fail = (e: unknown) => {
    setError(describeError(e));
  };

  useEffect(() => {
    sharedFolderGet().then(setState).catch(warn("reading the shared folder setting"));
  }, []);

  const save = (enabled: boolean, path: string) => {
    setError(null);
    sharedFolderSet(enabled, path)
      .then((next) => {
        setState(next);
        onSaved?.();
      })
      .catch(fail);
  };
  // The picker couldn't open (a denied permission): said, not dropped.
  const choose = () => {
    pickFolder({ defaultPath: state?.path || undefined, title: t("settings.sharedFolder.pick") })
      .then((picked) => {
        if (picked !== null) save(true, picked);
      })
      .catch(fail);
  };
  const openFolder = () => {
    sharedFolderOpen().catch(fail);
  };
  return { state, error, save, choose, openFolder };
}

/** The folder shared with the attack box: on/off, which folder, and a way to open it. Used in
 *  Settings and in the setup's attack box step (the same setting). `short`: one line under its
 *  name, the full description (where it works) in its tooltip, for the setup's side-by-side
 *  options. */
export function SharedFolderControl({ onSaved, framed = false, short = false }: { onSaved?: () => void; framed?: boolean; short?: boolean }) {
  const t = useT();
  const { state, error, save, choose, openFolder } = useSharedFolder(onSaved);

  if (!state) return null;
  return (
    <div className={framed ? "h-full rounded-control bg-glass px-4 py-3 text-left shadow-[inset_0_0_0_1px_var(--border)]" : ""}>
      <div className="flex items-center justify-between gap-3">
        <label
          htmlFor="shared-folder-on"
          className="min-w-0 cursor-pointer"
          title={short ? t("settings.sharedFolder.description", { mount: state.mountPoint }) : undefined}
        >
          <span className="block text-[0.8125rem] font-medium text-foreground">{t("settings.sharedFolder.title")}</span>
          <span className="block text-[0.75rem] text-muted-foreground">
            {short ? t("settings.sharedFolder.short", { mount: state.mountPoint }) : t("settings.sharedFolder.description", { mount: state.mountPoint })}
          </span>
        </label>
        <Switch
          id="shared-folder-on"
          checked={state.enabled}
          onCheckedChange={(on) => {
            save(on, state.path);
          }}
        />
      </div>
      {state.enabled && (
        <div className="mt-2.5 flex items-center gap-2">
          <span
            className="min-w-0 flex-1 truncate rounded-control bg-background px-2.5 py-1.5 font-mono text-[0.6875rem] text-foreground shadow-[inset_0_0_0_1px_var(--border)]"
            title={state.path}
          >
            {state.path}
          </span>
          <Button variant="outline" size="xs" onClick={choose}>
            {t("settings.sharedFolder.change")}
          </Button>
          <Button variant="ghost" size="xs" onClick={openFolder} title={t("settings.sharedFolder.open")}>
            <FolderOpen className="size-3.5" />
          </Button>
        </div>
      )}
      {error && <p className="mt-2 text-[0.75rem] text-destructive">{error}</p>}
    </div>
  );
}
