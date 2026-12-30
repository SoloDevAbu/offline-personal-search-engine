import { afterEach, it, expect, vi } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import App from "./App";
import type { Snapshot } from "../services";

const counts = vi.hoisted(() => ({ navigation: 0, input: 0 }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), Channel: class {} }));
vi.mock("./icons", async (load) => {
  const icons = await load<typeof import("./icons")>();
  return {
    ...icons,
    Icon: (props: Parameters<typeof icons.Icon>[0]) => {
      if (props.name === "settings") counts.navigation++;
      return <icons.Icon {...props} />;
    },
  };
});
vi.mock("./SearchInput", async (load) => {
  const input = await load<typeof import("./SearchInput")>();
  return {
    ...input,
    SearchInput: (props: Parameters<typeof input.SearchInput>[0]) => {
      counts.input++;
      return <input.SearchInput {...props} />;
    },
  };
});
afterEach(() => {
  cleanup();
  vi.resetAllMocks();
});
it("keeps search and navigation stable while indexing sends progress", async () => {
  const u = userEvent.setup();
  let deliver!: (s: Snapshot) => void;
  const state: Snapshot = {
    sequence: 0,
    locations: [],
    total: 0,
    bytes: 10,
    cap: 1024,
    theme: "Dark",
    exclusions: "",
  };
  vi.mocked(invoke).mockImplementation(async (name, args) => {
    if (name === "diagnostics")
      return { version: "1", platform: "linux", sqlite: 7, fts5: true };
    if (name === "connect") {
      deliver = (args as { updates: { onmessage: typeof deliver } }).updates
        .onmessage;
      return state;
    }
    if (name === "search") return { rows: [], terms: [], corrections: [] };
  });
  render(<App />);
  await waitFor(() => expect(screen.getByText("0 files indexed")).toBeTruthy());
  const field = screen.getByRole("textbox");
  await u.type(field, "remote");
  counts.input = counts.navigation = 0;
  for (let i = 1; i <= 20; i++)
    act(() =>
      deliver({
        ...state,
        sequence: i,
        total: i,
        locations: [
          {
            id: 1,
            root: "/fixture",
            state: "Indexing",
            processed: i,
            changed: 0,
            errors: 0,
            enabled: true,
          },
        ],
      }),
    );
  expect(screen.getByText("20 files indexed")).toBeTruthy();
  expect(document.activeElement).toBe(field);
  expect(counts).toEqual({ navigation: 0, input: 0 });
});
