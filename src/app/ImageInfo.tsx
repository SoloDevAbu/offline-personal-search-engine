import { useState } from "react";
import type { Photo } from "../services";

const hex = (rgb: number) =>
  "#" + rgb.toString(16).padStart(6, "0").toUpperCase();
function name(rgb: number) {
  const [r, g, b] = [rgb >> 16, (rgb >> 8) & 255, rgb & 255];
  const top = Math.max(r, g, b),
    span = top - Math.min(r, g, b);
  if (span < 16) return top < 40 ? "Black" : top > 225 ? "White" : "Gray";
  const hue =
    top === r
      ? (g - b) / span
      : top === g
        ? 2 + (b - r) / span
        : 4 + (r - g) / span;
  return [
    "Red",
    "Orange",
    "Yellow",
    "Lime",
    "Green",
    "Teal",
    "Cyan",
    "Azure",
    "Blue",
    "Violet",
    "Magenta",
    "Pink",
  ][Math.round((hue + 6) * 2) % 12];
}
function ratio(w: number, h: number) {
  let x = w,
    y = h;
  while (y) [x, y] = [y, x % y];
  return w / x + ":" + h / x;
}
export function ImageLine({ p }: { p: Photo }) {
  return (
    <small className="image-line">
      {p.palette.map(({ rgb, weight }, i) => (
        <span
          key={i}
          style={{ backgroundColor: hex(rgb) }}
          title={name(rgb) + " " + weight / 100 + "%"}
          aria-hidden="true"
        />
      ))}
      {p.format} · {p.width} × {p.height} · {ratio(p.width, p.height)}
    </small>
  );
}
export function ImageInfo({
  p,
  search,
}: {
  p: Photo;
  search: (s: string) => void;
}) {
  const [message, set] = useState("");
  const { width: w, height: h, rotation: r } = p;
  const taken = p.taken
    ?.toString()
    .replace(/^(\d{4})(\d\d)(\d\d)$/, "$1-$2-$3");
  const camera = [p.make, p.model].filter(Boolean).join(" ");
  const settings = [
    p.iso && "ISO " + p.iso,
    p.aperture && "ƒ/" + Number(p.aperture.toPrecision(3)),
    p.exposure &&
      (p.exposure < 1 ? "1/" + Math.round(1 / p.exposure) : p.exposure) + " s",
    p.focal && p.focal + " mm",
  ]
    .filter(Boolean)
    .join(" · ");
  const summary = [
    p.space,
    p.transparent && "Transparency",
    p.animated ? "Animated" : p.animated === false ? "Still" : null,
    p.frames && p.frames > 1 && p.frames + " frames",
    p.grayscale && "Grayscale",
  ]
    .filter(Boolean)
    .join(" · ");
  return (
    <section className="photo" aria-label="Image details">
      <b>
        {p.format} · {w} × {h} · {ratio(w, h)}
      </b>
      <small>
        {w === h ? "Square" : w > h ? "Landscape" : "Portrait"} ·{" "}
        {Number(((w * h) / 1e6).toPrecision(3))} MP
      </small>
      {r !== 1 && (
        <small>
          Stored {r >= 5 ? h : w} × {r >= 5 ? w : h} · EXIF {r}
        </small>
      )}
      {summary && <small>{summary}</small>}
      {p.palette.length > 0 && (
        <>
          <small>Palette · dominant first</small>
          {p.palette.map(({ rgb, weight }, i) => {
            const code = hex(rgb);
            return (
              <div className="color-actions" key={i}>
                <button
                  title={"Search for " + name(rgb)}
                  aria-label={"Search for " + name(rgb) + " " + code}
                  onClick={() => search(code)}
                >
                  <span style={{ backgroundColor: code }} />
                  {code} <small>{Number((weight / 100).toFixed(1))}%</small>
                </button>
                <button
                  aria-label={"Copy " + code}
                  onClick={async () => {
                    try {
                      await navigator.clipboard.writeText(code);
                      set("Copied " + code);
                    } catch {
                      set("Clipboard unavailable");
                    }
                  }}
                >
                  Copy
                </button>
              </div>
            );
          })}
          <small role="status">{message}</small>
          <small>
            {(p.brightness ?? 0) < 50 ? "Dark" : "Light"} · Brightness{" "}
            {p.brightness}% · Saturation {p.saturation}%
          </small>
        </>
      )}
      {camera && <div>{camera}</div>}
      {taken && <div>Taken {taken}</div>}
      {settings && <small>{settings}</small>}
    </section>
  );
}
