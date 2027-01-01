// Feed original compressed fixtures to the production worker without any
// test-only IPC or file-path arguments in the installed application.
import assert from "node:assert/strict";
import { verifyOcr } from "./ocr.mjs";
import fs from "node:fs";
import { execFileSync } from "node:child_process";
import path from "node:path";

const [, , binary, resources] = process.argv;
if (resources) {
  for (const notice of [
    "PDF-NOTICES.txt",
    "OFFICE-NOTICES.txt",
    "IMAGE-NOTICES.txt",
    "OCR-NOTICES.txt",
    "SEMANTIC-NOTICES.txt",
    "VISUAL-NOTICES.txt",
    "LAUNCHER-NOTICES.txt",
    "LICENSE-NOTICES.txt",
  ])
    assert.deepEqual(
      fs.readFileSync(path.join(resources, notice)),
      fs.readFileSync("src-tauri/" + notice),
    );
}
assert.deepEqual(
  fs.readFileSync(path.join(resources ?? path.dirname(binary), "minilm.q8")),
  fs.readFileSync("src-tauri/minilm.q8"),
);
execFileSync(path.resolve(binary), ["--check-semantic-model"], {
  windowsHide: true,
  timeout: 30000,
});
assert.deepEqual(
  fs.readFileSync(path.join(resources ?? path.dirname(binary), "tinyclip.q8")),
  fs.readFileSync("src-tauri/tinyclip.q8"),
);
const dashboard = fs.readFileSync("fixtures/visual/0.png");
const prefix = Buffer.alloc(4);
prefix.writeUInt32LE(dashboard.length);
const canvas = execFileSync(
  path.resolve(binary),
  ["--offline-preview-worker", "224"],
  {
    input: Buffer.concat([prefix, dashboard]),
    windowsHide: true,
    timeout: 15000,
  },
);
assert.equal(canvas.length, 16 + 224 * 224 * 4);
execFileSync(path.resolve(binary), ["--check-visual-model"], {
  input: canvas.subarray(16).filter((_, i) => i % 4 !== 3),
  windowsHide: true,
  timeout: 30000,
});
const extract = (name) =>
  execFileSync(path.resolve(binary), ["--offline-pdf-worker", "262144"], {
    input: fs.readFileSync("fixtures/pdf/" + name + ".pdf"),
    encoding: "utf8",
    timeout: 10000,
    windowsHide: true,
  });
const result = extract("research");
assert.match(result, /^0 4 [0-9a-f]{64}\n/);
assert.match(result.split("\f")[1], /Café Ω: database architecture/);
assert.match(result.split("\f")[3], /machine learning/);
assert.match(extract("scan"), /^4 1 [0-9a-f]{64}\n$/);

for (const [file, units, phrases] of [
  ["Agreement.docx", 0, ["Employment agreement", "Café & Ω", "Citation"]],
  ["Forecast.xlsx", 2, ["Annual revenue", "Sparseedge", "2024-01-01"]],
  [
    "Architecture.pptx",
    2,
    ["Project timeline", "Distributed systems", "Discuss replication"],
  ],
]) {
  const result = execFileSync(
    path.resolve(binary),
    ["--offline-pdf-worker", "262144", file.split(".")[1]],
    {
      input: fs.readFileSync("fixtures/office/" + file),
      encoding: "utf8",
      timeout: 10000,
      windowsHide: true,
    },
  );
  assert.ok(result.startsWith("0 " + units + " "));
  for (const phrase of phrases) assert.ok(result.includes(phrase), file);
  assert.doesNotMatch(result, /Concealed|Undisclosed|Invisible|Uncached/);
}

// Verify the installed application's binary image protocol and codec set.
const frame = (name) => {
  const data = fs.readFileSync("fixtures/images/" + name);
  const n = Buffer.alloc(4);
  n.writeUInt32LE(data.length);
  return Buffer.concat([n, data]);
};
const files = [
  "tiles.png",
  "rotated.jpg",
  "motion.gif",
  "tiles.bmp",
  "tiles.tiff",
  "tiles.webp",
  "vector.svg",
];
const output = execFileSync(path.resolve(binary), ["--offline-image-worker"], {
  input: Buffer.concat(files.map(frame)),
  encoding: "utf8",
  timeout: 15000,
  windowsHide: true,
});
assert.doesNotMatch(output, /excluded-serial|GPSLatitude/);
const photos = output
  .trim()
  .split("\n")
  .map((line) => JSON.parse(line));
assert.deepEqual(
  photos.map(([, status, p]) => [status, p.format]),
  ["PNG", "JPEG", "GIF", "BMP", "TIFF", "WebP", "SVG"].map((f) => [
    f === "SVG" ? 1 : 0,
    f,
  ]),
);
const [tiles, portrait, motion] = photos.map(([, , p]) => p);
assert.deepEqual(tiles.palette, [
  { rgb: 255, weight: 7500 },
  { rgb: 16711680, weight: 2500 },
]);
assert.equal(portrait.width, 90);
assert.equal(portrait.model, "Synthetic 6");
assert.equal(motion.frames, 2);
verifyOcr(binary, resources);

// The installed binary must orient before display and preserve alpha.
for (const [file, w, h] of [
  ["rotated.jpg", 90, 160],
  ["alpha.png", 100, 100],
]) {
  const pixels = execFileSync(
    path.resolve(binary),
    ["--offline-preview-worker", "256"],
    { input: frame(file), timeout: 10000, windowsHide: true },
  );
  assert.deepEqual(
    [0, 4, 8, 12].map((i) => pixels.readUInt32LE(i)),
    [w, h, w, h],
  );
  assert.equal(pixels.length, 16 + w * h * 4);
  if (file === "alpha.png")
    assert.ok(pixels.some((b, i) => i >= 19 && i % 4 === 3 && b === 0));
}
