import { useEffect, useState } from "react";
import { capture, check, type Report } from "../services/diagnostics";

export default function App() {
  const [theme, setTheme] = useState("System");
  const [data, setData] = useState<Report>();
  const [busy, setBusy] = useState(true);
  const [error, setError] = useState("");
  async function refresh() {
    setBusy(true);
    setError("");
    setData(undefined);
    try {
      const { data, ipc } = await check();
      setData(data);
      if (data.fts5 && data.sqlite === 1) capture(ipc);
    } catch (e) {
      setError(
        ["Directory", "SQLite", "Fts5", "Shutdown"].includes(String(e))
          ? "Local check failed (" + String(e) + ")."
          : "Desktop connection unavailable. Open the desktop app to run diagnostics.",
      );
    } finally {
      setBusy(false);
    }
  }
  useEffect(() => {
    void refresh();
  }, []);
  const rows = [
    ["Frontend", "React interface", true],
    ["Rust backend", "Desktop connection", !!data],
    ["SQLite", "Local database", data?.sqlite === 1],
    ["FTS5", "Full-text extension", data?.fts5],
  ] as const;
  return (
    <div className="page" data-theme={theme}>
      <header>
        <strong>
          <svg viewBox="0 0 32 32" aria-hidden="true">
            <circle cx="13" cy="13" r="8" />
            <path d="M19 19L27 27" />
          </svg>
          Offline Personal Search Engine
        </strong>
        <select
          aria-label="Appearance"
          value={theme}
          onChange={(e) => setTheme(e.target.value)}
        >
          {["System", "Light", "Dark"].map((t) => (
            <option key={t}>{t}</option>
          ))}
        </select>
      </header>
      <main>
        <small>DEVELOPMENT • PHASE 0</small>
        <h1>System readiness</h1>
        <p>Check the components running on this device.</p>
        <section aria-label="Component status" aria-busy={busy}>
          {rows.map(([name, detail, ok]) => (
            <article key={name}>
              <b>{name}</b>
              <span>{detail}</span>
              <em className={ok ? "ok" : ""}>
                {ok
                  ? "✓ Ready"
                  : busy
                    ? "Checking…"
                    : data
                      ? "Failed"
                      : "Unverified"}
              </em>
            </article>
          ))}
        </section>
        {error && <p role="alert">{error}</p>}
        <footer>
          <div aria-live="polite">
            {data
              ? "v" +
                data.version +
                "  ·  " +
                data.platform +
                "  ·  " +
                data.arch
              : "Version · Platform · CPU unavailable"}
          </div>
          <button disabled={busy} onClick={refresh}>
            {busy ? "Checking…" : "Run system diagnostics"}
          </button>
        </footer>
      </main>
    </div>
  );
}
