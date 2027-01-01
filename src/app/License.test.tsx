import { afterEach, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { License } from "./License";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
afterEach(() => {
  cleanup();
  vi.resetAllMocks();
});

it("requires an explicit action for each configured destination and sends no URL or license", async () => {
  const user = userEvent.setup();
  vi.mocked(invoke).mockResolvedValueOnce({ purchase: true, support: true });
  render(<License />);
  const buy = await screen.findByRole("button", { name: /Buy on Abu Store/ });
  await user.type(screen.getByLabelText("Or paste code"), "synthetic");
  expect(invoke).toHaveBeenCalledTimes(1);
  await user.click(buy);
  await user.click(screen.getByRole("button", { name: /Recovery support/ }));
  expect(vi.mocked(invoke).mock.calls).toEqual([
    ["license", { op: "Status" }],
    ["license", { op: "Purchase" }],
    ["license", { op: "Support" }],
  ]);
});

it("keeps recovery available with invalid storage and bounds file reads", async () => {
  const user = userEvent.setup();
  vi.mocked(invoke).mockResolvedValueOnce({ error: "Invalid signature." });
  render(<License />);
  expect(
    (await screen.findByText("Invalid signature.")).getAttribute("role"),
  ).toBe("status");
  expect(screen.getByText("Remove license")).toBeTruthy();
  await user.upload(
    screen.getByLabelText("License file"),
    new File(["x".repeat(8193)], "sample.abu-license"),
  );
  await user.click(screen.getByText("Activate license"));
  expect((await screen.findByRole("alert")).textContent).toContain("8 KiB");
  expect(invoke).toHaveBeenCalledTimes(1);
});
