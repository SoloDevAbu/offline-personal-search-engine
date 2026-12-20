import fs from "node:fs";
import assert from "node:assert/strict";
const read = (p) => JSON.parse(fs.readFileSync(p, "utf8"));
const current = read(process.argv[2] || "reports/full.json");
const base = read(process.argv[3] || "benchmarks/" + current.key + ".json");
for (const field of [
  "key",
  "hardware",
  "platform",
  "arch",
  "mode",
  "method",
  "budgetVersion",
  "samples",
])
  assert.deepEqual(current[field], base[field], field + " mismatch");
for (const [key, value] of Object.entries(base.metrics)) {
  const next = current.metrics[key];
  assert(Number.isFinite(next), key + " missing");
  console.log(key, value, "→", next);
  const gate = {
    bundleBytes: 1.05,
    exeBytes: 1.1,
    sqliteInitMs: 2,
    sqliteQueryMs: 2,
  }[key];
  if (gate && next > value * gate) {
    console.error("Regression", key);
    process.exitCode = 1;
  }
}
