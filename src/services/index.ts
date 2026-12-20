import { Channel, invoke } from "@tauri-apps/api/core";
export interface Location {
  id: number;
  root: string;
  state: string;
  enabled: boolean;
  processed: number;
  changed: number;
  errors: number;
}
export interface Snapshot {
  sequence: number;
  locations: Location[];
  total: number;
  bytes: number;
  theme: string;
  cap: number;
  exclusions: string;
}
export interface Hit {
  id: number;
  path: string;
  name: string;
  parent: string;
  size: number;
  category: string;
  modified: number;
  created: number | null;
  status: string;
  snippet: string | null;
}
export interface Page {
  rows: Hit[];
  ms: number;
  more: boolean;
  terms: string[];
}
export async function connect(onchange: (state: Snapshot) => void) {
  const updates = new Channel<Snapshot>();
  updates.onmessage = onchange;
  return invoke<Snapshot>("connect", { updates });
}
export const message = (e: unknown) =>
  typeof e === "string"
    ? e
    : "Desktop connection unavailable. Open the desktop app to continue.";
export const bytes = (n: number) =>
  n < 1024
    ? n + " B"
    : n < 1048576
      ? (n / 1024).toFixed(1) + " KB"
      : (n / 1048576).toFixed(1) + " MB";
export const date = (n: number | null) =>
  n
    ? new Date(n * 1000).toLocaleDateString(undefined, {
        month: "short",
        day: "numeric",
        year: "numeric",
      })
    : "Unavailable";
