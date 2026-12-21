import { execFileSync } from "node:child_process";
import assert from "node:assert/strict";
import os from "node:os";
const [arch, target, label] = {
  win32: ["x64", "x86_64-pc-windows-msvc", "Windows"],
  darwin: ["arm64", "aarch64-apple-darwin", "macOS"],
  linux: ["x64", "x86_64-unknown-linux-gnu", "Linux"],
}[process.platform];
const run = (cmd, ...args) =>
  execFileSync(cmd, args, { encoding: "utf8" }).trim();
assert.equal(process.arch, arch);
assert(
  (arch === "arm64" ? ["arm64"] : ["amd64", "x86_64"]).includes(
    os.machine().toLowerCase(),
  ),
);
if (process.env.GITHUB_ACTIONS) {
  assert.equal(process.env.RUNNER_OS, label);
  assert.equal(process.env.RUNNER_ARCH, arch.toUpperCase());
  assert.equal(process.env.HOST_KIND, "github-hosted");
}
const rust = run("rustc", "-vV");
assert(
  rust.includes("host: " + target) && rust.startsWith("rustc 1.95.0 "),
  target,
);
assert(
  run("rustup", "target", "list", "--installed").split(/\s+/).includes(target),
);
if (process.platform === "darwin") {
  assert.equal(run("uname", "-m"), "arm64");
  assert.equal(run("sysctl", "-in", "sysctl.proc_translated") || "0", "0");
  run("xcode-select", "-p");
  run("xcrun", "--show-sdk-path");
  run("which", "swift", "hdiutil", "lipo");
}
if (process.platform === "win32") {
  for (const exe of ["cl.exe", "link.exe", "rc.exe"]) run("where.exe", exe);
  assert(process.env.WindowsSdkDir && process.env.VSCMD_ARG_TGT_ARCH === "x64");
  run(
    "powershell.exe",
    "-NoProfile",
    "-Command",
    `$ErrorActionPreference='Stop'
 if (-not [Environment]::UserInteractive) { throw 'No interactive desktop' }
 $dirs=@("${"$"}{env:ProgramFiles(x86)}\\Microsoft\\EdgeWebView\\Application", "$env:LOCALAPPDATA\\Microsoft\\EdgeWebView\\Application")
 if (-not ($dirs | Where-Object { Test-Path "$_\\*\\msedgewebview2.exe" })) { throw 'Missing WebView2 Runtime' }`,
  );
}
console.log(label, process.version, arch, target, "native host verified");
