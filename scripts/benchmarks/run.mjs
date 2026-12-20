import os from "node:os";
import fs from "node:fs";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
const kind = process.argv[2];
const run = (file, ...args) =>
  execFileSync(file, args, { encoding: "utf8", maxBuffer: 8e6 }).trim();
const pnpm = (...args) =>
  run(process.execPath, process.env.npm_execpath, ...args);
const budget = JSON.parse(fs.readFileSync("benchmarks/budgets.json"));
const hardware = {
  cpu: os.cpus()[0].model,
  cores: os.cpus().length,
  ramGiB: Math.round(os.totalmem() / 2 ** 30),
  class: process.env.BENCH_CLASS || "local",
};
const { platform, arch } = process;
const key = [
  platform,
  arch,
  createHash("sha256")
    .update(JSON.stringify(hardware))
    .digest("hex")
    .slice(0, 12),
  kind,
].join("-");
const metrics = {},
  samples = {},
  raw = {};
const record = (name, data) => {
  if (!data.length || !data.every(Number.isFinite))
    throw Error("Invalid " + name);
  raw[name] = data;
  samples[name] = data.length;
  metrics[name] = [...data].sort((a, b) => a - b)[Math.floor(data.length / 2)];
};
fs.mkdirSync("reports", { recursive: true });
if (kind !== "native") {
  pnpm("build");
  record("bundleBytes", [
    fs
      .readdirSync("dist", { recursive: true })
      .map((f) => fs.statSync("dist/" + f))
      .reduce((s, f) => s + (f.isFile() ? f.size : 0), 0),
  ]);
  const rows = run(
    "cargo",
    "bench",
    "--locked",
    "-p",
    "storage",
    "--bench",
    "sqlite",
  )
    .split("\n")
    .filter((x) => x.startsWith("sqlite "))
    .map((l) => l.split(" ").slice(1).map(Number));
  if (rows.length !== 25) throw Error("Incomplete SQLite benchmark");
  record(
    "sqliteInitMs",
    rows.map((x) => x[0]),
  );
  record(
    "sqliteQueryMs",
    rows.map((x) => x[1]),
  );
}
if (kind !== "smoke") {
  const bin =
    "target/release/offline-search" + (platform === "win32" ? ".exe" : "");
  if (kind === "full") {
    pnpm("build:desktop");
    record("exeBytes", [fs.statSync(bin).size]);
  }
  try {
    pnpm("exec", "vite", "build", "--mode", "probe");
    run(
      "cargo",
      "build",
      "--release",
      "--locked",
      "-p",
      "offline-search",
      "--features",
      "probe,custom-protocol",
    );
    const python = platform === "win32" ? "python" : "python3";
    const command =
      platform === "linux" && !process.env.DISPLAY
        ? ["xvfb-run", "-a", python]
        : [python];
    if (
      platform === "linux" &&
      (process.env.WEBKIT_OVERLAY || process.env.OFFLINE_PROBE === "1")
    )
      command.unshift("bash", "scripts/setup/offline-linux.sh");
    const results = JSON.parse(
      run(
        ...command,
        "scripts/benchmarks/native.py",
        bin,
        kind === "full" ? "4" : "1",
      ),
    );
    record("coldMs", [results[0].startupMs]);
    if (results.length > 1)
      record(
        "warmMs",
        results.slice(1).map((r) => r.startupMs),
      );
    for (const name of Object.keys(results[0]).slice(1))
      record(
        name,
        results.map((r) => r[name]),
      );
  } finally {
    pnpm("build");
  }
}
const report = {
  key,
  hardware,
  platform,
  arch,
  mode: "release",
  commit: run("git", "rev-parse", "HEAD"),
  date: new Date().toISOString(),
  budgetVersion: budget.version,
  method: "v1 median, see docs/BENCHMARKS.md",
  samples,
  metrics,
  raw,
};
fs.writeFileSync("reports/" + kind + ".json", JSON.stringify(report, null, 2));
console.log(key, metrics);
for (const [name, max] of Object.entries(budget.gates))
  if (metrics[name] >= max) {
    console.error("Over budget", name);
    process.exitCode = 1;
  }
for (const [name, max] of Object.entries(budget.targets))
  if (metrics[name] >= max) console.warn("Target missed", name);
