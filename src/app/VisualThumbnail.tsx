import { useEffect, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";

// One decode in flight. Only mounted, intersecting virtual rows can wait.
const pending = new Set<() => Promise<void>>();
let active = false;
async function drain() {
  if (active) return;
  active = true;
  try {
    for (const job of pending) {
      pending.delete(job);
      await job();
    }
  } finally {
    active = false;
  }
}

export function VisualThumbnail({
  id,
  job,
  request,
}: {
  id: number;
  job: number;
  request: number;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const node = canvas.current;
    if (!node || typeof IntersectionObserver === "undefined") return;
    const release = () => {
      if (!node.isConnected) node.width = node.height = 0;
    };
    if (node.dataset.ready) return release;
    let gone = false;
    let drawing = false;
    const draw = async () => {
      drawing = true;
      try {
        const buffer = await invoke<ArrayBuffer>("visual_thumbnail", {
          id,
          job,
          request,
        });
        if (gone) return;
        const header = new DataView(buffer);
        const w = header.getUint32(0, true),
          h = header.getUint32(4, true);
        if (
          !w ||
          !h ||
          w > 80 ||
          h > 80 ||
          buffer.byteLength !== 16 + w * h * 4
        )
          return;
        node.width = w;
        node.height = h;
        node
          .getContext("2d")
          ?.putImageData(
            new ImageData(new Uint8ClampedArray(buffer, 16), w, h),
            0,
            0,
          );
        node.dataset.ready = "true";
        observer.disconnect();
      } catch {
        if (!gone) node.title = "Thumbnail unavailable";
      } finally {
        drawing = false;
      }
    };
    const observer = new IntersectionObserver(([entry]) => {
      if (!gone && !drawing && !node.dataset.ready && entry.isIntersecting) {
        pending.add(draw);
        void drain();
      } else pending.delete(draw);
    });
    observer.observe(node);
    return () => {
      gone = true;
      observer.disconnect();
      pending.delete(draw);
      release();
    };
  }, [id, job, request]);
  return (
    <canvas
      className="visual-thumb"
      width={48}
      height={48}
      ref={canvas}
      aria-hidden="true"
    />
  );
}
