import { useEffect, useLayoutEffect, useState, type RefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import { types } from "./Advanced";
export type Hint = { text: string; term: string; words: string[] };
const fields = [
  "name:",
  "ext:",
  "type:",
  "path:",
  "content:",
  "ocr:",
  "modified:",
  "created:",
  "size:",
  "color:",
  "dominant:",
  "width:",
  "height:",
  "dimensions:",
  "ratio:",
  "orientation:",
  "transparent:",
  "animated:",
  "brightness:",
  "grayscale:",
  "camera:",
  "taken:",
  "AND",
  "OR",
  "NOT",
];
const dates = ["today", "yesterday", "week", "month"];
const phrases = [
  "yesterday",
  "today",
  "this morning",
  "this week",
  "this month",
  "this year",
  "last week",
  "last weekend",
  "last month",
  "last year",
  "last Tuesday",
  "last 24 hours",
  "within the last 7 days",
  "in the past 30 days",
  "since last Monday",
  "between January and March 2025",
];
function completeDate(text: string) {
  const end = text.slice(-40).toLowerCase();
  for (let i = 0; i <= end.length - 3; i++) {
    if (
      i + text.length > end.length &&
      !/[\s(]/.test(text[text.length - end.length + i - 1])
    )
      continue;
    const prefix = end.slice(i);
    if (phrases.some((s) => s.toLowerCase() === prefix)) return;
    const options = phrases.filter((s) => s.toLowerCase().startsWith(prefix));
    if (options.length) return { options, length: prefix.length };
  }
}

export function SearchInput({
  privacy = 0,
  smart,
  semantic,
  visual,
  input,
  text,
  change,
  hint,
}: {
  privacy?: number;
  smart?: boolean;
  semantic?: boolean;
  visual?: boolean;
  input: RefObject<HTMLInputElement | null>;
  text: string;
  change: (v: string) => void;
  hint?: Hint;
}) {
  const [focused, focus] = useState(false);
  const [open, show] = useState(false);
  const [pos, select] = useState(-1);
  const [ext, set] = useState<string[]>([]);
  const token = text.match(/[^\s()]+$/)?.[0] ?? "";
  const [field, prefix] = token.toLowerCase().split(":");
  // Keep the input, caret and IME session intact. Only derived completions
  // and their outstanding requests belong to the previous permissions.
  useLayoutEffect(() => {
    if (privacy) {
      set([]);
      show(false);
      select(-1);
    }
  }, [privacy]);
  const need =
    privacy % 2 === 0 &&
    focused &&
    open &&
    field === "ext" &&
    prefix !== undefined;
  useEffect(() => {
    if (!need) return;
    let stale = false;
    invoke<string[]>("extensions")
      .then((values) => {
        if (!stale && Array.isArray(values)) set(values);
      })
      .catch(() => {});
    return () => {
      stale = true;
    };
  }, [need, privacy]);
  const typo = hint?.text === text ? hint : undefined;
  const phrase =
    focused && open && prefix === undefined ? completeDate(text) : undefined;
  function completions() {
    if (!focused || !open || text.split('"').length % 2 === 0) return [];
    if (phrase) return phrase.options;
    if (typo) return typo.words;
    if (prefix === undefined)
      return token.length >= 2
        ? fields.filter((s) => s.toLowerCase().startsWith(field) && s !== token)
        : [];
    const options =
      field === "ext"
        ? ext
        : field === "type"
          ? types
          : field === "modified" || field === "created" || field === "taken"
            ? dates
            : field === "color" || field === "dominant"
              ? [
                  "red",
                  "orange",
                  "yellow",
                  "green",
                  "blue",
                  "purple",
                  "black",
                  "white",
                ]
              : field === "orientation"
                ? ["landscape", "portrait", "square"]
                : ["transparent", "animated", "grayscale"].includes(field)
                  ? ["true", "false"]
                  : field === "brightness"
                    ? ["dark", "light"]
                    : field === "size"
                      ? [">1MB", "<500KB", "1MB..50MB"]
                      : [];
    const head = prefix.slice(0, prefix.lastIndexOf(",") + 1);
    return options
      .map((x) => field + ":" + head + x)
      .filter(
        (x) => x.startsWith(token.toLowerCase()) && x !== token.toLowerCase(),
      );
  }
  const items = completions().slice(0, 7);
  useLayoutEffect(() => {
    if (pos >= 0)
      document
        .getElementById("completion" + pos)
        ?.scrollIntoView?.({ block: "nearest" });
  }, [pos]);
  function apply(word: string) {
    const value = phrase
      ? text.slice(0, -phrase.length) + word
      : typo
        ? text
            .split(/([\s()]+)/)
            .map((part) => {
              const lower = part.toLowerCase();
              return lower === typo.term
                ? word
                : lower === "name:" + typo.term
                  ? "name:" + word
                  : part;
            })
            .join("")
        : text.slice(0, -token.length) + word;
    show(false);
    select(-1);
    change(value);
  }
  return (
    <>
      <input
        ref={input}
        aria-label="Search files"
        placeholder={
          smart
            ? "Describe a file, topic or scene…"
            : visual
              ? "Describe an image, scene or screenshot…"
              : semantic
                ? "Describe the passage you need…"
                : "Search filenames and contents…"
        }
        value={text}
        autoComplete="off"
        spellCheck={false}
        aria-autocomplete="list"
        aria-controls={items.length ? "completions" : undefined}
        aria-activedescendant={items[pos] ? "completion" + pos : undefined}
        onFocus={() => focus(true)}
        onBlur={() => {
          focus(false);
          show(false);
          select(-1);
        }}
        onChange={(e) => {
          select(-1);
          show(true);
          change(e.target.value);
        }}
        onKeyDown={(e) => {
          if (e.nativeEvent.isComposing || e.keyCode === 229) {
            e.stopPropagation();
            return;
          }
          if (!items.length || e.ctrlKey || e.metaKey || e.altKey || e.shiftKey)
            return;
          if (!["ArrowDown", "ArrowUp", "Enter", "Escape"].includes(e.key))
            return;
          e.preventDefault();
          e.stopPropagation();
          if (e.key === "Escape") {
            show(false);
            select(-1);
          } else if (e.key === "Enter") apply(items[pos] ?? items[0]);
          else
            select(
              e.key === "ArrowDown"
                ? (pos + 1) % items.length
                : pos <= 0
                  ? items.length - 1
                  : pos - 1,
            );
        }}
      />
      {!!items.length && (
        <div
          className="completions"
          id="completions"
          role="listbox"
          aria-label="Search suggestions"
        >
          {items.map((word, i) => (
            <div
              role="option"
              id={"completion" + i}
              key={word}
              aria-selected={pos === i}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => apply(word)}
            >
              {typo && !phrase ? "Did you mean " + word + "?" : word}
            </div>
          ))}
        </div>
      )}
    </>
  );
}
