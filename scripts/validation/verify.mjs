import { spawnSync } from "node:child_process";
import fs from "node:fs";
const full = process.argv[2] === "full";
const checks = [
  "policy",
  "lint",
  "format:check",
  "typecheck",
  "test",
  "cargo fmt --all --check",
  "cargo clippy --locked --workspace --all-targets -- -D warnings",
  "test:rust",
  "cargo test --locked -p storage --test persistence",
  "build",
  "perf:smoke",
];
if (full)
  checks.push("test:integration", "test:e2e", "test:native", "perf:full");
fs.mkdirSync("reports", { recursive: true });
const results = [];
for (const check of checks) {
  const [file, ...args] = check.startsWith("cargo ")
    ? check.split(" ")
    : [process.execPath, process.env.npm_execpath, "run", check];
  const { status, error } = spawnSync(file, args, { stdio: "inherit" });
  if (error) console.error(error.message);
  const result = error ? "BLOCKED" : status === 0 ? "PASSED" : "FAILED";
  results.push({ check, result, status });
  if (result !== "PASSED") process.exitCode = 1;
  fs.writeFileSync(
    "reports/validation.json",
    JSON.stringify({ full, date: new Date().toISOString(), results }, null, 2),
  );
}
console.table(results);
