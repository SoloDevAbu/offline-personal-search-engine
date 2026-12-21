import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const run = (tool, ...args) =>
  execFileSync(tool, args, { stdio: "inherit", timeout: 180000 });
const windows = (flag, file) =>
  run(
    "powershell.exe",
    "-NoProfile",
    "-NonInteractive",
    "-File",
    "scripts/packaging/smoke.ps1",
    flag,
    path.resolve(file),
  );
export function launch(binary) {
  if (process.platform === "win32") return windows("-Binary", binary);
  run("lipo", binary, "-verify_arch", "arm64");
  run("swift", "scripts/packaging/smoke.swift", path.resolve(binary));
}

export function smoke(installer) {
  if (process.platform === "win32") return windows("-Installer", installer);
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "offline-smoke-"));
  const mount = path.join(root, "volume");
  const app = path.join(root, "Installed.app");
  let mounted = false;
  try {
    run(
      "hdiutil",
      "attach",
      "-readonly",
      "-nobrowse",
      "-mountpoint",
      mount,
      installer,
    );
    mounted = true;
    run("ditto", path.join(mount, "Offline Personal Search Engine.app"), app);
    run("hdiutil", "detach", mount);
    mounted = false;
    run("plutil", "-lint", path.join(app, "Contents/Info.plist"));
    run(
      process.execPath,
      "scripts/packaging/pdf.mjs",
      path.join(app, "Contents/MacOS/offline-search"),
      path.join(app, "Contents/Resources"),
    );
    launch(path.join(app, "Contents/MacOS/offline-search"));
  } finally {
    if (mounted) run("hdiutil", "detach", mount);
    fs.rmSync(root, { recursive: true });
  }
}
