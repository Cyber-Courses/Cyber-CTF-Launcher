"use client";

import { CloudNotePanel, CloudPanel } from "@/features/labs/cloud-panel";
import { DeploymentPanel } from "@/features/labs/lab-detail/deployment-panel";
import { HeaderActions } from "@/features/labs/lab-detail/header-actions";
import { deployDestination } from "@/features/labs/lab-detail/labels";
import { cloudView, networkView, removing, type HeaderMode } from "@/features/labs/lab-detail/lab-state";
import { NetworkPanel } from "@/features/labs/lab-detail/network-panel";
import { Dimmed, RandomPortsButton } from "@/features/labs/lab-detail/page-parts";
import { ObserversPanel } from "@/features/labs/lab-detail/observers-panel";
import { StartLabButton } from "@/features/labs/lab-detail/start-lab-button";
import type { LabDetailProps, LabPage } from "@/features/labs/lab-detail/use-lab-detail";
import { useLabPage } from "@/features/labs/lab-detail/lab-page-context";
import { ObjectivesLoading, ObjectivesPanel } from "@/features/labs/objectives/objectives-panel";
import { ImportedObjectives, ImportedStart } from "@/features/labs/lab-detail/imported-parts";
import { useStartAfterSignIn } from "@/features/labs/lab-detail/use-start-after-sign-in";
import { useShowNetworkDiagram } from "@/lib/network-diagram-pref";
import { useT } from "@/lib/i18n";

// A lab's page: the header's actions, its notices, the deployment and the main column's panels.

/** The header's one thing to do next: Start (asking where first), or what the lab's state allows. */
export function LabHeaderActions({ mode, onRemove }: { mode: HeaderMode; onRemove: () => void }) {
  const { page, props: p } = useLabPage();
  const { s, acting, act } = page;
  const afterSignIn = useStartAfterSignIn(page, p);
  if (p.lab.imported && (mode === "start" || mode === "failed" || mode === "signIn")) return <ImportedStart lab={p.lab} />;
  if (mode === "start" || mode === "failed")
    return (
      <>
        {/* A port taken by a container started here: the same start on random free ports. Not a VM
            here (fixed forwarded ports) nor a server run (its ports aren't here): free the port. */}
        {mode === "failed" && s.isDocker && s.failureKind === "ports" && !s.remote && s.place !== "local_vm" && (
          <RandomPortsButton disabled={page.busy || !p.loggedIn} onStart={page.startOn} />
        )}
        <StartLabButton
          // Remounted when a sign-in from this header went through: the "where" question opens
          // at once when there is one (see useStartAfterSignIn).
          key={afterSignIn.tick}
          askAtOnce={afterSignIn.asking ? afterSignIn.asked : undefined}
          retry={mode === "failed"}
          lab={p.lab}
          run={page.run}
          isDocker={s.isDocker}
          cloud={s.isCloud ? page.preview : null}
          loggedIn={p.loggedIn}
          busy={page.busy}
          dockerRunning={p.dockerRunning ?? null}
          engineStart={{ engine: p.startableEngine, actions: page.engine }}
          onStart={page.startOn}
        />
      </>
    );
  return (
    <HeaderActions
      mode={mode}
      state={s}
      busy={page.busy}
      deploying={s.deploying}
      boxBusy={page.box.busy}
      acting={acting}
      resetting={page.resetting}
      onAct={(what) => void act(what)}
      onRemove={onRemove}
      onStop={p.onStop}
      onLogin={afterSignIn.login}
      startedAt={s.startedAt}
    />
  );
}

/** The deployment's steps, and the way to run a broken VM setup again. */
export function LabDeployment() {
  const { page } = useLabPage();
  const t = useT();
  const { s, run, acting, act } = page;
  return (
    <DeploymentPanel
      {...s.deployLog}
      busy={s.deploying}
      ready={s.running && !s.tearingDown}
      where={s.running && !s.deploying ? undefined : deployDestination(t, page.place, run.runOn, run.hosts)}
      operation={s.operation ?? s.lastOperation}
      startedAt={s.startedAt}
      liveStep={s.liveStep}
      offerRerun={s.deployFailed && s.canProvision && !page.busy && (s.running || s.interrupted)}
      rerunning={acting === "provision"}
      onRerun={() => void act("provision")}
    />
  );
}

/** What the network panel shows (see networkView); none for a cloud lab, a lab that asks for its
 *  network not to be drawn, or a player who turned the diagram off (`shown`, from Settings). */
export function labNetworkView(page: LabPage, p: LabDetailProps, shown: boolean) {
  const { status } = p;
  const { busy } = page;
  if (!shown || p.lab.hideNetworkDiagram === true) return "none";
  return page.s.isCloud ? "none" : networkView(page.s, { busy, acting: page.acting, hasMachines: !!status && status.machines.length > 0 });
}

/** The network panel: the diagram, or the note in its place. */
export function LabNetwork({ meta }: { meta: string }) {
  const { page, props: p } = useLabPage();
  const [shown] = useShowNetworkDiagram();
  const view = labNetworkView(page, p, shown);
  if (view === "none") return null;
  return (
    <Dimmed on={removing(page.s)} tour="lab-network">
      <NetworkPanel view={view} status={p.status} place={page.place} box={page.box.status} meta={p.lab.runtime ? meta : undefined} />
    </Dimmed>
  );
}

/** The main column's panels, after the deployment on top: the cloud services or note, the
 *  network (unless the page draws it above, full width), the observers. */
export function LabPanels({ meta, network = true }: { meta: string; network?: boolean }) {
  const { page, props: p } = useLabPage();
  const { s, busy } = page;
  const { status } = p;
  const services = s.isCloud ? cloudView(s, { busy }) : "none";
  return (
    <>
      {services === "services" && <CloudPanel message={status?.message ?? null} outputs={status?.outputs ?? []} where={status?.host ?? meta} />}
      {(services === "cloudLeftover" || services === "cloudIdle") && <CloudNotePanel note={services} meta={meta} />}
      {network && <LabNetwork meta={meta} />}
      {s.running && (!busy || removing(s)) && page.tools.length > 0 && (
        <Dimmed on={removing(s)}>
          <ObserversPanel tools={page.tools} />
        </Dimmed>
      )}
    </>
  );
}

/** The lab's challenges once read (the lab's question while they load). An imported lab's are
 *  its `.ctf/objectives.json`'s, to read only, and there are none without that file. */
export function LabObjectives() {
  const { page, props: p } = useLabPage();
  const { objectives } = page;
  const { lab } = p;
  if (lab.imported) return <ImportedObjectives lab={lab} />;
  if (objectives.state.kind === "loading") return lab.question ? <ObjectivesLoading question={lab.question} /> : null;
  if (objectives.state.kind !== "ready") return null;
  return (
    <ObjectivesPanel
      // One panel per lab: the player's progress landing later only picks its open rows again
      // (skipping solved ones), without throwing away an answer being typed.
      key={lab.id}
      challenges={objectives.state.challenges}
      progress={objectives.state.progress}
      progressRead={objectives.state.progressRead}
      signedIn={objectives.state.signedIn}
      actions={objectives}
    />
  );
}
