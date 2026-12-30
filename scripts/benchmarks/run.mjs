import os from "node:os";
import fs from "node:fs";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { pathToFileURL } from "node:url";
import assert from "node:assert/strict";

const run = (file, ...args) =>
  execFileSync(file, args, { encoding: "utf8", maxBuffer: 8e6 }).trim();
const pnpm = (...args) =>
  run(process.execPath, process.env.npm_execpath, ...args);
// Standalone commands always build their own inputs. The validation runner
// calls measure only after its production build succeeded in this invocation.
if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const kind = process.argv[2];
  assert(["full", "smoke", "native"].includes(kind));
  if (kind !== "native") pnpm(kind === "full" ? "build:desktop" : "build");
  measure(kind);
}
export function measure(kind) {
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
    metrics[name] = [...data].sort((a, b) => a - b)[
      Math.floor(data.length / 2)
    ];
  };
  fs.mkdirSync("reports", { recursive: true });
  if (kind !== "native") {
    record("bundleBytes", [
      fs
        .readdirSync("dist", { recursive: true })
        .map((f) => fs.statSync("dist/" + f))
        .reduce((s, f) => s + (f.isFile() ? f.size : 0), 0),
    ]);
    const output = run(
      "cargo",
      "bench",
      "--locked",
      "-p",
      "storage",
      "--bench",
      "sqlite",
    ).split("\n");
    const rows = output
      .filter((x) => x.startsWith("sqlite "))
      .map((l) => l.split(" ").slice(1).map(Number));
    writeSqliteStages(output);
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
      record("exeBytes", [fs.statSync(bin).size]);
      // Preserve production measurements even if the later instrumented run fails.
      fs.writeFileSync("reports/prelaunch.json", JSON.stringify(metrics));
    }
    // Keep the test callback out of dist. Cargo tracks TAURI_CONFIG as a build input.
    pnpm(
      "exec",
      "vite",
      "build",
      "--mode",
      "probe",
      "--outDir",
      "reports/probe-dist",
    );
    execFileSync(
      "cargo",
      [
        "build",
        "--release",
        "--locked",
        "-p",
        "offline-search",
        "--features",
        "probe,custom-protocol",
      ],
      {
        stdio: "inherit",
        env: {
          ...process.env,
          TAURI_CONFIG: JSON.stringify({
            build: { frontendDist: "../reports/probe-dist" },
          }),
        },
      },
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
    // A service launcher or WebView can also write to stdout. Read only
    // this invocation's structured evidence after a successful child exit.
    const launches = "reports/launches.json";
    fs.rmSync(launches, { force: true });
    const [launcher, ...args] = command;
    execFileSync(
      launcher,
      [
        ...args,
        "scripts/benchmarks/native.py",
        bin,
        kind === "full" ? "4" : "1",
        ...(platform === "linux" && !process.env.DISPLAY
          ? ["--private-xvfb"]
          : []),
      ],
      { stdio: "inherit", timeout: 900000, killSignal: "SIGKILL" },
    );
    const results = JSON.parse(fs.readFileSync(launches, "utf8"));
    fs.writeFileSync(
      "reports/" + kind + "-processes.json",
      JSON.stringify(results, null, 2),
    );
    assert.equal(results.length, kind === "full" ? 4 : 1);
    record("coldMs", [results[0].startupMs]);
    if (results.length > 1)
      record(
        "warmMs",
        results.slice(1).map((r) => r.startupMs),
      );
    for (const name of ["ipcMs", "renderMs", "idleCpuPct", "idleMB", "peakMB"])
      record(
        name,
        results.map((r) => r[name]),
      );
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
  fs.writeFileSync(
    "reports/" + kind + ".json",
    JSON.stringify(report, null, 2),
  );
  console.log(key, metrics);
  for (const [name, max] of Object.entries(budget.gates))
    if (metrics[name] >= max) {
      console.error("Over budget", name);
      throw Error("Budget exceeded: " + name);
    }
  for (const [name, max] of Object.entries(budget.targets))
    if (metrics[name] >= max) console.warn("Target missed", name);
}

// A supplemental decomposition, separate from the unchanged 25-open gate.
// A skipped transaction has no duration. Never report it as a zero.
export function writeSqliteStages(lines) {
  const fields = [
    "seedMs",
    "connectMs",
    "walMs",
    "setupMs",
    "lockMs",
    "schemaMs",
    "commitMs",
    "totalMs",
    "closeMs",
  ];
  const stages = {};
  for (const kind of ["fresh", "empty", "reopen"]) {
    const raw = lines
      .filter((line) => line.startsWith("sqliteStage " + kind + " "))
      .map((line) => {
        const values = line.split(" ").slice(2);
        assert.equal(values.length, fields.length);
        return Object.fromEntries(
          fields.map((field, i) => {
            const value = values[i];
            if (value === "NA" && i >= 4 && i <= 6 && kind !== "empty")
              return [field, null];
            assert(
              value && Number.isFinite(Number(value)) && Number(value) >= 0,
            );
            return [field, Number(value)];
          }),
        );
      });
    assert.equal(raw.length, 15);
    const median = {};
    for (const field of fields) {
      const values = raw
        .map((x) => x[field])
        .filter((v) => v !== null)
        .sort((a, b) => a - b);
      if (values.length) median[field] = values[Math.floor(values.length / 2)];
    }
    stages[kind] = {
      median,
      raw,
      migrations: raw.filter((x) => x.schemaMs !== null).length,
    };
  }
  fs.writeFileSync(
    "reports/sqlite-stages.json",
    JSON.stringify(stages, null, 2),
  );
}
