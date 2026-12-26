import { invoke } from "@tauri-apps/api/core";
export type Passage = { label: string; text: string; line: number };
export type DocumentView = {
  kind: "document";
  format: string;
  part: number;
  parts: number;
  sections: Passage[];
  truncated: boolean;
};
export type Stream = { kind: "media"; mime: string; token: string };
export type Pixels = {
  kind: "image";
  width: number;
  height: number;
  original: number;
  data: ImageData;
};
export type View = DocumentView | Stream | Pixels;

let serial = Math.floor(performance.timeOrigin) * 1000;
export const nextRequest = () => ++serial;
export function closePreview(request: number, clear = false) {
  void invoke("close_preview", { request, clear }).catch(() => {});
}
export async function loadPreview(query: {
  request: number;
  id: number;
  edge: number;
  part?: number;
  location?: string;
  matched?: string;
}): Promise<View> {
  const reply = await invoke<ArrayBuffer | number[] | DocumentView | Stream>(
    "load_preview",
    { query },
  );
  // Tauri's macOS postMessage transport serializes a raw response as bytes
  // if its custom IPC protocol has failed. Validate the same framing either way.
  const view = Array.isArray(reply) ? Uint8Array.from(reply).buffer : reply;
  if (view instanceof ArrayBuffer) {
    if (view.byteLength < 16) throw "Invalid preview frame.";
    const [width, height, w, h] = new Uint32Array(view, 0, 4);
    if (
      !width ||
      !height ||
      Math.max(width, height) > query.edge ||
      view.byteLength !== 16 + 4 * width * height
    )
      throw "Invalid preview frame.";
    return {
      kind: "image",
      width,
      height,
      original: Math.max(w, h),
      data: new ImageData(new Uint8ClampedArray(view, 16), width, height),
    };
  }
  if (view?.kind !== "document" && view?.kind !== "media")
    throw "Preview unavailable.";
  return view;
}
