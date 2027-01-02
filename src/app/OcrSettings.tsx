import { consent } from "./Privacy";
import { useState } from "react";
import type { Snapshot } from "../services";

export function OcrSettings({
  state,
  send,
  busy,
}: {
  state: Snapshot;
  send: (args: Record<string, unknown>) => void;
  busy: boolean;
}) {
  const o = state.ocr!;
  const [error, show] = useState("");
  const folders = state.locations.filter((l) => l.enabled);
  const paused = ["Paused", "Cancelled", "Unavailable"].includes(o.state);
  return (
    <section className="ocr-settings" aria-labelledby="ocr-title">
      <h3 id="ocr-title">Offline text recognition (OCR)</h3>
      <p>
        English ·{" "}
        <span role="status">
          {o.enabled
            ? o.state === "Ready"
              ? "Ready · model on demand"
              : o.state
            : "Off"}
        </span>
        {o.enabled &&
          " · " + o.completed + " completed · " + o.pending + " pending"}
        {o.discovering && " · Checking files…"}
      </p>
      <p>
        Recognized text is stored in your local index. Screenshots may contain
        passwords, messages or other sensitive details. Turning OCR off removes
        recognized text from search.
      </p>
      {!state.cap && (
        <p>Save a text indexing limit above zero before enabling OCR.</p>
      )}
      {!folders.length && <p>Add or enable a location first.</p>}
      {o.enabled && (
        <div className="buttons">
          <button
            disabled={busy}
            onClick={() => send({ action: paused ? "Resume" : "Pause" })}
          >
            {paused ? "Resume OCR" : "Pause OCR"}
          </button>
          {o.state !== "Cancelled" && (
            <button disabled={busy} onClick={() => send({ action: "Cancel" })}>
              Cancel OCR
            </button>
          )}
          <button
            className="danger"
            disabled={busy}
            onClick={() => {
              if (
                consent("Remove recognized text and vectors derived from it?")
              )
                send({ action: "Disable" });
            }}
          >
            Disable and remove OCR text
          </button>
        </div>
      )}
      <form
        key={JSON.stringify([o.roots, o.raster, o.scans, o.enabled])}
        onSubmit={(e) => {
          e.preventDefault();
          const data = new FormData(e.currentTarget);
          const roots = data.getAll("root").map(Number);
          const raster = data.has("raster"),
            scans = data.has("scans");
          if (!roots.length || !(raster || scans)) {
            show("Choose at least one file type and one indexed location.");
            return;
          }
          show("");
          if (
            !o.enabled ||
            (!o.roots.some((id) => !roots.includes(id)) &&
              (!o.raster || raster) &&
              (!o.scans || scans)) ||
            consent("Remove recognized text and vectors that lose permission?")
          )
            send({ action: "Enable", roots, raster, scans });
        }}
      >
        <fieldset disabled={busy || !state.cap || !folders.length}>
          <legend>Recognize text in</legend>
          <label>
            <input name="raster" type="checkbox" defaultChecked={o.raster} />
            Screenshots and images
          </label>
          <label>
            <input name="scans" type="checkbox" defaultChecked={o.scans} />
            Scanned PDF pages
          </label>
        </fieldset>
        <fieldset disabled={busy || !state.cap}>
          <legend>Eligible indexed locations</legend>
          {folders.map((l) => (
            <label key={l.id}>
              <input
                type="checkbox"
                name="root"
                value={l.id}
                defaultChecked={o.roots.includes(l.id)}
              />
              {l.root}
            </label>
          ))}
        </fieldset>
        {error && <p role="alert">{error}</p>}
        <button
          className="primary"
          disabled={busy || !state.cap || !folders.length}
        >
          {o.enabled ? "Save OCR choices" : "Enable OCR and index text"}
        </button>
      </form>
    </section>
  );
}
