import { invoke } from "@tauri-apps/api/core";
import { afterEach, expect, it, vi } from "vitest";
import { loadPreview } from "./preview";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
afterEach(() => {
  vi.unstubAllGlobals();
  vi.resetAllMocks();
});

const request = { id: 12, request: 42, edge: 680 };
it("accepts framed pixels from the custom protocol and WebKit byte fallback", async () => {
  vi.stubGlobal(
    "ImageData",
    class {
      constructor(public data: Uint8ClampedArray) {}
    },
  );
  const frame = new Uint8Array(24);
  new Uint32Array(frame.buffer, 0, 4).set([2, 1, 2, 1]);
  frame.set([255, 0, 0, 255, 0, 0, 255, 0], 16);
  for (const reply of [frame.buffer, Array.from(frame)]) {
    vi.mocked(invoke).mockResolvedValueOnce(reply);
    const result = await loadPreview(request);
    if (result.kind !== "image") throw Error("Expected pixels");
    expect([result.width, result.height, result.original]).toEqual([2, 1, 2]);
    expect([...result.data.data]).toEqual([...frame.slice(16)]);
  }
});
it("rejects incomplete and out-of-bounds frames before drawing", async () => {
  for (const value of [
    new ArrayBuffer(8),
    new Uint32Array([1, 1, 1, 1]).buffer,
    new Uint32Array([10000, 10000, 10000, 10000]).buffer,
  ]) {
    vi.mocked(invoke).mockResolvedValueOnce(value);
    await expect(loadPreview(request)).rejects.toBe("Invalid preview frame.");
  }
});
