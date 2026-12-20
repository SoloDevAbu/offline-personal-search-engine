// Included only by the probe build. Drive the rendered controls against real IPC.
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
  for (const theme of ["Dark", "Light"]) {
    click("Settings");
    await paint();
    const select = document.querySelector<HTMLSelectElement>(
      'select[aria-label="Appearance"]',
    )!;
    select.value = theme;
    select.dispatchEvent(new Event("change", { bubbles: true }));
    await sleep(150);
    click("All Files");
    await until(
      () =>
        document.querySelector(".inspector") && document.querySelector("mark"),
    );
    await shot(theme.toLowerCase());
  }
  await invoke("frame", { label: "metrics " + elapsed + " " + frameMs });
  await invoke("measured", { ipc, render: performance.now(), done: true });
}
