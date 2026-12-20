import fs from "node:fs";
import { spawnSync } from "node:child_process";
const read = (name) =>
  fs.existsSync("reports/" + name + ".json")
    ? JSON.parse(fs.readFileSync("reports/" + name + ".json"))
    : null;
const lines = [
  "## Native verification · " + process.platform + " " + process.arch,
];
function row(name, data) {
  if (data)
    lines.push(
      "- " +
        name +
        " " +
        Object.entries(data)
          .filter(([, v]) => Number.isFinite(v))
          .map(([k, v]) => k + "=" + Number(v.toFixed(3)))
          .join(" "),
    );
}
for (const { check, result, ms } of read("validation")?.results ?? [])
  lines.push("- " + result + " " + check + " (" + ms + " ms)");
const installer = read("installer");
if (installer)
  lines.push(
    "- " +
      installer.bundle +
      " " +
      installer.bytes +
      " bytes SHA-256 " +
      installer.sha256 +
      " installed smoke and cleanup " +
      (installer.installed ? "PASSED" : "FAILED"),
  );
const full = read("full");
if (full) {
  row(full.key, full.metrics);
  if (fs.existsSync("benchmarks/" + full.key + ".json")) {
    const check = spawnSync(
      process.execPath,
      ["scripts/benchmarks/compare.mjs"],
      { stdio: "inherit" },
    );
    if (check.status !== 0) process.exitCode = 1;
    lines.push(
      "- Compatible comparison " + (check.status === 0 ? "PASSED" : "FAILED"),
    );
  } else
    lines.push("- Initial measurement requiring review. No matching baseline.");
}
row("Interaction", read("interaction"));
const desktop = read("desktop");
for (const mode of ["session", "restart", "soak"]) {
  const summary = desktop?.[mode]?.summary;
  if (!summary) continue;
  row(mode, { shutdownMs: desktop[mode].shutdownMs });
  if (mode === "soak" && !desktop[mode].minimized)
    lines.push("- Minimization unconfirmed");
  for (const key of ["total", "scroll"]) row(key, summary[key]);
  for (const [phase, data] of Object.entries(summary.usage)) {
    if (
      !/^(fresh|postIndex|existing|background|search1|settled\d+|recover\d+|minimized)$/.test(
        phase,
      )
    )
      continue;
    for (const [group, metrics] of Object.entries(data.groups))
      row(mode + " " + phase + " " + group, metrics);
  }
  for (const item of desktop[mode].storage ?? []) row("Storage", item);
}
const search = read("search");
for (const tier of search?.tiers ?? []) {
  row(String(tier.count), tier);
  for (const family of ["searchMs", "extendedMs", "repeatMs"]) {
    const entries = Object.entries(tier[family] ?? {}).filter(
      ([, v]) => v?.p95,
    );
    if (entries.length)
      row(
        family + " p95",
        Object.fromEntries(entries.map(([k, v]) => [k, v.p95])),
      );
  }
}
row("Concurrent search", search?.physical?.during);
row("Text indexing", search?.sustained?.textDuration);
const body = lines.join("\n") + "\n";
console.log(body);
if (process.env.GITHUB_STEP_SUMMARY)
  fs.appendFileSync(process.env.GITHUB_STEP_SUMMARY, body);
