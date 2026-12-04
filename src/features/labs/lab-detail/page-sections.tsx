"use client";

import { useState } from "react";
import { NoticePanel } from "@/components/ui/notice-panel";
import { StatusDot } from "@/components/ui/status-pill";
import { HealthBanner } from "@/features/labs/lab-health";
import { ImportLab } from "@/features/labs/import-lab";
import { CloudNotePanel, CloudPanel } from "@/features/labs/cloud-panel";
import { DeploymentPanel } from "@/features/labs/lab-detail/deployment-panel";
import { HeaderActions } from "@/features/labs/lab-detail/header-actions";
import { deployDestination } from "@/features/labs/lab-detail/labels";
import { cloudView, interruptedNote, networkView, removing, type HeaderMode } from "@/features/labs/lab-detail/lab-state";
import { FailureNotice, ReapFailedNotice, StatusReadNotice, useOpenServer } from "@/features/labs/lab-detail/failure-notice";
import { NetworkPanel } from "@/features/labs/lab-detail/network-panel";
import { Dimmed, InterruptedNotice, RandomPortsButton } from "@/features/labs/lab-detail/page-parts";
import { ObserversPanel } from "@/features/labs/lab-detail/observers-panel";
import { useLabState } from "@/features/labs/lab-store";
import { StartLabButton } from "@/features/labs/lab-detail/start-lab-button";
import { EngineStartNote } from "@/features/labs/lab-detail/start-engine-button";
import type { LabDetailProps, LabPage } from "@/features/labs/lab-detail/use-lab-detail";
import { ObjectivesLoading, ObjectivesPanel } from "@/features/labs/objectives/objectives-panel";
import { ReadOnlyObjectives } from "@/features/labs/objectives/read-only-objectives";
import { useStartAfterSignIn } from "@/features/labs/lab-detail/use-start-after-sign-in";
import { useShowNetworkDiagram } from "@/lib/network-diagram-pref";
import { useT } from "@/lib/i18n";

// A lab's page: the header's actions, its notices, the deployment and the main column's panels.

/** The header's one thing to do next: Start (asking where first), or what the lab's state allows. */
export function LabHeaderActions({ mode, page, props: p, onRemove }: { mode: HeaderMode; page: LabPage; props: LabDetailProps; onRemove: () => void }) {
  const t = useT();
  const { s, acting, act } = page;
  const afterSignIn = useStartAfterSignIn(page, p);
  // An imported lab starts from its folder, which only an import names: import it again (signed
  // in or not: it runs without Cyber CTF).
  if (p.lab.imported && (mode === "start" || mode === "failed" || mode === "signIn")) return <ImportLab hint={t("labs.detail.importAgainHint")} />;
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
          chooseAtOnce={afterSignIn.tick > 0}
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

/** Under the header: the last operation's failure, an imported lab's `.ctf/` file that can't be
 *  read, a shell that failed to open, and the health banner (a container went down: say so,
 *  check it, offer a clean restart). */
export function LabNotices({ page, props: p }: { page: LabPage; props: LabDetailProps }) {
  const t = useT();
  const { s, shell, act } = page;
  // Dismissed for this failure only: the next one shows again.
  const failure = s.failure && s.failedOp ? { op: s.failedOp, message: s.failure, key: `${s.failedOp}|${String(s.startedAt ?? "")}|${s.failure}` } : null;
  const [dismissed, setDismissed] = useState<string | null>(null);
  // A read that failed while the lab's own operation runs isn't the lab's state: the operation's
  // progress is, and its own failure says what went wrong. The next read after it says the rest.
  const readError = useLabState("statusErrors")[p.lab.id];
  const statusError = s.deploying ? undefined : readError;
  const openServer = useOpenServer(p.status?.hostId);
  return (
    <>
      <InterruptedNotice note={interruptedNote(s, { busy: page.busy, hasMachines: !!p.status?.machines.length })} />
      {failure && failure.key !== dismissed && (
        <FailureNotice
          title={p.lab.title}
          op={failure.op}
          message={failure.message}
          kind={s.failureKind}
          {...{ holder: s.failureHolder, operation: s.failureOperation }}
          // Random free ports fix a container clash here, not a VM here (fixed forwarded ports) nor a server run: there, free the port.
          canRandomPorts={s.isDocker && !s.remote && s.place !== "local_vm"}
          stillUp={failure.op === "stop" && s.running}
          onOpenServer={openServer}
          onDismiss={() => {
            setDismissed(failure.key);
          }}
        />
      )}
      <EngineStartNote engine={p.startableEngine} actions={page.engine} />
      {statusError !== undefined && (
        <StatusReadNotice title={p.lab.title} error={statusError} engineDown={p.dockerRunning === false} onOpenServer={openServer} />
      )}
      {p.status?.reapError && <ReapFailedNotice title={p.lab.title} error={p.status.reapError} />}
      {p.lab.imported?.problems.map((problem) => (
        <NoticePanel key={problem.file} tone="warn">
          {t("labs.detail.ctfUnreadable", { file: problem.file, error: problem.error })}
        </NoticePanel>
      ))}
      {shell.error && (
        <p className="-mt-2 flex items-center gap-2 text-[0.75rem] text-muted-foreground">
          <StatusDot tone="fail" /> {shell.error}
        </p>
      )}
      {s.running && s.down.length > 0 && (
        <HealthBanner
          down={s.down.map((m) => m.name)}
          check={page.check}
          busy={page.busy}
          resetting={page.resetting}
          // Reset starts the lab again from the catalogue: an imported lab isn't in it.
          onReset={
            p.lab.imported
              ? undefined
              : () => {
                  void page.reset();
                }
          }
          onResume={s.canResumeDown && p.onResume ? () => void act("resume") : undefined}
        />
      )}
    </>
  );
}

/** The deployment's steps, and the way to run a broken VM setup again. */
export function LabDeployment({ page }: { page: LabPage }) {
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
export function LabNetwork({ page, props: p, meta }: { page: LabPage; props: LabDetailProps; meta: string }) {
  const [shown] = useShowNetworkDiagram();
  const view = labNetworkView(page, p, shown);
  if (view === "none") return null;
  return (
    <Dimmed on={removing(page.s)}>
      <NetworkPanel view={view} status={p.status} place={page.place} box={page.box.status} meta={p.lab.runtime ? meta : undefined} />
    </Dimmed>
  );
}

/** The main column's panels, after the deployment on top: the cloud services or note, the
 *  network (unless the page draws it above, full width), the observers. */
export function LabPanels({ page, props: p, meta, network = true }: { page: LabPage; props: LabDetailProps; meta: string; network?: boolean }) {
  const { s, busy } = page;
  const { status } = p;
  const services = s.isCloud ? cloudView(s, { busy }) : "none";
  return (
    <>
      {services === "services" && <CloudPanel message={status?.message ?? null} outputs={status?.outputs ?? []} where={status?.host ?? meta} />}
      {(services === "cloudLeftover" || services === "cloudIdle") && <CloudNotePanel note={services} meta={meta} />}
      {network && <LabNetwork page={page} props={p} meta={meta} />}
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
export function LabObjectives({ page, props: p }: { page: LabPage; props: LabDetailProps }) {
  const { objectives } = page;
  const { lab } = p;
  if (lab.imported) return lab.imported.objectives ? <ReadOnlyObjectives challenges={lab.imported.objectives} /> : null;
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
