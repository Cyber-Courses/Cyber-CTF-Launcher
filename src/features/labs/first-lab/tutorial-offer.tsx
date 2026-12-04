"use client";

import { GraduationCap } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Panel } from "@/components/ui/panel";
import { useT } from "@/lib/i18n";
import { beginTutorial, setTutorial, useTutorial } from "@/features/labs/first-lab/tutorial-store";

/** The offer of the tutorial, on Home and above the Labs list, until it is done or turned down: a
 *  guided first lab. It needs Docker (`dockerReady`: null while the machine is checked): the lab
 *  runs in containers. `onOpenLabs` opens the Labs list, where the tour begins. */
export function TutorialOffer({ dockerReady, onOpenLabs }: { dockerReady: boolean | null; onOpenLabs: () => void }) {
  const t = useT();
  const { stage } = useTutorial();
  if (stage !== "idle") return null;
  return (
    <Panel>
      <div className="flex flex-wrap items-center gap-3 px-4 py-3">
        <GraduationCap className="size-4 shrink-0 text-primary" />
        <div className="min-w-0 flex-1">
          <p className="text-[0.8125rem] font-medium text-foreground">{t("tutorial.offer.title")}</p>
          <p className="mt-0.5 text-[0.75rem] text-muted-foreground">
            {t(dockerReady === false ? "tutorial.offer.needsDocker" : "tutorial.offer.description")}
          </p>
        </div>
        <div className="flex shrink-0 gap-2">
          <Button
            variant="ghost"
            size="xs"
            onClick={() => {
              setTutorial("dismissed");
            }}
          >
            {t("tutorial.offer.later")}
          </Button>
          <Button
            size="xs"
            disabled={dockerReady !== true}
            onClick={() => {
              void beginTutorial(onOpenLabs);
            }}
          >
            {t("tutorial.offer.start")}
          </Button>
        </div>
      </div>
    </Panel>
  );
}
