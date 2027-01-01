import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { bytes, message, type Snapshot } from "../services";

const groups = {
  total: "Total file lengths",
  database: "Database",
  wal: "Write-ahead log",
  shm: "Shared memory",
  journal: "Rollback journal",
  logical: "Logical database",
  metadata: "File metadata",
  names: "Filename index",
  documents: "Documents & full text",
  images: "Images & colors",
  ocr: "OCR",
  semantic: "Semantic",
  visual: "Visual",
  other: "Other pages",
  reusable: "Reusable pages",
};
type Inventory = {
  directory: string;
  documents: number;
  images: number;
  bytes: Record<string, number>;
};
type Command = (
  name: string,
  args: Record<string, unknown>,
) => Promise<boolean>;

export function consent(prompt: string, shared = true) {
  return confirm(
    prompt +
      "\n\nSearch may pause during cleanup. " +
      (shared ? "Other authorized folders can keep shared records. " : "") +
      "Original files stay untouched. Deletion does not guarantee secure erasure.",
  );
}

export function Impact({
  location,
  epoch,
  busy,
}: {
  location?: number;
  epoch?: number;
  busy: boolean;
}) {
  const [result, note] = useState("");
  const button = useRef<HTMLButtonElement>(null);
  const job = useRef(0);
  useLayoutEffect(() => {
    const form = button.current?.form;
    function clear() {
      job.current++;
      note("");
    }
    clear();
    form?.addEventListener("input", clear);
    return () => {
      job.current++;
      form?.removeEventListener("input", clear);
    };
  }, [epoch]);
  return (
    <div>
      <button
        ref={button}
        disabled={busy}
        type="button"
        onClick={async (e) => {
          const rules = new FormData(e.currentTarget.form!).get(
            location ? "local" : "rules",
          );
          const n = ++job.current;
          note("Checking rules…");
          try {
            const [hits, count, more] = await invoke<[number, number, boolean]>(
              "rule_impact",
              { rules, location },
            );
            if (n === job.current)
              note(
                hits +
                  " of " +
                  count +
                  " indexed folder links match." +
                  (more ? " Sample only. More may match." : ""),
              );
          } catch (err) {
            if (n === job.current) note(message(err));
          }
        }}
      >
        {location ? "Preview folder rules" : "Preview global rules"}
      </button>
      <p role="status">{result}</p>
    </div>
  );
}

function Editor({
  id,
  run,
  busy,
}: {
  id: number;
  run: Command;
  busy: boolean;
}) {
  const [rules, set] = useState<string>();
  const [error, fail] = useState("");
  useEffect(() => {
    let current = true;
    invoke<string>("current_rules", { id }).then(
      (value) => {
        if (current) set(value);
      },
      (e) => {
        if (current) fail(message(e));
      },
    );
    return () => {
      current = false;
    };
  }, [id]);
  if (error) return <p role="alert">{error}</p>;
  if (rules === undefined) return <p role="status">Reading exclusions…</p>;
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        const next = new FormData(e.currentTarget).get("local");
        if (
          next !== rules &&
          consent(
            "Remove excluded records for this location and rescan if needed?",
          )
        )
          void run("location_rules", { id, rules: next });
      }}
    >
      <label>
        Additional exclusions for this location
        <textarea name="local" maxLength={4096} defaultValue={rules} />
      </label>
      <Impact location={id} busy={busy} />
      <button disabled={busy}>Save folder exclusions</button>
    </form>
  );
}

let serial = Math.floor(performance.timeOrigin) * 1000;
export function Privacy({
  state,
  run,
  busy,
}: {
  state: Snapshot;
  run: Command;
  busy: boolean;
}) {
  const [id, select] = useState(0);
  const [info, report] = useState<Inventory>();
  const [status, note] = useState("");
  const [reading, read] = useState(false);
  const job = useRef(0);
  function stop() {
    if (job.current)
      void invoke("cancel_inventory", { request: job.current }).catch(() => {});
    job.current = 0;
  }
  useLayoutEffect(() => {
    report(undefined);
    read(false);
    if (reading) note("Measurement cancelled.");
    return stop;
  }, [state.privacy]);
  async function measure() {
    const request = ++serial;
    job.current = request;
    read(true);
    report(undefined);
    note("Measuring storage… Large indexes can take several seconds.");
    try {
      const value = await invoke<Inventory>("inventory", { request });
      if (job.current === request) {
        report(value);
        note("Measurement complete.");
      }
    } catch (e) {
      if (job.current === request) note(message(e));
    } finally {
      if (job.current === request) {
        job.current = 0;
        read(false);
      }
    }
  }
  async function maintain(operation: string) {
    const check = operation === "Check";
    if (
      !confirm(
        check
          ? "Pause index access while checking SQLite and full-text indexes?"
          : "Rewrite the local database to release unused pages? This pauses index access and needs temporary free space. Original files are unaffected. Reclaiming space cannot guarantee secure erasure.",
      )
    )
      return;
    report(undefined);
    note(check ? "Checking integrity…" : "Reclaiming space…");
    note(
      (await run("maintenance", { operation }))
        ? check
          ? "Integrity checks passed."
          : "Database compacted. Measure storage again for current sizes."
        : "Maintenance did not finish.",
    );
  }

  return (
    <article>
      <h3>Access by location · {state.total.toLocaleString()} indexed files</h3>
      <p>
        Text and image settings apply to every enabled folder. Monitoring, OCR
        and vectors require separate permission. Pausing keeps existing records
        searchable. Rescan, rebuild or remove folders in Indexed Locations.
      </p>
      {state.locations.map((l) => (
        <p key={l.id}>
          <strong>{l.root}</strong>
          <br />
          {!l.enabled
            ? "Disabled"
            : [
                l.state,
                "Monitoring " + (l.live ?? "Off"),
                l.pending ? l.pending + " pending" : "",
                state.ocr?.roots.includes(l.id) && "OCR",
                state.semantic?.roots.includes(l.id) && "Semantic",
                state.visual?.roots.includes(l.id) && "Visual",
              ]
                .filter(Boolean)
                .join(" · ")}
        </p>
      ))}
      {state.locations.length > 0 && (
        <>
          <label>
            Folder exclusions
            <select
              className="folder-rules"
              value={id}
              onChange={(e) => select(+e.target.value)}
            >
              <option value={0}>Choose a location</option>
              {state.locations.map((l) => (
                <option value={l.id} key={l.id}>
                  {l.root}
                </option>
              ))}
            </select>
          </label>
          {state.locations.some((l) => l.id === id) && (
            <Editor
              key={id + "-" + state.privacy}
              id={id}
              run={run}
              busy={busy}
            />
          )}
        </>
      )}
      <h3 className="storage">Local storage &amp; maintenance</h3>
      <p>
        Storage is measured on request. File lengths include sidecars. Logical
        pages include reusable space and may overlap those files. Do not add the
        two totals.
      </p>
      <div className="buttons">
        <button
          disabled={busy && !reading}
          onClick={
            reading
              ? () => {
                  stop();
                  read(false);
                  note("Measurement cancelled.");
                }
              : measure
          }
        >
          {reading ? "Cancel measurement" : "Measure storage"}
        </button>
        <button
          disabled={busy || reading}
          onClick={() => void maintain("Check")}
        >
          Check integrity
        </button>
        <button
          disabled={busy || reading}
          onClick={() => void maintain("Reclaim")}
        >
          Reclaim space
        </button>
      </div>
      {reading && <progress aria-label="Storage measurement" />}
      <p role="status">{status}</p>
      {info && (
        <>
          <p>{info.directory}</p>
          <p>
            {info.documents} text records · {info.images} image records
          </p>
          <div className="inventory">
            {Object.entries(groups).map(([k, label]) => (
              <div className="health" key={k}>
                {label}
                <strong>{bytes(info.bytes[k])}</strong>
              </div>
            ))}
          </div>
        </>
      )}
    </article>
  );
}
