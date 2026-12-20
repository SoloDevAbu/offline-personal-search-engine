import { memo, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { bytes, date, message, type Page } from "../services";
import { Icon } from "./icons";

function highlight(text: string, terms: string[]) {
  if (import.meta.env.MODE === "probe") performance.mark("highlight");
  const escaped = terms.map((t) => t.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
  return escaped.length
    ? text
        .split(new RegExp("(" + escaped.join("|") + ")", "gi"))
        .map((s, i) => (i % 2 ? <mark key={i}>{s}</mark> : s))
    : text;
}
export const Results = memo(function Results({
  text,
  revision,
  platform,
}: {
  text: string;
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
  const [top, setTop] = useState(0);
  const [copied, setCopied] = useState(false);
  const list = useRef<HTMLDivElement>(null);
  const query = [text, ...filter].join(" ").trim();
  const current = page?.rows[selected];
  useEffect(() => {
    let stale = false;
    setBusy(true);
    setError("");
    const timer = setTimeout(() => {
      if (import.meta.env.MODE === "probe") performance.mark("dispatch");
      invoke<Page>("search", { query: { text: query, sort, offset } })
        .then((result) => {
          if (stale) return;
          if (import.meta.env.MODE === "probe") performance.mark("reply");
          setPage(result);
          setBusy(false);
          select(0);
          setCopied(false);
          setTop(0);
          if (list.current) list.current.scrollTop = 0;
        })
        .catch((e) => {
          if (!stale) {
            setPage(undefined);
            setBusy(false);
            setError(message(e));
          }
        });
    }, 90);
    return () => {
      stale = true;
      clearTimeout(timer);
      void invoke("cancel_search").catch(() => {});
    };
  }, [query, sort, offset, revision]);
  useEffect(() => {
    setOffset(0);
  }, [text]);
  async function action(action: string, hit = current) {
    if (!hit || busy) return;
    try {
      const path = await invoke<string>("file_action", { action, id: hit.id });
      if (action === "copy") {
        await navigator.clipboard.writeText(path);
        setCopied(true);
      }
    } catch (e) {
      setError(
        e instanceof DOMException ? "Clipboard unavailable" : message(e),
      );
    }
  }
  const choose = (i: number) => {
    select(i);
    setCopied(false);
    setError("");
    list.current
      ?.querySelector("#file" + i)
      ?.scrollIntoView?.({ block: "nearest" });
  };
  useEffect(() => {
    function key(e: KeyboardEvent) {
      if (
        !page?.rows.length ||
        busy ||
        e.target instanceof HTMLSelectElement ||
        e.target instanceof HTMLButtonElement
      )
        return;
      if (e.key === "Enter") void action("open");
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        const i = Math.max(
          0,
          Math.min(
            page.rows.length - 1,
            selected + (e.key === "ArrowDown" ? 1 : -1),
          ),
        );
        choose(i);
        if (list.current && !list.current.querySelector("#file" + i))
          list.current.scrollTop = i * 76;
      }
    }
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  });
  const start = Math.max(0, Math.floor(top / 76) - 3);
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
              setFilter(filter.map((v, k) => (i === k ? e.target.value : v)));
              setOffset(0);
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
            onScroll={(e) => setTop(e.currentTarget.scrollTop)}
          >
            <div style={{ height: (page?.rows.length ?? 0) * 76 }}>
              {page?.rows.slice(start, start + 24).map((h, k) => (
                <div
                  id={"file" + (start + k)}
                  role="option"
                  aria-selected={start + k === selected}
                  key={h.id}
                  style={{ top: (start + k) * 76 }}
                  onClick={() => choose(start + k)}
                  onDoubleClick={() => void action("open", h)}
                >
                  <i className={h.category}>
                    <Icon name={h.category} />
                  </i>
                  <div>
                    <strong>{highlight(h.name, page.terms)}</strong>
                    <small>{highlight(h.parent, page.terms)}</small>
                    {h.snippet && (
                      <small>{highlight(h.snippet, page.terms)}</small>
                    )}
                  </div>
                  <div>
                    <small>{bytes(h.size)}</small>
                    <small>{date(h.modified)}</small>
                  </div>
                </div>
              ))}
            </div>
          </div>
        </div>
        {current && (
          <aside className="inspector">
            <i className={current.category}>
              <Icon name={current.category} />
            </i>
            <h3>{current.name}</h3>
            {Object.entries({
              "File type": current.category,
              "Full path": current.path,
              "File size": bytes(current.size),
              Created: date(current.created),
              Modified: date(current.modified),
              "Text extraction": current.status,
            }).map(([label, value]) => (
              <div key={label}>
                <small>{label}</small>
                {value}
              </div>
            ))}
            <button className="primary" onClick={() => void action("open")}>
              <Icon name="open" />
              Open file
            </button>
            <button onClick={() => void action("reveal")}>
              <Icon name="folder" />
              Reveal in{" "}
              {platform === "macos"
                ? "Finder"
                : platform === "windows"
                  ? "Explorer"
                  : "folder"}
            </button>
            <button onClick={() => void action("copy")}>
              <Icon name="copy" />
              {copied ? "Copied" : "Copy file path"}
            </button>
          </aside>
        )}
      </section>
    </>
  );
});
