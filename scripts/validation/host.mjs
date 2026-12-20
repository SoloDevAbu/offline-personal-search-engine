import { execFileSync } from "node:child_process";
import assert from "node:assert/strict";
const [arch, target] = {
  win32: ["x64", "x86_64-pc-windows-msvc"],
  darwin: ["arm64", "aarch64-apple-darwin"],
  linux: ["x64", "x86_64-unknown-linux-gnu"],
}[process.platform];
assert.equal(process.arch, arch);
assert(
  execFileSync("rustc", ["-vV"], { encoding: "utf8" }).includes(
    "host: " + target,
  ),
  "Expected " + target,
);
if (process.platform === "darwin")
  assert.equal(
    execFileSync("uname", ["-m"], { encoding: "utf8" }).trim(),
    "arm64",
  );
