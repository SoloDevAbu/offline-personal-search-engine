import { it, expect, vi } from "vitest";
import { cleanup, fireEvent, render } from "@testing-library/react";
import { ResourceSettings } from "./ResourceSettings";
import type { Snapshot } from "../services";
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn().mockResolvedValue(undefined),
}));

it("edits resource preferences without changing grants or local pauses", () => {
  const save = vi.fn();
  const prefs = { mode: "Balanced" as const, paused: true, automatic: true };
  const state: Snapshot = {
    total: 1,
    bytes: 5,
    cap: 0,
    sequence: 1,
    theme: "Light",
    exclusions: "",
    locations: [],
    resources: {
      ...prefs,
      effective: "BatterySaver",
      battery: true,
      waiting: 1,
      active: null,
      text_loaded: false,
      visual_loaded: true,
    },
  };
  const ui = render(
    <ResourceSettings state={state} busy={false} save={save} />,
  );
  expect(ui.getByRole("status").textContent).toContain("Paused");
  expect(ui.getByText(/TinyCLIP/)).toBeTruthy();
  fireEvent.change(ui.getByLabelText("Resource mode"), {
    target: { value: "Performance" },
  });
  expect(save).toHaveBeenLastCalledWith({ ...prefs, mode: "Performance" });
  fireEvent.click(ui.getByRole("checkbox"));
  expect(save).toHaveBeenLastCalledWith({ ...prefs, automatic: false });
  fireEvent.click(
    ui.getByRole("button", { name: "Resume background indexing" }),
  );
  expect(save).toHaveBeenLastCalledWith({ ...prefs, paused: false });
  cleanup();
});
