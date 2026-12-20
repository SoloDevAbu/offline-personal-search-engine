import { execFileSync } from "node:child_process";
import fs from "node:fs";
import { createHash } from "node:crypto";
const windows = process.argv[2] === "win32";
const target = windows ? "x86_64-pc-windows-msvc" : "aarch64-apple-darwin";
const bundle = windows ? "nsis" : "dmg";
const run = (file, ...args) => execFileSync(file, args, { encoding: "utf8" });
if (
  process.platform !== process.argv[2] ||
  process.arch !== (windows ? "x64" : "arm64") ||
  !run("rustc", "-vV").includes("host: " + target)
)
  throw Error("Requires native " + target);
if (windows) {
  run("where", "link.exe");
  run("where", "rc.exe");
} else {
  run("xcode-select", "-p");
  run("which", "hdiutil", "lipo");
}
const dir = "target/" + target + "/release/bundle/" + bundle;
const start = Date.now();
execFileSync(
  process.execPath,
  [
    process.env.npm_execpath,
    "exec",
    "tauri",
    "build",
    "--target",
    target,
    "--bundles",
    bundle,
    "--",
    "--locked",
  ],
  { stdio: "inherit" },
);
const files = fs
  .readdirSync(dir)
  .filter(
    (f) =>
      f.endsWith(windows ? ".exe" : ".dmg") &&
      fs.statSync(dir + "/" + f).mtimeMs >= start - 1000,
  );
if (files.length !== 1) throw Error("Expected one new installer");
const path = dir + "/" + files[0];
if (windows) {
  const exe = fs.readFileSync(
    "target/" + target + "/release/offline-search.exe",
  );
  if (
    exe.readUInt16LE(exe.readUInt32LE(60) + 4) !== 0x8664 ||
    !fs.readFileSync(path).includes(Buffer.from("NullsoftInst"))
  )
    throw Error("Invalid x64 binary or NSIS installer");
} else {
  run(
    "lipo",
    "-verify_arch",
    "arm64",
    "target/" + target + "/release/offline-search",
  );
  run("hdiutil", "verify", path);
}
const hash = createHash("sha256");
for await (const buffer of fs.createReadStream(path)) hash.update(buffer);
const sum = hash.digest("hex");
fs.writeFileSync(path + ".sha256", sum + "  " + files[0] + "\n");
console.log(path, fs.statSync(path).size, "bytes", sum);
