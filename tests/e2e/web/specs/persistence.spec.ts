import type { Page } from "@playwright/test";
import { test, expect, openApp } from "../fixtures";
import frSettings from "../../../../src/messages/fr/settings.json";
import frShell from "../../../../src/messages/fr/shell.json";

// Settings are kept on this machine (localStorage): each one picked in the Settings window is
// still there after a reload, and the main window starts with it.

const sections = (page: Page) => page.getByRole("navigation", { name: /^(Settings sections|Sections des réglages)$/ });
const radio = (page: Page, group: string, option: string | RegExp) => page.getByRole("radiogroup", { name: group }).getByRole("radio", { name: option });

test.describe("settings persistence", () => {
  test("theme, language, lab ports and attack box image survive a reload", async ({ page, app }) => {
    await page.goto("/?mock&window=settings");
    await sections(page).getByRole("button", { name: "Labs" }).click();
    await radio(page, "Lab ports", "Default").click();
    await sections(page).getByRole("button", { name: "Attack box" }).click();
    await radio(page, "Attack box image", /^Kali/).click();
    await expect(radio(page, "Attack box image", /^Kali/)).toHaveAttribute("aria-checked", "true");
    await sections(page).getByRole("button", { name: "Appearance" }).click();
    await radio(page, "Theme", "Light").click();
    await page.getByRole("combobox", { name: "Language" }).selectOption("fr");
    await expect(page.locator("html")).toHaveAttribute("lang", "fr");

    await page.reload();
    await expect(page.locator("html")).toHaveAttribute("lang", "fr");
    await expect(page.locator("html")).toHaveClass(/\blight\b/);
    await sections(page).getByRole("button", { name: frSettings.tabs.appearance }).click();
    await expect(radio(page, frSettings.appearance.theme, frSettings.appearance.themes.light)).toHaveAttribute("aria-checked", "true");
    await expect(page.getByRole("combobox", { name: frSettings.appearance.language })).toHaveValue("fr");
    await sections(page).getByRole("button", { name: frSettings.tabs.labs }).click();
    await expect(radio(page, frSettings.labPorts.title, frSettings.labPorts.options.default)).toHaveAttribute("aria-checked", "true");
    await sections(page).getByRole("button", { name: frSettings.tabs.attackBox }).click();
    await expect(radio(page, frSettings.attackBox.title, /^Kali/)).toHaveAttribute("aria-checked", "true");
    // Neither Cyber CTF image (the default, nor its desktop build).
    for (const image of [/^Cyber CTF Par défaut/, /^Cyber CTF Desktop/]) {
      await expect(radio(page, frSettings.attackBox.title, image)).toHaveAttribute("aria-checked", "false");
    }

    // The main window opens in them too.
    await page.goto("/?mock");
    await expect(page.locator("html")).toHaveAttribute("lang", "fr");
    await expect(page.locator("html")).toHaveClass(/\blight\b/);
    await expect(app.nav(frShell.tabs.labs)).toBeVisible();
    await app.nav(frShell.tabs.machine).click();
    await expect(app.title).toHaveText(frShell.tabs.machine);
  });

  test("the lab ports picked in Settings are what a start uses, without asking", async ({ page, app, labs, lab }) => {
    await page.goto("/?mock&window=settings");
    await sections(page).getByRole("button", { name: "Labs" }).click();
    await radio(page, "Lab ports", "Default").click();

    await openApp(page);
    await app.nav("Labs").click();
    await labs.open("Exposed dashboard").click();
    const where = await lab.askWhere();
    // Containers here: Settings has answered which host ports, so picking them asks nothing more.
    await where.containersHere.click();
    await where.expectPicked(where.containersHere);
    await expect(where.dialog.getByRole("radiogroup", { name: "Host ports" })).toHaveCount(0);
    await where.start();
    // Its service is published on this machine on its own port, not a random one.
    await expect(page.getByRole("button", { name: "Delete" })).toBeEnabled();
    // (Details shows its full address.)
    await expect(app.main.getByRole("button", { name: "127.0.0.1:8443", exact: true })).toBeVisible();
  });

  // The "Saved" mark sits in an aria-live region: its text is there only once a change is saved, so
  // a screen reader neither reads it before any change nor misses the save. The lab ports are in
  // Settings > Labs' Containers card, which has its own mark.
  test("the Saved mark is only there after a change", async ({ page }) => {
    await page.goto("/?mock&window=settings");
    await sections(page).getByRole("button", { name: "Labs" }).click();
    const title = page.locator("section").filter({ has: page.getByRole("heading", { level: 2, name: "Containers" }) });
    // The section's description says "Saved on this computer" too: the mark is one more "Saved".
    const saves = async () => ((await title.ariaSnapshot()).match(/\bSaved\b/g) ?? []).length;
    const before = await saves();
    await radio(page, "Lab ports", "Random").click();
    await expect.poll(saves).toBe(before + 1);
  });
});

test.describe("machine page", () => {
  test("a fresh Windows machine lists what to set up", async ({ page, app, context }) => {
    await openApp(page, "&machine=fresh&os=windows&arch=x86_64");
    await app.nav("Machine").click();
    await expect(app.main).toContainText("2 lab types need setup");
    await expect(app.main).toContainText("Windows x86_64");
    const empty = page.getByRole("region", { name: "No provider installed" });
    await expect(empty).toContainText("Install a container engine or a hypervisor to run labs on this machine.");
    // Add a provider: what Windows can run, each one to install.
    const [add] = await Promise.all([context.waitForEvent("page"), empty.getByRole("button", { name: "Add a provider" }).click()]);
    await expect(add.getByRole("heading", { level: 1, name: "Add a provider" })).toBeVisible();
    // One is picked first, then its own way in on the next step.
    const pick = async (name: string) => {
      await add.getByRole("radio", { name: new RegExp(`^${name}`) }).click();
      await add.getByRole("button", { name: "Continue", exact: true }).click();
    };
    const back = () => add.getByRole("button", { name: "Back", exact: true }).click();
    for (const provider of ["Docker Desktop", "VirtualBox", "Hyper-V"]) {
      await pick(provider);
      await expect(add.getByRole("button", { name: `Install ${provider}` })).toBeVisible();
      await back();
    }
    // VMware Workstation only comes from Broadcom: its page, and Check again once it is installed.
    await expect(add.getByRole("radio", { name: /^VMware Workstation/ })).toContainText("Install it from the vendor's site.");
    await pick("VMware Workstation");
    await expect(add.getByRole("button", { name: "Open Broadcom's download page" })).toBeVisible();
    await expect(add.getByText("Broadcom offers VMware Workstation only on its own page.", { exact: false })).toBeVisible();
  });
});
