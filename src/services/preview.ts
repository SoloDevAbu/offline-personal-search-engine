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
  const view = await invoke<ArrayBuffer | DocumentView | Stream>(
    "load_preview",
    { query },
  );
  if (view instanceof ArrayBuffer) {
    const [width, height, w, h] = new Uint32Array(view, 0, 4);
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
