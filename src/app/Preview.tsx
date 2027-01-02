import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
  type RefObject,
} from "react";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { message, type Hit } from "../services";
import {
  closePreview,
  loadPreview,
  nextRequest,
  type DocumentView,
  type Stream,
  type Pixels,
} from "../services/preview";
import { Icon } from "./icons";
import "../styles/preview.css";

export function Preview({
  hit,
  large,
  revision,
  match,
  term,
  navigation,
}: {
  hit: Hit;
  large: boolean;
  revision: string;
  match: RegExp | null;
  term?: string;
  navigation: { part?: number };
}) {
  const [part, page] = useState(navigation.part ?? hit.page);
  function jump(n: number) {
    navigation.part = n;
    page(n);
  }
  const [zoom, scale] = useState(0);
  // The canvas retains a copy after putImageData. Keep up to 16 MiB of
  // transferred RGBA data out of the current and previous React states.
  const pending = useRef<ImageData | null>(null);
  const [response, set] = useState<{
    key: string;
    view?: DocumentView | Stream | Omit<Pixels, "data">;
    error?: string;
  }>();
  const edge = zoom ? 2048 : large ? 1440 : 680;
  const { id, location } = hit;
  const matched = hit.matched || term;
  const version = JSON.stringify([
    revision,
    hit.path,
    hit.size,
    hit.modified,
    hit.status,
    hit.ocr,
  ]);
  const key = JSON.stringify([id, version, edge, part, location, matched]);
  useEffect(() => {
    set(undefined);
    const request = nextRequest();
    let stale = false;
    const timer = setTimeout(() => {
      loadPreview({ request, id, edge, part, location, matched })
        .then((view) => {
          if (stale) return;
          if (view.kind === "image") {
            const { data, ...frame } = view;
            pending.current = data;
            set({ key, view: frame });
          } else set({ key, view });
        })
        .catch((e) => {
          if (!stale) set({ key, error: message(e) });
        });
    }, 90);
    return () => {
      stale = true;
      pending.current = null;
      clearTimeout(timer);
      closePreview(request);
    };
  }, [key, id, edge, part, location, matched]);
  const active = response?.key === key ? response : undefined;
  const view = active?.view;
  return (
    <section className="viewer" aria-label="File preview" aria-busy={!active}>
      {!view ? (
        <p role="status">
          <Icon name={hit.category} />
          {active?.error ?? "Loading preview…"}
          {active?.error && (
            <small>Use Open file to try your default app.</small>
          )}
        </p>
      ) : view.kind === "image" ? (
        <Picture frame={view} pending={pending} zoom={zoom} scale={scale} />
      ) : view.kind === "media" ? (
        <Player stream={view} small={hit.size <= 1 << 20} />
      ) : (
        <Reader doc={view} location={location} match={match} jump={jump} />
      )}
    </section>
  );
}

function Picture({
  frame,
  pending,
  zoom,
  scale,
}: {
  frame: Omit<Pixels, "data">;
  pending: RefObject<ImageData | null>;
  zoom: number;
  scale: (n: number) => void;
}) {
  const drag = useRef<{ x: number; y: number } | null>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  useLayoutEffect(() => {
    if (pending.current) {
      canvas.current?.getContext("2d")?.putImageData(pending.current, 0, 0);
      pending.current = null;
    }
  }, [frame, pending]);
  useEffect(() => {
    const el = canvas.current;
    return () => {
      // Release WebKit's backing surface even if a detached node is retained.
      if (el && !el.isConnected) el.width = el.height = 0;
    };
  }, []);
  function step(by: number) {
    const el = canvas.current!;
    const ratio = Math.min(
      el.clientWidth / frame.width,
      el.clientHeight / frame.height,
    );
    const full = Math.min(2048, frame.original);
    scale(
      Math.max(
        0.01,
        Math.min(
          8,
          (zoom || (ratio * Math.max(frame.width, frame.height)) / full) * by,
        ),
      ),
    );
  }
  return (
    <>
      <div
        className="checker"
        tabIndex={zoom ? 0 : undefined}
        role="group"
        aria-label="Image. Use arrow keys to pan when zoomed."
        data-pan={!!zoom}
        onPointerDown={(e) => {
          if (!zoom) return;
          const el = e.currentTarget;
          drag.current = {
            x: e.clientX + el.scrollLeft,
            y: e.clientY + el.scrollTop,
          };
          el.setPointerCapture(e.pointerId);
        }}
        onLostPointerCapture={() => (drag.current = null)}
        onPointerMove={(e) => {
          if (drag.current) {
            e.currentTarget.scrollLeft = drag.current.x - e.clientX;
            e.currentTarget.scrollTop = drag.current.y - e.clientY;
          }
        }}
      >
        <canvas
          ref={canvas}
          aria-label="Static image preview"
          role="img"
          width={frame.width}
          height={frame.height}
          style={
            zoom
              ? { width: frame.width * zoom, height: frame.height * zoom }
              : undefined
          }
        />
      </div>
      <div className="tools">
        <button
          aria-label="Zoom out"
          disabled={zoom === 0.01}
          onClick={() => step(0.5)}
        >
          −
        </button>
        <button
          aria-label="Zoom in"
          disabled={zoom >= 8}
          onClick={() => step(2)}
        >
          +
        </button>
        <button aria-pressed={!zoom} onClick={() => scale(0)}>
          Fit
        </button>
        {frame.original <= 2048 && (
          <button aria-pressed={zoom === 1} onClick={() => scale(1)}>
            Actual size
          </button>
        )}
      </div>
      {zoom > 0 && frame.original > 2048 && (
        <small>Zoomed from a reduced preview</small>
      )}
    </>
  );
}

function Player({ stream, small }: { stream: Stream; small: boolean }) {
  const [failed, fail] = useState(false);
  const [fill, toggle] = useState(false);
  const [info, describe] = useState("");
  const ref = useRef<HTMLVideoElement & HTMLAudioElement>(null);
  const video = stream.mime.startsWith("video/");
  useLayoutEffect(() => {
    const media = ref.current;
    if (!media) return;
    let url: string | undefined;
    let active = true;
    // WebKit may leave custom scheme requests pending indefinitely. Use a
    // revocable single-chunk URL for short clips and ranges for longer media.
    const deadline = setTimeout(() => {
      if (!media.readyState) fail(true);
    }, 5000);
    if (small) {
      invoke<ArrayBuffer | number[]>("read_clip", { token: stream.token })
        .then((data) => {
          if (!active) return;
          url = URL.createObjectURL(
            new Blob([Array.isArray(data) ? Uint8Array.from(data) : data], {
              type: stream.mime,
            }),
          );
          media.src = url;
          media.load();
        })
        .catch(() => {
          if (active) fail(true);
        });
    } else {
      media.src = convertFileSrc(stream.token, "localmedia");
      media.load();
    }
    return () => {
      clearTimeout(deadline);
      active = false;
      media.pause();
      media.removeAttribute("src");
      media.load();
      if (url) URL.revokeObjectURL(url);
    };
  }, [stream.token, stream.mime, small]);
  const Tag = video ? "video" : "audio";
  return (
    <>
      <Tag
        ref={ref}
        aria-label="Local media"
        controls
        preload="metadata"
        style={{ objectFit: fill ? "cover" : "contain" }}
        onError={() => fail(true)}
        onLoadedMetadata={(e) => {
          fail(false);
          const m = e.currentTarget;
          describe(
            (video
              ? (m as HTMLVideoElement).videoWidth +
                " × " +
                (m as HTMLVideoElement).videoHeight +
                " · "
              : "") +
              Math.round(m.duration) +
              " s",
          );
        }}
      />
      {failed ? (
        <p role="status">
          This codec or stream is unavailable. Open the file in a local player.
        </p>
      ) : (
        <div className="tools">
          <small>
            {stream.mime} {info}
          </small>
          {video && (
            <button onClick={() => toggle(!fill)}>
              {fill ? "Fit video" : "Fill frame"}
            </button>
          )}
        </div>
      )}
    </>
  );
}

function Reader({
  doc,
  location,
  match,
  jump,
}: {
  doc: DocumentView;
  location?: string;
  match: RegExp | null;
  jump: (n: number) => void;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const [numbers, number] = useState(false);
  const [wrap, toggle] = useState(true);
  const [position, go] = useState(0);
  const { part, parts, sections, format } = doc;
  const plain = !!sections[0]?.line;
  const pdf = format === "pdf";
  const unit = pdf
    ? "Page"
    : format === "xlsx"
      ? "Sheet view"
      : format === "pptx"
        ? "Slide view"
        : "Part";
  let hits = 0;
  function highlight(s: string) {
    if (!match || hits >= 200) return s;
    let i = 0;
    const nodes: ReactNode[] = [];
    for (const item of s.matchAll(match)) {
      if (hits >= 200) break;
      nodes.push(
        s.slice(i, item.index),
        <mark key={hits} data-current={position === hits}>
          {item[0]}
        </mark>,
      );
      hits++;
      i = item.index + item[0].length;
    }
    nodes.push(s.slice(i));
    return nodes;
  }
  const body = sections.map(({ text, label, line }, i) =>
    plain ? (
      <code key={i}>
        {numbers ? (
          text.split("\n").map((s, j) => (
            <span key={j}>
              <b aria-hidden="true">{j + line}</b>
              {highlight(s)}
              {"\n"}
            </span>
          ))
        ) : (
          <>
            {highlight(text)}
            {"\n"}
          </>
        )}
      </code>
    ) : (
      <section
        key={i}
        data-location={location === label}
        className={label.startsWith("Heading ") ? "heading" : ""}
      >
        <small>{label}</small>
        {highlight(text)}
      </section>
    ),
  );
  useLayoutEffect(() => {
    const root = ref.current;
    if (!root) return;
    const el =
      (!position && root.querySelector<HTMLElement>("[data-location=true]")) ||
      root.querySelector<HTMLElement>("mark[data-current=true]");
    root.scrollTop = el
      ? root.scrollTop +
        el.getBoundingClientRect().top -
        root.getBoundingClientRect().top -
        root.clientHeight / 3
      : 0;
  }, [position, doc, location]);
  return (
    <>
      <div className="tools">
        <strong>
          {plain ? "Plain text" : format.toUpperCase() + " · Extracted text"}
        </strong>
        {plain && (
          <>
            <button aria-pressed={numbers} onClick={() => number(!numbers)}>
              Lines
            </button>
            <button aria-pressed={wrap} onClick={() => toggle(!wrap)}>
              Wrap
            </button>
          </>
        )}
      </div>
      <div
        className="passages"
        ref={ref}
        tabIndex={0}
        style={{ whiteSpace: wrap ? "pre-wrap" : "pre" }}
      >
        {body.length ? body : "No indexed text on this page."}
      </div>
      {(parts > 1 || pdf || hits > 0) && (
        <div className="tools">
          {(parts > 1 || pdf) && (
            <>
              <button
                disabled={part <= 1}
                aria-label={"Previous " + unit.toLowerCase()}
                onClick={() => jump(part - 1)}
              >
                ‹
              </button>
              {unit} {part} of {parts}
              <button
                disabled={part >= parts}
                aria-label={"Next " + unit.toLowerCase()}
                onClick={() => jump(part + 1)}
              >
                ›
              </button>
            </>
          )}
          {hits > 0 && (
            <>
              <button
                aria-label="Previous match"
                onClick={() => go((position + hits - 1) % hits)}
              >
                ↑
              </button>
              {position + 1}/{hits}
              {hits === 200 ? "+" : ""}
              <button
                aria-label="Next match"
                onClick={() => go((position + 1) % hits)}
              >
                ↓
              </button>
            </>
          )}
        </div>
      )}
      {doc.truncated && (
        <small>Partial preview · indexed or displayed text was limited.</small>
      )}
    </>
  );
}
