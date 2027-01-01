import { defaults, type Look } from "../services/look";
import { VisualThumbnail } from "./VisualThumbnail";
import {
  memo,
  useEffect,
  useRef,
  useState,
  useMemo,
  useCallback,
  useLayoutEffect,
  useImperativeHandle,
  type Ref,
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
import { DateChips, useDateBoundary, type Choices } from "./DateChips";
import type { Hint } from "./SearchInput";
import { ImageLine, ImageInfo } from "./ImageInfo";
import { Preview } from "./Preview";
import { closePreview, nextRequest } from "../services/preview";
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
// Keep the 24-row cap. Spend less of it on overscan on taller displays.
function windowStart(el: HTMLElement, height: number) {
  const step = Math.max(
    1,
    Math.min(4, Math.floor((24 - Math.ceil(el.clientHeight / height)) / 2)),
  );
  return Math.max(
    0,
    Math.floor(el.scrollTop / (step * height)) * step - (step === 1 ? 0 : step),
  );
}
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
  look = defaults,
  hidden,
  initialReference,
  smart,
  inference,
  indexing,
  semantic,
  visual,
  seed,
  similar,
  visualState,
  text,
  category,
  suggest,
  searchFor,
  revision,
  previewRevision,
  platform,
}: {
  look?: Look;
  text: string;
  category: string;
  hidden?: boolean;
  initialReference?: number;
  smart?: boolean;
  inference?: boolean;
  indexing?: boolean;
  semantic?: boolean;
  visual?: boolean;
  seed?: { id: number; name: string };
  similar: (hit?: Hit) => void;
  visualState?: string;
  searchFor: (q: string) => void;
  suggest: (h?: Hint) => void;
  revision: string;
  previewRevision?: number;
  platform?: string;
}) {
  if (import.meta.env.MODE === "probe") performance.mark("render");
  const [page, setPage] = useState<Page & { request?: number }>();
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(true);
  const [offset, setOffset] = useState(0);
  const [sort, setSort] = useState("relevance");
  const [filter, setFilter] = useState(["", "", ""]);
  const [shown, show] = useState(
    () => localStorage.getItem("preview") !== "off",
  );
  const [large, enlarge] = useState(false);
  const [menu, actions] = useState<{
    x: number;
    y: number;
    id: number;
    selection: string;
  }>();
  const dialog = useRef<HTMLDialogElement>(null);
  const popup = useRef<HTMLDialogElement>(null);
  const [selected, select] = useState(0);
  // A burst can contain several key events before React commits a frame.
  // Keep the logical cursor synchronous with clicks and keyboard movement.
  const cursor = useRef(0);
  useLayoutEffect(() => {
    cursor.current = selected;
  }, [page, selected]);
  const [retrying, retry] = useState<number>();
  const [copied, setCopied] = useState(false);
  const list = useRef<ListHandle>(null);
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
    const trigger = document.querySelector<HTMLElement>(
      ".filters [aria-expanded=true]",
    );
    if (panel === "advanced")
      document
        .querySelector<HTMLElement>(".advanced input,.advanced select")
        ?.focus();
    const close = (e: KeyboardEvent) => {
      if (e.isComposing || e.keyCode === 229) return;
      if (e.key === "Escape") {
        e.stopPropagation();
        expand("");
      }
    };
    document.addEventListener("keydown", close);
    return () => {
      document.removeEventListener("keydown", close);
      if (document.activeElement === document.body) trigger?.focus();
    };
  }, [panel]);
  const current = page?.rows[selected];
  const navigation = useMemo<{ part?: number }>(
    () => ({}),
    [current?.id, query, scope],
  );
  const present = !!current && (shown || large);
  useEffect(() => {
    if (!present) return;
    return () => closePreview(nextRequest(), true);
  }, [present]);
  useLayoutEffect(() => {
    if (!current) {
      enlarge(false);
      actions(undefined);
      return;
    }
    if (large && !dialog.current?.open) {
      dialog.current?.showModal?.();
      dialog.current?.querySelector<HTMLElement>("aside")?.focus();
    }
    if (menu && menu.id !== current.id) actions(undefined);
    else if (menu && !popup.current?.open) popup.current?.showModal?.();
  }, [large, menu, current]);
  useEffect(() => {
    if (!large && !menu) return;
    const target = menu ? popup.current : dialog.current;
    const escape = (e: KeyboardEvent) => {
      if (e.isComposing || e.keyCode === 229) return;
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        target?.close?.();
        if (menu) actions(undefined);
        else {
          enlarge(false);
          list.current?.focus();
        }
      } else if (
        (e.ctrlKey || e.metaKey) &&
        ["k", "f"].includes(e.key.toLowerCase())
      ) {
        popup.current?.close();
        dialog.current?.close();
        actions(undefined);
        enlarge(false);
      }
    };
    window.addEventListener("keydown", escape, true);
    return () => {
      window.removeEventListener("keydown", escape, true);
      if (
        document.activeElement === document.body &&
        target &&
        !target.isConnected
      )
        list.current?.focus();
    };
  }, [large, menu]);
  const match = useMemo(() => pattern(page?.terms ?? []), [page?.terms]);
  const displayed = useRef("");
  const [overrides, setOverrides] = useState<{
    text: string;
    choices: Choices;
  }>();
  const choices = overrides?.text === text ? overrides.choices : undefined;
  const reference = useRef<number | undefined>(undefined);
  const [clock, tick] = useState(0);
  const resetClock = useCallback(() => {
    reference.current = undefined;
    tick((n) => n + 1);
  }, []);
  useDateBoundary(busy ? undefined : page?.interpretation, resetClock);
  const opening = useRef(initialReference);
  useEffect(() => {
    reference.current = opening.current;
    opening.current = undefined;
    setOverrides(undefined);
  }, [text]);
  const lastInput = useRef(-Infinity);
  const receive = useLatestCallback(
    (result: Page & { request?: number }, key: string, refresh: boolean) => {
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
      if (!refresh) list.current?.reset();
      else if (next !== selected) list.current?.reveal(Math.max(0, next));
      reference.current = result.interpretation?.reference;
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
    if (hidden) return;
    const key = JSON.stringify([
      query,
      scope,
      sort,
      offset,
      smart,
      semantic,
      visual,
      seed?.id,
    ]);
    const refresh = displayed.current === key;
    if ((semantic || visual) && !seed && !text.trim()) {
      setPage(undefined);
      setError("");
      setBusy(false);
      displayed.current = "";
      return;
    }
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
    const timer = setTimeout(
      () => {
        active = true;
        if (import.meta.env.MODE === "probe") performance.mark("dispatch");
        const dates =
          reference.current !== undefined || choices
            ? { dates: { reference: reference.current, ...choices } }
            : {};
        invoke<Page>("search", {
          query: {
            text: query,
            scope,
            sort,
            offset,
            request,
            ...(smart ? { smart: true } : {}),
            ...(semantic ? { semantic: true } : {}),
            ...(visual ? { visual: true, similar: seed?.id } : {}),
            ...dates,
          },
        })
          .then((result) => {
            active = false;
            if (stale) return;
            if (import.meta.env.MODE === "probe") performance.mark("reply");
            receive(
              visual || smart ? { ...result, request } : result,
              key,
              refresh,
            );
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
      },
      (semantic || visual || (smart && inference && text.trim())) && !refresh
        ? 160
        : delay,
    );
    return () => {
      stale = true;
      clearTimeout(timer);
      if (active) void invoke("cancel_search", { request }).catch(() => {});
    };
  }, [
    hidden,
    query,
    scope,
    sort,
    offset,
    revision,
    suggest,
    choices,
    clock,
    text,
    smart,
    inference,
    semantic,
    visual,
    seed,
  ]);
  useEffect(() => {
    setOffset(0);
  }, [text, category, smart, semantic, visual, seed]);
  const searchColor = useLatestCallback((color: string) =>
    change({ ...advanced, color, dominant: false }, filter),
  );
  const action = useLatestCallback(async (action: string, hit?: Hit) => {
    if (!hit || busy) return;
    try {
      if (action === "visual") {
        enlarge(false);
        setSort("relevance");
        change({ ...advanced, scope: "all" }, filter);
        similar(hit);
        return;
      }
      if (action === "folder" || action === "extension") {
        change(initial, ["", "", ""]);
        enlarge(false);
        searchFor(
          action === "folder"
            ? 'path:"' +
                hit.parent.replaceAll("\\", "/").replaceAll('"', '\\"') +
                '"'
            : "ext:" + hit.name.split(".").pop(),
        );
        return;
      }
      if (action === "similar" || action === "hex") {
        const color = hit.image?.palette[0];
        if (!color) return;
        const hex = "#" + color.rgb.toString(16).padStart(6, "0").toUpperCase();
        if (action === "hex") await navigator.clipboard.writeText(hex);
        else {
          enlarge(false);
          searchColor(hex);
        }
        return;
      }
      if (action === "ocr") {
        await invoke("copy_recognized", { id: hit.id });
        return;
      }
      if (action === "selected") {
        await navigator.clipboard.writeText(
          menu?.selection || window.getSelection()?.toString() || "",
        );
        return;
      }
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
      if (action.startsWith("copy")) {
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
  const context = useLatestCallback((i: number, x: number, y: number) => {
    if (!page || busy) return;
    choose(i);
    actions({
      x,
      y,
      id: page.rows[i].id,
      selection: window.getSelection()?.toString() ?? "",
    });
  });
  const toggle = useLatestCallback(() => {
    enlarge(!large);
    if (large) {
      dialog.current?.close?.();
      list.current?.focus();
    }
  });
  const key = useLatestCallback((e: KeyboardEvent) => {
    if (
      menu ||
      panel ||
      e.keyCode === 229 ||
      (e.target instanceof HTMLInputElement && !e.target.closest(".search")) ||
      e.ctrlKey ||
      e.metaKey ||
      e.altKey ||
      (e.shiftKey && e.key !== "F10") ||
      (e.target instanceof HTMLElement &&
        e.target.closest(
          "summary,textarea,audio,video,.passages,.checker,[role=separator],[contenteditable=true]",
        )) ||
      window.getSelection()?.toString() ||
      e.defaultPrevented ||
      e.isComposing ||
      !page?.rows.length ||
      busy ||
      e.target instanceof HTMLSelectElement ||
      e.target instanceof HTMLButtonElement
    )
      return;
    if (e.key === " " && !(e.target instanceof HTMLInputElement)) {
      e.preventDefault();
      if (!e.repeat) toggle();
      return;
    }
    if ((e.key === "F10" && e.shiftKey) || e.key === "ContextMenu") {
      e.preventDefault();
      context(cursor.current, innerWidth / 2, innerHeight / 3);
      return;
    }
    if ((large && e.key === "ArrowRight") || (large && e.key === "ArrowLeft")) {
      e.preventDefault();
      choose(
        Math.min(
          page.rows.length - 1,
          Math.max(0, cursor.current + (e.key === "ArrowRight" ? 1 : -1)),
        ),
      );
      list.current?.reveal(cursor.current);
      return;
    }
    if (
      e.target instanceof HTMLElement &&
      e.target.classList.contains("list") &&
      ["Home", "End"].includes(e.key)
    ) {
      e.preventDefault();
      choose(e.key === "Home" ? 0 : page.rows.length - 1);
      list.current?.reveal(cursor.current);
    }
    if (e.key === "Enter" && !e.repeat)
      void action("open", page.rows[cursor.current]);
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
      list.current?.reveal(i);
    }
  });
  useEffect(() => {
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, []);
  const inspect = current && (
    <Inspector
      searchColor={searchColor}
      current={current}
      platform={platform}
      copied={copied}
      retrying={retrying === current.id}
      action={action}
      large={large}
      toggle={toggle}
      more={(x, y) => context(selected, x, y)}
    >
      {!hidden && !busy && (
        <Preview
          key={JSON.stringify([current.id, query, scope, semantic, smart])}
          hit={current}
          navigation={navigation}
          large={large}
          revision={String(previewRevision ?? revision)}
          match={match}
          term={page?.terms[0]}
        />
      )}
    </Inspector>
  );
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
          <Icon name="filter" />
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
          disabled={(semantic || visual) && sort === "relevance"}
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
      {visual && (seed || visualState !== "Ready") && (
        <div className="visual-ref">
          {seed && (
            <button
              onClick={() => similar()}
              aria-label="Clear reference image"
            >
              Similar to {seed.name} ×
            </button>
          )}
          {visualState !== "Ready" && (
            <span role="status">
              {visualState === "Unavailable"
                ? "Model unavailable. Check the installation and resume in Settings."
                : visualState === "Paused"
                  ? "Visual indexing paused"
                  : "Indexing images…"}
            </span>
          )}
        </div>
      )}
      {!busy && (
        <DateChips
          key={text}
          chips={error ? [] : (page?.interpretation?.chips ?? [])}
          choices={choices}
          error={!!error && !!text}
          change={(v) => {
            setOffset(0);
            setOverrides(v ? { text, choices: v } : undefined);
          }}
        />
      )}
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
          <div className="count">
            <span role="status" aria-busy={busy}>
              {busy
                ? "Searching…"
                : page && (
                    <>
                      {page.rows.length ? offset + 1 + "–" : ""}
                      {offset + page.rows.length}
                      {page.more ? " +" : ""} results ·{" "}
                      <span aria-hidden="true">{page.ms.toFixed(1)} ms</span>
                    </>
                  )}
            </span>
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
            <button
              aria-label={shown ? "Hide preview" : "Show preview"}
              aria-expanded={shown}
              title={shown ? "Hide preview" : "Show preview"}
              onClick={() => {
                localStorage.setItem("preview", shown ? "off" : "on");
                show(!shown);
              }}
            >
              <Icon name="panel" />
            </button>
          </div>
          {smart && (page?.notes?.length || indexing) && !error ? (
            <div className="smart-notes" role="status">
              {page?.notes?.join(" ")}{" "}
              {indexing && "Indexing is still in progress."}
            </div>
          ) : null}
          {!busy && !page?.rows.length && !error && (
            <p className="empty" role="status">
              <Icon name={visual ? "image" : "search"} />
              {visual
                ? seed || text.trim()
                  ? "No matching images yet. Check filters and indexing progress in Settings."
                  : "Describe a scene in English. Try a blue dashboard or a mountain."
                : semantic
                  ? text.trim()
                    ? "No related indexed passages found. Check the filters or indexing progress in Settings."
                    : "Describe a topic in English. Try getting my money back to find refund policies."
                  : "No matching files. Try another term or filter."}
            </p>
          )}
          <VirtualList
            ref={list}
            look={look}
            rows={page?.rows}
            request={!hidden && (visual || smart) ? page?.request : undefined}
            selected={selected}
            match={match}
            choose={choose}
            context={context}
            action={action}
          />
        </div>
        {present &&
          (large ? (
            <dialog
              className="quick-look"
              ref={dialog}
              aria-label="Enlarged preview"
              onCancel={toggle}
              onClick={(e) => {
                if (e.target === e.currentTarget) toggle();
              }}
            >
              {inspect}
            </dialog>
          ) : (
            <>
              <Divider />
              {inspect}
            </>
          ))}
        {menu && current && (
          <dialog
            ref={popup}
            className="file-menu"
            aria-label="Quick actions"
            style={{
              left: Math.max(0, Math.min(innerWidth - 236, menu.x)),
              top: Math.max(0, Math.min(innerHeight - 460, menu.y)),
            }}
            onCancel={() => actions(undefined)}
            onClick={(e) => {
              if (e.target === e.currentTarget) actions(undefined);
            }}
          >
            <button
              onClick={() => {
                actions(undefined);
                toggle();
              }}
            >
              {large ? "Close preview" : "Enlarge preview"}
            </button>
            <Toolbar
              current={current}
              platform={platform}
              copied={copied}
              menu
              selection={!!menu.selection}
              action={(name, hit) => {
                popup.current?.close?.();
                actions(undefined);
                return action(name, hit);
              }}
            />
          </dialog>
        )}
      </section>
    </>
  );
});

type Action = (action: string, hit: Hit) => Promise<void>;
const format = (h: Hit) =>
  /\.(pdf|docx|xlsx|pptx)$/i.exec(h.name)?.[1].toUpperCase();
function canReindex(hit: Hit) {
  return (
    !["Protected", "Input too large"].includes(hit.status) &&
    !(
      (format(hit) || hit.category === "image") &&
      hit.status === "Metadata only"
    )
  );
}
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
// Only the visible row range changes while scrolling. Keep this state out of
// the search coordinator so scrolling never rebuilds the selected preview.
type ListHandle = {
  focus(): void;
  reset(): void;
  reveal(i: number): void;
};
const noRows: Hit[] = [];
const VirtualList = memo(function VirtualList({
  ref,
  rows = noRows,
  look,
  selected,
  request,
  match,
  choose,
  context,
  action,
}: {
  ref: Ref<ListHandle>;
  look: Look;
  rows?: Hit[];
  selected: number;
  request?: number;
  match: RegExp | null;
  choose: (i: number) => void;
  context: (i: number, x: number, y: number) => void;
  action: Action;
}) {
  if (import.meta.env.MODE === "probe") performance.mark("listRender");
  // Honor nonstandard WebView default font sizes as well as the app scale.
  const [base] = useState(
    () => parseFloat(getComputedStyle(document.documentElement).fontSize) || 16,
  );
  const rowHeight = Math.ceil(((look.compact ? 62 : 76) * base) / 16);
  const [start, setStart] = useState(0);
  const viewport = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = viewport.current!;
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(() =>
      setStart(windowStart(el, rowHeight)),
    );
    observer.observe(el);
    return () => observer.disconnect();
  }, [rowHeight]);
  const active =
    selected >= start && selected < start + 24 && rows[selected]
      ? "file" + selected
      : undefined;
  // Arrow navigation keeps the caret in search. Expose the same current
  // option there until a completion list takes ownership or focus moves.
  useLayoutEffect(() => {
    const field = document.activeElement;
    if (
      !active ||
      !(field instanceof HTMLInputElement) ||
      !field.closest(".search") ||
      document.getElementById("completions")
    )
      return;
    field.setAttribute("aria-controls", "result-list");
    field.setAttribute("aria-activedescendant", active);
    function clear() {
      if (field?.getAttribute("aria-controls") === "result-list") {
        field.removeAttribute("aria-controls");
        field.removeAttribute("aria-activedescendant");
      }
    }
    field.addEventListener("blur", clear);
    return () => {
      field.removeEventListener("blur", clear);
      clear();
    };
  }, [active, rows]);
  useImperativeHandle(
    ref,
    () => ({
      focus() {
        viewport.current?.focus();
      },
      reset() {
        setStart(0);
        if (viewport.current) viewport.current.scrollTop = 0;
      },
      reveal(i) {
        const el = viewport.current;
        if (!el) return;
        const top = i * rowHeight;
        if (top < el.scrollTop) el.scrollTop = top;
        else if (top + rowHeight > el.scrollTop + el.clientHeight)
          el.scrollTop = top + rowHeight - el.clientHeight;
        setStart(windowStart(el, rowHeight));
      },
    }),
    [rowHeight],
  );
  return (
    <div
      ref={viewport}
      className="list"
      id="result-list"
      style={{ maxHeight: 23 * rowHeight }}
      tabIndex={0}
      role="listbox"
      aria-activedescendant={active}
      aria-label="Search results"
      onScroll={(e) => {
        const next = windowStart(e.currentTarget, rowHeight);
        if (next !== start) setStart(next);
      }}
    >
      <div style={{ height: rows.length * rowHeight }}>
        {rows.slice(start, start + 24).map((h, k) => (
          <Row
            key={h.id}
            look={look}
            rowHeight={rowHeight}
            size={rows.length}
            h={h}
            request={request}
            i={start + k}
            selected={start + k === selected}
            match={match}
            choose={choose}
            context={context}
            action={action}
          />
        ))}
      </div>
    </div>
  );
});

const Row = memo(function Row({
  look,
  rowHeight,
  size,
  h,
  request,
  i,
  selected,
  match,
  choose,
  context,
  action,
}: {
  look: Look;
  rowHeight: number;
  size: number;
  h: Hit;
  request?: number;
  i: number;
  selected: boolean;
  match: RegExp | null;
  choose: (i: number) => void;
  context: (i: number, x: number, y: number) => void;
  action: Action;
}) {
  return (
    <div
      id={"file" + i}
      role="option"
      aria-selected={selected}
      aria-posinset={i + 1}
      aria-setsize={size}
      style={{ top: i * rowHeight, height: rowHeight }}
      onContextMenu={(e) => {
        e.preventDefault();
        context(i, e.clientX, e.clientY);
      }}
      onClick={(e) => {
        choose(i);
        e.currentTarget.closest<HTMLElement>(".list")?.focus();
      }}
      onDoubleClick={() => void action("open", h)}
    >
      {request && h.visualJob ? (
        <VisualThumbnail
          key={h.visualJob}
          id={h.id}
          job={h.visualJob}
          request={request}
        />
      ) : (
        <FileIcon hit={h} />
      )}
      <div>
        <strong dir="auto" title={h.name}>
          {highlight(h.name, match)}
        </strong>
        {look.paths && (
          <small dir="auto" title={h.parent}>
            {highlight(h.parent, match)}
          </small>
        )}
        {look.excerpts && (
          <>
            {h.evidence?.length && !h.snippet ? (
              <small className="visual-score">{h.evidence.join(" · ")}</small>
            ) : request && h.similarity !== undefined ? (
              <small className="visual-score">
                Visual match · {h.similarity.toFixed(2)} cosine similarity
              </small>
            ) : (
              h.image && !h.snippet && <ImageLine p={h.image} />
            )}
            {h.snippet && (
              <small>
                {h.similarity !== undefined && <b>Semantic · </b>}
                {h.evidence?.length ? (
                  <b className="visual-score">{h.evidence.join(" · ")} · </b>
                ) : (
                  h.ocrMatch && <b>OCR · </b>
                )}
                {(h.location || h.page) && (
                  <b>{h.location ?? pageLabel(h)} · </b>
                )}
                {excerpt(h, match)}
              </small>
            )}
            {format(h) &&
              !h.snippet &&
              !h.evidence &&
              h.similarity === undefined &&
              h.status !== "Indexed" && <small>{h.status}</small>}
          </>
        )}
      </div>
      <div hidden={!look.details}>
        <small>{bytes(h.size)}</small>
        <small>{date(h.modified)}</small>
      </div>
    </div>
  );
});
const Inspector = memo(function Inspector({
  children,
  large,
  toggle,
  more,
  current,
  searchColor,
  platform,
  copied,
  retrying,
  action,
}: {
  children: React.ReactNode;
  large: boolean;
  toggle: () => void;
  more: (x: number, y: number) => void;
  current: Hit;
  searchColor: (hex: string) => void;
  platform?: string;
  copied: boolean;
  retrying: boolean;
  action: Action;
}) {
  return (
    <aside
      tabIndex={-1}
      className={format(current) ? "inspector pdf-details" : "inspector"}
    >
      <section className="detail-title">
        <FileIcon hit={current} />
        <h3>{current.name}</h3>
        <button
          title={large ? "Close preview" : "Enlarge preview (Space)"}
          aria-label={large ? "Close preview" : "Enlarge preview"}
          onClick={toggle}
        >
          <Icon name={large ? "close" : "expand"} />
        </button>
      </section>
      {children}
      <section className="action-bar" role="group" aria-label="File actions">
        <Toolbar
          current={current}
          action={action}
          platform={platform}
          copied={copied}
        />
        <button
          title="Quick actions"
          aria-label="Quick actions"
          onMouseDown={(e) => e.preventDefault()}
          onClick={(e) => {
            const b = e.currentTarget.getBoundingClientRect();
            more(b.left, b.bottom);
          }}
        >
          <Icon name="more" />
        </button>
      </section>
      {current.evidence && (
        <details className="semantic-explanation smart-reasons">
          <summary>Why this result?</summary>
          <strong>{current.evidence.join(" · ")}</strong>
          {current.snippet && <p>{excerpt(current, null)}</p>}
          {current.evidence.includes("Visual match") && (
            <p>Similar appearance to the scene you described.</p>
          )}
          {current.evidence.includes("Similar meaning") && (
            <p>
              A passage relates to your description, even if the wording
              differs.
            </p>
          )}
        </details>
      )}
      {current.visualJob !== undefined && (
        <div className="semantic-explanation">
          {current.similarity !== undefined && (
            <p>
              <strong>
                Visual match · {current.similarity.toFixed(2)} cosine similarity
              </strong>
              <br />
              Based on image appearance. Higher scores mean closer matches.
            </p>
          )}
          <button onClick={() => void action("visual", current)}>
            Find similar images
          </button>
        </div>
      )}
      {current.visualJob === undefined && current.similarity !== undefined && (
        <div className="semantic-explanation">
          <strong>
            Related passage · {current.similarity.toFixed(2)} cosine similarity
          </strong>
          <small>
            Closest indexed passage in this file by meaning. Words may differ.
          </small>
          <p>{excerpt(current, null)}</p>
        </div>
      )}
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
        <div
          className={label === "Full path" ? "datum path" : "datum"}
          key={label}
        >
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
      {current.category === "image" && current.status !== "Indexed" && (
        <p>
          {imageReasons[current.status] ?? "Image details are unavailable."}
        </p>
      )}
      {canReindex(current) && (
        <button
          disabled={retrying}
          onClick={() => void action("retry", current)}
        >
          {retrying
            ? "Indexing…"
            : "Reindex " +
              (format(current) ??
                (current.category === "image" ? "image" : "file"))}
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

function Toolbar({
  current,
  action,
  copied,
  platform,
  menu,
  selection,
}: {
  current: Hit;
  action: Action;
  copied: boolean;
  platform?: string;
  menu?: boolean;
  selection?: boolean;
}) {
  return (
    <>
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
        [
          "copy",
          copied ? "check" : "copy",
          copied ? "Copied" : "Copy file path",
        ],
        ...(menu
          ? [
              ["copyName", "", "Copy filename"],
              ["copyParent", "", "Copy parent path"],
              ["folder", "", "Search in folder"],
              ...(/\.[\p{L}\d]+$/u.test(current.name)
                ? [["extension", "", "Find same extension"]]
                : []),
              ...(selection ? [["selected", "", "Copy selected text"]] : []),
              ...(current.visualJob
                ? [["visual", "", "Find similar images"]]
                : []),
              ...(current.image?.palette.length
                ? [
                    ["similar", "", "Find similar colors"],
                    ["hex", "", "Copy dominant color"],
                  ]
                : []),
              ...(["Recognized", "Partial", "Truncated"].includes(
                current.ocr ?? "",
              )
                ? [["ocr", "", "Copy recognized text"]]
                : []),
              ...(canReindex(current) ? [["retry", "", "Reindex file"]] : []),
            ]
          : []),
      ].map(([name, icon, label]) => (
        <button
          key={name}
          aria-label={label}
          title={label}
          className={name === "open" ? "primary" : undefined}
          onClick={() => void action(name, current)}
        >
          {icon && <Icon name={icon} />}
          {menu || name === "open" ? (
            label
          ) : (
            <span className="sr-action">{label}</span>
          )}
        </button>
      ))}
    </>
  );
}

function Divider() {
  const [width, resize] = useState(() =>
    Math.min(
      720,
      Math.max(264, Number(localStorage.getItem("previewWidth")) || 360),
    ),
  );
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    ref.current?.parentElement?.style.setProperty("--preview", width + "px");
  }, [width]);
  function adjust(w: number) {
    const next = Math.max(264, Math.min(720, Math.round(w)));
    resize(next);
  }
  return (
    <div
      ref={ref}
      className="divider"
      role="separator"
      aria-label="Preview width"
      aria-orientation="vertical"
      aria-valuemin={264}
      aria-valuemax={720}
      aria-valuenow={width}
      tabIndex={0}
      onKeyDown={(e) => {
        if (["ArrowLeft", "ArrowRight"].includes(e.key)) {
          e.preventDefault();
          const next = width + (e.key === "ArrowLeft" ? 24 : -24);
          adjust(next);
          localStorage.setItem(
            "previewWidth",
            String(Math.min(720, Math.max(264, next))),
          );
        }
      }}
      onBlur={() => localStorage.setItem("previewWidth", String(width))}
      onPointerDown={(e) => e.currentTarget.setPointerCapture(e.pointerId)}
      onPointerMove={(e) => {
        if (e.currentTarget.hasPointerCapture(e.pointerId))
          adjust(
            e.currentTarget.parentElement!.getBoundingClientRect().right -
              e.clientX,
          );
      }}
      onLostPointerCapture={() =>
        localStorage.setItem("previewWidth", String(width))
      }
    />
  );
}
