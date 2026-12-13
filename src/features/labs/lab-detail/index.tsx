"use client";

import { Trash2 } from "lucide-react";
import { Button } from "@/components/ui/button";
import { PageHeader } from "@/components/ui/page-header";
import { LabBrief } from "@/features/labs/lab-brief";
import { HeaderLead } from "@/features/labs/lab-detail/header-lead";
import { runtimeWord } from "@/features/labs/lab-detail/labels";
import { deployPlacement, diagramAbove, headerMode, WIDE_LAB_PAGE } from "@/features/labs/lab-detail/lab-state";
import { costEstimate } from "@/features/labs/cloud-panel";
import { BackLink } from "@/features/labs/lab-detail/page-parts";
import { LabDeployment, LabHeaderActions, LabNetwork, labNetworkView, LabObjectives, LabPanels } from "@/features/labs/lab-detail/page-sections";
import { LabNotices } from "@/features/labs/lab-detail/lab-notices";
import { LabSideRail } from "@/features/labs/lab-detail/side-rail";
import { confirmRemoveOnPage, keepOf } from "@/features/labs/confirm-remove";
import { LabDetailSkeleton } from "@/features/labs/lab-detail/skeleton";
import { useEscapeBack } from "@/features/labs/lab-detail/use-escape-back";
import { useRemoveLab } from "@/features/labs/lab-detail/use-remove-lab";
import { useLabDetail, type LabDetailProps } from "@/features/labs/lab-detail/use-lab-detail";
import { LabPageProvider, useLabPage } from "@/features/labs/lab-detail/lab-page-context";
import { useT } from "@/lib/i18n";
import { useShowNetworkDiagram } from "@/lib/network-diagram-pref";
import { useMediaQuery } from "@/lib/use-media-query";

export type { LabDetailProps } from "@/features/labs/lab-detail/use-lab-detail";

/** A lab's own page: what it is, its state and the one thing to do next, then its deployment,
 *  network, brief and side rail (objective, attack box, where it runs, details). */
export function LabDetail(props: LabDetailProps) {
  const { lab, ready = true } = props;
  const t = useT();
  useEscapeBack(props.onBack);
  const page = useLabDetail(props);
  const { s } = page;
  const wide = useMediaQuery(WIDE_LAB_PAGE);
  const [diagramShown] = useShowNetworkDiagram();

  if (!ready) return <LabDetailSkeleton />;

  const meta = runtimeWord(t, s);
  const placement = deployPlacement(s, { busy: page.busy, failed: s.deployFailed, logged: s.deployLog.lines.length > 0 });
  // The lab's own hourly estimate, for the aside.
  const cost = s.isCloud ? costEstimate(t, page.preview.preview?.hourlyUsd) : null;
  // A lab that is up: how it was deployed is behind it, so it comes after what to do (`bottom`).
  // Rendered in one place whichever its placement, ordered by CSS: moved between two places in
  // the tree it mounted again when a start finished, folding its open step and its log (#130).
  const deploy = placement && (
    <div data-tour="deploy" className={placement === "bottom" ? "order-last" : undefined}>
      <LabDeployment />
    </div>
  );
  // On a wide window the diagram takes the page's full width, above the main column and the rail,
  // so a wide lab is drawn whole instead of scrolling sideways beside the rail.
  const above = diagramAbove(wide, labNetworkView(page, props, diagramShown), placement);

  return (
    <LabPageProvider value={{ page, props }}>
      <div className="animate-rise-in space-y-5">
        <BackLink onBack={props.onBack} />

        <LabHeader
          onRemove={() => {
            // Delete only once the player confirmed it.
            void confirmRemoveOnPage(t, { title: lab.title, keep: keepOf({ pause: s.canPause, shutdown: s.canShutdown }), cloud: s.isCloud }).then(
              async (yes) => {
                if (!yes) return;
                // An imported lab is its files: once they went, it is no longer a lab to show.
                if ((await (props.onDelete ?? props.onStop)()) === true && lab.imported) props.onBack();
              },
            );
          }}
        />
        <LabNotices />

        {above && <LabNetwork meta={meta} />}

        <div className="grid items-start gap-5 lg:grid-cols-[minmax(0,1fr)_19rem] 2xl:grid-cols-[minmax(0,1fr)_22rem]">
          <div className="flex min-w-0 flex-col gap-5">
            {deploy}
            <LabPanels meta={meta} network={!above} />
            {/* The brief first: it sets the scene (and the lab's accounts) the objectives build on.
              It is the catalogue's: an imported lab has none. */}
            {!lab.imported && <LabBrief labId={lab.id} />}
            <LabObjectives />
          </div>

          <LabSideRail meta={meta} cost={cost} />
        </div>
      </div>
    </LabPageProvider>
  );
}

/** The header: what the lab is, its state at a glance, and the one thing to do next. An imported
 *  lab that isn't up keeps a quiet Delete: the way to take it out of the app. A catalogue lab has
 *  none: its files here are the app's business, not the player's. */
function LabHeader({ onRemove }: { onRemove: () => void }) {
  const { page, props } = useLabPage();
  const { lab, status, loggedIn } = props;
  const { s } = page;
  const t = useT();
  const mode = headerMode(s, { loggedIn, canLogin: !!props.onLogin, canResume: !!props.onResume });
  const files = useRemoveLab(lab, props.onBack);
  const idle = !(s.running || s.unknown || s.deploying || !!s.parked || s.interrupted || page.busy);
  return (
    <PageHeader
      // Opened from the list (whose row is gone now): the focus starts here, not on <body>.
      focusTitle
      title={lab.title}
      lead={<HeaderLead lab={lab} state={s} status={status} place={page.place} />}
      actions={
        <>
          {!!lab.imported && idle && (
            <Button variant="ghost" size="sm" onClick={files.remove} disabled={files.removing}>
              <Trash2 className="size-3.5" /> {t(files.removing ? "labs.uninstall.removing" : "labs.uninstall.button")}
            </Button>
          )}
          <LabHeaderActions mode={mode} onRemove={onRemove} />
        </>
      }
    />
  );
}
