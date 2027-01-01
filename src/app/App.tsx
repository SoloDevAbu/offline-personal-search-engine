import { License } from "./License";
import { Appearance } from "./Appearance";
import { readLook, applyLook } from "../services/look";
import { Privacy, Impact, consent } from "./Privacy";
import { ResourceSettings } from "./ResourceSettings";
import { SemanticSettings } from "./SemanticSettings";
import { OcrSettings } from "./OcrSettings";
import {
  memo,
  useCallback,
  useState,
  useEffect,
  useLayoutEffect,
  useRef,
} from "react";
import { Shortcut } from "./Shortcut";
import { invoke, Channel } from "@tauri-apps/api/core";
import {
  connect,
  message,
  bytes,
  type Snapshot,
  type Location,
} from "../services";
import { capture, check, type Report } from "../services/diagnostics";
import { FolderArt, Icon } from "./icons";
import { Locations } from "./Advanced";
import { SearchInput as Input, type Hint } from "./SearchInput";
import { Results } from "./Results";

const groups = [
  "All Files",
  "Documents",
  "Images",
  "Videos",
  "Audio",
  "Archives",
  "Other Files",
];
const categories = [
  "all",
  "document",
  "image",
  "video",
  "audio",
  "archive",
  "other",
];
const active = (l: Location) =>
  ["Indexing", "Queued", "Paused", "Cancelling"].includes(l.state);
const pauseAction = (l: Location) =>
  l.state === "Paused" ? "Resume" : "Pause";
function locationActions(l: Location) {
  if (!l.enabled) return ["Enable", "Remove"];
  const jobs = !active(l)
    ? ["Rescan", "Rebuild"]
    : l.state === "Cancelling"
      ? []
      : [pauseAction(l), "Cancel"];
  return [...jobs, "Disable", "Remove"];
}
const SearchInput = memo(Input);
const Navigation = memo(function Navigation({
  view,
  select,
}: {
  view: string;
  select: (label: string) => void;
}) {
  const nav = (label: string, icon: string) => (
    <button
      key={label}
      title={label}
      aria-label={label}
      aria-current={view === label ? "page" : undefined}
      onClick={() => select(label)}
    >
      <Icon name={icon} />
      <span>{label}</span>
    </button>
  );
  return (
    <nav aria-label="Library">
      <div className="brand">
        <i>
          <Icon name="brand" />
        </i>
        <b>Offline Search</b>
      </div>
      <small>Library</small>
      {groups.map((label, i) => nav(label, categories[i]))}
      <hr />
      <small>Workspace</small>
      {nav("Indexed Locations", "folder")}
      {nav("Settings", "settings")}
    </nav>
  );
});
export default function App() {
  if (import.meta.env.MODE === "probe") performance.mark("appRender");
  const [state, setSnapshot] = useState<Snapshot>();
  const update = (next: Snapshot) => {
    if (import.meta.env.MODE === "probe") performance.mark("snapshot");
    setSnapshot((prev) =>
      prev && prev.sequence > next.sequence ? prev : next,
    );
  };
  const [info, setInfo] = useState<Report>();
  const [checking, setChecking] = useState(true);
  const [error, fail] = useState("");
  const [view, show] = useState("All Files");
  const [hint, setHint] = useState<Hint>();
  const [text, setText] = useState("");
  const [method, mode] = useState(
    () => localStorage.getItem("searchMode") ?? "keyword",
  );
  const smart = method === "smart";
  const [seed, reference] = useState<{ id: number; name: string }>();
  const canSee = !!state?.visual && state.visual.state !== "Off";
  const visual = method === "visual" && canSee;
  const similar = useCallback((file?: { id: number; name: string }) => {
    setHint(undefined);
    mode("visual");
    setText("");
    reference(file ? { id: file.id, name: file.name } : undefined);
    show("All Files");
  }, []);
  const available = !!state?.semantic && state.semantic.state !== "Off";
  const semantic = method === "semantic" && available;
  const searchFor = useCallback((query: string) => {
    setHint(undefined);
    mode("keyword");
    setText(query);
    show("All Files");
    input.current?.focus();
  }, []);
  const [hidden, hide] = useState(document.hidden);
  const [look, display] = useState(readLook);
  useLayoutEffect(() => applyLook(look), [look]);
  const [theme, appearance] = useState("System");
  const [waiting, wait] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  const [transfer, handoff] = useState<{
    id: number;
    text: string;
    reference?: number;
  }>();
  const epoch = state?.privacy ?? 0;
  const locked = epoch % 2 === 1;
  useLayoutEffect(() => {
    if (epoch) {
      setHint(undefined);
      reference(undefined);
      handoff(undefined);
    }
  }, [epoch]);
  function link() {
    const c = new Channel<{ text: string; mode: string; reference?: number }>();
    c.onmessage = (item) => {
      if (item.mode === "error") {
        fail("Could not open floating search. Try the shortcut again.");
        return;
      }
      reference(undefined);
      setHint(undefined);
      fail("");
      setText(item.text);
      mode(item.mode);
      show("All Files");
      handoff((prev) => ({ ...item, id: (prev?.id ?? 0) + 1 }));
      requestAnimationFrame(() => input.current?.focus());
    };
    void invoke("link_launcher", { main: c }).catch(() => {});
  }
  const effective = smart
    ? "smart"
    : visual
      ? "visual"
      : semantic
        ? "semantic"
        : "keyword";
  useEffect(() => {
    if (state)
      void invoke("launcher_preferences", { theme, mode: effective }).catch(
        () => {},
      );
  }, [!!state, theme, effective]);
  const group = groups.indexOf(view);
  const job =
    state?.locations.find((l) => l.state === "Indexing") ??
    state?.locations.find(active);
  const live =
    state?.locations.find(
      (l) => l.live === "Error" || l.live === "Unavailable",
    ) ??
    state?.locations.find(
      (l) => l.live === "Updating" || l.live === "Reconciling",
    ) ??
    state?.locations.find((l) => l.live === "Watching");
  const pdf = state?.pdf;
  const welcome = !state?.locations.length && !text && group === 0;
  async function diagnose(initial = false) {
    if (!initial) {
      setChecking(true);
      fail("");
      setInfo(undefined);
    }
    try {
      const { data, ipc } = await check(initial);
      setInfo(data);
      if (initial && data.fts5 && data.sqlite === 8) capture(ipc);
    } catch (e) {
      fail(
        ["Directory", "SQLite", "Fts5", "Shutdown"].includes(String(e))
          ? "Local check failed (" + String(e) + ")."
          : message(e),
      );
    } finally {
      setChecking(false);
    }
  }
  useEffect(() => {
    void diagnose(true);
    connect(update)
      .then((snapshot) => {
        link();
        update(snapshot);
        appearance(snapshot.theme);
      })
      .catch((e) => fail(message(e)));
    const handler = (e: KeyboardEvent) => {
      if (
        e.isComposing ||
        e.keyCode === 229 ||
        e.defaultPrevented ||
        e.altKey ||
        e.shiftKey
      )
        return;
      if (
        (e.ctrlKey || e.metaKey) &&
        ["k", "f"].includes(e.key.toLowerCase())
      ) {
        e.preventDefault();
        show("All Files");
        input.current?.focus();
        input.current?.select();
      }
      if (e.key === "Escape" && !(e.target instanceof HTMLTextAreaElement)) {
        fail("");
        setText("");
        show("All Files");
        input.current?.focus();
      }
    };
    const visibility = () => {
      if (import.meta.env.MODE === "probe")
        performance.mark(document.hidden ? "hidden" : "visible");
      hide(document.hidden);
      void invoke("idle_window", { hidden: document.hidden }).catch(() => {});
    };
    document.addEventListener("visibilitychange", visibility);
    window.addEventListener("keydown", handler);
    return () => {
      document.removeEventListener("visibilitychange", visibility);
      window.removeEventListener("keydown", handler);
    };
  }, []);
  async function command(name: string, args: Record<string, unknown>) {
    fail("");
    wait(true);
    try {
      const result = await invoke<Snapshot>(name, args);
      update(result);
      appearance(result.theme);
      if (
        name === "add_folder" &&
        result.locations.length > (state?.locations.length ?? 0)
      ) {
        if (!state?.locations.length && !localStorage.getItem("searchMode")) {
          mode("smart");
          localStorage.setItem("searchMode", "smart");
        }
        show("Indexed Locations");
        setText("");
      }
      return true;
    } catch (e) {
      fail(message(e));
      return false;
    } finally {
      wait(false);
    }
  }
  const add = (suggestion = "") => command("add_folder", { suggestion });
  const control = (id: number, action: string) => {
    if (
      ["Clear", "Remove", "Disable", "Rebuild"].includes(action) &&
      !consent(
        action === "Rebuild"
          ? "Refresh all indexed information for this folder? "
          : action === "Clear"
            ? "Clear all records, remove every location and turn off optional indexes? "
            : action +
              " indexed records and revoke optional access for this folder? ",
        action !== "Clear",
      )
    )
      return;
    void command("manage", { id, action });
  };
  const pause = (l: Location) => (
    <button onClick={() => control(l.id, pauseAction(l))}>
      {pauseAction(l)}
    </button>
  );
  const addButton = (
    <button className="primary" disabled={waiting} onClick={() => void add()}>
      <Icon name="add" />
      Add Folder
    </button>
  );
  const select = useCallback((label: string) => {
    show(label);
    fail("");
  }, []);
  const change = useCallback(
    (value: string) => {
      if (group < 0) show("All Files");
      reference(undefined);
      setText(value);
      setHint(undefined);
    },
    [group],
  );
  return (
    <div className="shell" data-theme={theme}>
      <Navigation view={view} select={select} />
      <main>
        <header>
          <div className="search">
            <Icon name="search" />
            <SearchInput
              privacy={epoch}
              smart={smart}
              visual={visual}
              semantic={semantic}
              input={input}
              text={text}
              hint={hint}
              change={change}
            />
            {text ? (
              <button
                aria-label="Clear search"
                onClick={() => {
                  setText("");
                  input.current?.focus();
                }}
              >
                <Icon name="close" />
              </button>
            ) : (
              <kbd>{info?.platform === "macos" ? "⌘" : "Ctrl"} K</kbd>
            )}
            {(state?.semantic || state?.visual) && !welcome && (
              <select
                className="search-mode"
                title="Smart combines available sources · Keywords for exact terms · Semantic for topics · Visual for scenes"
                aria-label="Search mode"
                value={
                  smart
                    ? "smart"
                    : visual
                      ? "visual"
                      : semantic
                        ? "semantic"
                        : "keyword"
                }
                onChange={(e) => {
                  const choice = e.target.value;
                  if (
                    (choice === "visual" && !canSee) ||
                    (choice === "semantic" && !available)
                  ) {
                    show("Settings");
                    requestAnimationFrame(() =>
                      document
                        .querySelector("." + choice + "-settings")
                        ?.scrollIntoView({ block: "center" }),
                    );
                    return;
                  }
                  localStorage.setItem("searchMode", choice);
                  mode(choice);
                  reference(undefined);
                  setHint(undefined);
                  if (group < 0) show("All Files");
                  input.current?.focus();
                }}
              >
                <option value="smart">Smart</option>
                <option value="keyword">Keywords</option>
                <option value="semantic">
                  {available ? "Semantic" : "Semantic…"}
                </option>
                {state.visual && (
                  <option value="visual">
                    {canSee ? "Visual" : "Visual…"}
                  </option>
                )}
              </select>
            )}
          </div>
          {!welcome && view !== "Settings" && addButton}
        </header>
        {error && <p role="alert">{error}</p>}
        {locked && (view !== "Settings" || state?.interrupted) ? (
          <section className="pane" role="status">
            {state?.interrupted ? (
              <>
                <p>
                  Privacy cleanup was interrupted. Access is locked until
                  cleanup completes. Resume to finish removing access. Original
                  files stay untouched.
                </p>
                <button
                  disabled={waiting}
                  onClick={() =>
                    void command("maintenance", { operation: "Recover" })
                  }
                >
                  Resume cleanup
                </button>
              </>
            ) : (
              "Updating the local index. Access is temporarily paused."
            )}
          </section>
        ) : welcome ? (
          <section className="welcome">
            <FolderArt />
            <h1>Find your files, faster.</h1>
            <p>
              Choose a folder to build a private index on this computer.{" "}
              <strong>Smart search</strong> finds files by name, text or date.
            </p>
            {addButton}
            <div className="suggest">
              {["Documents", "Desktop", "Downloads"].map((x) => (
                <button key={x} disabled={waiting} onClick={() => void add(x)}>
                  <Icon name="folder" />
                  {x}
                </button>
              ))}
            </div>
            <small>
              <Icon name="lock" />
              Private by design · Search works offline
            </small>
            <details>
              <summary>What can I search for?</summary>
              <p>
                Try <b>invoices last month</b> or <b>ext:pdf "project plan"</b>.
              </p>
              <p>
                In Settings, choose folders for OCR, Semantic or Visual search
                and set a global shortcut for the floating launcher. All are
                optional.
              </p>
            </details>
          </section>
        ) : view === "Indexed Locations" ? (
          <section className="pane">
            <h1>Indexed Locations</h1>
            <p>
              Rescan manually or turn on live updates while the app is open.
              Removing a folder leaves the originals in place.
            </p>
            {pdf &&
              (pdf.processed > 0 ||
                !["Ready", "Complete"].includes(pdf.state)) && (
                <article>
                  <strong>Document and image upgrade</strong>
                  <p>
                    <span role="status">{pdf.state}</span> · {pdf.processed}{" "}
                    checked · {pdf.skipped} skipped
                  </p>
                  {pdf.skipped > 0 && (
                    <p>
                      Reconnect unavailable locations and rescan to retry
                      skipped files.
                    </p>
                  )}
                  {pdf.state !== "Complete" && (
                    <>
                      <button
                        disabled={waiting}
                        onClick={() =>
                          void command("pdf_control", {
                            action:
                              pdf.state === "Running" ? "Pause" : "Resume",
                          })
                        }
                      >
                        {pdf.state === "Running" ? "Pause" : "Resume"} index
                        upgrade
                      </button>
                      {pdf.state !== "Cancelled" && (
                        <button
                          disabled={waiting}
                          onClick={() =>
                            void command("pdf_control", { action: "Cancel" })
                          }
                        >
                          Cancel for this session
                        </button>
                      )}
                    </>
                  )}
                </article>
              )}
            {!state?.locations.length && <p>No folders added yet.</p>}
            {state?.locations.map((l) => (
              <article key={l.id} aria-labelledby={"folder" + l.id}>
                <strong id={"folder" + l.id}>
                  <Icon name="folder" />
                  {l.root}
                </strong>
                <p>
                  <b
                    role="status"
                    className={
                      l.enabled && l.state === "Completed" ? "done" : undefined
                    }
                  >
                    {l.enabled ? l.state : "Disabled"}
                  </b>{" "}
                  · {l.processed} checked · {l.changed} updated · {l.errors}{" "}
                  errors
                </p>
                <div className="buttons">
                  {locationActions(l).map((a) => (
                    <button
                      className={a === "Remove" ? "danger" : undefined}
                      key={a}
                      onClick={() => control(l.id, a)}
                    >
                      {a}
                    </button>
                  ))}
                </div>
                {l.enabled && (
                  <div className="monitor">
                    <div className="buttons">
                      <label>
                        <input
                          type="checkbox"
                          checked={!!l.live && l.live !== "Off"}
                          disabled={waiting}
                          onChange={(e) =>
                            control(
                              l.id,
                              e.target.checked ? "Watch" : "Unwatch",
                            )
                          }
                        />
                        Live updates
                      </label>
                      <span data-live={l.live ?? "Off"}>
                        <span role="status">{l.live ?? "Off"}</span>
                        {l.pending ? " · " + l.pending + " pending" : ""}
                      </span>
                      {l.live &&
                        l.live !== "Off" &&
                        (l.live === "Paused" ? (
                          <button onClick={() => control(l.id, "Watch")}>
                            Resume updates
                          </button>
                        ) : (
                          <>
                            <button onClick={() => control(l.id, "PauseWatch")}>
                              Pause updates
                            </button>
                            <button
                              disabled={
                                waiting ||
                                l.live === "Starting" ||
                                l.live === "Reconciling"
                              }
                              onClick={() => control(l.id, "Watch")}
                            >
                              Sync now
                            </button>
                          </>
                        ))}
                    </div>
                    {l.last_sync && (
                      <small>
                        Last synced{" "}
                        {new Date(l.last_sync * 1000).toLocaleString()}
                      </small>
                    )}
                    {l.live === "Error" && (
                      <p>
                        Live updates stopped. Check permissions and system watch
                        limits, then try Sync now. Manual rescan is available.
                      </p>
                    )}
                    {l.live === "Unavailable" && (
                      <p>
                        Reconnect the original folder and choose Sync now. To
                        authorize a replacement, remove this location and add it
                        again.
                      </p>
                    )}
                  </div>
                )}
              </article>
            ))}
          </section>
        ) : view === "Settings" ? (
          <section className="pane">
            <div className="jump">
              <h1>Settings</h1>
              <select
                aria-label="Jump to section"
                value=""
                onChange={(e) => {
                  const target = e.currentTarget
                    .closest(".pane")
                    ?.querySelector<HTMLElement>(e.target.value);
                  if (target) {
                    target.tabIndex = -1;
                    target.focus();
                    target.scrollIntoView({ block: "start" });
                  }
                }}
              >
                <option value="" disabled>
                  Jump to section…
                </option>
                <option value=".display">Display</option>
                <option value=".keys summary">Shortcuts</option>
                {state?.resources && (
                  <option value=".shortcut[aria-label]">
                    Background processing
                  </option>
                )}
                <option value=".shortcut:not([aria-label])">
                  Floating launcher
                </option>
                {state && (
                  <option value=".storage">Storage &amp; maintenance</option>
                )}
                {state && (
                  <option value=".privacy">
                    Privacy &amp; Index Management
                  </option>
                )}
                {state?.semantic && (
                  <option value=".semantic-settings">Semantic</option>
                )}
                {state?.visual && (
                  <option value=".visual-settings">Visual</option>
                )}
                {state?.ocr && <option value=".ocr-settings">OCR</option>}
                <option value=".license">License and purchases</option>
                <option value=".diagnostics">Diagnostics</option>
              </select>
            </div>
            {locked && (
              <p role="status">Index access paused during maintenance.</p>
            )}
            <Appearance
              look={look}
              save={(value) => {
                display(value);
                localStorage.setItem("look", JSON.stringify(value));
              }}
              available={available}
              visual={canSee}
              busy={waiting || locked}
              theme={theme}
              change={(next, choice) => {
                if (choice) {
                  mode(choice);
                  reference(undefined);
                  setHint(undefined);
                }
                if (next) {
                  appearance(next);
                  if (state)
                    void command("preferences", { theme: next }).then((ok) => {
                      if (!ok) appearance(theme);
                    });
                }
              }}
            />
            {state?.resources && (
              <ResourceSettings
                state={state}
                busy={waiting}
                save={(preferences) =>
                  void command("background_preferences", { preferences })
                }
              />
            )}
            <Shortcut mac={info?.platform === "macos"} />
            {state && (
              <form
                className="privacy"
                key={state.exclusions + state.cap + String(state.images)}
                onSubmit={(e) => {
                  e.preventDefault();
                  const data = new FormData(e.currentTarget);
                  if (
                    (Number(data.get("cap")) * 1024 !== state.cap ||
                      state.exclusions !== data.get("rules") ||
                      (state.images && !data.has("images"))) &&
                    !consent(
                      "Apply changes and remove excluded data? Limit changes reset records. Zero disables OCR, text vectors and image analysis. Disabling analysis clears visual vectors.",
                    )
                  )
                    return;
                  void command("preferences", {
                    theme,
                    cap: Number(data.get("cap")) * 1024,
                    exclusions: data.get("rules"),
                    images: data.has("images"),
                  });
                }}
              >
                <h3>Privacy & Index Management</h3>
                <p>
                  The local index can contain sensitive text. It is not
                  encrypted. Clearing records does not guarantee forensic
                  erasure. Nothing is uploaded. External apps can share files
                  you open.
                </p>
                <label>
                  Text limit per file (KiB)
                  <input
                    name="cap"
                    required
                    type="number"
                    min="0"
                    max="2048"
                    defaultValue={state.cap / 1024}
                  />
                </label>
                <p>
                  Changing to zero also turns off image analysis. You can enable
                  images separately after saving. System folders, caches,
                  temporary and build folders, Trash, .git, node_modules and
                  common key stores are excluded automatically.
                </p>
                <label>
                  <input
                    type="checkbox"
                    name="images"
                    defaultChecked={state.images}
                  />{" "}
                  Analyze image colors and camera details
                </label>
                <p>
                  Includes capture dates. Turning this off removes image details
                  and palettes from search.
                </p>
                <label>
                  Global exclusions, one per line
                  <textarea
                    name="rules"
                    maxLength={4096}
                    defaultValue={state.exclusions}
                  />
                </label>
                <p>
                  Use exact names or ext:pdf, file:*.bak, folder:Temp? and
                  path:Work/draft.txt. * matches any characters and ? one
                  character within a name. Rules ignore case. Global paths match
                  at any depth, folder paths start at that location. Editing
                  legacy lists activates prefixes. Use literal: for names
                  containing a colon.
                </p>
                <Impact epoch={epoch} busy={waiting || locked} />
                <div className="buttons">
                  <button disabled={waiting || locked} type="submit">
                    Save indexing settings
                  </button>
                  <button
                    disabled={waiting || locked}
                    type="button"
                    className="danger"
                    onClick={() => control(0, "Clear")}
                  >
                    Clear index
                  </button>
                </div>
              </form>
            )}
            {state && (
              <Privacy state={state} run={command} busy={waiting || locked} />
            )}
            {state?.semantic && (
              <SemanticSettings
                state={state}
                busy={waiting}
                send={(request) => {
                  if (request.action === "Clear" && semantic) mode("keyword");
                  void command("semantic_control", { request });
                }}
              />
            )}
            {state?.visual && (
              <SemanticSettings
                visual
                state={state}
                busy={waiting}
                send={(request) => {
                  if (request.action === "Clear") {
                    reference(undefined);
                    if (visual) mode("keyword");
                  }
                  void command("visual_control", { request });
                }}
              />
            )}
            {state?.ocr && (
              <OcrSettings
                state={state}
                send={(request) => void command("ocr_control", { request })}
                busy={waiting}
              />
            )}
            <License />
            <section className="system">
              <h3 className="diagnostics">System readiness</h3>
              <p>
                Offline Personal Search Engine{" "}
                {info &&
                  "v" +
                    info.version +
                    " · " +
                    info.platform +
                    " · " +
                    info.arch}
              </p>
              {["Frontend", "Rust backend", "SQLite", "FTS5"].map(
                (label, i) => (
                  <div className="health" key={label}>
                    {label}
                    <b>
                      {[true, !!info, info?.sqlite === 8, info?.fts5][i]
                        ? "✓ Ready"
                        : checking
                          ? "Checking…"
                          : "Unverified"}
                    </b>
                  </div>
                ),
              )}
              <button disabled={checking} onClick={() => void diagnose()}>
                {checking ? "Checking…" : "Run system diagnostics"}
              </button>
            </section>
          </section>
        ) : (
          <Locations.Provider value={state?.locations ?? []}>
            <Results
              look={look}
              hidden={hidden}
              key={epoch + "-" + transfer?.id}
              initialReference={
                transfer?.text === text ? transfer.reference : undefined
              }
              smart={smart}
              inference={available || canSee}
              indexing={
                smart &&
                [
                  state?.semantic?.state,
                  state?.visual?.state,
                  state?.ocr?.state,
                ].some((x) => x === "Running" || x === "Indexing")
              }
              visual={visual}
              seed={visual ? seed : undefined}
              similar={similar}
              visualState={visual ? state?.visual?.state : undefined}
              semantic={semantic}
              text={text}
              category={group > 0 ? "type:" + categories[group] : ""}
              suggest={setHint}
              searchFor={searchFor}
              revision={
                (smart && text.trim()
                  ? [
                      state?.semantic?.state,
                      state?.semantic?.revision,
                      state?.visual?.state,
                      state?.visual?.revision,
                    ].join(":") + "|"
                  : visual
                    ? "v" + state?.visual?.revision + "|"
                    : semantic
                      ? "s" + state?.semantic?.revision + "|"
                      : canSee
                        ? "images:" + state?.visual?.state + "|"
                        : "") +
                (state?.updates?.[group] ?? 0) +
                "|" +
                (state?.locations
                  .map((l) => l.id + l.state + Math.floor(l.changed / 512))
                  .join() ?? "")
              }
              previewRevision={state?.preview}
              platform={info?.platform}
            />
          </Locations.Provider>
        )}
      </main>
      <footer data-active={!!job}>
        <span>
          <i />
          {state
            ? state.total.toLocaleString() + " files indexed"
            : "Index unavailable"}
        </span>
        {state?.resources?.paused && (
          <button onClick={() => show("Settings")}>Background paused</button>
        )}
        {!job && pdf?.state === "Running" && (
          <button onClick={() => show("Indexed Locations")}>
            Index upgrade · {pdf.processed} checked
          </button>
        )}
        {!job && live && <span>Live updates · {live.live}</span>}
        {job && (
          <>
            <span title={job.root}>
              {job.state} · {job.processed} checked · {job.root}
            </span>
            {job.state !== "Cancelling" && pause(job)}
          </>
        )}
        <span>
          {state && (
            <>
              <Icon name="lock" />
              {bytes(state.bytes)} local index
            </>
          )}
        </span>
      </footer>
    </div>
  );
}
