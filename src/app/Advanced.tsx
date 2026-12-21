import { createContext, useContext, useState } from "react";
import type { Location } from "../services";
export const Locations = createContext<Location[]>([]);
export const types = [
  "document",
  "image",
  "video",
  "audio",
  "archive",
  "other",
];
export const initial = {
  scope: "all",
  extensions: "",
  types: [] as string[],
  location: "",
  min: "",
  max: "",
  date: "modified",
  from: "",
  to: "",
};
export type Filters = typeof initial;
const scopes: Record<string, string> = {
  all: "Everything",
  name: "Filenames",
  content: "File contents",
  path: "Folder paths",
};

function range(field: string, a: string, b: string) {
  return a || b
    ? field + ":" + (a && b ? a + ".." + b : a ? ">=" + a : "<=" + b)
    : "";
}
export function combine(
  text: string,
  category: string,
  quick: string[],
  a: Filters,
) {
  const parts = [
    ...quick,
    category,
    a.extensions && "ext:" + a.extensions,
    a.types.length ? "type:" + a.types.join(",") : "",
    a.location && "location:" + a.location,
    range("size", a.min, a.max),
    range(a.date, a.from, a.to),
  ];
  const body = text.trim();
  // Keep the expression intact when appending implicit AND restrictions.
  const wrap =
    body && parts.some(Boolean) && /\b(?:AND|NOT|OR)\b|[()"]|-$/.test(body);
  return [wrap ? "(" + text + ")" : text, ...parts].join(" ").trim();
}

export function Chips({
  filters,
  quick,
  change,
  reset,
}: {
  filters: Filters;
  quick: string[];
  change: (next: Filters, quick: string[]) => void;
  reset: () => void;
}) {
  const locations = useContext(Locations);
  const f = filters;
  const items: { label: string; remove: () => void }[] = [];
  const add = (label: string, patch: Partial<Filters>) =>
    items.push({ label, remove: () => change({ ...f, ...patch }, quick) });
  quick.forEach((value, i) => {
    if (value)
      items.push({
        label: value,
        remove: () =>
          change(
            f,
            quick.map((v, k) => (i === k ? "" : v)),
          ),
      });
  });
  if (f.scope !== "all") add(scopes[f.scope], { scope: "all" });
  for (const type of f.types)
    add(type, { types: f.types.filter((x) => x !== type) });
  const ext = f.extensions.split(",").filter(Boolean);
  for (const x of ext)
    add("." + x, { extensions: ext.filter((y) => x !== y).join(",") });
  if (f.location)
    add(
      locations.find((l) => String(l.id) === f.location)?.root ??
        "Removed location",
      { location: "" },
    );
  if (f.min) add("At least " + f.min, { min: "" });
  if (f.max) add("At most " + f.max, { max: "" });
  if (f.from) add(f.date + " from " + f.from, { from: "" });
  if (f.to) add(f.date + " through " + f.to, { to: "" });
  return items.length ? (
    <div className="chips" aria-label="Active filters">
      {items.map(({ label, remove }, i) => (
        <button
          key={i}
          title={label}
          aria-label={"Remove " + label}
          onClick={remove}
        >
          <span>{label}</span> ×
        </button>
      ))}
      <button onClick={reset}>Clear filters</button>
    </div>
  ) : null;
}
export function Advanced({
  value,
  apply,
  cancel,
}: {
  value: Filters;
  apply: (v: Filters) => void;
  cancel: () => void;
}) {
  const locations = useContext(Locations);
  const [f, set] = useState(value);
  const field = (key: keyof Filters) => ({
    value: f[key],
    onChange: (e: React.ChangeEvent<HTMLInputElement | HTMLSelectElement>) =>
      set({ ...f, [key]: e.target.value }),
  });
  return (
    <form
      className="advanced"
      aria-label="Advanced filters"
      onSubmit={(e) => {
        e.preventDefault();
        apply({
          ...f,
          extensions: [
            ...new Set(
              f.extensions
                .toLowerCase()
                .split(",")
                .map((x) => x.trim())
                .filter(Boolean),
            ),
          ].join(","),
        });
      }}
    >
      <label>
        Search in
        <select {...field("scope")}>
          {Object.entries(scopes).map(([key, name]) => (
            <option key={key} value={key}>
              {name}
            </option>
          ))}
        </select>
      </label>
      <label>
        Indexed location
        <select {...field("location")}>
          <option value="">All locations</option>
          {locations
            .filter((l) => l.enabled)
            .map((l) => (
              <option key={l.id} value={l.id}>
                {l.root}
              </option>
            ))}
        </select>
      </label>
      <label>
        Extensions
        <input
          {...field("extensions")}
          placeholder="pdf, txt, md"
          pattern="[a-zA-Z0-9_+\-]+(, *[a-zA-Z0-9_+\-]+)*"
          title="Separate extensions with commas, without dots"
        />
      </label>
      <label>
        Minimum size
        <input
          {...field("min")}
          placeholder="0B"
          pattern="[0-9]+([kKmMgG]?[bB])?"
          title="Whole number with B, KB, MB or GB"
        />
      </label>
      <label>
        Maximum size
        <input
          {...field("max")}
          placeholder="50MB"
          pattern="[0-9]+([kKmMgG]?[bB])?"
          title="Whole number with B, KB, MB or GB"
        />
      </label>
      <label>
        Date field
        <select {...field("date")}>
          <option value="modified">Modified</option>
          <option value="created">Created</option>
        </select>
      </label>
      <label>
        From
        <input type="date" {...field("from")} />
      </label>
      <label>
        Through
        <input type="date" {...field("to")} />
      </label>
      <fieldset>
        <legend>File categories · match any</legend>
        {types.map((t) => (
          <label key={t}>
            <input
              type="checkbox"
              checked={f.types.includes(t)}
              onChange={(e) =>
                set({
                  ...f,
                  types: e.target.checked
                    ? [...f.types, t]
                    : f.types.filter((x) => x !== t),
                })
              }
            />
            {t}
          </label>
        ))}
      </fieldset>
      <div className="buttons">
        <button type="button" onClick={cancel}>
          Cancel
        </button>
        <button className="primary">Apply filters</button>
      </div>
    </form>
  );
}
export function Help() {
  return (
    <section className="syntax" aria-label="Search syntax">
      <strong>Search syntax</strong>
      <p>
        Use quotes for phrases. Spaces mean AND. Group with parentheses, then
        NOT or a leading hyphen, AND, OR in that order.
      </p>
      <code>(invoice OR receipt) -draft ext:pdf,txt</code>
      <p>
        Choose a field with name:, content: or path:. Explicit fields override
        the scope. Visual filters narrow the whole expression.
      </p>
      <code>
        name:"annual report" path:Projects type:document size:1MB..50MB
      </code>
      <p>
        Use modified: or created: with today, yesterday, week, month or calendar
        dates. Use &lt;, &lt;=, &gt;, &gt;= or .. for ranges.
      </p>
      <code>modified:2026-12-01..2026-12-15</code>
    </section>
  );
}
