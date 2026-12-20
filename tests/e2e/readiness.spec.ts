import { expect, test } from "@playwright/test";
test("browser only, no IPC bridge, local assets and offline controls", async ({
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
  await expect(page.getByRole("heading")).toHaveText("System readiness");
  await expect(page.getByRole("alert")).toContainText(
    "Desktop connection unavailable",
  );
  await context.setOffline(true);
  await page.keyboard.press("Tab");
  const theme = page.getByRole("combobox");
  await expect(theme).toBeFocused();
  for (const value of ["Dark", "Light", "System"]) {
    await theme.selectOption(value);
    await expect(page.locator(".page")).toHaveAttribute("data-theme", value);
  }
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button")).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("alert")).toBeVisible();
  expect(errors).toEqual([]);
});
