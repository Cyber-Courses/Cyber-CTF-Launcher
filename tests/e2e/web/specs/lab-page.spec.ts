import { test, expect, openApp } from "../fixtures";

// What a lab's page says beside its start and its network, through the dev mock's catalogue
// (src/lib/dev-mock/labs.ts): what the lab needs of a machine (`lab_requirements`) and the
// observers it puts beside itself (`lab_tools`: Burp Suite, on the running Invoice portal API).

test.describe("lab page", () => {
  test("a lab's needs are said before it starts: a range over its forms, or one value", async ({ page, app, labs }) => {
    await openApp(page, "&deploying=none");
    // Three columns under "Needs", each a figure over its name.
    const needs = app.main.getByText("Needs", { exact: true }).locator("xpath=../..");
    // GOAD Light: its lightest form to its heaviest. The figures are the contract, as formatted.
    await labs.openLab("GOAD Light");
    await expect(needs.getByRole("term")).toHaveText(["vCPU", "RAM", "Disk"]);
    await expect(needs.getByRole("definition")).toHaveText(["4–6", "2.7–13 GB", "25–120 GB"]);
    // Blind orders: one form, one value each.
    await labs.openLab("Blind orders");
    await expect(needs.getByRole("definition")).toHaveText(["2", "1.1 GB", "20 GB"]);
  });

  test("the observers a running lab puts beside itself are listed at their address", async ({ page, app, labs }) => {
    await openApp(page);
    await labs.openLab("Invoice portal API");
    // The panel's title, with how many there are beside it.
    const observers = app.main.getByRole("heading", { name: "Observers", exact: true });
    await expect(observers).toBeVisible();
    await expect(observers.locator("xpath=..")).toContainText("Observers1");
    await expect(app.main.getByText("Burp Suite", { exact: true })).toBeVisible();
    await expect(app.main.getByText("default 10.42.0.9", { exact: true })).toBeVisible();
  });
});
