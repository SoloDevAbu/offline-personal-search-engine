import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

export function smoke(installer) {
  const run = (tool, ...args) =>
    execFileSync(tool, args, { stdio: "inherit", timeout: 120000 });
  if (process.platform === "win32") {
    run(
      "powershell.exe",
      "-NoProfile",
      "-NonInteractive",
      "-File",
      "scripts/packaging/smoke.ps1",
      path.resolve(installer),
    );
    return;
  }
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "offline-smoke-"));
  const mount = path.join(root, "volume");
  const app = path.join(root, "Installed.app");
  run(
    "hdiutil",
    "attach",
    "-readonly",
    "-nobrowse",
    "-mountpoint",
    mount,
    installer,
  );
  try {
    run("ditto", path.join(mount, "Offline Personal Search Engine.app"), app);
  } finally {
    run("hdiutil", "detach", mount);
  }
  const binary = path.join(app, "Contents/MacOS/offline-search");
  run("lipo", "-verify_arch", "arm64", binary);
  run("swift", "scripts/packaging/smoke.swift", binary);
}
