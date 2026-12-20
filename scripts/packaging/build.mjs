import { smoke } from "./installed.mjs";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import { createHash } from "node:crypto";
const reuse = process.argv[2] === "verify";
const release = reuse || process.argv[2] === "release";
const platform = release ? process.platform : process.argv[2];
if (!["win32", "darwin"].includes(platform))
  throw Error("Requires native Windows x64 or macOS arm64");
if (release && process.env.RELEASE_TEST_HOST !== "1")
  throw Error(
    "Run release checks on a disposable installer host with RELEASE_TEST_HOST=1",
  );
const windows = platform === "win32";
const target = windows ? "x86_64-pc-windows-msvc" : "aarch64-apple-darwin";
const bundle = windows ? "nsis" : "dmg";
const run = (file, ...args) => execFileSync(file, args, { encoding: "utf8" });
if (
  process.platform !== platform ||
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
const output = "target/" + (reuse ? "" : target + "/") + "release/";
const dir = output + "bundle/" + bundle;
const start = Date.now();
execFileSync(
  process.execPath,
  [
    process.env.npm_execpath,
    "exec",
    "tauri",
    ...(reuse
      ? ["bundle", "--ci", "--bundles", bundle]
      : ["build", "--target", target, "--bundles", bundle, "--", "--locked"]),
  ],
  { stdio: "inherit", timeout: reuse ? 600000 : undefined },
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
  const exe = fs.readFileSync(output + "offline-search.exe");
  if (
    JSON.parse(fs.readFileSync("src-tauri/tauri.conf.json")).bundle.windows
      .webviewInstallMode.type !== "offlineInstaller" ||
    fs.statSync(path).size < 100_000_000 ||
    exe.readUInt16LE(exe.readUInt32LE(60) + 4) !== 0x8664 ||
    !fs.readFileSync(path).includes(Buffer.from("NullsoftInst"))
  )
    throw Error("Invalid x64 binary or NSIS installer");
} else {
  run("lipo", output + "offline-search", "-verify_arch", "arm64");
  run("hdiutil", "verify", path);
}
const hash = createHash("sha256");
for await (const buffer of fs.createReadStream(path)) hash.update(buffer);
const sum = hash.digest("hex");
fs.writeFileSync(path + ".sha256", sum + "  " + files[0] + "\n");
console.log(path, fs.statSync(path).size, "bytes", sum);
if (release) {
  fs.mkdirSync("reports", { recursive: true });
  const result = {
    bundle,
    bytes: fs.statSync(path).size,
    sha256: sum,
    installed: false,
  };
  const save = () =>
    fs.writeFileSync("reports/installer.json", JSON.stringify(result));
  save();
  smoke(path);
  result.installed = true;
  save();
}
