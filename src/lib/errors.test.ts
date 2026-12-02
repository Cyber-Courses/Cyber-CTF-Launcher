import { afterEach, describe, expect, it } from "vitest";
import { commandError, describeError, errorCode, isSignedOut, type CommandError } from "@/lib/errors";
import { setLocalePreference } from "@/lib/i18n";
import { messages as en } from "@/messages/en";

const signedOut: CommandError = { code: "signedOut", message: "You're signed out. Sign in again to continue." };
const port: CommandError = { code: "portInUse", args: { port: 8080 }, message: "Host port 8080 is already in use" };

describe("command errors", () => {
  afterEach(() => {
    setLocalePreference("en");
  });

  it("are read from what a command rejects with, and nothing else", () => {
    expect(commandError(port)).toBe(port);
    expect(errorCode(port)).toBe("portInUse");
    for (const other of [null, undefined, "boom", new Error("boom"), { message: "no code" }, { code: 1, message: "x" }]) expect(errorCode(other)).toBeNull();
  });

  it("say a known code in the player's language, with its values", () => {
    setLocalePreference("fr");
    expect(describeError(signedOut)).toBe("Vous êtes déconnecté. Reconnectez-vous pour continuer.");
    expect(describeError(port)).toContain("Le port 8080");
    setLocalePreference("ja");
    expect(describeError(port)).toContain("8080");
    expect(describeError(port)).not.toContain("already in use");
  });

  it("keep the core's own message for an error it has no code for", () => {
    setLocalePreference("de");
    expect(describeError({ code: "other", message: "lab `x` is not installed" })).toBe("lab `x` is not installed");
  });

  it("keep a refusal's own words, which say what to put right", () => {
    setLocalePreference("de");
    expect(describeError({ code: "refused", message: "This lab is still running on esxi1." })).toBe("This lab is still running on esxi1.");
    expect(describeError({ code: "refusedBeforeActing", message: "The run isn't up." })).toBe("The run isn't up.");
  });

  it("say a JS error by its message, without the 'Error: ' String() adds", () => {
    expect(describeError(new Error("Pick a cloud account"))).toBe("Pick a cloud account");
    expect(describeError("plain text")).toBe("plain text");
  });

  it("tell a signed-out error by its code, not its words", () => {
    expect(isSignedOut(signedOut)).toBe(true);
    expect(isSignedOut({ code: "sessionExpired", message: "" })).toBe(true);
    expect(isSignedOut({ code: "other", message: "You're signed out." })).toBe(false);
    expect(isSignedOut("You're signed out.")).toBe(false);
  });

  it("have an English message for every code the core sends", () => {
    // The generated union lists every code; `describeError` type-checks one key per code, and
    // the catalog tests make every language carry the same keys.
    expect(Object.keys(en.errors.codes).sort()).toEqual(
      [
        "alreadyInProgress",
        "boxDownloadFailed",
        "boxDownloadStalled",
        "commandFailed",
        "dockerDenied",
        "dockerDeniedWindows",
        "dockerDesktopAgreement",
        "dockerNotRunning",
        "dockerOtherDistribution",
        "downloadFailed",
        "downloadStalled",
        "elevationFailed",
        "hostHasLabs",
        "hypervHomeEdition",
        "inputsMissing",
        "labImportedFromAnotherFolder",
        "labNotReady",
        "labRunningHere",
        "labRunningOn",
        "loginTimeout",
        "machinesGone",
        "noHypervisor",
        "noPasswordStored",
        "notParkable",
        "nothingToResume",
        "offlineReady",
        "pickCloudAccount",
        "placementLockedAccount",
        "placementLockedHost",
        "portInUse",
        "reapNoHost",
        "serverAuthFailed",
        "sessionExpired",
        "signInCancelled",
        "signInCodeUnavailable",
        "signInDenied",
        "signedOut",
        "sshHostKeyRefused",
        "stepCeiling",
        "stepSilent",
        "stepStalled",
        "stepTimedOut",
        "tlsChanged",
        "tlsUnconfirmed",
        "toolMissing",
        "toolTooOld",
        "turnedOffByPolicy",
        "unreachable",
        "virtiofsdMissing",
        "runnerUnreachable",
        "hypervisorNotPermitted",
        "hypervisorNotApproved",
      ].sort(),
    );
  });
});
