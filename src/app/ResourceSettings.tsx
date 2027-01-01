import { useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { Snapshot, ResourcePreferences } from "../services";

export function ResourceSettings({
  state,
  busy,
  save,
}: {
  state: Snapshot;
  busy: boolean;
  save: (p: ResourcePreferences) => void;
}) {
  // Refresh model residency on entry, never on an interval.
  useEffect(() => {
    if (!document.hidden)
      void invoke("idle_window", { hidden: false }).catch(() => {});
  }, []);
  const r = state.resources!;
  const { mode, automatic, paused } = r;
  const change = (patch: Partial<ResourcePreferences>) =>
    save({ mode, automatic, paused, ...patch });
  const saver = r.effective === "BatterySaver";
  const scans = state.locations.filter((l) =>
    ["Queued", "Indexing"].includes(l.state),
  ).length;
  const jobs =
    (state.semantic?.pending ?? 0) +
    (state.visual?.pending ?? 0) +
    (state.ocr?.pending ?? 0);
  const models = [
    r.text_loaded && "MiniLM",
    r.visual_loaded && "TinyCLIP",
  ].filter(Boolean);
  const pending = state.locations.reduce((sum, l) => sum + (l.pending ?? 0), 0);
  const activity = paused
    ? "Paused"
    : r.active ||
      (scans || pending || (!saver && jobs) || r.waiting
        ? "Pending"
        : saver && jobs
          ? "Deferred"
          : "Idle");
  return (
    <section className="shortcut" aria-label="Background processing">
      <h3>Background processing</h3>
      <div className="buttons">
        <label>
          Resource mode{" "}
          <select
            disabled={busy}
            value={mode}
            onChange={(e) => change({ mode: e.target.value as typeof mode })}
          >
            <option>Balanced</option>
            <option value="BatterySaver">Battery Saver</option>
            <option>Performance</option>
          </select>
        </label>
        <button disabled={busy} onClick={() => change({ paused: !paused })}>
          {paused ? "Resume background indexing" : "Pause background indexing"}
        </button>
      </div>
      <p>
        {saver
          ? "Battery Saver slows scans and live updates. Background OCR and embedding jobs wait until you leave this mode."
          : mode === "Performance"
            ? "Shorter waits between indexing batches. Search keeps priority."
            : "Background work yields to interactive searches."}
      </p>
      <label>
        <input
          type="checkbox"
          disabled={busy}
          checked={automatic}
          onChange={() => change({ automatic: !automatic })}
        />{" "}
        Use Battery Saver on battery power
      </label>
      <small>
        {r.battery == null
          ? "Power source unavailable"
          : r.battery
            ? "On battery"
            : "Connected to power"}
      </small>
      <small>
        <span role="status">{activity}</span> · {scans} scans · {jobs}{" "}
        recognition and embedding jobs · {pending} pending paths
      </small>
      <small>Models in memory · {models.join(", ") || "None"}</small>
    </section>
  );
}
