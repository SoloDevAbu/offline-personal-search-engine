import { expect, it, vi } from "vitest";
import { fireEvent, waitFor, render, cleanup } from "@testing-library/react";
import html from "../launcher.html?raw";
import { invoke } from "@tauri-apps/api/core";
import { Shortcut } from "./app/Shortcut";
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), Channel: class {} }));

it("records only modified keys and preserves the shortcut after a conflict", async () => {
  const setting = {
    enabled: false,
    key: "Ctrl+Alt+Space",
    suggested: "Ctrl+Alt+Space",
  };
  const backend = vi.mocked(invoke);
  backend.mockResolvedValueOnce(setting);
  const ui = render(<Shortcut mac={false} />);
  const active = await ui.findByRole("checkbox");
  backend.mockResolvedValueOnce({ ...setting, enabled: true });
  fireEvent.click(active);
  await waitFor(() => expect((active as HTMLInputElement).checked).toBe(true));
  const record = ui.getByRole("button", { name: "Record shortcut" });
  fireEvent.click(record);
  fireEvent.keyDown(record, { key: "h", code: "KeyH" });
  expect(backend).toHaveBeenCalledTimes(2);
  backend.mockRejectedValueOnce("Already registered");
  fireEvent.keyDown(record, { ctrlKey: true, key: "j", code: "KeyJ" });
  await ui.findByText("Already registered");
  expect(backend).toHaveBeenLastCalledWith("shortcut", {
    enabled: true,
    key: "Ctrl+KeyJ",
  });
  expect(record.textContent).toContain("Space");
  cleanup();
});
it("keeps the launcher empty until typing, rejects stale results and clears on dismissal", async () => {
  document.body.replaceChildren(
    ...Array.from(
      new DOMParser().parseFromString(html, "text/html").body.children,
    ),
  );
  vi.stubGlobal("matchMedia", () => ({
    matches: false,
    addEventListener: vi.fn(),
  }));
  HTMLElement.prototype.scrollIntoView = vi.fn();
  let send: (msg: object) => Promise<void>;
  const backend = vi.mocked(invoke);
  let release: (a: unknown) => void;
  const page = {
    rows: [1, 2].map((id) => ({
      id,
      name: "report " + id + ".txt",
      category: "document",
      parent: "test",
      snippet: "<i>safe</i>",
    })),
    interpretation: { reference: 77, chips: [], next: 1 },
  };
  backend.mockImplementation(async (name, args) => {
    if (name === "listen_launcher")
      send = (args as { channel: { onmessage: typeof send } }).channel
        .onmessage;
    if (name === "find") {
      const text = (args as { query: { text: string } }).query.text;
      if (text === "old")
        return new Promise((resolve) => {
          release = resolve;
        });
      if (text === "empty") return { rows: [] };
      return page;
    }
    if (name === "act") throw "File unavailable";
  });
  await import("./launcher");
  const input = document.querySelector("input")!;
  const open = { kind: "Open", session: 1, mode: "keyword", theme: "Light" };
  await send!(open);
  expect(document.activeElement).toBe(input);
  expect(backend.mock.calls.some(([n]) => n === "find")).toBe(false);
  const type = (value: string) => fireEvent.input(input, { target: { value } });
  const results = () => document.querySelectorAll("[role=option]");
  type("old");
  await waitFor(() => expect(release).toBeDefined());
  type("report");
  await waitFor(() => expect(results()).toHaveLength(2));
  release!({ rows: [] });
  await Promise.resolve();
  expect(results()[0].textContent).toContain("<i>safe</i>");
  fireEvent.keyDown(input, { key: "ArrowDown" });
  fireEvent.keyDown(input, { key: "Enter", isComposing: true });
  expect(backend.mock.calls.some(([n]) => n === "act")).toBe(false);
  for (const [key, action] of [
    ["Enter", "open"],
    ["Enter", "reveal"],
    ["c", "copy"],
  ]) {
    fireEvent.keyDown(input, {
      key,
      ctrlKey: action !== "open",
      shiftKey: key === "c",
    });
    await waitFor(() =>
      expect(backend).toHaveBeenCalledWith("act", {
        session: 1,
        id: 2,
        action,
      }),
    );
    expect(input.value).toBe("report");
  }
  expect(document.body.textContent).toContain("File unavailable");
  await send!({ kind: "Refresh" });
  expect(results()).toHaveLength(0);
  type("empty");
  await waitFor(() =>
    expect(document.body.textContent).toContain("No matches"),
  );
  type("report");
  await waitFor(() => expect(results()).toHaveLength(2));
  fireEvent.click(document.getElementById("all")!);
  await waitFor(() => expect(input.value).toBe(""));
  expect(backend).toHaveBeenCalledWith("close_launcher", {
    session: 1,
    transfer: { text: "report", mode: "keyword", reference: 77 },
  });
  await send!({ ...open, session: 3 });
  type("report");
  fireEvent.keyDown(input, { key: "Escape" });
  await waitFor(() => expect(input.value).toBe(""));
  expect(results()).toHaveLength(0);
  vi.unstubAllGlobals();
});
