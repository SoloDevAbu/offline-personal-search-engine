import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { bytes, type Snapshot } from "../services";

export function SemanticSettings({
  state,
  busy,
  send,
}: {
  state: Snapshot;
  busy: boolean;
  send: (request: Record<string, unknown>) => void;
}) {
  const index = state.semantic!;
  const enabled = index.state !== "Off";
  const folders = state.locations.filter((l) => l.enabled);
  const [notice, set] = useState("");
  const [usage, measure] = useState("");
  const paused = ["Paused", "Unavailable"].includes(index.state);
  return (
    <section
      className="semantic-settings"
      aria-labelledby="semantic-title"
    >
      <h3 id="semantic-title">Semantic text search</h3>
      <p role="status">
        English · {index.state}
        {enabled && (
          <>
            {" "}
            · {index.completed} sources indexed · {index.pending} pending ·{" "}
            {index.chunks} passages
            {index.discovering ? " · Checking files…" : ""}
          </>
        )}
      </p>
      <p>
        Find related passages even when the words differ. MiniLM processes
        indexed text on this computer, including permitted OCR text. Its local
        vectors can reveal sensitive information. Indexing uses CPU and extra
        disk space.
      </p>
      {enabled && (
        <>
          <p>
            {bytes(index.chunks * 384)} of vectors plus lookup tables. {usage}
          </p>
          <div className="buttons">
            <button
              disabled={busy}
              onClick={async () => {
                measure("Measuring…");
                try {
                  measure(
                    bytes(await invoke<number>("semantic_bytes")) +
                      " allocated in SQLite.",
                  );
                } catch {
                  measure("Measurement unavailable.");
                }
              }}
            >
              Measure storage
            </button>
            <button
              disabled={busy}
              onClick={() => send({ action: paused ? "Resume" : "Pause" })}
            >
              {paused ? "Resume" : "Pause"} semantic indexing
            </button>
            <button disabled={busy} onClick={() => send({ action: "Rebuild" })}>
              Rebuild vectors
            </button>
            <button disabled={busy} onClick={() => send({ action: "Clear" })}>
              Disable and clear vectors
            </button>
          </div>
          {index.state === "Unavailable" && (
            <p role="alert">
              Indexing stopped. Check the installed model and local storage
              before resuming.
            </p>
          )}
        </>
      )}
      {!state.cap && (
        <p>Save a text indexing limit above zero to enable semantic search.</p>
      )}
      <form
        key={index.roots.join(",")}
        onSubmit={(e) => {
          e.preventDefault();
          const roots = new FormData(e.currentTarget)
            .getAll("root")
            .map(Number);
          if (!roots.length) {
            set("Choose at least one enabled folder.");
            return;
          }
          set("");
          measure("");
          send({ action: "Enable", roots });
        }}
      >
        <fieldset disabled={busy || !state.cap}>
          <legend>Include indexed text from</legend>
          {folders.map((l) => (
            <label key={l.id}>
              <input
                type="checkbox"
                name="root"
                value={l.id}
                defaultChecked={index.roots.includes(l.id)}
              />
              {l.root}
            </label>
          ))}
        </fieldset>
        <p>
          Removing a folder here clears its vectors unless another selected
          location still permits them. Original files and keyword search stay
          available.
        </p>
        {notice && <p role="alert">{notice}</p>}
        <button
          className="primary"
          disabled={busy || !state.cap || !folders.length}
        >
          {enabled ? "Save semantic folders" : "Enable semantic indexing"}
        </button>
      </form>
    </section>
  );
}
