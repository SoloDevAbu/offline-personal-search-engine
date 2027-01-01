import { useEffect, useState, useRef } from "react";
import type { DateChip, Interpretation } from "../services";

type Edit = { index: number; from: string; to: string };
export type Choices = { literal?: boolean; removed?: number[]; edits?: Edit[] };

// One deadline per dated query. Focus also handles sleep, clock and zone changes.
export function useDateBoundary(
  details: Interpretation | undefined,
  reset: () => void,
) {
  const next = details?.next;
  const reference = details?.reference;
  useEffect(() => {
    if (next === undefined || reference === undefined) return;
    const zone = () => Intl.DateTimeFormat().resolvedOptions().timeZone;
    const original = zone();
    let expired = false;
    const invalidate = () => {
      if (expired) return;
      expired = true;
      reset();
    };
    const resume = () => {
      if (document.hidden) return;
      const now = Date.now() / 1000;
      if (
        now >= next ||
        now < reference ||
        zone() !== original ||
        now - reference >= 60
      )
        invalidate();
    };
    const timer = setTimeout(
      invalidate,
      Math.max(0, next * 1000 - Date.now() + 50),
    );
    window.addEventListener("focus", resume);
    document.addEventListener("visibilitychange", resume);
    return () => {
      clearTimeout(timer);
      window.removeEventListener("focus", resume);
      document.removeEventListener("visibilitychange", resume);
    };
  }, [next, reference, reset]);
}

export function DateChips({
  chips,
  choices,
  change,
  error,
}: {
  chips: DateChip[];
  choices?: Choices;
  change: (v?: Choices) => void;
  error: boolean;
}) {
  const opener = useRef<HTMLButtonElement>(null);
  const [edit, set] = useState<Edit>();
  function close() {
    set(undefined);
    opener.current?.focus();
  }
  const removed = choices?.removed ?? [];
  const literal = choices?.literal;
  if (!chips.length && !choices && !error) return null;
  function apply(v?: Choices) {
    close();
    change(v);
  }
  return (
    <section className="chips date-chips" aria-label="Date interpretation">
      {literal && <strong>Literal words</strong>}
      {!literal &&
        chips.map(({ index, label, from, to }) => (
          <div className="inferred" key={index}>
            {from || to ? (
              <button
                title="Adjust date range"
                aria-label={"Adjust " + label}
                onClick={(e) => {
                  opener.current = e.currentTarget;
                  set({ index, from: from ?? "", to: to ?? "" });
                }}
              >
                {label}
              </button>
            ) : (
              <strong>{label}</strong>
            )}
            <button
              aria-label={"Remove " + label}
              onClick={() =>
                apply({ ...choices, removed: [...removed, index] })
              }
            >
              ×
            </button>
          </div>
        ))}
      {!literal && !chips.length && removed.length > 0 && (
        <strong>Automatic filters cleared</strong>
      )}
      {choices && (
        <button onClick={() => apply()}>Restore interpretation</button>
      )}
      {chips.length > 0 && (
        <button
          onClick={() =>
            apply({ removed: [...removed, ...chips.map((c) => c.index)] })
          }
        >
          Clear automatic filters
        </button>
      )}
      {!literal && (
        <button
          title="Keep explicit fields and Boolean operators"
          onClick={() => apply({ literal: true })}
        >
          Search literally
        </button>
      )}
      {edit && (
        <form
          aria-label="Adjust calendar dates"
          onKeyDown={(e) => {
            if (e.ctrlKey || e.metaKey || e.nativeEvent.isComposing) return;
            e.stopPropagation();
            if (e.key === "Escape") {
              e.preventDefault();
              close();
            }
          }}
          onSubmit={(e) => {
            e.preventDefault();
            if (edit.from || edit.to)
              apply({
                ...choices,
                edits: [
                  ...(choices?.edits ?? []).filter(
                    (v) => v.index !== edit.index,
                  ),
                  edit,
                ],
              });
          }}
        >
          <strong>Replace with whole days</strong>
          <label>
            From{" "}
            <input
              autoFocus
              type="date"
              value={edit.from}
              max={edit.to || undefined}
              onChange={(e) => set({ ...edit, from: e.target.value })}
            />
          </label>
          <label>
            Through{" "}
            <input
              type="date"
              value={edit.to}
              min={edit.from || undefined}
              onChange={(e) => set({ ...edit, to: e.target.value })}
            />
          </label>
          <button className="primary" disabled={!edit.from && !edit.to}>
            Apply dates
          </button>
          <button type="button" onClick={close}>
            Cancel
          </button>
        </form>
      )}
    </section>
  );
}
