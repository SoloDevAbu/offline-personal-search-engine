import { act, renderHook } from "@testing-library/react";
import { it, expect, vi } from "vitest";
import { useDateBoundary } from "./DateChips";
it("schedules one local rollover and releases the deadline on unmount", () => {
  vi.useFakeTimers();
  try {
    const reset = vi.fn();
    const next = Date.UTC(2026, 0, 1) / 1000;
    vi.setSystemTime((next - 1) * 1000);
    const { unmount, rerender } = renderHook(
      (end: number) =>
        useDateBoundary({ reference: end - 1, next: end, chips: [] }, reset),
      { initialProps: next },
    );
    act(() => vi.advanceTimersByTime(900));
    expect(reset).not.toHaveBeenCalled();
    act(() => vi.advanceTimersByTime(200));
    expect(reset).toHaveBeenCalledTimes(1);
    rerender(next + 86400);
    unmount();
    act(() => vi.advanceTimersByTime(86401000));
    expect(reset).toHaveBeenCalledTimes(1);
  } finally {
    vi.useRealTimers();
  }
});
