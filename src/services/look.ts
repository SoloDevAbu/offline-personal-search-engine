import "../styles/look.css";
export const defaults = {
  compact: false,
  scale: 100,
  accent: "Jade",
  contrast: false,
  reduce: false,
  paths: true,
  excerpts: true,
  details: true,
};
export type Look = typeof defaults;

export function readLook(): Look {
  const result = { ...defaults };
  try {
    const saved = JSON.parse(localStorage.getItem("look") || "{}");
    for (const key of Object.keys(result) as (keyof Look)[]) {
      if (typeof saved[key] === "boolean" && typeof defaults[key] === "boolean")
        Object.assign(result, { [key]: saved[key] });
    }
    if ([100, 115, 130, 150].includes(saved.scale)) result.scale = saved.scale;
    if (["Blue", "Plum"].includes(saved.accent)) result.accent = saved.accent;
  } catch {
    /* Invalid preferences are local to this view. */
  }
  return result;
}
export function applyLook(p: Look) {
  const el = document.documentElement;
  el.style.fontSize = p.scale + "%";
  el.dataset.accent = p.accent;
  for (const k of ["compact", "contrast", "reduce"] as const)
    el.classList.toggle(k, p[k]);
}
