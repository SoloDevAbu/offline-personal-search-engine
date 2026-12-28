// Probe build only. Exercise actual commands and both native WebViews.
import { invoke } from "@tauri-apps/api/core";
const wait = (n: number) => new Promise((resolve) => setTimeout(resolve, n));
const signal = (label: string) => invoke("frame", { label });
async function active() {
  return invoke<[number, boolean]>("probe_toggle", { show: false });
}
export async function run(ipc: number, keyboard: boolean) {
  const config = await invoke<{ enabled: boolean; error?: string }>("shortcut");
  if (config.error) throw Error("Shortcut unavailable");
  await signal(config.enabled ? "on" : "off");
  await wait(6200);
  const key = "Ctrl+Alt+KeyJ";
  if (!config.enabled) {
    if (document.querySelectorAll(".list [role=option]").length !== 6)
      throw Error("Missing seed");
    await invoke("shortcut", { enabled: true, key });
    await signal("saved");
  } else {
    const start = async (index: number) => {
      if (keyboard) await signal("inject");
      else await invoke("probe_toggle", { show: true });

      for (let i = 0; i < 240; i++) {
        const [session] = await active();
        if (session === (index + 1) * 2) return;
        await wait(50);
      }
      await signal("missedToggle");
      throw Error("Missing activation or dismissal");
    };
    const mode = document.querySelector<HTMLSelectElement>(".search-mode")!;
    mode.value = "smart";
    mode.dispatchEvent(new Event("change", { bubbles: true }));
    await wait(150);
    for (let i = 0; i < 6; i++) {
      const cycle = start(i);
      await wait(80);
      const t = performance.now();
      const input = document.querySelector<HTMLInputElement>("header input")!;
      const token = 'name:"report ' + (i + 1) + '."';
      Object.getOwnPropertyDescriptor(
        HTMLInputElement.prototype,
        "value",
      )!.set!.call(input, token);
      input.dispatchEvent(new Event("input", { bubbles: true }));
      for (
        let n = 0;
        n < 200 &&
        !document
          .querySelector(".list [role=option]")
          ?.textContent?.includes("report " + (i + 1));
        n++
      )
        await wait(15);
      if (
        !document
          .querySelector(".list [role=option]")
          ?.textContent?.includes("report " + (i + 1))
      ) {
        await signal("missingMain");
        throw Error("Main search missing");
      }
      await signal("concurrent " + (performance.now() - t));
      await cycle;
      await signal("hidden");
      await wait(240);
    }
    await wait(480);
    if (
      !document
        .querySelector<HTMLInputElement>("header input")
        ?.value.includes("ext:pdf") ||
      !document.querySelector(".list [role=option]")
    ) {
      await signal("failedHandoff");
      throw Error("Handoff failed");
    }
    await signal("handoff");
    await wait(33000);
    if ((await active())[1]) throw Error("Window still resident");
    await signal("recovered");
    await wait(6200);
    const configure = async (mode: string, paused: boolean) => {
      const state = await invoke<{
        resources: { effective: string; paused: boolean };
      }>("background_preferences", {
        preferences: { mode, paused, automatic: false },
      });
      if (
        state.resources.effective !== mode ||
        state.resources.paused !== paused
      )
        throw Error("Policy mismatch");
    };
    await configure("BatterySaver", true);
    await start(6);
    await signal("recreated");
    await wait(3600);
    if ((await active())[1]) throw Error("Saver did not release the panel");
    await configure("Performance", false);
    await configure("Balanced", false);
    await invoke("shortcut", { enabled: false, key });
  }
  await invoke("measured", { ipc, render: performance.now(), done: true });
}
