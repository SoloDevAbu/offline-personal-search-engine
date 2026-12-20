import { invoke } from "@tauri-apps/api/core";
export interface Report {
  platform: string;
  arch: string;
  version: string;
  sqlite: number;
  fts5: boolean;
}
export async function check() {
  const start = performance.now();
  const data = await invoke<Report>("diagnostics");
  return { data, ipc: performance.now() - start };
}
export function capture(ipc: number) {
  if (import.meta.env.MODE === "probe") {
    requestAnimationFrame(() =>
      requestAnimationFrame(async () => {
        if (
          await invoke<boolean>("measured", {
            ipc,
            render: performance.now(),
            done: false,
          })
        ) {
          await (await import("./exercise")).exercise(ipc);
        }
      }),
    );
  }
}
