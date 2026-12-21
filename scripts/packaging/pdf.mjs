// Feed original compressed fixtures to the production worker without any
// test-only IPC or file-path arguments in the installed application.
import assert from "node:assert/strict";
import fs from "node:fs";
import { execFileSync } from "node:child_process";
import path from "node:path";

const [, , binary, resources] = process.argv;
if (resources) {
  assert.deepEqual(
    fs.readFileSync(path.join(resources, "PDF-NOTICES.txt")),
    fs.readFileSync("src-tauri/PDF-NOTICES.txt"),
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
