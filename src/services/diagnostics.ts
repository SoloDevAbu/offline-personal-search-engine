import { invoke } from "@tauri-apps/api/core";
export interface Report {
  platform: string;
  arch: string;
  version: string;
  sqlite: number;
  fts5: boolean;
}
export async function check(initial = false) {
  const start = performance.now();
  if (initial && import.meta.env.MODE === "probe") performance.mark("appMount");
  const data = await invoke<Report>("diagnostics", { initial });
  return { data, ipc: performance.now() - start };
}
export function capture(ipc: number) {
  if (import.meta.env.MODE === "probe") {
    requestAnimationFrame(() =>
      requestAnimationFrame(async () => {
        const render = performance.now();
        const exercise = await invoke<boolean>("measured", {
          ipc,
          render,
          done: false,
        });
        const entry = performance.getEntriesByName("appModule")[0];
        const mounted = performance.getEntriesByName("appMount")[0];
        await invoke("frame", {
          label: [
            "bootTiming",
            entry?.startTime ?? -1,
            mounted.startTime,
            document.getElementsByTagName("*").length,
          ].join(" "),
        });
        if (exercise) {
          await (await import("./exercise")).exercise(ipc);
        }
      }),
    );
  }
}
