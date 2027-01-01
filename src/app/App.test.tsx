import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, act } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import type { Snapshot, Page } from "../services";
import App from "./App";
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), Channel: class {} }));
const info = {
  version: "1",
  platform: "linux",
  arch: "arm",
  sqlite: 8,
  fts5: true,
};
const state: Snapshot = {
  sequence: 0,
  locations: [],
  total: 0,
  bytes: 80,
  cap: 1024,
  theme: "Dark",
  exclusions: "",
};
const folder = {
  id: 1,
  root: "/fixture",
  state: "Indexing",
  processed: 42,
  changed: 1,
  errors: 0,
  enabled: true,
};
const indexed = { ...state, locations: [folder], total: 60 };
const page: Page = {
  terms: ["report"],
  more: false,
  ms: 8,
  rows: Array.from({ length: 60 }, (_, i) => ({
    id: i,
    name: "report" + i,
    path: "/folder/report" + i,
    parent: "/folder",
    status: "Indexed",
    category: "document",
    size: 123,
    created: null,
    modified: 1,
    snippet: "<script>sample</script>",
  })),
};
let send: (s: Snapshot) => void;
beforeEach(() => {
  localStorage.removeItem("searchMode");
  vi.mocked(invoke).mockImplementation(async (name, args) => {
    if (name === "connect") {
      send = (args as { updates: { onmessage: typeof send } }).updates
        .onmessage;
      return state;
    }
    if (name === "diagnostics") return info;
    if (name === "search") return page;
    if (name === "preferences") return { ...state, ...args };
    return indexed;
  });
});
afterEach(() => {
  cleanup();
  vi.resetAllMocks();
});
it("renders onboarding, handles progress and pauses through location management", async () => {
  const u = userEvent.setup();
  render(<App />);
  expect(screen.getByRole("heading").textContent).toContain("Find your files");
  await u.click(screen.getByText("Documents", { selector: ".suggest button" }));
  expect(invoke).toHaveBeenCalledWith("add_folder", {
    suggestion: "Documents",
  });
  await screen.findByText(/42 checked · 1 updated/);
  await u.click(screen.getAllByText("Pause")[0]);
  expect(invoke).toHaveBeenCalledWith("manage", { action: "Pause", id: 1 });
  act(() =>
    send({
      ...indexed,
      locations: [{ ...folder, state: "Paused", processed: 80 }],
    }),
  );
  expect(screen.getAllByText("Resume")).toHaveLength(2);
});
it("shows diagnostic loading, error, retry and persisted appearance", async () => {
  const u = userEvent.setup();
  vi.mocked(invoke).mockImplementationOnce(() => new Promise(() => {}));
  const { container } = render(<App />);
  await u.click(screen.getByRole("button", { name: "Settings" }));
  expect(
    screen.getByRole("button", { name: "Checking…" }).hasAttribute("disabled"),
  ).toBe(true);
  expect(container.firstElementChild?.getAttribute("data-theme")).toBe("Dark");
  await u.selectOptions(screen.getByLabelText("Appearance"), "Light");
  expect(invoke).toHaveBeenCalledWith(
    "preferences",
    expect.objectContaining({ theme: "Light" }),
  );
});
it("retries failed diagnostics", async () => {
  const u = userEvent.setup();
  vi.mocked(invoke).mockRejectedValueOnce("SQLite");
  render(<App />);
  await screen.findByRole("alert");
  expect(invoke).toHaveBeenCalledWith("diagnostics", { initial: true });
  await u.click(screen.getByRole("button", { name: "Settings" }));
  await u.click(screen.getByText("Run system diagnostics"));
  expect(invoke).toHaveBeenCalledWith("diagnostics", { initial: false });
  expect(await screen.findAllByText("✓ Ready")).toHaveLength(4);
});
it("bounds rows, escapes snippets, combines filters, navigates and opens by ID", async () => {
  const u = userEvent.setup();
  render(<App />);
  await u.keyboard("{Control>}k{/Control}");
  expect(document.activeElement).toBe(screen.getByRole("textbox"));
  await u.keyboard("report");
  await screen.findAllByRole("option", { selected: true });
  await waitFor(() =>
    expect(document.querySelectorAll("[role=option]").length).toBe(24),
  );
  expect(document.querySelector(".list script")).toBeNull();
  await u.keyboard("{ArrowDown}{Enter}");
  expect(invoke).toHaveBeenCalledWith("file_action", { action: "open", id: 1 });
  await u.selectOptions(screen.getByLabelText("All types"), "type:document");
  await u.selectOptions(screen.getByLabelText("Any size"), "size:>1MB");
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("search", {
      query: expect.objectContaining({
        text: "report type:document  size:>1MB",
      }),
    }),
  );
  await u.click(screen.getByText("Reveal in folder"));
  expect(invoke).toHaveBeenCalledWith("file_action", {
    action: "reveal",
    id: 0,
  });
  await u.keyboard("{Escape}");
  expect(screen.getByRole("heading").textContent).toContain("Find your files");
});
it("ignores late search replies and displays empty and invalid searches", async () => {
  const u = userEvent.setup();
  render(<App />);
  let finish!: (page: Page) => void;
  vi.mocked(invoke).mockImplementation(async (name, args) => {
    if (name !== "search") return;
    const q = (args as { query: { text: string } }).query.text;
    if (q === "old")
      return new Promise<Page>((resolve) => {
        finish = resolve;
      });
    if (q === "bad:filter") throw "Check filter";
    return { ...page, rows: [] };
  });
  const field = screen.getByRole("textbox");
  await u.type(field, "old");
  await waitFor(() => expect(finish).toBeDefined());
  await u.clear(field);
  const prior = vi
    .mocked(invoke)
    .mock.calls.find(([name]) => name === "search")![1] as {
    query: { request: number };
  };
  expect(invoke).toHaveBeenCalledWith("cancel_search", {
    request: prior.query.request,
  });
  await u.type(field, "new");
  await screen.findByText(/No matching files/);
  await act(async () => finish(page));
  expect(document.querySelector(".inspector")).toBeNull();
  await u.clear(field);
  await u.type(field, "bad:filter");
  expect((await screen.findByRole("alert")).textContent).toBe("Check filter");
});

it("retains keyboard selection, scroll and page on an indexing refresh", async () => {
  const u = userEvent.setup();
  const next = { ...page, more: true };
  vi.mocked(invoke).mockImplementation(async (name, args) => {
    if (name === "diagnostics") return info;
    if (name === "connect") {
      send = (args as { updates: { onmessage: typeof send } }).updates
        .onmessage;
      return indexed;
    }
    return next;
  });
  render(<App />);
  await screen.findByText("report0", { selector: "h3" });
  await u.click(screen.getByText("Next"));
  await screen.findByText(/61–120/);
  const list = screen.getByRole("listbox");
  list.focus();
  await u.keyboard("{ArrowDown}");
  list.scrollTop = 140;
  const calls = () =>
    vi.mocked(invoke).mock.calls.filter(([n]) => n === "search");
  const count = calls().length;
  act(() =>
    send({
      ...indexed,
      sequence: 1,
      locations: [{ ...folder, processed: 2048, changed: 1 }],
    }),
  );
  await act(() => new Promise((r) => setTimeout(r, 100)));
  expect(calls()).toHaveLength(count);
  act(() =>
    send({
      ...indexed,
      sequence: 2,
      locations: [{ ...folder, state: "Completed" }],
    }),
  );
  await waitFor(() => expect(calls()).toHaveLength(count + 1));
  expect(screen.getByRole("heading").textContent).toBe("report1");
  expect(list.scrollTop).toBe(140);
  expect(screen.getByText(/61–120/)).toBeTruthy();
});

it("applies every navigation key before opening during a burst", async () => {
  const u = userEvent.setup();
  render(<App />);
  await u.type(screen.getByRole("textbox"), "report");
  await screen.findByText("report0", { selector: "h3" });
  act(() => {
    for (const key of [
      "ArrowDown",
      "ArrowDown",
      "ArrowDown",
      "ArrowUp",
      "Enter",
    ]) {
      window.dispatchEvent(new KeyboardEvent("keydown", { key }));
    }
  });
  expect(screen.getByRole("heading").textContent).toBe("report2");
  expect(invoke).toHaveBeenCalledWith("file_action", { action: "open", id: 2 });
});
it("opts in per folder and exposes pause, resume and recovery", async () => {
  const u = userEvent.setup();
  render(<App />);
  await u.click(screen.getByText("Documents", { selector: ".suggest button" }));
  const toggle = (await screen.findByLabelText(
    "Live updates",
  )) as HTMLInputElement;
  expect(toggle.checked).toBe(false);
  await u.click(toggle);
  expect(invoke).toHaveBeenCalledWith("manage", { id: 1, action: "Watch" });
  const status = (live: Snapshot["locations"][number], sequence: number) =>
    act(() => send({ ...indexed, sequence, locations: [live] }));
  status({ ...folder, live: "Watching" }, 1);
  await u.click(screen.getByText("Pause updates"));
  expect(invoke).toHaveBeenCalledWith("manage", {
    id: 1,
    action: "PauseWatch",
  });
  status({ ...folder, live: "Paused" }, 2);
  await u.click(screen.getByText("Resume updates"));
  expect(invoke).toHaveBeenLastCalledWith("manage", { id: 1, action: "Watch" });
  status({ ...folder, live: "Unavailable" }, 3);
  expect(screen.getByText(/Reconnect the original/)).toBeTruthy();
  await u.click(toggle);
  expect(invoke).toHaveBeenCalledWith("manage", { id: 1, action: "Unwatch" });
});

it("narrows a whole Boolean expression with removable visual filters", async () => {
  const u = userEvent.setup();
  render(<App />);
  const field = screen.getByLabelText("Search files") as HTMLInputElement;
  await u.type(field, "invoice OR receipt");
  act(() => send({ ...indexed, sequence: 10 }));
  await u.click(screen.getByText("Advanced"));
  await u.selectOptions(screen.getByLabelText("Search in"), "name");
  await u.selectOptions(screen.getByLabelText("Indexed location"), "1");
  await u.type(screen.getByLabelText("Extensions"), "pdf, txt");
  await u.type(screen.getByLabelText("Minimum size"), "1KB");
  await u.type(screen.getByLabelText("Maximum size"), "50MB");
  await u.click(screen.getByLabelText("document"));
  await u.click(screen.getByLabelText("image"));
  await u.click(screen.getByText("Apply filters"));
  const query = () =>
    vi
      .mocked(invoke)
      .mock.calls.filter(([n]) => n === "search")
      .at(-1)?.[1] as { query: { text: string; scope: string } };
  await waitFor(() => expect(query().query.scope).toBe("name"));
  expect(query().query.text.replace(/ +/g, " ")).toBe(
    "(invoice OR receipt) ext:pdf,txt type:document,image location:1 size:1KB..50MB",
  );
  await u.click(screen.getByRole("button", { name: "Remove .pdf" }));
  await waitFor(() => expect(query().query.text).toContain("ext:txt"));
  await u.click(screen.getByText("Clear filters"));
  await waitFor(() =>
    expect(query().query).toMatchObject({
      text: "invoice OR receipt",
      scope: "all",
    }),
  );
  expect(field.value).toBe("invoice OR receipt");
  await u.click(screen.getByLabelText("Search syntax help"));
  await u.keyboard("{Escape}");
  expect(screen.queryByText("Search syntax")).toBeNull();
  expect(field.value).toBe("invoice OR receipt");
});
it("routes suggestion keys before file actions and dismisses controls first", async () => {
  const u = userEvent.setup();
  render(<App />);
  const field = screen.getByLabelText("Search files") as HTMLInputElement;
  await u.type(field, "type:");
  await screen.findByText("report0", { selector: "h3" });
  await u.keyboard("{ArrowDown}{ArrowDown}{Enter}");
  expect(field.value).toBe("type:image");
  expect(invoke).not.toHaveBeenCalledWith("file_action", expect.anything());
  await u.clear(field);
  await u.type(field, "mod");
  await screen.findByRole("listbox", { name: "Search suggestions" });
  await u.keyboard("{Escape}");
  expect(field.value).toBe("mod");
  await u.click(screen.getByText("Advanced"));
  await u.keyboard("{Escape}");
  expect(screen.queryByLabelText("Minimum size")).toBeNull();
  expect(field.value).toBe("mod");
});
it("offers explicit typo corrections and locally indexed extensions", async () => {
  const u = userEvent.setup();
  render(<App />);
  vi.mocked(invoke).mockImplementation(async (n, args) => {
    if (n === "extensions") return ["md", "txt"];
    // Only the misspelled filename has a correction. A late search for
    // an operator must not replace the completion list between keystrokes.
    if (
      n === "search" &&
      (args as { query: { text: string } }).query.text === "inovice"
    )
      return {
        ...page,
        rows: [],
        terms: ["inovice"],
        corrections: ["invoice"],
      };
    return { ...page, rows: [], terms: [], corrections: [] };
  });
  const field = screen.getByLabelText("Search files") as HTMLInputElement;
  await u.type(field, "inovice");
  await screen.findByText("Did you mean invoice?");
  expect(field.value).toBe("inovice");
  await u.keyboard("{ArrowDown}{Enter}");
  expect(field.value).toBe("invoice");
  await u.clear(field);
  await u.type(field, "ext:");
  await screen.findByText("ext:md");
  await u.keyboard("{ArrowDown}{Enter}");
  expect(field.value).toBe("ext:md");
  await u.clear(field);
  await u.type(field, "color:bl");
  await screen.findByRole("option", { name: "color:blue" });
  await u.keyboard("{ArrowDown}{Enter}");
  expect(field.value).toBe("color:blue");
  expect(invoke).not.toHaveBeenCalledWith("file_action", expect.anything());
});

it("displays PDF page spans and requests a targeted retry by ID", async () => {
  const u = userEvent.setup();
  vi.mocked(invoke).mockImplementation(async (name) => {
    if (name === "connect") return indexed;
    if (name === "diagnostics") return info;
    if (name === "search")
      return {
        ...page,
        rows: [
          {
            ...page.rows[0],
            id: 77,
            name: "test.pdf",
            page: 2,
            through: 3,
            pages: 4,
            status: "Partial",
          },
        ],
      };
  });
  render(<App />);
  await screen.findByText("Pages 2–3");
  expect(screen.getByText(/Some text could not be decoded/)).toBeTruthy();
  expect(document.querySelector(".list script")).toBeNull();
  await u.click(screen.getByRole("button", { name: "Reindex PDF" }));
  expect(invoke).toHaveBeenCalledWith("retry_pdf", { id: 77 });
});

it("exposes progress and pause for existing PDF upgrades", async () => {
  const u = userEvent.setup();
  render(<App />);
  await screen.findByText("Find your files, faster.");
  act(() =>
    send({
      ...indexed,
      sequence: 1,
      pdf: { state: "Running", processed: 12, skipped: 1 },
    }),
  );
  await u.click(screen.getByRole("button", { name: "Indexed Locations" }));
  expect(screen.getByText(/12 checked · 1 skipped/)).toBeTruthy();
  await u.click(screen.getByRole("button", { name: "Pause index upgrade" }));
  expect(invoke).toHaveBeenCalledWith("pdf_control", { action: "Pause" });
});
it("shows Office references and reindexes only the selected record", async () => {
  const u = userEvent.setup();
  vi.mocked(invoke).mockImplementation(async (name) => {
    if (name === "connect") return indexed;
    if (name === "diagnostics") return info;
    if (name === "search")
      return {
        ...page,
        rows: [
          {
            ...page.rows[0],
            id: 78,
            name: "Book.xlsx",
            location: "Sheet Q4 · B17",
            units: 2,
            status: "Truncated",
            snippet: "Annual revenue forecast",
            matched: "Annual revenue",
          },
        ],
      };
  });
  render(<App />);
  await screen.findByText("Visible worksheets");
  expect(document.querySelector(".inspector")?.textContent).toContain(
    "Sheet Q4 · B17",
  );
  expect(document.querySelector(".list mark")?.textContent).toBe(
    "Annual revenue",
  );
  await u.click(screen.getByRole("button", { name: "Reindex XLSX" }));
  expect(invoke).toHaveBeenCalledWith("retry_pdf", { id: 78 });
});

it("keeps Boolean terms grouped while applying and clearing image filters", async () => {
  const u = userEvent.setup();
  render(<App />);
  await u.type(screen.getByLabelText("Search files"), "sun OR sea");
  act(() => send({ ...indexed, sequence: 10 }));
  await u.click(screen.getByText("Advanced"));
  await u.click(screen.getByText("Image colors and dimensions"));
  await u.click(screen.getByLabelText("Choose blue"));
  await u.selectOptions(screen.getByLabelText("Color match"), "dominant");
  await u.type(screen.getByLabelText("width (px)"), ">=1920");
  await u.selectOptions(screen.getByLabelText("orientation"), "landscape");
  await u.click(screen.getByText("Apply filters"));
  const query = () =>
    (
      vi
        .mocked(invoke)
        .mock.calls.filter(([n]) => n === "search")
        .at(-1)?.[1] as { query: { text: string } }
    ).query.text.replace(/ +/g, " ");
  await waitFor(() =>
    expect(query()).toBe(
      "(sun OR sea) dominant:#0000ff~12 width:>=1920 orientation:landscape",
    ),
  );
  await u.click(
    screen.getByRole("button", { name: "Remove Dominant #0000ff ±12" }),
  );
  await waitFor(() =>
    expect(query()).toBe("(sun OR sea) width:>=1920 orientation:landscape"),
  );
});
it("copies a named palette color and applies a similarity filter", async () => {
  const u = userEvent.setup();
  vi.mocked(invoke).mockImplementation(async (n) => {
    if (n === "connect") return indexed;
    if (n === "diagnostics") return info;
    if (n === "search")
      return {
        ...page,
        rows: [
          {
            ...page.rows[0],
            category: "image",
            name: "sky.png",
            image: {
              format: "PNG",
              width: 160,
              height: 90,
              rotation: 1,
              palette: [{ rgb: 255, weight: 10000 }],
              taken: 20260315,
            },
          },
        ],
      };
  });
  render(<App />);
  await screen.findByText("Taken 2026-03-15");
  await u.click(screen.getByLabelText("Copy #0000FF"));
  expect(await navigator.clipboard.readText()).toBe("#0000FF");
  await u.click(screen.getByLabelText("Search for Blue #0000FF"));
  await screen.findByRole("button", { name: "Remove Color #0000FF ±12" });
});
it("requires affirmative OCR consent for selected folders and media", async () => {
  const u = userEvent.setup();
  render(<App />);
  await u.click(screen.getByRole("button", { name: "Settings" }));
  act(() =>
    send({
      ...indexed,
      sequence: 10,
      ocr: {
        enabled: false,
        state: "Off",
        completed: 0,
        pending: 0,
        discovering: false,
        roots: [],
        raster: true,
        scans: false,
      },
    }),
  );
  const submit = screen.getByRole("button", {
    name: "Enable OCR and index text",
  });
  await u.click(submit);
  expect(screen.getByRole("alert").textContent).toContain(
    "one indexed location",
  );
  expect(invoke).not.toHaveBeenCalledWith("ocr_control", expect.anything());
  await u.click(screen.getByLabelText("/fixture"));
  await u.click(screen.getByLabelText("Scanned PDF pages"));
  await u.click(submit);
  expect(invoke).toHaveBeenCalledWith("ocr_control", {
    request: { action: "Enable", roots: [1], raster: true, scans: true },
  });
});

it("keeps Quick Look outside typing, restores the inspector and scopes actions to the row", async () => {
  const u = userEvent.setup();
  render(<App />);
  const field = screen.getByRole("textbox");
  await u.type(field, "two words");
  await screen.findByText("report0", { selector: "h3" });
  expect(document.querySelector(".quick-look")).toBeNull();
  await u.click(
    document.querySelectorAll<HTMLElement>(".list [role=option]")[0],
  );
  await u.keyboard(" ");
  expect(document.querySelector(".quick-look")).toBeTruthy();
  await u.keyboard("{ArrowDown}{Enter}");
  expect(invoke).toHaveBeenCalledWith("file_action", { action: "open", id: 1 });
  await u.keyboard("{Escape}");
  expect(document.querySelector(".quick-look")).toBeNull();
  expect((field as HTMLInputElement).value).toEqual("two words");
  await u.pointer({
    keys: "[MouseRight]",
    target: document.querySelectorAll<HTMLElement>(".list [role=option]")[3],
  });
  await u.click(screen.getByText("Copy filename"));
  expect(invoke).toHaveBeenCalledWith("file_action", {
    action: "copyName",
    id: 3,
  });
  await u.click(screen.getByLabelText("Quick actions"));
  await u.click(screen.getByText("Search in folder"));
  expect((field as HTMLInputElement).value).toBe('path:"/folder"');
});

it("ignores late frames, marks inert passages, cancels on collapse and remembers panel preferences", async () => {
  const u = userEvent.setup();
  let resolveOld!: (v: unknown) => void;
  const doc = (text: string) => ({
    kind: "document",
    format: "md",
    part: 1,
    parts: 1,
    sections: [{ line: 1, label: "", text }],
  });
  vi.mocked(invoke).mockImplementation(async (name, args) => {
    if (name === "connect") return indexed;
    if (name === "diagnostics") return info;
    if (name === "search") return page;
    if (name === "load_preview") {
      const { id } = (args as { query: { id: number } }).query;
      if (id === 0) return new Promise((r) => (resolveOld = r));
      return doc("<img src=x> report\nnext report");
    }
  });
  try {
    const view = render(<App />);
    await waitFor(() => expect(resolveOld).toBeDefined());
    await u.click(
      document.querySelectorAll<HTMLElement>(".list [role=option]")[1],
    );
    await waitFor(() =>
      expect(document.querySelectorAll(".passages mark")).toHaveLength(2),
    );
    await act(async () => resolveOld(doc("expired")));
    expect(document.querySelector(".passages img")).toBeNull();
    expect(screen.queryByText("expired")).toBeNull();
    await u.click(screen.getByLabelText("Next match"));
    expect(
      document.querySelectorAll("code mark")[1].getAttribute("data-current"),
    ).toBe("true");
    await u.click(screen.getByText("Lines"));
    expect(document.querySelectorAll(".passages b")).toHaveLength(2);
    screen.getByRole("separator", { name: "Preview width" }).focus();
    await u.keyboard("{ArrowLeft}{Tab}");
    expect(localStorage.getItem("previewWidth")).toBe("384");
    await u.click(screen.getByLabelText("Hide preview"));
    expect(invoke).toHaveBeenCalledWith(
      "close_preview",
      expect.objectContaining({ clear: true }),
    );
    const calls = () =>
      vi.mocked(invoke).mock.calls.filter(([k]) => k === "load_preview").length;
    const before = calls();
    view.unmount();
    render(<App />);
    await screen.findByLabelText("Show preview");
    await u.click(
      document.querySelectorAll<HTMLElement>(".list [role=option]")[2],
    );
    expect(calls()).toBe(before);
    await u.click(screen.getByLabelText("Show preview"));
    expect(
      screen
        .getByRole("separator", { name: "Preview width" })
        .getAttribute("aria-valuenow"),
    ).toBe("384");
  } finally {
    localStorage.clear();
  }
});

it("keeps date choices and the reference across pages and live refreshes", async () => {
  const u = userEvent.setup();
  const text = "presentations edited last week";
  const reference = Math.floor(Date.now() / 1000);
  const options = () =>
    (
      vi
        .mocked(invoke)
        .mock.calls.filter(([n]) => n === "search")
        .at(-1)?.[1] as {
        query: {
          dates?: {
            literal?: boolean;
            removed?: number[];
            reference?: number;
            edits?: { from: string }[];
          };
        };
      }
    ).query.dates;
  vi.mocked(invoke).mockImplementation(async (n, args) => {
    if (n === "connect") {
      send = (args as { updates: { onmessage: typeof send } }).updates
        .onmessage;
      return indexed;
    }
    if (n !== "search") return info;
    const q = (args as { query: { text: string } }).query;
    const dates = options();
    if (q.text !== text || dates?.literal) return page;
    return {
      ...page,
      more: true,
      interpretation: {
        reference,
        next: reference + 3600,
        chips: [
          { index: 0, label: "PowerPoint presentations", from: null, to: null },
          {
            index: 1,
            label: "Modified · Dec 15, 2025",
            from: "2025-12-15",
            to: "2025-12-15",
          },
        ].filter((c) => !dates?.removed?.includes(c.index)),
      },
    };
  });
  render(<App />);
  const field = screen.getByLabelText("Search files") as HTMLInputElement;
  await u.type(field, "presentations edited last w");
  await u.keyboard("{ArrowDown}{Enter}");
  expect(field.value).toBe(text);
  expect(invoke).not.toHaveBeenCalledWith("file_action", expect.anything());
  await u.click(
    await screen.findByLabelText("Remove PowerPoint presentations"),
  );
  await waitFor(() =>
    expect(
      screen.queryByLabelText("Remove PowerPoint presentations"),
    ).toBeNull(),
  );
  await u.click(screen.getByLabelText(/Adjust Modified/));
  await u.clear(screen.getByLabelText("From"));
  await u.type(screen.getByLabelText("From"), "2025-12-01");
  await u.click(screen.getByText("Apply dates"));
  await waitFor(() => expect(options()?.edits?.[0].from).toBe("2025-12-01"));
  expect(options()?.removed).toEqual([0]);
  await u.click(screen.getByText("Next"));
  await screen.findByText(/61–120/);
  screen.getByRole("listbox").focus();
  await u.keyboard("{ArrowDown}");
  act(() =>
    send({ ...indexed, sequence: 1, locations: [{ ...folder, changed: 600 }] }),
  );
  await waitFor(() =>
    expect(screen.getByRole("heading").textContent).toBe("report1"),
  );
  expect(options()?.reference).toBe(reference);
  await u.click(screen.getByText("Clear automatic filters"));
  await screen.findByText("Automatic filters cleared");
  await u.click(screen.getByText("Search literally"));
  await waitFor(() => expect(options()?.literal).toBe(true));
  const count = () =>
    vi.mocked(invoke).mock.calls.filter(([n]) => n === "search").length;
  const before = count();
  act(() =>
    send({
      ...indexed,
      sequence: 2,
      locations: [{ ...folder, state: "Completed" }],
    }),
  );
  await waitFor(() => expect(count()).toBeGreaterThan(before));
  expect(options()?.literal).toBe(true);
  expect(field.value).toBe(text);
  await u.click(screen.getByText("Restore interpretation"));
  await screen.findByLabelText("Remove PowerPoint presentations");
});
it("requires a folder choice and keeps the dated description across search modes", async () => {
  const u = userEvent.setup();
  let status = {
    ...indexed,
    semantic: {
      state: "Off",
      revision: 0,
      roots: [] as number[],
      pending: 0,
      completed: 0,
      chunks: 0,
      discovering: false,
    },
  };
  vi.mocked(invoke).mockImplementation(async (name, args) => {
    if (name === "diagnostics") return info;
    if (name === "connect") return status;
    if (name === "semantic_control") {
      status = {
        ...status,
        sequence: 1,
        semantic: {
          ...status.semantic,
          state: "Ready",
          roots: [1],
          completed: 1,
          chunks: 2,
        },
      };
      return status;
    }
    if (name === "search") {
      const q = (args as { query: { semantic?: boolean } }).query;
      if (q.semantic)
        return {
          ...page,
          rows: [
            {
              ...page.rows[0],
              snippet: "Payroll and salaries",
              matched: "Payroll",
              similarity: 0.61,
            },
          ],
          interpretation: {
            reference: Math.floor(Date.now() / 1000),
            next: Math.floor(Date.now() / 1000) + 3600,
            chips: [
              {
                index: 0,
                label: "Modified · Nov 2025",
                from: "2025-11-01",
                to: "2025-11-30",
              },
            ],
          },
        };
      return page;
    }
    return indexed;
  });
  render(<App />);
  await u.click(await screen.findByLabelText("Settings"));
  await u.click(screen.getByText("Enable semantic indexing"));
  await screen.findByText("Choose at least one enabled folder.");
  const checkbox = document.querySelector<HTMLInputElement>(
    ".semantic-settings input",
  )!;
  expect(checkbox.checked).toBe(false);
  await u.click(checkbox);
  await u.click(screen.getByText("Enable semantic indexing"));
  await screen.findByText("Pause semantic indexing");
  expect(invoke).toHaveBeenCalledWith("semantic_control", {
    request: { action: "Enable", roots: [1] },
  });
  await u.click(screen.getByLabelText("All Files"));
  const mode = screen.getByLabelText("Search mode") as HTMLSelectElement;
  expect(mode.value).toBe("keyword");
  const input = screen.getByLabelText("Search files") as HTMLInputElement;
  const text = "employee compensation ext:pdf from last month";
  await u.type(input, text);
  await u.selectOptions(mode, "semantic");
  await screen.findByText(/0.61 cosine similarity/);
  expect(screen.getByLabelText(/Adjust Modified/)).toBeTruthy();
  expect(invoke).toHaveBeenCalledWith("search", {
    query: expect.objectContaining({ text, semantic: true }),
  });
  await u.selectOptions(mode, "keyword");
  await waitFor(() =>
    expect(screen.queryByText(/cosine similarity/)).toBeNull(),
  );
  expect(input.value).toBe(text);
});

it("requires a folder for Visual and searches by an indexed image ID", async () => {
  const u = userEvent.setup();
  const initial = {
    ...indexed,
    images: true,
    visual: {
      state: "Off",
      indexed: 0,
      pending: 0,
      failed: 0,
      roots: [] as number[],
      revision: 0,
      discovering: false,
      model_bytes: 58223902,
    },
  };
  vi.mocked(invoke).mockImplementation(async (name) => {
    if (name === "diagnostics") return info;
    if (name === "connect") return initial;
    if (name === "visual_control")
      return {
        ...initial,
        sequence: 1,
        visual: { ...initial.visual, state: "Ready", indexed: 1, roots: [1] },
      };
    if (name === "search")
      return {
        ...page,
        rows: [
          {
            ...page.rows[0],
            id: 21,
            category: "image",
            visualJob: 30,
            similarity: 0.35,
          },
        ],
      };
    return indexed;
  });
  render(<App />);
  await u.click(await screen.findByLabelText("Settings"));
  const checkbox = document.querySelector<HTMLInputElement>(
    ".visual-settings input",
  )!;
  expect(checkbox.checked).toBe(false);
  await u.click(screen.getByText("Enable visual indexing"));
  await screen.findByText("Choose at least one enabled folder.");
  await u.click(checkbox);
  await u.click(screen.getByText("Enable visual indexing"));
  await screen.findByText("Pause visual indexing");
  expect(invoke).toHaveBeenCalledWith("visual_control", {
    request: { action: "Enable", roots: [1] },
  });
  await u.click(screen.getByLabelText("All Files"));
  await u.selectOptions(screen.getByLabelText("Search mode"), "visual");
  await u.type(screen.getByLabelText("Search files"), "blue dashboard");
  await u.click(await screen.findByText("Find similar images"));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("search", {
      query: expect.objectContaining({ visual: true, similar: 21, text: "" }),
    }),
  );
  expect(invoke).not.toHaveBeenCalledWith(
    "semantic_control",
    expect.anything(),
  );
});

it("recommends Smart on first add and explains matches without changing consent", async () => {
  const u = userEvent.setup();
  localStorage.clear();
  const semantic = {
    state: "Off",
    revision: 0,
    roots: [],
    pending: 0,
    completed: 0,
    chunks: 0,
    discovering: false,
  };
  vi.mocked(invoke).mockImplementation(async (name) => {
    if (name === "connect") return { ...state, semantic };
    if (name === "diagnostics") return info;
    if (name === "search")
      return {
        ...page,
        notes: ["No indexed semantic passages."],
        rows: [
          { ...page.rows[0], evidence: ["Filename match", "Document content"] },
        ],
      };
    return { ...indexed, semantic };
  });
  render(<App />);
  await u.click(
    await screen.findByText("Documents", { selector: ".suggest button" }),
  );
  await u.click(await screen.findByLabelText("All Files"));
  const mode = screen.getByLabelText("Search mode") as HTMLSelectElement;
  expect(mode.value).toBe("smart");
  await u.type(screen.getByLabelText("Search files"), "annual report");
  await screen.findByText("No indexed semantic passages.");
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("search", {
      query: expect.objectContaining({ smart: true, text: "annual report" }),
    }),
  );
  await u.click(await screen.findByText("Why this result?"));
  expect(document.querySelector("details[open]")?.textContent).toContain(
    "Filename match · Document content",
  );
  await u.selectOptions(mode, "keyword");
  expect(localStorage.getItem("searchMode")).toBe("keyword");
  for (const name of ["semantic_control", "ocr_control", "visual_control"])
    expect(invoke).not.toHaveBeenCalledWith(name, expect.anything());
});

it("suspends previews while hidden and restores the current search", async () => {
  const user = userEvent.setup();
  render(<App />);
  const field = screen.getByRole("textbox") as HTMLInputElement;
  await user.type(field, "report");
  await screen.findByLabelText("File preview");
  const hidden = vi.spyOn(document, "hidden", "get");
  try {
    hidden.mockReturnValue(true);
    act(() => {
      document.dispatchEvent(new Event("visibilitychange"));
    });
    expect(invoke).toHaveBeenCalledWith("idle_window", { hidden: true });
    expect(screen.queryByLabelText("File preview")).toBeNull();
    hidden.mockReturnValue(false);
    act(() => {
      document.dispatchEvent(new Event("visibilitychange"));
    });
    expect(invoke).toHaveBeenCalledWith("idle_window", { hidden: false });
    await screen.findByLabelText("File preview");
    expect(field.value).toBe("report");
  } finally {
    hidden.mockRestore();
  }
});

it("drops search and preview contents on cleanup and rejects older snapshots", async () => {
  const u = userEvent.setup();
  render(<App />);
  await u.type(screen.getByRole("textbox"), "report");
  await screen.findByLabelText("File preview");
  act(() => {
    send({ ...indexed, privacy: 1, interrupted: true, sequence: 3 });
    send({ ...indexed, privacy: 0, sequence: 2 });
  });
  expect(screen.queryByLabelText("File preview")).toBeNull();
  expect(document.body.textContent).not.toContain("report0");
  await u.click(screen.getByText("Resume cleanup"));
  expect(invoke).toHaveBeenCalledWith("maintenance", { operation: "Recover" });
});

it("loads storage and folder rules only on demand and confirms privacy actions", async () => {
  const u = userEvent.setup();
  const confirm = vi.spyOn(window, "confirm").mockReturnValue(false);
  const previous = vi.mocked(invoke).getMockImplementation()!;
  vi.mocked(invoke).mockImplementation(async (name, args) => {
    if (name === "current_rules") return "ext:bak";
    if (name === "inventory")
      return {
        bytes: { total: 512 },
        directory: "/synthetic/local",
        images: 3,
        documents: 12,
      };
    return previous(name, args);
  });
  try {
    render(<App />);
    act(() => send({ ...indexed, sequence: 1 }));
    await u.click(screen.getByRole("button", { name: "Settings" }));
    expect(invoke).not.toHaveBeenCalledWith("inventory");
    await u.click(screen.getByText("Measure storage"));
    await screen.findByText("/synthetic/local");
    await u.selectOptions(screen.getByLabelText("Folder exclusions"), "1");
    await u.type(
      await screen.findByDisplayValue("ext:bak"),
      "{enter}folder:private",
    );
    await u.click(screen.getByText("Save folder exclusions"));
    await u.click(screen.getByText("Reclaim space"));
    await u.click(screen.getByText("Clear index"));
    expect(confirm).toHaveBeenCalledTimes(3);
    expect(confirm).toHaveBeenCalledWith(
      expect.stringMatching(/Search may pause.*Original files/),
    );
    for (const name of ["location_rules", "maintenance", "manage"])
      expect(invoke).not.toHaveBeenCalledWith(name, expect.anything());
    confirm.mockReturnValue(true);
    await u.click(screen.getByText("Save folder exclusions"));
    expect(invoke).toHaveBeenCalledWith("location_rules", {
      id: 1,
      rules: "ext:bak\nfolder:private",
    });
    await u.click(screen.getByText("Check integrity"));
    await screen.findByText("Integrity checks passed.");
  } finally {
    confirm.mockRestore();
  }
});

it("retires indexed suggestions without replacing the active input across privacy changes", async () => {
  const u = userEvent.setup();
  const previous = vi.mocked(invoke).getMockImplementation()!;
  vi.mocked(invoke).mockImplementation(async (name, args) =>
    name === "extensions" ? ["synthetic"] : previous(name, args),
  );
  render(<App />);
  const field = screen.getByLabelText("Search files") as HTMLInputElement;
  await u.type(field, "ext:");
  await screen.findByText("ext:synthetic");
  act(() => send({ ...indexed, privacy: 1, sequence: 2 }));
  expect(screen.queryByText("ext:synthetic")).toBeNull();
  act(() => send({ ...indexed, privacy: 2, sequence: 3 }));
  expect(screen.getByLabelText("Search files")).toBe(field);
  expect(document.activeElement).toBe(field);
  expect(screen.queryByText("ext:synthetic")).toBeNull();
  await u.keyboard("txt");
  expect(field.value).toBe("ext:txt");
});

it("restores display preferences independently of search mode and grants", async () => {
  const u = userEvent.setup();
  localStorage.setItem("look", '{"scale":150,"contrast":true}');
  localStorage.setItem("preview", "off");
  localStorage.setItem("previewWidth", "590");
  render(<App />);
  await u.click(screen.getByLabelText("Settings"));
  const scale = screen.getByLabelText("Text size") as HTMLSelectElement;
  expect(scale.value).toBe("150");
  await u.selectOptions(
    screen.getByLabelText("Preferred search mode"),
    "smart",
  );
  await u.click(screen.getByText("Restore appearance defaults"));
  expect(invoke).toHaveBeenCalledWith("preferences", { theme: "System" });
  expect(scale.value).toBe("100");
  expect(localStorage.getItem("preview")).toBeNull();
  expect(localStorage.getItem("previewWidth")).toBeNull();
  expect(localStorage.getItem("searchMode")).toBe("smart");
  expect(document.documentElement.classList.contains("contrast")).toBe(false);
  localStorage.removeItem("look");
});

it("invalidates exclusion samples and cancels reports even if replies arrive late", async () => {
  const u = userEvent.setup();
  const normal = vi.mocked(invoke).getMockImplementation()!;
  let release: (value: unknown) => void;
  vi.mocked(invoke).mockImplementation(async (name, args) => {
    if (name === "inventory")
      return new Promise((r) => {
        release = r;
      });
    if (name === "rule_impact") return [7, 256, true];
    return normal(name, args);
  });
  render(<App />);
  await u.click(screen.getByLabelText("Settings"));
  const field = screen.getByLabelText(/Global exclusions/);
  await u.type(field, "ext:pdf");
  await u.click(screen.getByText("Preview global rules"));
  await screen.findByText(/7 of 256.*Sample only/);
  await u.clear(field);
  expect(screen.queryByText(/Sample only/)).toBeNull();
  await u.click(screen.getByText("Measure storage"));
  const request = vi
    .mocked(invoke)
    .mock.calls.find((c) => c[0] === "inventory")![1];
  expect(screen.getByRole("progressbar").getAttribute("aria-label")).toBe(
    "Storage measurement",
  );
  expect(document.activeElement).toBe(screen.getByText("Cancel measurement"));
  await u.keyboard("{Enter}");
  expect(document.activeElement).toBe(screen.getByText("Measure storage"));
  expect(invoke).toHaveBeenCalledWith("cancel_inventory", request);
  await act(async () => release({ directory: "obsolete", bytes: {} }));
  expect(screen.queryByText("obsolete")).toBeNull();
  expect(screen.getByText(/Measurement cancelled/)).toBeTruthy();
  await u.click(screen.getByText("Measure storage"));
  act(() => send({ ...indexed, sequence: 8, privacy: 1, interrupted: true }));
  await act(async () => release({ directory: "obsolete", bytes: {} }));
  expect(screen.queryByText("obsolete")).toBeNull();
  expect(screen.getByText(/Access is locked/)).toBeTruthy();
});
