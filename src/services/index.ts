import { Channel, invoke } from "@tauri-apps/api/core";
export interface Location {
  id: number;
  root: string;
  state: string;
  enabled: boolean;
  processed: number;
  changed: number;
  errors: number;
  live?:
    | "Off"
    | "Starting"
    | "Watching"
    | "Updating"
    | "Paused"
    | "Reconciling"
    | "Unavailable"
    | "Error";
  pending?: number | null;
  last_sync?: number | null;
}
export type ResourcePreferences = {
  mode: "Balanced" | "BatterySaver" | "Performance";
  automatic: boolean;
  paused: boolean;
};
export interface Snapshot {
  privacy?: number;
  interrupted?: boolean;
  resources?: ResourcePreferences & {
    effective: ResourcePreferences["mode"];
    battery: boolean | null;
    waiting: number;
    active: string | null;
    text_loaded: boolean;
    visual_loaded: boolean;
  };
  visual?: {
    state: string;
    indexed: number;
    failed: number;
    roots: number[];
    revision: number;
    pending: number;
    discovering: boolean;
    model_bytes: number;
  };
  semantic?: {
    state: string;
    roots: number[];
    pending: number;
    completed: number;
    chunks: number;
    revision: number;
    discovering: boolean;
  };
  sequence: number;
  preview?: number;
  ocr?: {
    enabled: boolean;
    raster: boolean;
    scans: boolean;
    roots: number[];
    state: string;
    discovering: boolean;
    pending: number;
    completed: number;
  };
  pdf?: { state: string; processed: number; skipped: number };
  updates?: number[];
  locations: Location[];
  total: number;
  bytes: number;
  theme: string;
  cap: number;
  images?: boolean;
  exclusions: string;
}
export interface Photo {
  format: string;
  width: number;
  height: number;
  rotation: number;
  transparent: boolean | null;
  animated: boolean | null;
  frames: number | null;
  space: string | null;
  make: string | null;
  model: string | null;
  taken: number | null;
  iso: number | null;
  aperture: number | null;
  exposure: number | null;
  focal: number | null;
  brightness: number | null;
  saturation: number | null;
  grayscale: boolean | null;
  palette: { rgb: number; weight: number }[];
}
export interface Hit {
  evidence?: string[];
  visualJob?: number;
  similarity?: number;
  image?: Photo;
  ocr?: string;
  ocrMatch?: boolean;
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
  page?: number;
  units?: number;
  location?: string;
  pages?: number;
  through?: number;
  matched?: string;
}
export interface DateChip {
  index: number;
  label: string;
  from: string | null;
  to: string | null;
}
export interface Interpretation {
  reference: number;
  next: number;
  chips: DateChip[];
}
export interface Page {
  notes?: string[];
  interpretation?: Interpretation;
  rows: Hit[];
  ms: number;
  more: boolean;
  terms: string[];
  corrections?: string[];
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
let formatter: Intl.DateTimeFormat | undefined;
export const date = (n: number | null) =>
  n === null
    ? "Unavailable"
    : (formatter ??= new Intl.DateTimeFormat(undefined, {
        month: "short",
        day: "numeric",
        year: "numeric",
      })).format(n * 1000);
