import { expect, test } from "@playwright/test";
test("browser only, local assets and offline controls without the native bridge", async ({
  page,
  context,
}) => {
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await context.route("**/*", (route) => {
    const url = new URL(route.request().url());
    if (url.origin === "http://127.0.0.1:4173") return route.continue();
    errors.push(url.origin);
    return route.abort();
  });
  await page.goto("/");
  await expect(page.getByRole("heading")).toHaveText(
    "Find your files, faster.",
  );
  await expect(page.getByRole("alert")).toContainText(
    "Desktop connection unavailable",
  );
  await context.setOffline(true);
  await page.keyboard.press("Control+k");
  await expect(page.getByRole("textbox")).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "Add Folder" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("alert")).toBeVisible();
  await page.getByRole("button", { name: "Settings" }).click();
  for (const value of ["Dark", "Light", "System"]) {
    await page.getByLabel("Appearance").selectOption(value);
    await expect(page.locator(".shell")).toHaveAttribute("data-theme", value);
  }
  await page.getByText("Run system diagnostics").click();
  await expect(page.getByRole("alert")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("heading")).toContainText("Find your files");
  const examples = page.getByText("What can I search for?");
  await examples.focus();
  await examples.press("Enter");
  await expect(page.getByText("invoices last month")).toBeVisible();
  await examples.press("Enter");
  await expect(page.getByText("invoices last month")).toBeHidden();
  expect(errors).toEqual([]);
});
