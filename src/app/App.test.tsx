import { afterEach, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import App from "./App";
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
afterEach(() => {
  cleanup();
  vi.resetAllMocks();
});
it("renders while the backend is pending", () => {
  vi.mocked(invoke).mockReturnValue(new Promise(() => {}));
  render(<App />);
  expect(screen.getByRole("heading").textContent).toBe("System readiness");
  expect(screen.getByRole("button").hasAttribute("disabled")).toBe(true);
  expect(screen.getAllByText("Checking…")).toHaveLength(4);
});
it("retries a failed diagnostic by keyboard and switches appearance", async () => {
  const user = userEvent.setup();
  vi.mocked(invoke)
    .mockRejectedValueOnce("SQLite")
    .mockResolvedValue({
      version: "1",
      platform: "linux",
      arch: "arm",
      sqlite: 1,
      fts5: true,
    });
  const { container } = render(<App />);
  expect((await screen.findByRole("alert")).textContent).toContain("SQLite");
  await user.tab();
  expect(document.activeElement).toBe(screen.getByRole("combobox"));
  await user.selectOptions(screen.getByRole("combobox"), "Dark");
  expect(container.firstElementChild?.getAttribute("data-theme")).toBe("Dark");
  await user.tab();
  await user.keyboard("{Enter}");
  expect(await screen.findAllByText("✓ Ready")).toHaveLength(4);
  expect(invoke).toHaveBeenCalledTimes(2);
  expect(screen.queryByRole("alert")).toBeNull();
});
