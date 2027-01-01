import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

type Status = {
  development: boolean;
  receipt?: { masked: string; purchase: string; issued: string };
  error?: string;
  purchase: boolean;
  support: boolean;
};

export function License() {
  const [state, set] = useState<Status>();
  const [error, report] = useState("");
  const [busy, wait] = useState(false);
  const receipt = state?.receipt;
  async function run(op: string, form?: HTMLFormElement) {
    wait(true);
    report("");
    try {
      let code;
      if (form && op === "Install") {
        const file = form.querySelector("input")!.files?.[0];
        const text = form.querySelector("textarea")!.value.trim();
        if (!!file === !!text)
          throw "Choose one license file or paste one code.";
        if (file && file.size > 8192) throw "License exceeds 8 KiB.";
        code = file ? await file.text() : text;
      }
      const next = await invoke<Status>("license", { op, code });
      if (next) set(next);
      if (form) {
        form.reset();
        form.querySelector("textarea")!.focus();
      }
    } catch (e) {
      report(
        typeof e === "string"
          ? e
          : op === "Status"
            ? "Open the desktop app to manage licenses."
            : "Cannot read license. Try again.",
      );
    } finally {
      wait(false);
    }
  }
  useEffect(() => {
    void run("Status");
  }, []);
  return (
    <form
      className="license"
      autoComplete="off"
      onSubmit={(e) => {
        e.preventDefault();
        if (
          !receipt ||
          confirm(
            "Replace the local license after verification? Keep your original code for recovery.",
          )
        )
          void run("Install", e.currentTarget);
      }}
    >
      <h2>License and purchases</h2>
      {state?.development && (
        <small>
          Development edition · Sample licenses only · Search unlocked.
        </small>
      )}
      <p role="status" className={receipt ? "done" : undefined}>
        {receipt ? (
          <>
            Active · Offline Personal Search · {receipt.purchase} ·{" "}
            {receipt.masked} · Issued {receipt.issued}
          </>
        ) : (
          state?.error || (state && "Not activated")
        )}
        {busy && " Checking…"}
      </p>
      {error && <p role={state ? "alert" : "status"}>{error}</p>}
      <p>
        Verify a one-time purchase offline. To recover access, import the
        original file or code from your Abu Store receipt.
      </p>
      <div className="choices">
        <label>
          License file
          <input type="file" accept=".abu-license,.txt" disabled={busy} />
        </label>
        <label>
          Or paste code
          <textarea
            autoComplete="off"
            spellCheck={false}
            maxLength={8192}
            readOnly={busy}
          />
        </label>
      </div>{" "}
      <div className="buttons">
        <button className="primary" disabled={busy || !state}>
          {receipt ? "Replace" : "Activate"} license
        </button>
        {(receipt || state?.error) && (
          <button
            className="danger"
            type="button"
            disabled={busy}
            onClick={(e) => {
              if (
                confirm(
                  "Remove the local license? Paid search may lock until reactivation. Files, index and privacy settings stay unchanged.",
                )
              )
                void run("Remove", e.currentTarget.form!);
            }}
          >
            Remove license
          </button>
        )}
        {state?.purchase && (
          <button
            type="button"
            disabled={busy}
            onClick={() => void run("Purchase")}
          >
            Buy on Abu Store ↗
          </button>
        )}
        {state?.support && (
          <button
            type="button"
            disabled={busy}
            onClick={() => void run("Support")}
          >
            Recovery support ↗
          </button>
        )}
      </div>
      {state && !state.purchase && (
        <p>Purchase link unavailable in this build.</p>
      )}
    </form>
  );
}
