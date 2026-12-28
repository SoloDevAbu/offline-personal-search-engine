import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { message } from "../services";

type Preference = {
  enabled: boolean;
  key: string;
  suggested: string;
  error?: string;
};
export function Shortcut({ mac }: { mac: boolean }) {
  const [value, set] = useState<Preference>();
  const [record, listen] = useState(false);
  const [busy, wait] = useState(false);
  const [error, fail] = useState("");
  useEffect(() => {
    void invoke<Preference>("shortcut")
      .then(set)
      .catch((e) => fail(message(e)));
  }, []);
  async function save(enabled: boolean, key: string) {
    wait(true);
    listen(false);
    fail("");
    try {
      set(await invoke<Preference>("shortcut", { enabled, key }));
    } catch (e) {
      fail(message(e));
    } finally {
      wait(false);
    }
  }
  return (
    <section className="shortcut">
      <h3>Floating search</h3>
      <p>
        Search from any app while Offline Search is running. Closing the
        launcher clears your query.
      </p>
      {value?.key && (
        <div className="buttons">
          <label>
            <input
              type="checkbox"
              disabled={busy}
              checked={value.enabled}
              onChange={(e) => void save(e.currentTarget.checked, value.key)}
            />{" "}
            Enable global shortcut
          </label>
          <button
            type="button"
            disabled={busy}
            aria-label="Record shortcut"
            aria-pressed={record}
            onBlur={() => listen(false)}
            onClick={() => {
              fail("");
              listen(!record);
            }}
            onKeyDown={(e) => {
              if (!record || e.nativeEvent.isComposing || e.key === "Tab")
                return;
              e.preventDefault();
              e.stopPropagation();
              if (e.key === "Escape") {
                listen(false);
                fail("");
                return;
              }
              if (
                e.repeat ||
                ["Control", "Alt", "Shift", "Meta"].includes(e.key)
              )
                return;
              if (
                !(e.ctrlKey || e.altKey || e.metaKey) ||
                !/^(Key[A-Z]|Digit[0-9]|Space)$/.test(e.code)
              ) {
                fail(
                  "Hold Ctrl, Alt or Command and press a letter, number or Space.",
                );
                return;
              }
              void save(
                value.enabled,
                [
                  e.ctrlKey && "Ctrl",
                  e.altKey && "Alt",
                  e.shiftKey && "Shift",
                  e.metaKey && "Super",
                  e.code,
                ]
                  .filter(Boolean)
                  .join("+"),
              );
            }}
          >
            {record
              ? "Press shortcut…"
              : value.key
                  .replace("Super", mac ? "⌘" : "Super")
                  .replace("Alt", mac ? "Option" : "Alt")
                  .replace(/Key|Digit/g, "")
                  .replaceAll("+", " + ")}
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={() => void save(value.enabled, value.suggested)}
          >
            Reset shortcut
          </button>
        </div>
      )}
      <small role="status">
        {error ||
          value?.error ||
          (record
            ? "Press Escape to cancel."
            : "Select the keys above to record a new shortcut.")}
      </small>
    </section>
  );
}
