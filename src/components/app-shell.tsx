"use client";

import { useLayoutEffect, useRef, useState } from "react";
import { CommandPalette } from "@/components/command-palette";
import { UpdateBanner } from "@/components/update-banner";
import { Toaster } from "@/components/ui/toaster";
import { Sidebar } from "@/components/shell/sidebar";
import { ShellHeader } from "@/components/shell/shell-header";
import { Screen } from "@/components/shell/screen";
import { SettingsWindowView } from "@/components/shell/settings-window";
import { paletteCommands } from "@/components/shell/palette-commands";
import { breadcrumbs, type Tab } from "@/components/shell/shell-model";
import { markOnboarded } from "@/lib/onboarded-flag";
import { openSettingsWindow, useShellListeners, useShellMount } from "@/components/shell/use-shell-setup";
import { useNavigation, type OpenLab } from "@/components/shell/use-navigation";
import { useAuthSession } from "@/components/shell/use-auth-session";
import { useSidebarLabs } from "@/components/shell/use-sidebar-labs";
import { useShellMachineReport } from "@/features/machine/use-machine-report";
import { QuitGuard } from "@/features/app/quit-guard";
import { LaunchConfirm } from "@/features/app/launch-confirm";
import { Onboarding } from "@/features/onboarding/onboarding";
import { PortModePrompt } from "@/features/labs/port-mode-prompt";
import { HypervisorPrompt } from "@/features/labs/hypervisor-prompt";
import { OfflineStartPrompt } from "@/features/labs/offline-start-prompt";
import { NodeKeysPrompt } from "@/features/servers/node-keys-prompt";
import { DialogPrompts } from "@/components/destructive-prompt";
import { useActiveOperations } from "@/features/labs/runs/operations";
import { useT } from "@/lib/i18n";
import { TutorialTour } from "@/features/tutorial/tutorial-tour";
import { TUTORIAL_LAB, beginTutorial } from "@/features/labs/first-lab/tutorial-store";
import { WindowTitleBar } from "@/components/window-title-bar";

/**
 * The main window: sidebar, header and the open screen, plus the app-wide listeners (deep links,
 * requests from the Settings window, session changes, keyboard shortcuts) and prompts (quit guard,
 * launch confirmation, port mode). The Settings window runs this shell too, as just its screen.
 */
export function AppShell() {
  const nav = useNavigation();
  const { navigate, findALab } = nav;
  const [paletteOpen, setPaletteOpen] = useState(false);
  // The lab page open in Labs, for the breadcrumb (null on the list and other screens).
  const [labTitle, setLabTitle] = useState<string | null>(null);
  const system = useShellMachineReport();
  const { check } = system;
  const session = useAuthSession();
  const mount = useShellMount(check, session.init);
  const { setOnboarded } = mount;
  const mainWindow = mount.ready && !mount.settingsWindow;

  useShellListeners({ navigate, findALab, setOnboarded, setPaletteOpen, mainWindow, onboarded: mount.onboarded });

  // What each busy lab is doing and the step it is at, for a live line under its name. Main
  // window only: Settings runs this shell too, and its view uses none of this, so it must not
  // double every poll (docker and vagrant are run for the workloads one).
  const ops = useActiveOperations(mainWindow);
  // Main window only: two windows must not both start a box.
  const sidebarLabs = useSidebarLabs(session.auth?.loggedIn, ops, mainWindow);

  function completeOnboarding() {
    markOnboarded();
    setOnboarded(true);
    nav.setTab("labs");
    void check();
    // Pick up a sign-in done during onboarding: the shell's auth was read once at mount (before
    // onboarding), so re-read the persisted session, otherwise the app stays "offline" until a
    // restart even though the user just signed in.
    session.reread();
  }

  if (!mount.ready)
    return (
      // The title bar already (the window's buttons on Linux and Windows): this is the Settings
      // window too.
      <div className="flex h-dvh flex-col bg-background">
        <WindowTitleBar />
      </div>
    );
  // Settings runs standalone in its own window: no sidebar, no onboarding, just the screen.
  if (mount.settingsWindow) return <SettingsWindowView auth={session.auth} onAuthChange={session.changed} />;
  // The launch confirmation is the same one, at the same place, during the onboarding and after
  // it: a cloud launch asked from the website while the onboarding is up must be shown (the
  // website takes the silence for a no), and still be there once the onboarding ends.
  // With its own Toaster: `tell()` shows errors as toasts while the window has focus. And its own
  // dialogs: a question asked with none mounted is a no at once, so the setup's Restart computer
  // (after Turn on WSL 2) did nothing at all.
  if (!mount.onboarded)
    return (
      <>
        <LaunchConfirm />
        <Onboarding onComplete={completeOnboarding} onFirstLab={startTutorial(completeOnboarding, navigate)} />
        <DialogPrompts />
        <Toaster />
      </>
    );
  return (
    <>
      <LaunchConfirm />
      <MainWindow
        nav={nav}
        system={system}
        session={session}
        chrome={{ isMac: mount.isMac, version: mount.version }}
        palette={{ open: paletteOpen, setOpen: setPaletteOpen }}
        labTitle={labTitle}
        onLabChange={setLabTitle}
        sidebarLabs={sidebarLabs}
      />
    </>
  );
}

/** Opens the tutorial's lab page. */
const firstLabOpener = (navigate: (tab: Tab, slug?: string) => void) => () => {
  navigate("labs", TUTORIAL_LAB);
};

/** Opens the Labs list. */
const labsOpener = (navigate: (tab: Tab, slug?: string) => void) => () => {
  navigate("labs");
};

/** Ends the onboarding (`complete`) into the tutorial, which begins on the Labs list. */
const startTutorial = (complete: () => void, navigate: (tab: Tab, slug?: string) => void) => () => {
  complete();
  void beginTutorial(labsOpener(navigate));
};

type MainWindowProps = {
  nav: ReturnType<typeof useNavigation>;
  system: ReturnType<typeof useShellMachineReport>;
  session: ReturnType<typeof useAuthSession>;
  /** The platform (for the titlebar band and shortcuts) and the app version. */
  chrome: { isMac: boolean; version: string | null };
  palette: { open: boolean; setOpen: (open: boolean) => void };
  labTitle: string | null;
  onLabChange: (title: string | null) => void;
  sidebarLabs: ReturnType<typeof useSidebarLabs>;
};

/** The onboarded main window: the palette, the app-wide prompts, the sidebar and the open screen.
 *  The launch confirmation stays with the shell, at the place it has during the onboarding, so a
 *  question asked then is still there once it ends. */
function MainWindow({ nav, system, session, chrome, palette, labTitle, onLabChange, sidebarLabs }: MainWindowProps) {
  const t = useT();
  const { tab, openLab, navigate, findALab } = nav;
  const commands = paletteCommands(t, sidebarLabs.labs, { findLab: findALab, openSettings: openSettingsWindow, navigate });

  // The sidebar and the main column both run to the window's top on every system: the column's
  // header is the title bar (ShellHeader). `overflow-clip`, not `hidden`: a hidden box can still
  // be scrolled (focus, scrollIntoView, a wheel over the sidebar), which shifted the whole window
  // up under the titlebar.
  return (
    <div className="flex h-dvh overflow-clip bg-background text-foreground">
      <CommandPalette
        key={palette.open ? "open" : "closed"}
        open={palette.open}
        onClose={() => {
          palette.setOpen(false);
        }}
        commands={commands}
      />
      <QuitGuard />
      <TutorialTour onOpenLab={firstLabOpener(navigate)} onOpenLabs={labsOpener(navigate)} />
      <PortModePrompt />
      <HypervisorPrompt />
      <OfflineStartPrompt />
      <NodeKeysPrompt />
      <DialogPrompts />
      <Toaster />
      <Sidebar
        tab={tab}
        isMac={chrome.isMac}
        version={chrome.version}
        labCount={sidebarLabs.labs.length}
        activeLabs={sidebarLabs.active}
        auth={session.auth}
        onFind={() => {
          palette.setOpen(true);
        }}
        onNavigate={navigate}
        onOpenSettings={openSettingsWindow}
        onAuthChange={session.changed}
      />

      <MainColumn tab={tab} openLab={openLab} system={system} session={session} labTitle={labTitle} onLabChange={onLabChange} onNavigate={navigate} />
    </div>
  );
}

/** The main column: the header with its breadcrumb, the update banner and the open screen. */
function MainColumn({
  tab,
  openLab,
  system,
  session,
  labTitle,
  onLabChange,
  onNavigate,
}: Pick<MainWindowProps, "system" | "session" | "labTitle" | "onLabChange"> & {
  tab: Tab;
  openLab: OpenLab;
  onNavigate: (tab: Tab, slug?: string) => void;
}) {
  const t = useT();
  const { report, checkError, check } = system;
  const title = (id: Tab) => t(`shell.tabs.${id}`);
  // Another screen, or a lab's page opened or left, starts at its top: the column is one scroller
  // for every screen, and kept the last one's offset (a lab opened from far down the list showed
  // mid-page, its header and Start out of view).
  const scroller = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (scroller.current) scroller.current.scrollTop = 0;
  }, [tab, labTitle]);
  return (
    <main className="flex min-w-0 flex-1 flex-col overflow-clip">
      <ShellHeader crumbs={breadcrumbs(tab, labTitle, title)} report={report} checkError={checkError} />
      <div ref={scroller} className="flex-1 overflow-y-auto [scrollbar-gutter:stable_both-edges]">
        <UpdateBanner />
        <div className="mx-auto w-full max-w-[160rem] px-7 pt-7 pb-10 2xl:px-10">
          <Screen
            tab={tab}
            report={report}
            checkError={checkError}
            auth={session.auth}
            openLab={openLab}
            onRefresh={check}
            onNavigate={onNavigate}
            onAuthChange={session.changed}
            onLabChange={onLabChange}
          />
        </div>
      </div>
    </main>
  );
}
