import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

function edits(a, b) {
  let costs = Array.from({ length: b.length + 1 }, (_, j) => j);
  for (let i = 1; i <= a.length; i++) {
    const next = [i];
    for (let j = 1; j <= b.length; j++)
      next.push(
        Math.min(
          costs[j] + 1,
          next[j - 1] + 1,
          costs[j - 1] + Number(a[i - 1] !== b[j - 1]),
        ),
      );
    costs = next;
  }
  return costs[b.length];
}
const folder = "fixtures/ocr/";
export function verifyOcr(binary, resources) {
  const data = fs.readFileSync(
    path.join(resources ?? "src-tauri", "eng.traineddata"),
  );
  assert.equal(
    createHash("sha256").update(data).digest("hex"),
    "7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2",
  );
  const truth = JSON.parse(fs.readFileSync(folder + "truth.json", "utf8"));
  truth["single.pdf"] = truth["scan.tiff"];
  truth["scans.pdf"] = truth["light.png"] + "\f" + truth["scan.tiff"];
  truth["mixed.pdf"] = "\f" + truth["scan.tiff"];
  const input = Object.keys(truth).map((name) => {
    const bytes = fs.readFileSync(folder + name);
    const len = Buffer.alloc(4);
    len.writeUInt32LE(bytes.length + (name.endsWith(".pdf") ? 2 ** 31 : 0));
    return Buffer.concat([len, bytes]);
  });
  const results = execFileSync(
    path.resolve(binary),
    ["--offline-ocr-worker", "262144"],
    {
      input: Buffer.concat(input),
      encoding: "utf8",
      windowsHide: true,
      timeout: 50000,
    },
  )
    .trim()
    .split("\n")
    .map((s) => JSON.parse(s));
  assert.equal(results.length, input.length);
  let charErrors = 0,
    wordErrors = 0,
    chars = 0,
    words = 0;
  for (const [i, [name, expected]] of Object.entries(truth).entries()) {
    const r = results[i];
    assert.equal(r.state, "Recognized", name);
    const clean = (s) => s.trim().replace(/\s+/g, " ");
    const original = clean(expected),
      actual = clean(r.text);
    const ce = edits(original, actual);
    const we = edits(original.split(" "), actual.split(" "));
    const wc = original.split(" ").length;
    charErrors += ce;
    wordErrors += we;
    chars += original.length;
    words += wc;
    const small = ["code.webp", "small.gif", "faint.bmp"].includes(name);
    assert.ok(
      ce / original.length <= (small ? 0.1 : 0.04) &&
        we / wc <= (small ? 0.34 : 0.2),
      name + " accuracy regression",
    );
    assert.equal(r.text.split("\f").length, expected.split("\f").length);
    if (name === "mixed.pdf")
      assert.ok(r.text.startsWith("\f") && !r.text.includes("embedded"));
  }
  const report = {
    modelBytes: data.length,
    noticeBytes: fs.statSync("src-tauri/OCR-NOTICES.txt").size,
    fixtures: results.length,
    chars,
    words,
    charErrors,
    wordErrors,
    cer: charErrors / chars,
    wer: wordErrors / words,
    initMs: results[0].init_us / 1000,
  };
  if (!resources) {
    fs.mkdirSync("reports", { recursive: true });
    fs.writeFileSync("reports/ocr-accuracy.json", JSON.stringify(report));
  }
  console.log("English OCR", report);
}
