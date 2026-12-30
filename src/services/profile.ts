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
    if (performance.now() - start > 30000) throw Error("Profile state timeout");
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
  if (mode === "picker") {
    await invoke("add_folder", { suggestion: "" });
    await signal("pickerClosed");
    return finish();
  }
  if (mode === "os") {
    await until(() => find(".inspector"));
    input("revisiontoken5");
    await until(() => find(".inspector h3")?.textContent === "Journal 42.txt");
    const copy = find('.inspector [aria-label="Copy file path"]')!;
    if (!navigator.clipboard) await signal("clipboardUnavailable");
    if (navigator.userActivation?.isActive === false)
      await signal("noActivation");
    copy.click();
    await wait(1000);
    if (copy.textContent?.includes("Copied"))
      await signal("clipboardAcknowledged");
    if (document.body.textContent?.includes("Clipboard unavailable"))
      await signal("clipboardDenied");
    const result = await invoke<{ rows: { id: number; name: string }[] }>(
      "search",
      {
        query: {
          text: "revisiontoken5",
          offset: 0,
          sort: "relevance",
          request: Math.floor(performance.timeOrigin) * 1000 + 100000,
        },
      },
    );
    if (result.rows.length !== 1 || result.rows[0].name !== "Journal 42.txt")
      throw Error("Unexpected fixture");
    for (const action of ["reveal", "open"]) {
      await invoke("file_action", { action, id: result.rows[0].id }).then(
        () => signal(action + "Accepted"),
        () => signal(action + "Rejected"),
      );
    }
    await signal("actionsDone");
    return finish();
  }
  if (mode === "soak") {
    await soak();
    return finish();
  }
  if (mode === "restart") {
    await until(() => find(".inspector"));
    const [saved] = await snapshot();
    if (saved.theme !== "Dark" || saved.total !== 1200)
      throw Error("Settings or index lost");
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
    const el = document.querySelector<HTMLSelectElement>(
      'select[aria-label="Appearance"]',
    )!;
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

type State = {
  total: number;
  theme: string;
  locations: { id: number; state: string; errors: number }[];
};
const snapshot = () => invoke<[State, number]>("probe_state");
async function complete() {
  for (let i = 0; i < 300; i++) {
    const [state] = await snapshot();
    if (state.locations[0]?.state === "Completed" && state.total === 1200)
      return state.locations[0].id;
    await wait(100);
  }
  throw Error("Incomplete fixture");
}
async function soak() {
  await until(() => find(".inspector"));
  for (let round = 0; round < 6; round++) {
    const id = await complete();
    const control = (action: string) => invoke<State>("manage", { action, id });
    await signal("change" + round);
    // The harness changes only its generated files during this hidden interval.
    await invoke("background");
    await signal("cycle" + round);
    await control("Rescan");
    await complete();
    input("revisiontoken" + round);
    await until(() => find(".inspector")?.textContent?.includes("Journal 42"));
    input("");
    await until(() => document.querySelectorAll('[role="option"]').length > 2);
    const filter = document.querySelector<HTMLSelectElement>(
      '[aria-label="All types"]',
    )!;
    for (const value of ["type:document", ""]) {
      counts();
      filter.value = value;
      filter.dispatchEvent(new Event("change", { bubbles: true }));
      await until(() => performance.getEntriesByName("reply").length);
      await frame();
    }
    const list = find(".list")!;
    for (let i = 0; i < 32; i++) {
      list.scrollTop = i * 86;
      await frame();
    }
    document.querySelectorAll<HTMLElement>('[role="option"]')[1].click();
    await frame();
    find('nav [aria-label="Settings"]')!.click();
    await until(() => find('[aria-label="Appearance"]'));
    const theme = document.querySelector<HTMLSelectElement>(
      '[aria-label="Appearance"]',
    )!;
    theme.value = round % 2 ? "Dark" : "Light";
    theme.dispatchEvent(new Event("change", { bubbles: true }));
    await until(() => find(".shell")?.dataset.theme === theme.value);
    find('nav [aria-label="All Files"]')!.click();
    await until(() => find(".inspector"));
    await control("Rebuild");
    if ((await control("Pause")).locations[0].state !== "Paused")
      throw Error("Pause missed");
    if ((await control("Cancel")).locations[0].state !== "Cancelled")
      throw Error("Cancel missed");
    if ((await control("Remove")).total !== 0) throw Error("Stale records");
    await invoke("probe_folder");
    await complete();
    await until(() => find(".inspector"));
    await wait(1500);
    const [state, connections] = await snapshot();
    if (
      connections !== 2 ||
      state.total !== 1200 ||
      state.locations.length !== 1 ||
      state.locations[0].errors
    )
      throw Error("Recovery failed");
    await signal("recover" + round);
    await report({ round, connections, records: state.total, ...footprint() });
    await wait(4500);
  }
  await signal("cooldown");
  await wait(15000);
  await liveCycles();
  await signal("minimized");
  await invoke("background", { minimize: true });
  await lifecycle();
  await signal("done");
}

// Aggregate counts only. Never take a heap snapshot or force collection.
function footprint() {
  const rows = document.querySelectorAll('.list [role="option"]').length;
  if (rows > 24) throw Error("Virtualized window exceeded");
  const heap = (
    performance as Performance & {
      memory?: { usedJSHeapSize?: number };
    }
  ).memory?.usedJSHeapSize;
  return {
    elements: document.getElementsByTagName("*").length,
    rows,
    ...(heap && Number.isFinite(heap) ? { heapMB: heap / 1e6 } : {}),
  };
}

// Keep the original session, six recoveries, cooldown, live checks and
// minimize/restore intact. All extra interactions follow those windows.
async function lifecycle() {
  await signal("lifecycle");
  const selected = () =>
    find(".inspector h3")?.textContent === "Journal 42.txt" &&
    find(".viewer .passages")?.textContent?.includes("revisiontoken5");
  const marks = [];
  for (let round = 0; round < 3; round++) {
    await until(() => find(".inspector"));
    input("revisiontoken5");
    await until(selected);
    find('[aria-label="Hide preview"]')!.click();
    await until(() => !find(".viewer") && find('[aria-label="Show preview"]'));
    find('[aria-label="Show preview"]')!.click();
    await until(selected);
    marks.push(footprint());
    input("");
    await until(
      () => document.querySelectorAll('.list [role="option"]').length > 2,
    );
    find('nav [aria-label="Settings"]')!.click();
    const diagnostics = () =>
      Array.from(document.querySelectorAll("button")).find(
        (button) =>
          button.textContent === "Run system diagnostics" && !button.disabled,
      );
    await until(diagnostics);
    diagnostics()!.click();
    await frame();
    await until(
      () =>
        diagnostics() &&
        document.querySelectorAll(".health b").length === 4 &&
        Array.from(document.querySelectorAll(".health b")).every((el) =>
          el.textContent?.includes("Ready"),
        ),
    );
    find('nav [aria-label="All Files"]')!.click();
  }

  const toggleMonitor = async (status: string) => {
    find('nav [aria-label="Indexed Locations"]')!.click();
    await until(() => find(".monitor input:not(:disabled)"));
    find(".monitor input")!.click();
    await until(() => find('[data-live="' + status + '"]'));
    find('nav [aria-label="All Files"]')!.click();
    await until(() => find(".inspector"));
  };
  await toggleMonitor("Watching");
  input("revisiontoken5");
  await until(selected);
  counts();
  await signal("hiddenIndex");
  await invoke("background", { minimize: true });
  await signal("restoring");
  const visibility = counts();
  await until(selected);
  if (
    document.querySelector<HTMLInputElement>(".search input")?.value !==
    "revisiontoken5"
  )
    throw Error("Lost search on restore");
  input("windowfixture");
  await until(
    () => find(".inspector h3")?.textContent === "Window fixture.txt",
  );
  await signal("removeFixture");
  await until(() => document.body.textContent?.includes("No matching files"));
  input("");
  await until(() => find(".inspector"));
  await toggleMonitor("Off");
  await complete();
  await wait(1500);
  counts();
  await signal("restoredIdle");
  await wait(22000);
  await report({ previews: marks, visibility, idle: counts() });
}

// Exercise the actual controls and observe commits through the normal channel.
// Only the external fixture harness writes files.
async function liveCycles() {
  const locations = async () => {
    find('nav [aria-label="Indexed Locations"]')!.click();
    await until(() => find(".monitor input:not(:disabled)"));
  };
  await locations();
  await wait(1500);
  await signal("liveOff");
  await wait(8000);
  await signal("liveStart");
  find(".monitor input")!.click();
  await until(() => find('[data-live="Watching"]'));
  await wait(1500);
  await signal("liveOn");
  await wait(8000);
  find('nav [aria-label="All Files"]')!.click();
  await until(() => find(".inspector"));
  input("survey");
  const empty = () => document.body.textContent?.includes("No matching files");
  await until(empty);
  const id = await complete();
  for (let i = 0; i < 15; i++) {
    if (i === 10) {
      input("(content:survey OR name:notebook) -name:draft location:" + id);
      const type = document.querySelector<HTMLSelectElement>(
        '[aria-label="All types"]',
      )!;
      type.value = "type:document";
      type.dispatchEvent(new Event("change", { bubbles: true }));
      await until(() => find(".chips") && empty());
    }
    await signal("liveAdd");
    await until(
      () => find(".inspector h3")?.textContent === "Field notebook.txt",
    );
    if (i === 0) {
      await frame();
      await signal("liveResults");
      await wait(500);
    }
    await signal("liveEdit");
    await until(() => find(".list")?.textContent?.includes("marshland"));
    await signal("liveDelete");
    await until(empty);
  }
  if (!find(".chips")?.textContent?.includes("document"))
    throw Error("Filter lost during monitoring");
  find(".chips button:last-child")!.click();
  input("");
  await until(() => find(".inspector"));
  await locations();
  find(".monitor input")!.click();
  await until(() => find('[data-live="Off"]'));
  await wait(1500);
  await signal("liveRecovery");
  await wait(8000);
  find('nav [aria-label="All Files"]')!.click();
  await until(() => find(".inspector"));
}
