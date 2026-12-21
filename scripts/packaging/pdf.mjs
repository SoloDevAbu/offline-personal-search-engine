// Feed original compressed fixtures to the production worker without any
// test-only IPC or file-path arguments in the installed application.
import assert from "node:assert/strict";
import fs from "node:fs";
import { execFileSync } from "node:child_process";
import path from "node:path";

const [, , binary, resources] = process.argv;
if (resources) {
  for (const notice of ["PDF-NOTICES.txt", "OFFICE-NOTICES.txt"])
    assert.deepEqual(
      fs.readFileSync(path.join(resources, notice)),
      fs.readFileSync("src-tauri/" + notice),
    );
}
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
