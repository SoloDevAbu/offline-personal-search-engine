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
const colors = {
  red: "#ff0000",
  orange: "#ff8800",
  yellow: "#ffff00",
  green: "#00ff00",
  blue: "#0000ff",
  purple: "#800080",
  pink: "#ffa0c0",
  black: "#000000",
  gray: "#808080",
  white: "#ffffff",
};
const attributes = {
  orientation: ["landscape", "portrait", "square"],
  ratio: ["1:1", "3:2", "4:3", "16:9", "2:3", "3:4", "9:16"],
  transparent: ["true", "false"],
  animated: ["true", "false"],
  brightness: ["dark", "light"],
  grayscale: ["true", "false"],
};
const visual = [
  "width",
  "height",
  "orientation",
  "ratio",
  "transparent",
  "animated",
  "brightness",
  "grayscale",
] as const;
export const initial = {
  color: "",
  dominant: false,
  tolerance: "12",
  width: "",
  height: "",
  orientation: "",
  ratio: "",
  transparent: "",
  animated: "",
  brightness: "",
  grayscale: "",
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
  ocr: "Recognized text (OCR)",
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
    a.color &&
      (a.dominant ? "dominant:" : "color:") + a.color + "~" + a.tolerance,
    ...visual.map((k) => a[k] && k + ":" + a[k]),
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
  if (f.color)
    add((f.dominant ? "Dominant " : "Color ") + f.color + " ±" + f.tolerance, {
      color: "",
    });
  for (const k of visual) if (f[k]) add(k + ": " + f[k], { [k]: "" });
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
    <div className="chips" role="group" aria-label="Active filters">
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
  const field = (key: Exclude<keyof Filters, "dominant">) => ({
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
          <option value="taken">Taken</option>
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
      <details
        className="visual"
        open={!!value.color || visual.some((k) => value[k])}
      >
        <summary>Image colors and dimensions</summary>
        <div className="swatches">
          {Object.entries(colors).map(([name, hex]) => (
            <button
              type="button"
              key={hex}
              aria-label={"Choose " + name}
              title={name}
              aria-pressed={f.color === hex}
              style={{ backgroundColor: hex }}
              onClick={() => set({ ...f, color: hex })}
            />
          ))}
          <input
            type="color"
            aria-label="Pick a custom color"
            value={/^#[0-9a-f]{6}$/i.test(f.color) ? f.color : "#0000ff"}
            onChange={(e) => set({ ...f, color: e.target.value })}
          />
          <button type="button" onClick={() => set({ ...f, color: "" })}>
            Clear color
          </button>
        </div>
        <div className="visual-fields">
          <label>
            Hex color
            <input
              placeholder="#FF5733"
              pattern="#[0-9A-Fa-f]{6}"
              title="Use # followed by six hex digits"
              {...field("color")}
            />
          </label>
          <label>
            Color match
            <select
              value={f.dominant ? "dominant" : "any"}
              onChange={(e) =>
                set({ ...f, dominant: e.target.value === "dominant" })
              }
            >
              <option value="any">Any palette color</option>
              <option value="dominant">Dominant only</option>
            </select>
          </label>
          <label>
            Tolerance · {f.tolerance}
            <input type="range" min="0" max="30" {...field("tolerance")} />
          </label>
          {(["width", "height"] as const).map((k) => (
            <label key={k}>
              {k} (px)
              <input
                {...field(k)}
                placeholder=">=1080"
                pattern="(&gt;=?|&lt;=?)?[0-9]+(\.\.[0-9]+)?"
                title="Use pixels, a comparison or a range"
              />
            </label>
          ))}
          {(Object.keys(attributes) as (keyof typeof attributes)[]).map((k) => (
            <label key={k}>
              {k === "ratio" ? "Aspect ratio" : k}
              <select {...field(k)}>
                <option value="">Any</option>
                {attributes[k].map((v) => (
                  <option key={v}>{v}</option>
                ))}
              </select>
            </label>
          ))}
        </div>
      </details>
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
        Choose a field with name:, content:, ocr: or path:. Explicit fields
        override the scope. Visual filters narrow the whole expression.
      </p>
      <code>
        name:"annual report" path:Projects type:document size:1MB..50MB
      </code>
      <p>
        Use modified: or created: with today, yesterday, week, month or calendar
        dates. Use &lt;, &lt;=, &gt;, &gt;= or .. for ranges.
      </p>
      <p>
        Smart combines names, folders and indexed text with the optional local
        indexes you enable. Try “PDF about distributed systems” or “screenshot
        of a dark editor”. Inferred filters can be removed. Use Search literally
        to skip interpretation. Quotes, Boolean expressions, explicit text
        fields and custom sorting keep keyword behavior.
      </p>
      <p>
        Choose Semantic after enabling folders in Settings. Use one English
        description and metadata filters with Everything and relevance. Quote
        names of dates to keep them in the description. Use Keywords for Boolean
        text or an explicit content scope.
      </p>
      <code>employee compensation ext:pdf from last month</code>
      <p>
        Enable Visual in Settings to search images by appearance. A word like
        blue describes the scene. Use color:blue for a required palette match.
        Choose Find similar images to search using an indexed image.
      </p>
      <code>blue dashboard ext:png modified last week</code>
      <code>presentations edited last Tuesday</code>
      <code>(invoice OR receipt) from last week</code>
      <code>PDFs created yesterday after 5 PM</code>
      <p>
        Dates use local time. Last week is the previous Monday through Sunday.
        Last 7 days includes today. Last 24 hours counts back from the search.
        Try photos taken yesterday for capture dates, which have day precision.
        Select a date chip to adjust it or quote "last week" to find those
        words.
      </p>
      <code>ocr:"payment successful" color:blue</code>
      <p>Enable offline OCR in Settings to search recognized English text.</p>
      <code>color:blue,green orientation:portrait taken:month</code>
      <p>
        Use dominant: for the largest color. Add ~0 for exact hex or ~1 through
        ~30 for wider matches. Dimensions use display orientation.
      </p>
      <code>dominant:#FF5733~8 width:&gt;=1920 ratio:16:9</code>
      <code>modified:2026-12-01..2026-12-15</code>
    </section>
  );
}
