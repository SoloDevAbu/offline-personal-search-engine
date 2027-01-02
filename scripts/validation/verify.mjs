import { checkHostGraph } from "../packaging/notices.mjs";
import { launch } from "../packaging/installed.mjs";
import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import { measure } from "../benchmarks/run.mjs";
const full = process.argv[2] === "full";
const { scripts } = JSON.parse(fs.readFileSync("package.json", "utf8"));
const results = [];
const started = performance.now();
fs.mkdirSync("reports", { recursive: true });

// Run only fixed repository commands in the pnpm script PATH, avoiding a
// package-manager startup per gate. Never interpolate user-supplied arguments.
function check(name, action) {
  const start = performance.now();
  if (process.env.GITHUB_ACTIONS === "true") {
    console.log("Starting", name);
    fs.writeFileSync("reports/current-check.json", JSON.stringify({ name }));
  }
  let status = null,
    result = "BLOCKED";
  try {
    if (action === undefined) {
      const child = spawnSync(scripts[name] ?? name, {
        shell: true,
        stdio: "inherit",
      });
      if (child.error) throw child.error;
      status = child.status;
      result = status === 0 ? "PASSED" : "FAILED";
    } else if (action) {
      action();
      status = 0;
      result = "PASSED";
    }
  } catch (error) {
    console.error(name, error);
    status = error.status ?? 1;
    result = "FAILED";
  }
  if (result !== "PASSED") process.exitCode = 1;
  results.push({
    check: name,
    result,
    status,
    ms: Math.round(performance.now() - start),
  });
  fs.writeFileSync(
    "reports/validation.json",
    JSON.stringify(
      {
        full,
        date: new Date().toISOString(),
        elapsedMs: Math.round(performance.now() - started),
        results,
      },
      null,
      2,
    ),
  );
  if (process.env.GITHUB_ACTIONS === "true")
    fs.writeFileSync("reports/current-check.json", "{}");
  return result === "PASSED";
}
for (const name of [
  "policy",
  "test:infra",
  "lint",
  "format:check",
  "typecheck",
  "test",
  "cargo fmt --all --check",
  "cargo clippy --locked --workspace --all-targets -- -D warnings",
  "test:integration",
])
  check(name);
check("locked native dependency notices", checkHostGraph);
const built = check(full ? "build:desktop" : "build");
if (full) {
  const binary =
    "target/release/offline-search" +
    (process.platform === "win32" ? ".exe" : "");
  const production = check(
    "production isolation",
    built
      ? () => {
          for (const file of [
            binary,
            ...fs
              .readdirSync("dist", { recursive: true })
              .filter((f) => f.endsWith(".js"))
              .map((f) => "dist/" + f),
          ]) {
            const bytes = fs.readFileSync(file);
            for (const marker of [
              "OFFLINE_SEARCH_FIXTURE",
              "abu1.sample-v1.",
              "probe_folder",
              "profile_mode",
              "probe_state",
              "revisiontoken5",
              "PROBE_DB",
            ])
              if (bytes.includes(marker))
                throw Error("Test control present: " + marker);
          }
        }
      : null,
  );
  check(
    "production PDF worker",
    production
      ? () =>
          execFileSync(
            process.execPath,
            ["scripts/packaging/pdf.mjs", binary],
            { stdio: "inherit" },
          )
      : null,
  );
  if (process.env.GITHUB_ACTIONS === "true" && process.platform !== "linux")
    check(
      "production window and exit",
      production ? () => launch(binary) : null,
    );
  if (process.env.VERIFY_INSTALLER === "true")
    check(
      "installer and cleanup",
      production
        ? () =>
            execFileSync(
              process.execPath,
              ["scripts/packaging/build.mjs", "verify"],
              { stdio: "inherit" },
            )
        : null,
    );
  check("test:e2e", built ? undefined : null);
}
const kind = full ? "full" : "smoke";
check("perf:" + kind, built ? () => measure(kind) : null);
check(full ? "bench:search" : "bench:quick");
console.table(results);
