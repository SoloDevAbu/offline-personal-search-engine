// Imported only by the instrumented release. No content or paths in the trace.
import { invoke } from "@tauri-apps/api/core";
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
const frame = () =>
  new Promise<number>((resolve) => requestAnimationFrame(resolve));
const signal = (label: string) =>
  invoke("frame", { label: "profile " + label });
const find = (s: string) => document.querySelector<HTMLElement>(s);
async function until(ready: () => unknown) {
  const start = performance.now();
  while (!ready()) {
    if (performance.now() - start > 12000) throw Error("Profile state timeout");
    await frame();
  }
}
function input(value: string) {
  const el = find(".search input")!;
  Object.getOwnPropertyDescriptor(
    HTMLInputElement.prototype,
    "value",
  )!.set!.call(el, value);
  el.dispatchEvent(new Event("input", { bubbles: true }));
}
function counts() {
  const data: Record<string, number> = {};
  for (const m of performance.getEntriesByType("mark"))
    data[m.name] = (data[m.name] || 0) + 1;
  performance.clearMarks();
  return data;
}
const report = (data: object) => signal(JSON.stringify(data));
async function scroll(name: string, move: boolean) {
  await signal(name);
  counts();
  const list = find(".list")!;
  const intervals = [];
  let last = await frame();
  for (let i = 0; i < 96; i++) {
    if (move) list.scrollTop = Math.abs(48 - i) * 76;
    const now = await frame();
    intervals.push(now - last);
    last = now;
  }
  await report({ name, intervals, counts: counts() });
}
export async function profile(mode: string, ipc: number) {
  const finish = () =>
    invoke("measured", { ipc, render: performance.now(), done: true });
  if (mode === "restart") {
    await until(() => find(".inspector"));
    await signal("existing");
    await wait(10000);
    await signal("background");
    await invoke("background");
    await signal("restored");
    return finish();
  }
  await until(() => find(".welcome"));
  await signal("fresh");
  await wait(8000);
  await signal("index");
  await invoke("probe_folder");
  await until(() => find(".inspector"));
  await scroll("scanScroll", true);
  await until(() => !find("footer [title]"));
  await signal("settle");
  await wait(5000);
  await signal("postIndex");
  await wait(10000);
  await scroll("control", false);
  await scroll("scroll", true);
  await signal("keys");
  counts();
  for (let i = 0; i < 60; i++) {
    window.dispatchEvent(
      new KeyboardEvent("keydown", { key: i < 30 ? "ArrowDown" : "ArrowUp" }),
    );
    await frame();
  }
  await report({ name: "keys", counts: counts() });
  for (let round = 0; round < 3; round++) {
    await signal("search" + round);
    const samples = [];
    for (const value of [
      "distributed",
      "Journal",
      "distributed systems",
      "Journal",
      "",
      "Research",
      "Journal",
      "distributed",
    ]) {
      counts();
      const start = performance.now();
      input(value);
      await until(
        () =>
          performance.getEntriesByName("reply").length > 0 &&
          !find(".count")?.textContent?.includes("Searching"),
      );
      await frame();
      const end = performance.now();
      const times = ["dispatch", "reply"].map(
        (k) => performance.getEntriesByName(k)[0].startTime - start,
      );
      samples.push([
        times[0],
        times[1] - times[0],
        end - start - times[1],
        end - start,
      ]);
    }
    await report({ name: "search", samples });
    await signal("typing" + round);
    counts();
    for (const term of [
      "r",
      "re",
      "res",
      "rese",
      "resea",
      "re",
      "research",
      "distributed systems",
    ]) {
      input(term);
      await wait(32);
    }
    await wait(350);
    if (!find(".inspector")?.textContent?.includes("Research"))
      throw Error("Stale results");
    await report({ name: "typing", counts: counts() });
    await signal("settings" + round);
    find('nav [aria-label="Settings"]')!.click();
    await wait(450);
    await signal("theme" + round);
    const el = document.querySelector<HTMLSelectElement>("select")!;
    el.value = round === 1 ? "Light" : "Dark";
    el.dispatchEvent(new Event("change", { bubbles: true }));
    await wait(450);
    find('nav [aria-label="All Files"]')!.click();
    await until(() => find(".inspector"));
    await signal("recovery" + round);
    counts();
    await wait(round === 2 ? 15000 : 4000);
    await report({ name: "recovery", counts: counts() });
  }
  // This probe has its own new database and a single generated folder.
  find('nav [aria-label="Indexed Locations"]')!.click();
  await until(() => find("article"));
  for (let id = 1; id <= 3; id++) {
    await signal("remove" + id);
    const empty = await invoke<{ total: number; locations: unknown[] }>(
      "manage",
      { id, action: "Remove" },
    );
    if (empty.total || empty.locations.length)
      throw Error("Fixture was not removed");
    await signal("reindex" + id);
    await invoke("probe_folder");
    await until(() => find("footer [title]"));
    await until(() => find("article")?.textContent?.includes("Completed"));
    if (
      !find("article")?.textContent?.includes(
        "1200 checked · 1200 updated · 0 errors",
      )
    )
      throw Error("Incomplete rescan");
    await signal("settled" + id);
    await wait(4000);
  }
  await signal("done");
  return finish();
}
