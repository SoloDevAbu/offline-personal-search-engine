import {
  memo,
  useEffect,
  useRef,
  useState,
  useMemo,
  useCallback,
  useLayoutEffect,
} from "react";
import { invoke } from "@tauri-apps/api/core";
import { bytes, date, message, type Page, type Hit } from "../services";
import {
  Advanced,
  Chips,
  Help,
  initial,
  combine,
  type Filters,
} from "./Advanced";
import type { Hint } from "./SearchInput";
import { ImageLine, ImageInfo } from "./ImageInfo";
import { Icon } from "./icons";

// Keep the installed listener stable and publish only committed state.
function useLatestCallback<T extends unknown[], R>(fn: (...args: T) => R) {
  const latest = useRef(fn);
  useLayoutEffect(() => {
    latest.current = fn;
  });
  return useCallback((...args: T) => latest.current(...args), []);
}
// Continue the sequence across component remounts and WebView reloads.
let requestId = Math.floor(performance.timeOrigin) * 1000;
const rowHeight = 76;
const windowStart = (top: number) =>
  Math.max(0, Math.floor(top / (4 * rowHeight)) * 4 - 4);
function pattern(terms: string[]) {
  const escaped = terms.map((t) => t.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
  return escaped.length
    ? new RegExp("(" + escaped.join("|") + ")", "gi")
    : null;
}
function excerpt(h: Hit, match: RegExp | null) {
  const text = h.snippet ?? "";
  if (!h.matched) return highlight(text, match);
  const start = text.indexOf(h.matched);
  if (start < 0) return highlight(text, match);
  return (
    <>
      {text.slice(0, start)}
      <mark>{h.matched}</mark>
      {highlight(text.slice(start + h.matched.length), match)}
    </>
  );
}
function highlight(text: string, match: RegExp | null) {
  if (import.meta.env.MODE === "probe") performance.mark("highlight");
  return match
    ? text.split(match).map((s, i) => (i % 2 ? <mark key={i}>{s}</mark> : s))
    : text;
}
export const Results = memo(function Results({
  text,
  category,
  suggest,
  revision,
  platform,
}: {
  text: string;
  category: string;
  suggest: (h?: Hint) => void;
  revision: string;
  platform?: string;
}) {
  if (import.meta.env.MODE === "probe") performance.mark("render");
  const [page, setPage] = useState<Page>();
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(true);
  const [offset, setOffset] = useState(0);
  const [sort, setSort] = useState("relevance");
  const [filter, setFilter] = useState(["", "", ""]);
  const [selected, select] = useState(0);
  // A burst can contain several key events before React commits a frame.
  // Keep the logical cursor synchronous with clicks and keyboard movement.
  const cursor = useRef(0);
  useLayoutEffect(() => {
    cursor.current = selected;
  }, [page, selected]);
  const [start, setStart] = useState(0);
  const [retrying, retry] = useState<number>();
  const [copied, setCopied] = useState(false);
  const list = useRef<HTMLDivElement>(null);
  const [advanced, update] = useState<Filters>(initial);
  const [panel, expand] = useState("");
  const query = useMemo(
    () => combine(text, category, filter, advanced),
    [text, category, filter, advanced],
  );
  const scope = advanced.scope;
  function change(next: Filters, quick: string[]) {
    update(next);
    setFilter(quick);
    setOffset(0);
    expand("");
  }
  useEffect(() => {
    if (!panel) return;
    const close = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        expand("");
      }
    };
    document.addEventListener("keydown", close);
    return () => document.removeEventListener("keydown", close);
  }, [panel]);
  const current = page?.rows[selected];
  const match = useMemo(() => pattern(page?.terms ?? []), [page?.terms]);
  const displayed = useRef("");
  const lastInput = useRef(-Infinity);
  const receive = useLatestCallback(
    (result: Page, key: string, refresh: boolean) => {
      if (refresh && !result.rows.length && offset > 0) {
        setOffset(offset - 60);
        return;
      }
      const next = refresh
        ? result.rows.findIndex((h) => h.id === current?.id)
        : -1;
      select(next < 0 ? 0 : next);
      if (next < 0 || current?.path !== result.rows[next]?.path)
        setCopied(false);
      if (!refresh) {
        setStart(0);
        if (list.current) list.current.scrollTop = 0;
      }
      displayed.current = key;
      suggest(
        result.corrections?.length
          ? { text, term: result.terms[0], words: result.corrections }
          : undefined,
      );
      setPage(result);
      setBusy(false);
    },
  );
  useEffect(() => {
    const key = JSON.stringify([query, scope, sort, offset]);
    const refresh = displayed.current === key;
    const now = performance.now();
    // Coalesce a typing burst. Navigation and a first input need less delay.
    const delay = refresh
      ? 60
      : !query
        ? 0
        : now - lastInput.current < 110
          ? 72
          : 24;
    if (!refresh) {
      lastInput.current = now;
      setBusy(true);
      setError("");
    }
    let stale = false;
    let active = false;
    const request = ++requestId;
    const timer = setTimeout(() => {
      active = true;
      if (import.meta.env.MODE === "probe") performance.mark("dispatch");
      invoke<Page>("search", {
        query: { text: query, scope, sort, offset, request },
      })
        .then((result) => {
          active = false;
          if (stale) return;
          if (import.meta.env.MODE === "probe") performance.mark("reply");
          receive(result, key, refresh);
        })
        .catch((e) => {
          active = false;
          if (!stale) {
            displayed.current = "";
            suggest(undefined);
            setPage(undefined);
            setBusy(false);
            setError(message(e));
          }
        });
    }, delay);
    return () => {
      stale = true;
      clearTimeout(timer);
      if (active) void invoke("cancel_search", { request }).catch(() => {});
    };
  }, [query, scope, sort, offset, revision, suggest]);
  useEffect(() => {
    setOffset(0);
  }, [text, category]);
  const searchColor = useLatestCallback((color: string) =>
    change({ ...advanced, color, dominant: false }, filter),
  );
  const action = useLatestCallback(async (action: string, hit?: Hit) => {
    if (!hit || busy) return;
    try {
      if (action === "retry") {
        if (retrying !== undefined) return;
        retry(hit.id);
        setError("");
        try {
          await invoke("retry_pdf", { id: hit.id });
        } finally {
          retry(undefined);
        }
        return;
      }
      const path = await invoke<string>("file_action", {
        action,
        id: hit.id,
      });
      if (action === "copy") {
        await navigator.clipboard.writeText(path);
        setCopied(true);
      }
    } catch (e) {
      setError(
        e instanceof DOMException ? "Clipboard unavailable" : message(e),
      );
    }
  });
  const choose = useCallback((i: number) => {
    cursor.current = i;
    select(i);
    setCopied(false);
    setError("");
  }, []);
  const key = useLatestCallback((e: KeyboardEvent) => {
    if (
      panel ||
      e.defaultPrevented ||
      e.isComposing ||
      !page?.rows.length ||
      busy ||
      e.target instanceof HTMLSelectElement ||
      e.target instanceof HTMLButtonElement
    )
      return;
    if (e.key === "Enter") void action("open", page.rows[cursor.current]);
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const i = Math.max(
        0,
        Math.min(
          page.rows.length - 1,
          cursor.current + (e.key === "ArrowDown" ? 1 : -1),
        ),
      );
      choose(i);
      const el = list.current;
      if (el) {
        const top = i * rowHeight;
        if (top < el.scrollTop) el.scrollTop = top;
        else if (top + rowHeight > el.scrollTop + el.clientHeight)
          el.scrollTop = top + rowHeight - el.clientHeight;
      }
    }
  });
  useEffect(() => {
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, []);
  return (
    <>
      <div className="filters">
        {[
          [
            "All types",
            "type:document",
            "type:image",
            "type:video",
            "type:audio",
            "type:archive",
            "type:other",
          ],
          [
            "Modified",
            "modified:today",
            "modified:yesterday",
            "modified:week",
            "modified:month",
          ],
          ["Any size", "size:<1MB", "size:>1MB", "size:>10MB", "size:>100MB"],
        ].map(([title, ...options], i) => (
          <select
            key={title}
            aria-label={title}
            value={filter[i]}
            onChange={(e) => {
              const reset =
                i === 0
                  ? { types: [] }
                  : i === 1
                    ? { from: "", to: "" }
                    : { min: "", max: "" };
              change(
                { ...advanced, ...reset },
                filter.map((v, k) => (i === k ? e.target.value : v)),
              );
            }}
          >
            <option value="">{title}</option>
            {options.map((v) => (
              <option key={v} value={v}>
                {v
                  .split(":")[1]
                  .replace("week", "Last 7 days")
                  .replace("month", "Last 30 days")}
              </option>
            ))}
          </select>
        ))}
        <button
          aria-expanded={panel === "advanced"}
          onClick={() => expand(panel === "advanced" ? "" : "advanced")}
        >
          Advanced
        </button>
        <button
          aria-label="Search syntax help"
          title="Search syntax help"
          aria-expanded={panel === "help"}
          onClick={() => expand(panel === "help" ? "" : "help")}
        >
          ?
        </button>
        <select
          aria-label="Sort"
          value={sort}
          onChange={(e) => {
            setSort(e.target.value);
            setOffset(0);
          }}
        >
          {["relevance", "recent", "oldest", "name", "size"].map((x) => (
            <option key={x} value={x}>
              {x}
            </option>
          ))}
        </select>
      </div>
      <Chips
        filters={advanced}
        quick={filter}
        change={change}
        reset={() => change(initial, ["", "", ""])}
      />
      {panel === "advanced" && (
        <Advanced
          value={advanced}
          cancel={() => expand("")}
          apply={(f) =>
            change(f, [
              f.types.length ? "" : filter[0],
              f.date === "modified" && (f.from || f.to) ? "" : filter[1],
              f.min || f.max ? "" : filter[2],
            ])
          }
        />
      )}
      {panel === "help" && <Help />}
      {error && <p role="alert">{error}</p>}
      <section className="workspace">
        <div className="matches">
          <div className="count" role="status">
            {busy
              ? "Searching…"
              : page && (
                  <>
                    {page.rows.length ? offset + 1 + "–" : ""}
                    {offset + page.rows.length}
                    {page.more ? " +" : ""} results · {page.ms.toFixed(1)} ms
                  </>
                )}
            <button
              disabled={!offset || busy}
              onClick={() => setOffset(offset - 60)}
            >
              Previous
            </button>
            <button
              disabled={!page?.more || busy}
              onClick={() => setOffset(offset + 60)}
            >
              Next
            </button>
          </div>
          {!busy && !page?.rows.length && !error && (
            <p className="empty">
              No matching files. Try another term or filter.
            </p>
          )}
          <div
            ref={list}
            className="list"
            tabIndex={0}
            role="listbox"
            aria-activedescendant={
              selected >= start && selected < start + 24 && current
                ? "file" + selected
                : undefined
            }
            aria-label="Search results"
            onScroll={(e) => {
              const next = windowStart(e.currentTarget.scrollTop);
              if (next !== start) setStart(next);
            }}
          >
            <div style={{ height: (page?.rows.length ?? 0) * rowHeight }}>
              {page?.rows.slice(start, start + 24).map((h, k) => (
                <Row
                  key={h.id}
                  h={h}
                  i={start + k}
                  selected={start + k === selected}
                  match={match}
                  choose={choose}
                  action={action}
                />
              ))}
            </div>
          </div>
        </div>
        {current && (
          <Inspector
            searchColor={searchColor}
            current={current}
            platform={platform}
            copied={copied}
            retrying={retrying === current.id}
            action={action}
          />
        )}
      </section>
    </>
  );
});

type Action = (action: string, hit: Hit) => Promise<void>;
const format = (h: Hit) =>
  /\.(pdf|docx|xlsx|pptx)$/i.exec(h.name)?.[1].toUpperCase();
const legacy = (h: Hit) => /\.(doc|xls|ppt)$/i.exec(h.name)?.[1].toUpperCase();
function FileIcon({ hit }: { hit: Hit }) {
  const label = format(hit);
  return label ? (
    <i className={"pdf " + label} aria-hidden="true">
      {label}
    </i>
  ) : (
    <i className={hit.category}>
      <Icon name={hit.category} />
    </i>
  );
}
const pageLabel = (h: Hit) =>
  h.through ? "Pages " + h.page + "–" + h.through : "Page " + h.page;
const reasons: Record<string, string> = {
  Protected: "Encrypted document. Only file details are searchable.",
  "No extractable text":
    "No embedded text found. Scanned images are not searched.",
  Partial: "Some text could not be decoded or was unavailable.",
  Truncated: "Only the beginning was indexed due to a text or page limit.",
  Unsupported: "Unsupported document structure or text encoding.",
  "Input too large": "Document exceeds the 32 MiB input limit.",
  Failed: "Could not read this document. It may be damaged or incomplete.",
  "Parser stopped": "Extraction stopped or exceeded a resource limit.",
  "Resource limit":
    "This document exceeds safe processing limits. Only file details are searchable.",
  Unreadable: "The file changed or could not be read.",
  "Metadata only": "Waiting for upgrade or text indexing is disabled.",
};
const Row = memo(function Row({
  h,
  i,
  selected,
  match,
  choose,
  action,
}: {
  h: Hit;
  i: number;
  selected: boolean;
  match: RegExp | null;
  choose: (i: number) => void;
  action: Action;
}) {
  return (
    <div
      id={"file" + i}
      role="option"
      aria-selected={selected}
      style={{ top: i * rowHeight }}
      onClick={() => choose(i)}
      onDoubleClick={() => void action("open", h)}
    >
      <FileIcon hit={h} />
      <div>
        <strong>{highlight(h.name, match)}</strong>
        <small>{highlight(h.parent, match)}</small>
        {h.image && !h.snippet && <ImageLine p={h.image} />}
        {h.snippet && (
          <small>
            {h.ocrMatch && <b>OCR · </b>}
            {(h.location || h.page) && <b>{h.location ?? pageLabel(h)} · </b>}
            {excerpt(h, match)}
          </small>
        )}
        {format(h) && !h.snippet && h.status !== "Indexed" && (
          <small>{h.status}</small>
        )}
      </div>
      <div>
        <small>{bytes(h.size)}</small>
        <small>{date(h.modified)}</small>
      </div>
    </div>
  );
});
const Inspector = memo(function Inspector({
  current,
  searchColor,
  platform,
  copied,
  retrying,
  action,
}: {
  current: Hit;
  searchColor: (hex: string) => void;
  platform?: string;
  copied: boolean;
  retrying: boolean;
  action: Action;
}) {
  return (
    <aside className={format(current) ? "inspector pdf-details" : "inspector"}>
      <FileIcon hit={current} />
      <h3>{current.name}</h3>
      {current.ocr && (
        <Recognition key={current.id + ":" + current.ocr} hit={current} />
      )}
      {current.image && (
        <ImageInfo key={current.id} p={current.image} search={searchColor} />
      )}
      {Object.entries({
        "File type":
          current.image?.format ??
          (format(current)
            ? format(current) + " document"
            : (legacy(current) ?? current.category)),
        ...(current.units
          ? {
              [format(current) === "XLSX" ? "Visible worksheets" : "Slides"]:
                String(current.units),
            }
          : {}),
        ...(current.location ? { "Content match": current.location } : {}),
        ...(current.pages ? { Pages: String(current.pages) } : {}),
        ...(current.page ? { "Content match": pageLabel(current) } : {}),
        "Full path": current.path,
        "File size": bytes(current.size),
        Created: date(current.created),
        Modified: date(current.modified),
        [current.category === "image" ? "Image analysis" : "Text extraction"]:
          current.status,
      }).map(([label, value]) => (
        <div key={label}>
          <small>{label}</small>
          {value}
        </div>
      ))}
      {legacy(current) && (
        <p>Legacy Office format. Only file details are searchable.</p>
      )}
      {format(current) && reasons[current.status] && (
        <p>{reasons[current.status]}</p>
      )}
      {[
        ["open", "open", "Open file"],
        [
          "reveal",
          "folder",
          "Reveal in " +
            (platform === "macos"
              ? "Finder"
              : platform === "windows"
                ? "Explorer"
                : "folder"),
        ],
        ["copy", "copy", copied ? "Copied" : "Copy file path"],
      ].map(([name, icon, label]) => (
        <button
          key={name}
          className={name === "open" ? "primary" : undefined}
          onClick={() => void action(name, current)}
        >
          <Icon name={icon} />
          {label}
        </button>
      ))}
      {current.category === "image" && current.status !== "Indexed" && (
        <p>
          {imageReasons[current.status] ?? "Image details are unavailable."}
        </p>
      )}
      {(format(current) ||
        (/\.(jpe?g|png|gif|webp|bmp|tiff?|svg)$/i.test(current.name) &&
          current.status !== "Metadata only")) &&
        !["Protected", "Input too large"].includes(current.status) && (
          <button
            disabled={retrying}
            onClick={() => void action("retry", current)}
          >
            {retrying ? "Indexing…" : "Reindex " + (format(current) ?? "image")}
          </button>
        )}
    </aside>
  );
});

const imageReasons: Record<string, string> = {
  "Dimensions only": "Only explicit SVG dimensions are read. No rendering.",
  "Input too large": "Larger than the 32 MiB analysis limit.",
  "Pixel limit": "Too large to decode safely. Dimensions retained.",
  "Metadata only": "Unsupported format or image analysis is off or pending.",
  "Color unavailable": "No visible pixels or incomplete pixel data.",
  Failed: "Unrecognized or incomplete image.",
  "Parser stopped": "Analysis stopped or reached a resource limit.",
};

function Recognition({ hit }: { hit: Hit }) {
  const [feedback, set] = useState("");
  const copy = async () => {
    try {
      await invoke("copy_recognized", { id: hit.id });
      set("Recognized text copied");
    } catch (e) {
      set(message(e));
    }
  };
  const retry = async () => {
    try {
      await invoke("ocr_control", { request: { action: "Retry", id: hit.id } });
      set("Recognition queued");
    } catch (e) {
      set(message(e));
    }
  };
  return (
    <section className="ocr-details" aria-label="Recognition">
      <b>
        OCR · {hit.ocr}
        {hit.ocrMatch && hit.page ? " · " + pageLabel(hit) : ""}
      </b>
      {hit.ocr === "No text" && <small>No English text detected.</small>}
      {hit.ocr === "Unsupported layout" && (
        <small>This page cannot be read as a single scan.</small>
      )}
      {hit.ocrMatch && <p>{excerpt(hit, null)}</p>}
      {["Recognized", "Partial", "Truncated"].includes(hit.ocr ?? "") && (
        <button onClick={copy}>Copy recognized text</button>
      )}
      {hit.ocr !== "Pending" && hit.ocr !== "Protected" && (
        <button onClick={retry}>Retry recognition</button>
      )}
      <small role="status">{feedback}</small>
    </section>
  );
}
