import { useState } from "react";
import { defaults, type Look } from "../services/look";

export function Appearance({
  look,
  save,
  theme,
  change,
  available,
  visual,
  busy,
}: {
  look: Look;
  save: (x: Look) => void;
  theme: string;
  change: (theme?: string, mode?: string) => void;
  available: boolean;
  visual: boolean;
  busy: boolean;
}) {
  const [mode, setMode] = useState(
    () => localStorage.getItem("searchMode") || "keyword",
  );
  const [preview, panel] = useState(
    () => localStorage.getItem("preview") !== "off",
  );
  const [width, size] = useState(
    () => Number(localStorage.getItem("previewWidth")) || 360,
  );
  function choose(value: string) {
    localStorage.setItem("searchMode", value);
    setMode(value);
    change(undefined, value);
  }
  return (
    <>
      <details className="keys">
        <summary>Keyboard shortcuts</summary>
        <p>
          Use Ctrl on Windows and Linux or ⌘ on Mac. Ctrl/⌘ + K or F focuses
          search. ↑ ↓ select suggestions or files. Enter applies or opens.
          Escape dismisses or clears.
        </p>
        <p>
          Tab and Shift + Tab move between controls. In results, Space toggles
          the enlarged preview and Shift + F10 opens actions. Use ← → on the
          divider to resize or in Quick Look to switch files.
        </p>
        <p>
          In floating search, Ctrl/⌘ + Enter reveals a file and Ctrl/⌘ + Shift +
          C copies its path. Configure the global shortcut below.
        </p>
      </details>
      <article className="display">
        <h2>Display &amp; search</h2>
        <div className="choices">
          <label>
            Appearance
            <select
              aria-label="Appearance"
              value={theme}
              disabled={busy}
              onChange={(e) => change(e.target.value)}
            >
              {["Light", "Dark", "System"].map((v) => (
                <option key={v}>{v}</option>
              ))}
            </select>
          </label>
          <label>
            Accent
            <select
              value={look.accent}
              onChange={(e) => save({ ...look, accent: e.target.value })}
            >
              {["Jade", "Blue", "Plum"].map((v) => (
                <option key={v}>{v}</option>
              ))}
            </select>
          </label>
          <label>
            Density
            <select
              name="density"
              value={+look.compact}
              onChange={(e) => save({ ...look, compact: !!+e.target.value })}
            >
              <option value="0">Comfortable</option>
              <option value="1">Compact</option>
            </select>
          </label>
          <label>
            Text size
            <select
              value={look.scale}
              onChange={(e) => save({ ...look, scale: +e.target.value })}
            >
              {[100, 115, 130, 150].map((n) => (
                <option key={n} value={n}>
                  {n}%
                </option>
              ))}
            </select>
          </label>
          {(
            [
              ["contrast", "High contrast"],
              ["reduce", "Reduce motion"],
              ["paths", "Folder paths"],
              ["excerpts", "Match descriptions"],
              ["details", "Size and date"],
            ] as const
          ).map(([key, label]) => (
            <label key={key}>
              {label}
              <input
                type="checkbox"
                checked={look[key]}
                onChange={() => save({ ...look, [key]: !look[key] })}
              />
            </label>
          ))}
          <label>
            Preview panel
            <input
              type="checkbox"
              checked={preview}
              onChange={() => {
                localStorage.setItem("preview", preview ? "off" : "on");
                panel(!preview);
              }}
            />
          </label>
          <label>
            Preview width
            <input
              type="range"
              min="264"
              max="720"
              value={width}
              aria-valuetext={width + " pixels"}
              onChange={(e) => {
                size(+e.target.value);
                localStorage.setItem("previewWidth", e.target.value);
              }}
            />
          </label>
        </div>
        <label>
          Preferred search mode
          <select value={mode} onChange={(e) => choose(e.target.value)}>
            <option value="keyword">Keywords</option>
            <option value="smart">Smart</option>
            <option value="semantic" disabled={!available}>
              Semantic
            </option>
            <option value="visual" disabled={!visual}>
              Visual
            </option>
          </select>
        </label>
        <button
          disabled={busy}
          onClick={() => {
            save(defaults);
            change("System");
            panel(true);
            size(360);
            localStorage.removeItem("preview");
            localStorage.removeItem("previewWidth");
          }}
        >
          Restore appearance defaults
        </button>
      </article>
    </>
  );
}
