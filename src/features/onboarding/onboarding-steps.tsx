"use client";

import { ArrowRight, GraduationCap } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Panel } from "@/components/ui/panel";
import { StatusDot } from "@/components/ui/status-pill";
import { Icon } from "@/components/ui/icon";
import { SignInWait } from "@/features/account/account";
import { SetupOutcome, type MachineSetupState } from "@/features/machine/setup-steps";
import { isDockerReady } from "@/features/machine/setup-steps/steps";
import { Feature, StepActions, StepFooter, StepHeader, SummaryRow } from "@/features/onboarding/onboarding-parts";
import type { AuthStatus, SystemReport } from "@/lib/tauri";
import { useT, type T } from "@/lib/i18n";

const em = (s: string) => <em>{s}</em>;

/** "Signed in as Ada" (or just "Signed in"). */
const signedInLabel = (t: T, auth: AuthStatus) => (auth.name ? t("onboarding.signin.signedInAs", { name: auth.name }) : t("onboarding.signin.signedIn"));

/** What Cyber CTF does, and the way in. */
export function WelcomeStep({ onNext }: { onNext: () => void }) {
  const t = useT();
  return (
    <div className="flex flex-1 flex-col">
      <StepHeader title={<>{t.rich("onboarding.welcome.title", { em })}</>} description={t("onboarding.welcome.description")} />
      <Panel className="mt-8">
        <Feature icon="container" title={t("onboarding.welcome.labsTitle")} description={t("onboarding.welcome.labsDescription")} />
        <Feature icon="cloud" title={t("onboarding.welcome.whereTitle")} description={t("onboarding.welcome.whereDescription")} />
        <Feature icon="shield" title={t("onboarding.welcome.targetsTitle")} description={t("onboarding.welcome.targetsDescription")} />
        <Feature icon="plug" title={t("onboarding.welcome.launchTitle")} description={t("onboarding.welcome.launchDescription")} />
      </Panel>
      <StepFooter className="flex justify-center">
        <Button size="lg" className="min-w-48" onClick={onNext}>
          {t("onboarding.welcome.start")} <ArrowRight className="size-4" />
        </Button>
      </StepFooter>
    </div>
  );
}

/** What an account gives: the same three lines before signing in (as reasons) and after (as done). */
function AccountBenefits({ done }: { done?: boolean }) {
  const t = useT();
  return (
    <>
      <Feature icon="labs" done={done} title={t("onboarding.signin.catalogueTitle")} description={t("onboarding.signin.catalogueDescription")} />
      <Feature icon="plug" done={done} title={t("onboarding.signin.anywhereTitle")} description={t("onboarding.signin.anywhereDescription")} />
      <Feature icon="machine" done={done} title={t("onboarding.signin.machineTitle")} description={t("onboarding.signin.machineDescription")} />
    </>
  );
}

/** The browser sign-in, or who is signed in already. */
export function SignInStep({
  auth,
  loggingIn,
  loginError,
  onLogin,
  onBack,
  onNext,
}: {
  auth: AuthStatus | null;
  loggingIn: boolean;
  loginError: string | null;
  onLogin: () => void;
  onBack: () => void;
  onNext: () => void;
}) {
  const t = useT();
  const signedIn = !!auth?.loggedIn;
  return (
    <div className="flex flex-1 flex-col">
      <StepHeader
        title={signedIn ? <>{t.rich("onboarding.signin.signedInTitle", { em })}</> : t("onboarding.signin.title")}
        description={signedIn ? t("onboarding.signin.signedInDescription") : t("onboarding.signin.description")}
      />
      <div className="mt-8">
        {auth?.loggedIn ? <SignedInPanel auth={auth} /> : <SignInPanel loggingIn={loggingIn} loginError={loginError} onLogin={onLogin} />}
      </div>
      {/* Signing in is optional (labs run without an account): said on the button, so going on
          without it reads as a choice, not a mistake. */}
      <StepActions
        onBack={onBack}
        onNext={onNext}
        nextLabel={signedIn ? t("onboarding.continue") : t("onboarding.signin.skip")}
        nextVariant={signedIn ? "primary" : "secondary"}
      />
    </div>
  );
}

/** Who is signed in (an initial, the name, the address), over what the account now gives. */
function SignedInPanel({ auth }: { auth: AuthStatus }) {
  const t = useT();
  const initial = (auth.name ?? auth.email ?? "").trim().charAt(0).toUpperCase();
  return (
    <Panel>
      <div className="flex items-center gap-3.5 px-4 py-4">
        <span aria-hidden className="grid size-10 shrink-0 place-items-center rounded-full bg-jewel-solid text-[0.9375rem] font-semibold text-background">
          {initial || <Icon name="user" className="size-4" />}
        </span>
        <div className="min-w-0 flex-1">
          <p className="truncate text-[0.875rem] font-medium text-foreground">{signedInLabel(t, auth)}</p>
          {auth.email && <p className="truncate font-mono text-[0.6875rem] text-faint">{auth.email}</p>}
        </div>
        <StatusDot tone="ok" />
      </div>
      <div className="border-t border-border">
        <AccountBenefits done />
      </div>
    </Panel>
  );
}

/** Why sign in, then the button (or the wait while the sign-in runs, and why the last one failed). */
function SignInPanel({ loggingIn, loginError, onLogin }: { loggingIn: boolean; loginError: string | null; onLogin: () => void }) {
  const t = useT();
  return (
    <>
      <Panel>
        <AccountBenefits />
      </Panel>
      <div className="mt-5 text-center">
        {loggingIn ? (
          <Panel className="px-5 py-5">
            <SignInWait className="text-left" />
          </Panel>
        ) : (
          <Button size="lg" className="w-full" onClick={onLogin}>
            <Icon name="user" className="size-4" /> {t("onboarding.signin.button")} <Icon name="external" className="size-3.5 opacity-70" />
          </Button>
        )}
        <p className="mt-3 text-[0.75rem] text-muted-foreground">
          {t.rich("onboarding.signin.opens", { mono: (s) => <span className="font-mono text-[0.6875rem]">{s}</span> })} {t("onboarding.signin.later")}
        </p>
        {loginError && (
          <p role="alert" className="surface-log mt-4 flex items-start gap-2 rounded-control p-3 text-left text-[0.75rem] text-foreground">
            <StatusDot tone="fail" className="mt-[0.3rem]" />
            <span className="min-w-0 break-words">{loginError}</span>
          </p>
        )}
      </div>
    </>
  );
}

/** The summary: the account and what this machine can run now. */
export function DoneStep({
  auth,
  report,
  setup,
  onComplete,
  onFirstLab,
}: {
  auth: AuthStatus | null;
  report: SystemReport | null;
  setup: MachineSetupState;
  onComplete: () => void;
  /** Ends the onboarding into the tutorial: offered where its lab can run (Docker is ready). */
  onFirstLab?: () => void;
}) {
  const t = useT();
  return (
    <div className="flex flex-1 flex-col">
      <StepHeader title={<>{t.rich("onboarding.done.title", { em })}</>} description={t("onboarding.done.description")} />
      <div className="mt-8 space-y-2.5">
        <SummaryRow
          ok={!!auth?.loggedIn}
          label={t("onboarding.done.account")}
          value={auth?.loggedIn ? signedInLabel(t, auth) : t("onboarding.done.notSignedIn")}
        />
        <SetupOutcome report={report} setup={setup} />
      </div>
      <StepFooter className="flex flex-wrap justify-center gap-3">
        {onFirstLab && isDockerReady(report) && (
          <Button variant="outline" size="lg" className="min-w-48" onClick={onFirstLab}>
            <GraduationCap className="size-4" /> {t("onboarding.done.firstLab")}
          </Button>
        )}
        <Button size="lg" className="min-w-48" onClick={onComplete}>
          {t("onboarding.done.browse")} <ArrowRight className="size-4" />
        </Button>
      </StepFooter>
    </div>
  );
}
