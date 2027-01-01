// Included only by the probe build. Drive the rendered controls against real IPC.
import sample from "../../crates/licensing/fixtures/bundle.txt?raw";
import { invoke } from "@tauri-apps/api/core";
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const paint = () =>
  new Promise<void>((resolve) =>
    requestAnimationFrame(() => requestAnimationFrame(() => resolve())),
  );
async function until(condition: () => unknown) {
  for (let i = 0; i < 180; i++) {
    if (condition()) return;
    await sleep(40);
  }
  throw Error("Native UI did not reach the expected state");
}
async function shot(label: string) {
  await paint();
  await invoke("frame", { label });
  await sleep(240);
}
const click = (label: string) =>
  document
    .querySelector<HTMLButtonElement>('nav [aria-label="' + label + '"]')!
    .click();
export async function exercise(ipc: number) {
  const mode = await invoke<string>("profile_mode");
  if (mode === "launcher-seed") {
    await invoke("probe_folder");
    await until(
      () => document.querySelectorAll(".list [role=option]").length === 6,
    );
    await shot("seeded");
    await invoke("measured", { ipc, render: performance.now(), done: true });
    return;
  }
  if (mode.startsWith("launcher"))
    return (await import("./launcherTest")).run(ipc, mode === "launcher-key");
  if (mode) return (await import("./profile")).profile(mode, ipc);
  await until(() => document.querySelector(".welcome"));
  await shot("onboarding");
  click("Indexed Locations");
  await invoke("probe_folder");
  await until(() => document.querySelector("article"));
  await shot("indexing");
  await until(() =>
    document.querySelector("article")?.textContent?.includes("Completed"),
  );
  await shot("locations");
  click("All Files");
  await until(() => document.querySelector('[role="option"]'));
  const list = document.querySelector<HTMLElement>(".list")!;
  const start = performance.now();
  for (let i = 1; i <= 24; i++) {
    list.scrollTop = 96 * i;
    await new Promise(requestAnimationFrame);
  }
  const frameMs = (performance.now() - start) / 24;
  const field = document.querySelector<HTMLInputElement>(".search input")!;
  const before = performance.now();
  Object.getOwnPropertyDescriptor(
    HTMLInputElement.prototype,
    "value",
  )!.set!.call(field, "distributed systems");
  field.dispatchEvent(new Event("input", { bubbles: true }));
  await until(
    () =>
      document.querySelector("mark") &&
      document.querySelector(".inspector")?.textContent?.includes("Research"),
  );
  await paint();
  const elapsed = performance.now() - before;
  await shot("results");
  const rows = document.querySelectorAll<HTMLElement>('[role="option"]');
  if (rows.length < 2) throw Error("Missing fixture results");
  rows[1].click();
  await shot("inspector");
  // The isolated probe profile accepts only synthetic receipts.
  const signed = await invoke<{ receipt: { purchase: string } }>("license", {
    op: "Install",
    code: sample,
  });
  if (signed.receipt.purchase !== "bundle")
    throw Error("Offline license verification failed");
  await invoke("license", { op: "Remove" });
  for (const theme of ["Dark", "Light"]) {
    click("Settings");
    await paint();
    const select = document.querySelector<HTMLSelectElement>(
      'select[aria-label="Appearance"]',
    )!;
    // Use the existing native theme round trip to check row scaling too.
    const density = document.querySelector<HTMLSelectElement>(
      "select[name=density]",
    )!;
    density.value = theme === "Dark" ? "1" : "0";
    density.dispatchEvent(new Event("change", { bubbles: true }));
    select.value = theme;
    select.dispatchEvent(new Event("change", { bubbles: true }));
    await sleep(150);
    click("All Files");
    await until(
      () =>
        document.querySelector(".inspector") && document.querySelector("mark"),
    );
    const row = document.querySelector<HTMLElement>(".list [role=option]")!;
    const height = Math.ceil(
      ((theme === "Dark" ? 62 : 76) *
        parseFloat(getComputedStyle(document.documentElement).fontSize)) /
        16,
    );
    if (
      row.offsetHeight !== height ||
      row.getAttribute("aria-posinset") !== "1" ||
      row.getAttribute("aria-selected") !== "true"
    )
      throw Error("Invalid virtual row geometry or selection");
    await shot(theme.toLowerCase());
  }
  await advanced(field);
  await invoke("frame", { label: "metrics " + elapsed + " " + frameMs });
  await invoke("measured", { ipc, render: performance.now(), done: true });
}

async function advanced(field: HTMLInputElement) {
  const input = (el: HTMLInputElement, value: string) => {
    Object.getOwnPropertyDescriptor(
      HTMLInputElement.prototype,
      "value",
    )!.set!.call(el, value);
    el.dispatchEvent(new Event("input", { bubbles: true }));
  };
  const matches = (name: string) =>
    document.querySelector(".inspector h3")?.textContent?.includes(name);
  const timings = [];
  const expression = '(name:research OR content:"distributed systems") -draft';
  for (let i = 0; i < 10; i++) {
    const start = performance.now();
    input(field, i % 2 === 0 ? "name:journal ext:txt size:>1KB" : expression);
    await until(() => matches(i % 2 === 0 ? "Journal" : "Research"));
    await paint();
    timings.push(performance.now() - start);
  }
  await invoke("frame", { label: "advancedTiming " + timings.join(" ") });
  document.querySelector<HTMLButtonElement>(".filters button")!.click();
  await until(() => document.querySelector(".advanced"));
  const form = document.querySelector<HTMLFormElement>(".advanced")!;
  input(
    form.querySelector<HTMLInputElement>('[placeholder="pdf, txt, md"]')!,
    "md, txt",
  );
  input(form.querySelector<HTMLInputElement>('[placeholder="50MB"]')!, "1MB");
  form.querySelector<HTMLInputElement>('input[type="checkbox"]')!.click();
  const location = form.querySelectorAll("select")[1];
  location.selectedIndex = 1;
  location.dispatchEvent(new Event("change", { bubbles: true }));
  await shot("advanced");
  form.querySelector<HTMLButtonElement>(".primary")!.click();
  await until(
    () =>
      document.querySelector(".chips") &&
      matches("Research") &&
      !document.querySelector(".count")?.textContent?.includes("Searching"),
  );
  await shot("filtered");
  document
    .querySelector<HTMLButtonElement>(".chips button:last-child")!
    .click();
  await paint();
  field.focus();
  input(field, "reserch");
  await until(() =>
    document.querySelector(".completions")?.textContent?.includes("research"),
  );
  await shot("correction");
  for (const key of ["ArrowDown", "Enter"])
    field.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true }));
  await until(() => field.value === "research" && matches("Research"));
  input(field, 'content:"database architecture" ext:pdf');
  await until(
    () =>
      matches("Local indexing handbook") &&
      document
        .querySelector(".list mark")
        ?.textContent?.includes("database architecture") &&
      document.querySelector(".inspector")?.textContent?.includes("Page 2"),
  );
  await until(
    () =>
      document.querySelector(".viewer .passages mark") &&
      document.querySelector(".viewer")?.textContent?.includes("Page 2 of 4"),
  );
  await shot("pdf");
  document
    .querySelector<HTMLButtonElement>('[aria-label="Next page"]')!
    .click();
  await until(() =>
    document.querySelector(".viewer")?.textContent?.includes("Page 3 of 4"),
  );
  input(field, "name:scanned ext:pdf");
  await until(
    () =>
      matches("Scanned worksheet") &&
      document
        .querySelector(".inspector")
        ?.textContent?.includes("No extractable text"),
  );
  await shot("pdf-scan");
  for (const [ext, phrase, file, place] of [
    ["docx", "employment agreement", "Employment terms", "Paragraph 2"],
    ["xlsx", "annual revenue", "Budget forecast", "Sheet Q4 · B17"],
    [
      "pptx",
      "replication strategy",
      "Architecture overview",
      "Slide 2 · Speaker notes",
    ],
  ]) {
    input(field, 'content:"' + phrase + '" ext:' + ext);
    await until(
      () =>
        matches(file) &&
        document.querySelector(".inspector")?.textContent?.includes(place) &&
        Array.from(document.querySelectorAll(".list mark")).some((m) =>
          m.textContent?.toLowerCase().includes(phrase),
        ),
    );
    await until(
      () =>
        document.querySelector(".passages")?.textContent?.includes(place) &&
        document.querySelector(".passages mark"),
    );
    await shot(ext);
  }

  input(field, 'camera:"Canon" taken:2026-03-15');
  await until(
    () =>
      matches("Morning study") &&
      document.querySelector(".photo")?.textContent?.includes("90 × 160"),
  );
  await until(
    () =>
      document.querySelector("canvas")?.width === 90 &&
      document.querySelector("canvas")?.height === 160,
  );
  await shot("camera");
  document.querySelector<HTMLButtonElement>('[aria-label="Zoom in"]')!.click();
  await until(() => document.querySelector("canvas")?.clientWidth === 180);
  await invoke("frame", { label: "zoomed" });
  input(field, "type:image dominant:blue");
  await until(() => document.querySelector(".color-actions button"));
  await until(
    () =>
      field.value === "type:image dominant:blue" &&
      !document.querySelector(".count")?.textContent?.includes("Searching") &&
      document.querySelectorAll(".image-line").length > 1,
  );
  document.querySelector<HTMLButtonElement>(".color-actions button")!.click();
  await until(() =>
    document.querySelector(".chips")?.textContent?.includes("Color #"),
  );
  await until(
    () =>
      document.querySelectorAll(".image-line").length > 1 &&
      document.querySelector(".count")?.textContent?.includes("results ·"),
  );
  await shot("colors");
  click("Settings");
  await until(() => document.querySelector(".ocr-settings input[name=root]"));
  const panel = document.querySelector<HTMLElement>(".ocr-settings")!;
  for (const key of ["root", "scans"])
    panel.querySelector<HTMLInputElement>("input[name=" + key + "]")!.click();
  panel.querySelector<HTMLButtonElement>(".primary")!.click();
  await until(() => panel.textContent?.includes("Ready · model on demand"));
  panel.scrollIntoView({ block: "center" });
  await shot("consent");
  click("All Files");
  await until(
    () => document.querySelector(".list") || document.querySelector(".count"),
  );
  const search = document.querySelector<HTMLInputElement>(".search input")!;
  input(search, 'ocr:"GitHub Actions" color:blue');
  await until(
    () =>
      matches("Browser confirmation") &&
      document
        .querySelector(".ocr-details mark")
        ?.textContent?.includes("GitHub"),
  );
  await until(() => document.querySelector("canvas"));
  await shot("ocr");
  const results = document.querySelector<HTMLElement>(".list")!;
  results.focus();
  results.dispatchEvent(
    new KeyboardEvent("keydown", { key: " ", bubbles: true }),
  );
  await until(() => document.querySelector(".quick-look[open] canvas"));
  await shot("enlarged");
  window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
  await until(() => !document.querySelector(".quick-look"));
  input(search, 'ocr:"payment received" ext:pdf');
  await until(
    () =>
      matches("Quarterly statement") &&
      document.querySelector(".ocr-details")?.textContent?.includes("Page 2"),
  );
  await until(
    () =>
      document.querySelector(".passages mark") &&
      document.querySelector(".passages small")?.textContent === "OCR",
  );
  await shot("scanned");
  const start = performance.now();
  input(search, 'content:"distributed systems" ext:md');
  await until(() => document.querySelector(".passages code mark"));
  await paint();
  const first = performance.now() - start;
  await shot("plain");
  document
    .querySelector<HTMLButtonElement>('[aria-label="Quick actions"]')!
    .click();
  await until(() => document.querySelector(".file-menu[open]"));
  await shot("actions");
  window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
  const codecs = [];
  for (const [kind, ext] of [
    ["audio", "wav"],
    ["video", "webm"],
  ]) {
    input(search, "ext:" + ext);
    await until(() => document.querySelector(".viewer " + kind));
    const media = document.querySelector<HTMLMediaElement>(".viewer " + kind)!;
    await invoke("frame", {
      label: kind === "audio" ? "mediaAudio" : "mediaVideo",
    });
    await until(
      () => media.readyState >= 1 || document.querySelector(".viewer p"),
    );
    if (!media.paused || media.autoplay) throw Error("Unexpected playback");
    if (media.readyState >= 1 && kind === "video") {
      await invoke("frame", { label: "videoPlay" });
      media.muted = true;
      await media
        .play()
        .then(async () => {
          await invoke("frame", { label: "videoProgress" });
          await until(() => media.currentTime > 0);
          media.pause();
        })
        .catch((e) => {
          if (e.name !== "NotAllowedError") throw e;
        });
    }
    if (!media.paused || media.autoplay) throw Error("Unexpected playback");
    codecs.push(
      !media.readyState || media.error
        ? "unsupported"
        : media.currentTime > 0
          ? "played"
          : "ready",
    );
    await shot(kind);
    input(search, "name:morning");
    await until(() => !media.hasAttribute("src") && media.paused);
  }
  await invoke("frame", {
    label: "previewTiming " + first + " " + codecs.join(" "),
  });
  const natural = "presentations edited December 15, 2025";
  input(search, natural);
  await until(
    () =>
      matches("Architecture overview") &&
      document
        .querySelector(".date-chips")
        ?.textContent?.includes("Dec 15, 2025") &&
      document.querySelector(".passages"),
  );
  await shot("dates");
  document
    .querySelector<HTMLButtonElement>('.inferred [aria-label^="Adjust"]')!
    .click();
  await until(() => document.querySelector(".date-chips form"));
  await shot("date-edit");
  document
    .querySelector<HTMLButtonElement>(".date-chips form .primary")!
    .click();
  await until(
    () =>
      document
        .querySelector(".date-chips")
        ?.textContent?.includes("Restore interpretation") &&
      matches("Architecture overview"),
  );
  if (search.value !== natural) throw Error("Date edit replaced search text");
  input(search, "presentations edited December 16, 2025");
  await until(
    () =>
      document
        .querySelector(".date-chips")
        ?.textContent?.includes("Dec 16, 2025") &&
      !matches("Architecture overview"),
  );
  await invoke("ocr_control", { request: { action: "Disable" } });
  await invoke("probe_folder", { policies: true });
  click("Settings");
  await until(
    () => document.querySelectorAll(".semantic-settings input").length === 2,
  );
  const settings = document.querySelector<HTMLElement>(".semantic-settings")!;
  Array.from(settings.querySelectorAll("label"))
    .find((l) => l.textContent?.includes("Policies"))!
    .querySelector("input")!
    .click();
  settings.querySelector<HTMLButtonElement>(".primary")!.click();
  await until(() => settings.textContent?.includes("1 passages"));
  click("All Files");
  await until(() => document.querySelector(".list"));
  const modeSelect = document.querySelector<HTMLSelectElement>(".search-mode")!;
  modeSelect.value = "semantic";
  modeSelect.dispatchEvent(new Event("change", { bubbles: true }));
  input(search, "Getting my money back modified December 2025");
  await until(
    () =>
      matches("Customer returns") &&
      document
        .querySelector(".semantic-explanation mark")
        ?.textContent?.includes("Refund") &&
      document.querySelector(".date-chips"),
  );
  await shot("semantic");

  click("Settings");
  await until(
    () => document.querySelectorAll(".visual-settings input").length === 2,
  );
  const vision = document.querySelector<HTMLElement>(".visual-settings")!;
  Array.from(vision.querySelectorAll("label"))
    .find((l) => l.textContent?.includes("Policies"))!
    .querySelector("input")!
    .click();
  vision.querySelector<HTMLButtonElement>(".primary")!.click();
  await until(() => vision.textContent?.includes("6 images indexed"));
  click("All Files");
  await until(() => document.querySelector(".list"));
  modeSelect.value = "visual";
  modeSelect.dispatchEvent(new Event("change", { bubbles: true }));
  input(
    search,
    "a screenshot containing a blue dashboard modified December 2025",
  );
  await until(
    () =>
      matches("Study 01") &&
      document.querySelector(".visual-thumb[data-ready]") &&
      document.querySelector(".date-chips"),
  );
  await until(() => document.querySelector(".inspector canvas"));
  await shot("visual");
  Array.from(document.querySelectorAll<HTMLButtonElement>(".inspector button"))
    .find((b) => b.textContent === "Find similar images")!
    .click();
  await until(
    () =>
      matches("Study 02") &&
      document.querySelector(".visual-ref") &&
      document.querySelector(".visual-thumb[data-ready]"),
  );
  await shot("similar");
  const smartStart = performance.now();
  modeSelect.value = "smart";
  modeSelect.dispatchEvent(new Event("change", { bubbles: true }));
  input(
    search,
    "That screenshot containing a blue dashboard modified December 2025",
  );
  await until(
    () =>
      matches("Study 01") &&
      document.querySelector(".visual-thumb[data-ready]") &&
      document.querySelector(".smart-reasons") &&
      document.querySelector(".date-chips"),
  );
  await paint();
  const imageMs = performance.now() - smartStart;
  document.querySelector<HTMLDetailsElement>(".smart-reasons")!.open = true;
  await until(
    () =>
      document.querySelectorAll(".visual-thumb[data-ready]").length >= 1 &&
      document.querySelector(".inspector canvas"),
  );
  await shot("smart");
  const textStart = performance.now();
  input(search, "Documents about getting my money back");
  await until(
    () =>
      matches("Customer returns") &&
      document
        .querySelector(".smart-reasons")
        ?.textContent?.includes("Similar meaning"),
  );
  document.querySelector<HTMLDetailsElement>(".smart-reasons")!.open = true;
  await paint();
  await invoke("frame", {
    label: "smartTiming " + imageMs + " " + (performance.now() - textStart),
  });
  await until(() =>
    document
      .querySelector('.viewer[aria-busy="false"]')
      ?.textContent?.includes("Refund"),
  );
  await shot("smart-text");
  await invoke("semantic_control", { request: { action: "Clear" } });
  await invoke("visual_control", { request: { action: "Clear" } });
  await invoke("frame", { label: "previewEnd" });
}
