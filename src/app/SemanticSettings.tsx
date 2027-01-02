import { consent } from "./Privacy";
import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { bytes, type Snapshot } from "../services";

export function SemanticSettings({
  state,
  visual = false,
  busy,
  send,
}: {
  state: Snapshot;
  visual?: boolean;
  busy: boolean;
  send: (request: Record<string, unknown>) => void;
}) {
  const index = visual ? state.visual! : state.semantic!;
  const kind = visual ? "visual" : "semantic";
  const permitted = visual ? state.images : !!state.cap;
  const enabled = index.state !== "Off";
  const folders = state.locations.filter((l) => l.enabled);
  const [notice, set] = useState("");
  const [usage, measure] = useState("");
  const paused = ["Paused", "Unavailable"].includes(index.state);
  return (
    <section className={kind + "-settings"} aria-labelledby={kind + "-title"}>
      <h3 id={kind + "-title"}>
        {visual ? "Visual image search" : "Semantic text search"}
      </h3>
      <p>
        English · <span role="status">{index.state}</span>
        {enabled && (
          <>
            {" "}
            ·{" "}
            {"indexed" in index ? (
              <>
                {index.indexed} images indexed · {index.pending} pending ·{" "}
                {index.failed} unavailable
              </>
            ) : (
              <>
                {index.completed} sources indexed · {index.pending} pending ·{" "}
                {index.chunks} passages
              </>
            )}
            {index.discovering ? " · Checking files…" : ""}
          </>
        )}
      </p>
      <p>
        {"indexed" in index ? (
          <>
            Find images and screenshots by appearance or description. TinyCLIP (
            {bytes(index.model_bytes)} installed) analyzes pixels locally. Its
            vectors may reveal sensitive details. Visual indexing uses CPU and
            disk space and does not enable OCR or text search.
          </>
        ) : (
          <>
            Find related passages even when the words differ. MiniLM processes
            indexed text on this computer, including permitted OCR text. Its
            local vectors can reveal sensitive information. Indexing uses CPU
            and extra disk space.
          </>
        )}
      </p>
      {enabled && (
        <>
          <p>
            {bytes(
              "indexed" in index ? index.indexed * 512 : index.chunks * 384,
            )}{" "}
            of vectors plus lookup tables. {usage}
          </p>
          <div className="buttons">
            <button
              disabled={busy}
              onClick={async () => {
                measure("Measuring…");
                try {
                  measure(
                    bytes(await invoke<number>(kind + "_bytes")) +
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
              {paused ? "Resume" : "Pause"} {kind} indexing
            </button>
            <button
              disabled={busy}
              onClick={() => {
                if (consent("Delete and regenerate " + kind + " vectors?"))
                  send({ action: "Rebuild" });
              }}
            >
              Rebuild {kind} vectors
            </button>
            <button
              className="danger"
              disabled={busy}
              onClick={() => {
                if (
                  consent(
                    "Disable " + kind + " search and delete its local index?",
                  )
                )
                  send({ action: "Clear" });
              }}
            >
              Disable and clear {kind} vectors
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
      {!permitted && (
        <p>
          {visual
            ? "Enable image analysis under Privacy & Index Management first."
            : "Save a text indexing limit above zero to enable semantic search."}
        </p>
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
          if (
            !index.roots.some((id) => !roots.includes(id)) ||
            consent("Remove vectors that lose folder permission?")
          )
            send({ action: "Enable", roots });
        }}
      >
        <fieldset disabled={busy || !permitted}>
          <legend>Include {visual ? "images" : "indexed text"} from</legend>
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
          disabled={busy || !permitted || !folders.length}
        >
          {enabled
            ? "Save " + kind + " folders"
            : "Enable " + kind + " indexing"}
        </button>
      </form>
    </section>
  );
}
