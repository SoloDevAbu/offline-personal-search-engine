import { useEffect, useState } from "react";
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
          confirm(
            "Remove excluded records for this location and rescan if needed? Other locations may still authorize these files.",
          )
        )
          void run("location_rules", { id, rules: next });
      }}
    >
      <label>
        Additional exclusions for this location
        <textarea name="local" maxLength={4096} defaultValue={rules} />
      </label>
      <button disabled={busy}>Save folder exclusions</button>
    </form>
  );
}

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
  async function measure() {
    read(true);
    note("Measuring storage…");
    try {
      report(await invoke<Inventory>("inventory"));
      note("");
    } catch (e) {
      note(message(e));
    } finally {
      read(false);
    }
  }
  async function maintain(operation: string) {
    const check = operation === "Check";
    if (
      !confirm(
        check
          ? "Pause index access while checking SQLite and full-text indexes?"
          : "Rewrite the local database to release unused pages? This pauses index access and needs temporary free space. Original files are unaffected.",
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
  useEffect(() => {
    report(undefined);
  }, [state.privacy]);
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
      <h3>Local storage &amp; maintenance</h3>
      <p>
        Storage is measured on request. File lengths include sidecars. Logical
        pages include reusable space and may overlap those files. Do not add the
        two totals.
      </p>
      <div className="buttons">
        <button disabled={busy || reading} onClick={measure}>
          Measure storage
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
      <p role="status">{status}</p>
      {info && (
        <>
          <p>{info.directory}</p>
          <p>
            {info.documents} text records · {info.images} image records
          </p>
          {Object.entries(groups).map(([k, label]) => (
            <div className="health" key={k}>
              {label}
              <strong>{bytes(info.bytes[k])}</strong>
            </div>
          ))}
        </>
      )}
    </article>
  );
}
