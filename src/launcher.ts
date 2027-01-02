import { applyLook, readLook } from "./services/look";
import { Channel, invoke } from "@tauri-apps/api/core";
import type { Hit, Page } from "./services";
import "./styles/launcher.css";

type EventMessage =
  | { kind: "Open"; session: number; mode: string; theme: string }
  | { kind: "Refresh" | "Clear" };
const get = <T extends HTMLElement = HTMLElement>(selector: string) =>
  document.querySelector<T>(selector)!;
const field = get<HTMLInputElement>("input"),
  mode = get<HTMLSelectElement>("select");
const list = get("#matches"),
  status = get("#status"),
  bar = get("footer"),
  actions = get("#actions"),
  more = get("#more");
const colors = matchMedia("(prefers-color-scheme: dark)");
let session = 0,
  serial = 0,
  selected = 0,
  theme = "",
  rows: Hit[] = [],
  reference: number | undefined;
let pending = 0,
  boundary = 0,
  composing = false,
  busy = false;
let look = readLook();
function appearance() {
  look = readLook();
  applyLook(look);
  document.documentElement.classList.toggle(
    "dark",
    theme === "Dark" || (theme === "System" && colors.matches),
  );
}
window.addEventListener("storage", (e) => {
  if (e.key === "look" && session) {
    appearance();
    list.replaceChildren(...rows.map(option));
    select(selected);
    void size().catch(() => {});
  }
});
colors.addEventListener("change", appearance);
if (/Mac/.test(navigator.platform)) {
  for (const k of actions.querySelectorAll("kbd"))
    k.textContent = k.textContent?.replace("Ctrl", "⌘") ?? "";
}
function menu(show: boolean) {
  actions.hidden = !show;
  more.setAttribute("aria-expanded", String(show));
  if (show) get("aside button").focus();
}
function retire() {
  clearTimeout(pending);
  clearTimeout(boundary);
  if (session && serial)
    void invoke("cancel", { session, serial }).catch(() => {});
  serial++;
  rows = [];
  list.replaceChildren();
  status.textContent = "";
  bar.hidden = true;
  menu(false);
  field.removeAttribute("aria-activedescendant");
  field.setAttribute("aria-expanded", "false");
}
function reset() {
  retire();
  field.value = "";
  session = 0;
  serial = 0;
  composing = busy = false;
  reference = undefined;
}
function size(opening = false) {
  const height =
    68 +
    (status.textContent ? Math.min(70, status.scrollHeight + 1) : 0) +
    (bar.hidden ? 0 : Math.max(44, bar.scrollHeight)) +
    (rows.length ? list.scrollHeight : 0);
  return invoke("present_launcher", { session, height, opening });
}
function report(error: unknown) {
  status.textContent =
    typeof error === "string" ? error : "Unable to complete this action.";
  void size().catch(() => {});
}
async function dismiss(transfer = false, acted = false) {
  const token = session;
  if (!token) return;
  try {
    await invoke("close_launcher", {
      session,
      ...(acted ? { acted } : {}),
      transfer: transfer
        ? { text: field.value, mode: mode.value, reference }
        : null,
    });
    if (token === session) reset();
  } catch (e) {
    if (session === token) report(e);
  }
}
function select(i: number) {
  if (!rows.length) return;
  selected = Math.min(rows.length - 1, Math.max(0, i));
  for (const [index, item] of Array.from(list.children).entries()) {
    item.setAttribute("aria-selected", String(index === selected));
    if (index === selected) {
      field.setAttribute("aria-activedescendant", item.id);
      item.scrollIntoView({ block: "nearest" });
    }
  }
}
async function act(action: string) {
  const hit = rows[selected];
  if (!session || !hit || busy) return;
  const id = session,
    seq = serial;
  busy = true;
  menu(false);
  try {
    await invoke("act", { id: hit.id, action, session });
    if (session === id && seq === serial)
      await dismiss(false, action !== "copy");
  } catch (e) {
    if (session === id && seq === serial) {
      report(e);
      field.focus();
    }
  } finally {
    if (session === id) busy = false;
  }
}
function node(tag: string, text: string) {
  const el = document.createElement(tag);
  el.textContent = text;
  return el;
}
function option(hit: Hit, i: number) {
  const item = document.createElement("article");
  item.id = "hit-" + i;
  item.setAttribute("role", "option");
  item.setAttribute("aria-posinset", String(i + 1));
  item.setAttribute("aria-setsize", String(rows.length));
  const ext = hit.name.includes(".")
    ? hit.name.split(".").pop()!.toLowerCase()
    : "";
  const icon = node("i", (ext || hit.category).slice(0, 4).toUpperCase());
  if (/^(pdf|docx|xlsx|pptx)$/.test(ext))
    icon.className = "pdf " + ext.toUpperCase();
  else icon.className = hit.category;
  icon.setAttribute("aria-hidden", "true");
  const info = node("div", "");
  const where = hit.page ? "Page " + hit.page : hit.location;
  info.append(
    node("strong", hit.name),
    node(
      "small",
      [
        look.excerpts && where,
        (look.excerpts && hit.snippet) || (look.paths && hit.parent),
      ]
        .filter(Boolean)
        .join(" · "),
    ),
  );
  item.append(icon, info);
  const reason =
    hit.evidence?.join(" · ") ||
    (hit.ocrMatch ? "Recognized text" : mode.selectedOptions[0].text);
  const label = node(
    "em",
    hit.evidence && hit.evidence.length > 1
      ? hit.evidence[0] + " +" + (hit.evidence.length - 1)
      : reason,
  );
  label.title = reason;
  if (look.excerpts) item.append(label);
  item.onclick = () => {
    select(i);
    field.focus();
  };
  item.ondblclick = () => {
    select(i);
    void act("open");
  };
  item.oncontextmenu = (event) => {
    event.preventDefault();
    select(i);
    menu(true);
  };
  return item;
}
async function thumbnails(seq: number, token: number) {
  for (const [i, hit] of rows.entries()) {
    if (!hit.visualJob) continue;
    if (seq !== serial || token !== session) return;
    try {
      const data = await invoke<ArrayBuffer>("thumbnail", {
        session,
        serial,
        id: hit.id,
        job: hit.visualJob,
      });
      if (seq !== serial || token !== session) return;
      const header = new DataView(data);
      const w = header.getUint32(0, true),
        h = header.getUint32(4, true);
      if (w && h && w <= 80 && h <= 80 && data.byteLength === 16 + w * h * 4) {
        const canvas = document.createElement("canvas");
        canvas.width = w;
        canvas.height = h;
        canvas
          .getContext("2d")
          ?.putImageData(
            new ImageData(new Uint8ClampedArray(data, 16), w, h),
            0,
            0,
          );
        list.children[i]?.firstChild?.replaceWith(canvas);
      }
    } catch {
      /* Keep the format badge when a thumbnail is unavailable. */
    }
  }
}
function search(refresh = false) {
  const prev = refresh ? rows[selected]?.id : undefined;
  retire();
  const token = session,
    seq = serial,
    text = field.value,
    choice = mode.value;
  if (!refresh) reference = undefined;
  if (!token) return;
  if (!text.trim() || composing) {
    void size().catch(() => {});
    return;
  }
  const current = () => seq === serial && token === session;
  pending = window.setTimeout(
    async () => {
      const loading = window.setTimeout(() => {
        if (current()) report("Searching…");
      }, 160);
      try {
        const result = await invoke<Page>("find", {
          session,
          query: {
            request: seq,
            text,
            sort: "relevance",
            offset: 0,
            smart: choice === "smart",
            semantic: choice === "semantic",
            visual: choice === "visual",
            dates: { reference },
          },
        });
        if (!current()) return;
        reference = result.interpretation?.reference;
        if (result.interpretation) {
          const ms = result.interpretation.next * 1000 - Date.now();
          if (ms > 0 && ms < 2147483000)
            boundary = window.setTimeout(() => search(), ms + 50);
        }
        rows = result.rows.slice(0, 8);
        list.replaceChildren(...rows.map(option));
        field.setAttribute("aria-expanded", String(!!rows.length));
        select(rows.findIndex((row) => row.id === prev));
        bar.hidden = false;
        more.hidden = !rows.length;
        const chips = result.interpretation?.chips.map((c) => c.label) ?? [];
        status.textContent = [
          ...(!rows.length ? ["No matches in indexed folders."] : []),
          ...chips,
          ...(!rows.length ? (result.notes ?? []) : []),
        ].join(" · ");
        await size();
        if (current()) void thumbnails(seq, token);
      } catch (e) {
        if (current()) report(e);
      } finally {
        clearTimeout(loading);
      }
    },
    refresh ? 80 : choice === "keyword" ? 55 : 145,
  );
}
field.oninput = () => search();
field.addEventListener("compositionstart", () => {
  composing = true;
  retire();
});
field.addEventListener("compositionend", () => {
  composing = false;
  search();
});
mode.onchange = () => {
  field.focus();
  search();
};
get("#dismiss").onclick = () => void dismiss();
get("#all").onclick = () => void dismiss(true);
more.onclick = () => menu(actions.hidden);
actions.onclick = (e) => {
  const a = (e.target as Element).closest("button")?.dataset.act;
  if (a) void act(a);
};
document.addEventListener("pointerdown", (e) => {
  if (!actions.contains(e.target as Node) && e.target !== more) menu(false);
});
document.addEventListener("keydown", (e) => {
  if (!session || e.isComposing || composing || e.keyCode === 229) return;
  if (e.key === "Escape") {
    e.preventDefault();
    if (!actions.hidden) {
      menu(false);
      field.focus();
    } else void dismiss();
    return;
  }
  if (e.target !== field || e.altKey) return;
  const mod = e.ctrlKey || e.metaKey;
  if (
    !mod &&
    !e.shiftKey &&
    (e.key === "ArrowDown" || e.key === "ArrowUp") &&
    rows.length
  ) {
    e.preventDefault();
    select(selected + (e.key === "ArrowDown" ? 1 : -1));
  } else if (e.key === "Enter" && !e.shiftKey) {
    e.preventDefault();
    if (!e.repeat) void act(mod ? "reveal" : "open");
  } else if (mod && e.shiftKey && e.key.toLowerCase() === "c") {
    e.preventDefault();
    if (!e.repeat) void act("copy");
  }
});

const channel = new Channel<EventMessage>();
channel.onmessage = async (event) => {
  if (event.kind === "Clear") {
    reset();
    return;
  }
  if (event.kind !== "Open") {
    if (session) search(true);
    return;
  }
  reset();
  session = event.session;
  theme = event.theme;
  appearance();
  mode.value = event.mode || "keyword";
  try {
    await size(true);
    if (event.session === session) {
      field.focus();
      if (import.meta.env.MODE === "probe")
        void (await import("./services/launcherProbe")).exercise(
          field,
          session,
        );
    }
  } catch {
    if (session === event.session) void dismiss();
  }
};
void invoke("listen_launcher", { channel }).catch(() => {});
