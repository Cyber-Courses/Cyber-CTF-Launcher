"use client";

import { Play, Square } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import type { AttackBox } from "@/features/labs/use-attack-box";
import { useT } from "@/lib/i18n";

/** Start or stop the box by hand, picking which lab network it joins when the backend offers
 *  more than one (none where the lab declares the player's seat), its default until picked. A box
 *  in the lab but stopped (`added`, not running) is started where it is, or taken out: never
 *  added a second time. */
export function BoxControls({ box }: { box: AttackBox }) {
  const t = useT();
  const { status, busy, networks, network, defaultNetwork, setNetwork } = box;
  const added = !!status?.added || !!status?.running;
  const choosing = !added && networks.length > 1;
  return (
    <div className="space-y-2">
      {choosing && (
        <label className="block space-y-1">
          <span className="text-[0.6875rem] text-faint">{t("labs.attackBox.network")}</span>
          <select
            className="w-full rounded-md border border-border bg-background px-2 py-1 text-[0.75rem]"
            value={network ?? defaultNetwork}
            onChange={(e) => {
              setNetwork(e.target.value);
            }}
            disabled={busy}
          >
            {networks.map((n) => (
              <option key={n} value={n}>
                {n}
              </option>
            ))}
          </select>
        </label>
      )}
      {!status?.running && (
        <Button
          variant="outline"
          size="sm"
          className="w-full"
          data-tour="attack-start"
          onClick={() => {
            void box.start();
          }}
          disabled={busy}
        >
          {busy ? <Spinner className="size-3.5" /> : <Play className="size-3.5" />} {t("labs.attackBox.start")}
        </Button>
      )}
      {added && (
        <Button
          variant="ghost"
          size="sm"
          className="w-full"
          onClick={() => {
            void box.stop();
          }}
          disabled={busy}
        >
          <Square className="size-3.5" /> {busy ? t("labs.attackBox.working") : t("labs.attackBox.stop")}
        </Button>
      )}
    </div>
  );
}
