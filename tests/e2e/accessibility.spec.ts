import { expect, test, type Page } from "@playwright/test";
import AxeBuilder from "@axe-core/playwright";

async function audit(page: Page) {
  const scan = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
    .analyze();
  expect(
    scan.violations.map((v) => [
      v.id,
      v.nodes.slice(0, 3).map((n) => [n.target, n.failureSummary]),
    ]),
  ).toEqual([]);
}
test.beforeEach(async ({ page }) => {
  await page.addInitScript(() => {
    const state = {
      sequence: 1,
      privacy: 0,
      theme: localStorage.getItem("fixtureTheme") || "Light",
      total: 60,
      cap: 262144,
      images: true,
      exclusions: "",
      bytes: 2097152,
      locations: [
        {
          id: 1,
          root: "/Sample/Design",
          state: "Completed",
          live: "Off",
          enabled: true,
          processed: 60,
          changed: 0,
          errors: 0,
        },
      ],
      semantic: {
        state: "Ready",
        completed: 60,
        pending: 0,
        chunks: 70,
        roots: [1],
      },
      visual: {
        state: "Off",
        indexed: 0,
        pending: 0,
        failed: 0,
        model_bytes: 33000000,
        roots: [],
      },
      ocr: {
        enabled: false,
        raster: false,
        scans: false,
        state: "Off",
        roots: [],
        completed: 0,
        pending: 0,
      },
    };
    const names = [
      "Spring campaign brief.pdf",
      "Customer interviews.docx",
      "Campaign overview.pptx",
      "Editorial calendar.xlsx",
      "Campaign style guide.md",
      "Research notes.txt",
      "Launch plan.pdf",
      "Brand guidelines.pdf",
      "Review schedule.xlsx",
      "Project summary.md",
    ];
    const rows = Array.from({ length: 60 }, (_, i) => {
      const name =
        names[i] ?? "Design — 春のキャンペーン " + i + "·".repeat(90) + ".pdf";
      const parent =
        "/Sample/Design/" +
        (i < names.length ? "Campaigns" : "Projects/".repeat(35));
      return {
        id: i + 1,
        name,
        parent,
        path: parent + "/" + name,
        category: "document",
        size: 98345 + i * 41357,
        status: "Indexed",
        modified: 1760554800,
        created: null,
        snippet: [
          "A spring campaign for the new collection.",
          "Ideas and feedback from the first campaign.",
          "Campaign milestones and the creative direction.",
          "Key campaign dates and owners for each channel.",
          "Use a consistent type scale for campaign titles.",
          "Research for the previous campaign.",
          "Invite partners to the campaign preview.",
          "Our campaign palette and typefaces.",
          "Campaign review dates for regional teams.",
          "Notes on campaign scope and deliverables.",
        ][i % names.length],
        evidence: ["Document content"],
      };
    });
    const doc = {
      kind: "document",
      format: "pdf",
      part: 1,
      parts: 5,
      sections: [
        {
          label: "Page 1",
          line: 0,
          text: "Spring campaign\n\nA spring campaign for the new collection. The design team will share early sketches in March and present the collection in April.",
        },
      ],
    };
    let receipt: object | undefined;
    Object.assign(window, {
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        invoke: async (
          name: string,
          args: {
            op?: string;
            code?: string;
            theme?: string;
            channel?: { onmessage: (m: object) => void };
          },
        ) => {
          if (name === "license") {
            if (args.op === "Install") {
              if (args.code !== "fixture") throw "Invalid signature.";
              receipt = {
                purchase: "bundle",
                masked: "••••1729",
                issued: "2026-02-14",
              };
            }
            if (args.op === "Remove") receipt = undefined;
            return { development: true, receipt };
          }
          if (name === "listen_launcher")
            args.channel?.onmessage({
              kind: "Open",
              session: 1,
              mode: "smart",
              theme: state.theme,
            });
          if (name === "preferences" && args.theme)
            localStorage.setItem("fixtureTheme", (state.theme = args.theme));
          return (
            {
              diagnostics: {
                sqlite: 8,
                platform: "linux",
                version: "0.1",
                arch: "x64",
                fts5: true,
              },
              connect: state,
              preferences: state,
              shortcut: {
                enabled: false,
                key: "Ctrl+Alt+Space",
                suggested: "Ctrl+Alt+Space",
              },
              search: { terms: ["campaign"], rows, ms: 4.2, more: false },
              find: { rows: rows.slice(0, 6), ms: 2 },
              load_preview: doc,
              rule_impact: [3, 60, false],
            } as Record<string, unknown>
          )[name];
        },
      },
    });
  });
});
test("keyboard, responsive appearance and virtual positions", async ({
  page,
}) => {
  await page.goto("/");
  const results = page.getByRole("listbox", { name: "Search results" });
  await expect(results.getByRole("option")).toHaveCount(24);
  await page.getByText(/The design team/).waitFor();
  await audit(page);
  await page.getByLabel("Settings", { exact: true }).click();
  await page.getByLabel("Density").selectOption("Compact");
  await page.getByLabel("Text size").selectOption("150");
  await page.getByLabel("Accent").selectOption("Plum");
  await page.getByLabel("Appearance", { exact: true }).selectOption("Dark");
  await page.getByLabel("Reduce motion").check();
  await page.setViewportSize({ width: 640, height: 660 });
  for (const width of [360, 640]) {
    await page.setViewportSize({ width, height: 660 });
    expect(
      await page
        .locator("main,.pane,.search")
        .evaluateAll((elements) =>
          elements.every((el) => el.scrollWidth <= el.clientWidth + 1),
        ),
    ).toBe(true);
  }
  await audit(page);
  await page.reload();
  await expect(page.locator(".shell")).toHaveAttribute("data-theme", "Dark");
  await expect(page.locator("html")).toHaveClass(/compact/);
  await expect(page.locator("html")).toHaveClass(/reduce/);
  await expect(page.locator("html")).toHaveAttribute("data-accent", "Plum");
  await results.focus();
  await page.keyboard.press("End");
  const active = results.getByRole("option", { selected: true });
  await expect(active).toHaveAttribute("aria-posinset", "60");
  await expect(active).toHaveAttribute("aria-setsize", "60");
  await expect(active).toBeInViewport();
  await expect(active).toHaveCSS("height", "93px");
  expect(
    await active.evaluate((el) => el.scrollHeight <= el.clientHeight),
  ).toBe(true);
  await page.keyboard.press("Shift+F10");
  await expect(page.getByRole("dialog")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(results).toBeFocused();
  await page.keyboard.press("Space");
  await expect(page.getByRole("dialog")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(results).toBeFocused();
  await page.keyboard.press("Control+k");
  await expect(page.getByLabel("Search files")).toBeFocused();
  await page.keyboard.press("ArrowUp");
  await expect(page.getByLabel("Search files")).toHaveAttribute(
    "aria-activedescendant",
    "file58",
  );
  await page.emulateMedia({ forcedColors: "active", reducedMotion: "reduce" });
  await expect(active).toHaveCSS("outline-style", "solid");
});
test("launcher on a scaled display", async ({ page }) => {
  await page.goto("/");
  await page.getByLabel("Settings", { exact: true }).click();
  await page.getByLabel("Text size").selectOption("130");
  await page.getByLabel("High contrast").check();
  await page.getByLabel("Folder paths").uncheck();
  await page.getByLabel("Match descriptions").uncheck();
  await page.setViewportSize({ width: 600, height: 430 });
  await page.goto("/launcher.html");
  await expect(page.locator("html")).toHaveClass(/contrast/);
  const input = page.getByRole("combobox", { name: "Search indexed files" });
  await expect(input).toBeFocused();
  await input.fill("campaign");
  await expect(
    page.locator("#matches").getByRole("option", { selected: true }),
  ).toBeVisible();
  await expect(page.locator("#matches small").first()).toBeEmpty();
  await input.press("ArrowDown");
  await expect(input).toHaveAttribute("aria-activedescendant", "hit-1");
  await audit(page);
});

test("offline keyboard activation, file import and confirmed removal", async ({
  page,
  context,
}) => {
  await page.goto("/");
  await context.setOffline(true);
  await page.getByLabel("Settings", { exact: true }).click();
  await page.getByLabel("Jump to section").selectOption(".license");
  const card = page.locator(".license");
  await expect(card).toBeFocused();
  await expect(card).toContainText("Not activated");
  await expect(card).toContainText("Purchase link unavailable");
  await page.keyboard.press("Tab");
  const file = card.getByLabel("License file");
  await expect(file).toBeFocused();
  await page.keyboard.press("Tab");
  const code = card.getByLabel("Or paste code");
  await expect(code).toBeFocused();
  await page.keyboard.type("invalid");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(card.getByRole("alert")).toHaveText("Invalid signature.");
  await code.clear();
  await file.setInputFiles({
    name: "sample.abu-license",
    mimeType: "text/plain",
    buffer: Buffer.from("fixture"),
  });
  await card.getByRole("button", { name: "Activate license" }).click();
  await expect(card).toContainText("bundle");
  await expect(code).toBeFocused();
  await expect(file).toHaveValue("");
  await code.fill("invalid");
  page.once("dialog", (dialog) => dialog.accept());
  await card.getByText("Replace license").click();
  await expect(card.getByRole("alert")).toBeVisible();
  await expect(card).toContainText("••••1729");
  const remove = card.getByText("Remove license");
  page.once("dialog", (dialog) => dialog.dismiss());
  await remove.click();
  await expect(card).toContainText("bundle");
  page.once("dialog", (dialog) => dialog.accept());
  await remove.press("Enter");
  await expect(card).toContainText("Not activated");
  await expect(code).toHaveValue("");
  await expect(code).toBeFocused();
  await code.fill("fixture");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(card).toContainText("••••1729");
  await expect(code).toHaveValue("");
  expect(await page.evaluate(() => JSON.stringify(localStorage))).not.toContain(
    "1729",
  );
});

test("search controls, preview reading order and keyboard settings navigation", async ({
  page,
}) => {
  await page.goto("/");
  const input = page.getByLabel("Search files");
  await input.fill("campaign");
  await input.press("Tab");
  const clear = page.getByRole("button", { name: "Clear search" });
  await expect(clear).toBeFocused();
  await clear.press("Tab");
  await expect(page.getByLabel("Search mode", { exact: true })).toBeFocused();
  const preview = page.getByLabel("File preview");
  await expect(preview.getByText(/The design team/)).toBeVisible();
  const reason = page.getByText("Why this result?");
  expect((await preview.boundingBox())!.y).toBeLessThan(
    (await reason.boundingBox())!.y,
  );
  await reason.focus();
  await reason.press("Enter");
  await expect(page.locator(".smart-reasons strong")).toBeVisible();
  await page.getByLabel("Indexed Locations", { exact: true }).click();
  await expect(page.getByText("Completed", { exact: true })).toHaveClass(
    "done",
  );
  await page.getByLabel("Settings", { exact: true }).click();
  const menu = page.getByLabel("Jump to section");
  for (const target of [
    ".storage",
    ".shortcut:not([aria-label])",
    ".privacy",
    ".display",
    ".diagnostics",
  ]) {
    await menu.selectOption(target);
    await expect(page.locator(target)).toBeFocused();
    await expect(page.locator(target)).toBeInViewport();
  }
  await page.getByLabel("Text size").selectOption("150");
  await page.setViewportSize({ width: 360, height: 480 });
  await menu.selectOption(".license");
  await expect(page.locator(".license h2")).toBeInViewport();
  await page.keyboard.press("Tab");
  await expect(page.locator(".license input")).toBeFocused();
  await expect(page.locator(".license input")).toBeInViewport();
  await expect(page.locator(".license textarea")).toHaveAccessibleName(
    "Or paste code",
  );
  expect(
    await page
      .locator(".pane")
      .evaluate((el) => el.scrollWidth - el.clientWidth),
  ).toBeLessThanOrEqual(1);
});
