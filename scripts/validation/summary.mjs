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
const pending = read("current-check")?.name;
if (pending) lines.push("- BLOCKED interrupted during " + pending);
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
for (const [kind, stage] of Object.entries(read("sqlite-stages") ?? {}))
  row("SQLite stages " + kind, {
    ...stage.median,
    migrations: stage.migrations,
  });
const full = read("full");
if (!full) row("Before desktop probe", read("prelaunch"));
if (full) {
  row(full.key, full.metrics);
  row("Host", full.hardware);
  for (const [k, target] of Object.entries(
    JSON.parse(fs.readFileSync("benchmarks/budgets.json")).targets,
  )) {
    if (full.metrics[k] >= target) lines.push("- Target missed " + k);
  }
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
for (const [i, launch] of (read("launches") ?? []).entries())
  row("Launch " + (i + 1), launch);
row("Advanced visible", read("advanced-visible"));
row("Interaction", read("interaction"));
row("Feature process", read("interaction")?.functionalRun);
for (const [key, value] of Object.entries(read("os") ?? {}))
  lines.push("- OS " + key + " " + value);
for (const [mode, data] of Object.entries(read("shell") ?? {})) {
  row("Shell " + mode, data.timing);
  for (const [group, metrics] of Object.entries(data.groups))
    row("Shell " + mode + " " + group, metrics);
}
const desktop = read("desktop");
for (const mode of ["session", "restart", "soak"]) {
  const summary = desktop?.[mode]?.summary;
  if (!summary) continue;
  row(mode, { shutdownMs: desktop[mode].shutdownMs });
  if (mode === "soak") row("Retention", summary.retention);
  if (mode === "soak" && !desktop[mode].minimized)
    lines.push("- Minimization unconfirmed");
  for (const key of ["total", "scroll"]) row(key, summary[key]);
  if (mode === "session")
    for (const phase of [
      "database",
      "scheduleAndWait",
      "serialize",
      "dispatch",
      "ipc",
      "present",
    ])
      row("Delivery " + phase, summary[phase]);
  for (const [phase, data] of Object.entries(summary.usage)) {
    if (
      !/^(fresh|postIndex|existing|background|search1|settled\d+|recover\d+|cooldown|live(?:Off|On|Recovery)(?:Idle)?|minimized|hiddenIndex|restored(?:Idle|First|Second)|lifecycle)$/.test(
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
row("Date parser", search?.dateParser);
row("Write amplification", search?.writes);
for (const key of ["simpleUs", "complexUs", "calendarUs"])
  row("Date parser " + key, search?.dateParser?.[key]);
row("Dates during scan", search?.physical?.dateDuring);
row("Date cancellation", search?.physical?.dateCancel);
for (const tier of search?.tiers ?? []) {
  row(String(tier.count), tier);
  row("Smart lookup " + tier.count, tier.smartMs?.smartRetrieval);
  row("Fusion " + tier.count, tier.smartMs?.fusion);
  row("Storage bytes " + tier.count, {
    ...tier.allocatedBytes,
    ...tier.vectorCosts,
  });
  row(
    "Stage medians " + tier.count,
    Object.fromEntries(
      Object.entries(tier.stages ?? {})
        .filter(([, v]) => v?.p50 != null)
        .map(([k, v]) => [k, v.p50]),
    ),
  );
  row("First query " + tier.count, {
    filename: tier.searchMs?.filenameFirstMs,
    common: tier.searchMs?.commonFirstMs,
    filenameWarm: tier.searchMs?.filenameWarm?.p50,
    commonWarm: tier.searchMs?.commonWarm?.p50,
  });
  row("Privacy " + tier.count, tier.privacy);
  row("Visual " + tier.count, tier.visualMs);
  row("Vision search " + tier.count, tier.visualMs?.visualRetrieval);
  row("Semantic " + tier.count, tier.semanticMs);
  row("Retrieval " + tier.count, tier.semanticMs?.retrieval);
  for (const label of [
    "month",
    "monthStructured",
    "combined",
    "combinedStructured",
  ])
    row("Dates " + tier.count + " " + label, tier.dateMs?.[label]);
  for (const label of ["palette", "visual"])
    row("Color " + tier.count + " " + label, tier.advancedMs?.[label]);
  row("Broad", tier.extendedMs?.broad);
  if (tier.targetMisses?.length)
    lines.push("- Search target missed " + tier.targetMisses.join(", "));
  if (tier.advancedMisses?.length)
    lines.push("- Advanced target missed " + tier.advancedMisses.join(", "));
  row("Advanced resources " + tier.count, tier.advancedMs);
  for (const family of ["searchMs", "extendedMs", "repeatMs", "advancedMs"]) {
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
row("OCR accuracy", read("ocr-accuracy"));
row("OCR", read("ocr"));
row("Vision", read("vision"));
row("Launcher", read("launcher"));
row("Smart", read("smart"));
row("Smart visible", read("smart-visible"));
row("Semantic", read("semantic"));
row("Preview", read("preview"));
const visible = read("preview-visible");
row("Preview visible", visible);
if (visible)
  lines.push(
    "- Native media audio=" + visible.audio + " video=" + visible.video,
  );
row("Monitoring", read("monitor"));
const monitor = read("monitor");
if (monitor)
  row(
    "Resource modes",
    Object.fromEntries(
      Object.entries(monitor).filter(([key]) =>
        /^(Balanced|BatterySaver|Performance|resourceFiles)/.test(key),
      ),
    ),
  );
for (const [group, metrics] of Object.entries(read("pdf") ?? {}))
  if (typeof metrics === "object") row("PDF " + group, metrics);
for (const [group, metrics] of Object.entries(read("office") ?? {}))
  if (typeof metrics === "object") row("Office " + group, metrics);
for (const [group, metrics] of Object.entries(read("images") ?? {}))
  if (typeof metrics === "object") row("Image " + group, metrics);
row("Physical", search?.physical);
row("Concurrent search", search?.physical?.during);
row("Advanced during scan", search?.physical?.advancedDuring);
row("Cancel to latest", search?.physical?.cancelToLatest);
row("Sustained", search?.sustained);
row("Text indexing", search?.sustained?.textDuration);
const body = lines.join("\n") + "\n";
console.log(body);
if (process.env.GITHUB_STEP_SUMMARY)
  fs.appendFileSync(process.env.GITHUB_STEP_SUMMARY, body);

// Keep actionable evidence available via the Checks API, even for readers
// without access to the separate log storage service.
if (process.env.GITHUB_ACTIONS === "true") {
  const notice = (title, content, level = "notice") =>
    console.log(
      "::" +
        level +
        " title=" +
        title +
        "::" +
        content
          .replaceAll("%", "%25")
          .replaceAll("\r", "%0D")
          .replaceAll("\n", "%0A"),
    );
  if (
    fs.existsSync("reports/validation.log") &&
    (pending || read("validation")?.results.some((r) => r.result !== "PASSED"))
  ) {
    // Failed runs can have ten full measurement notices. Give the failure
    // its own annotation first so the Checks API retains the failing test.
    const diagnostics = fs
      .readFileSync("reports/validation.log", "utf8")
      .split(/\r?\n/)
      .map((line) => line.trimStart())
      .filter(
        (line) =>
          /^(?:perf:full |installer and cleanup |production window and exit |.*(?:[A-Za-z]+Error|assertion failed|Error: linking)|error(?:\[E\d+\])?:|[\w.]*Error:|thread '.+' panicked at|test [\w:]+ \.\.\. FAILED|.*\bfailed window|.*Error: Command failed:|.*\.ps1 : |.*\bfatal error:|session |soak |restart |.*\bfailed to bundle|.*bwrap:|.*\bBudget exceeded)/i.test(
            line,
          ) && !/https?:|token=|secret|authorization|password/i.test(line),
      )
      .map((s) => s.slice(0, 240));
    if (diagnostics.length)
      notice(
        "Validation diagnostics",
        [
          ...new Set(
            diagnostics
              .filter((line) => !/^(session|soak|restart) /.test(line))
              .concat(diagnostics.slice(-6)),
          ),
        ]
          .slice(0, 32)
          .join("\n")
          .slice(0, 3600),
        "error",
      );
  }
  // GitHub truncates annotation messages at 4 KiB.
  let chunk = "",
    part = 1;
  for (const line of lines) {
    if (Buffer.byteLength(chunk + line) > 3950) {
      notice("Validation and measurements " + part++, chunk.trimEnd());
      chunk = "";
    }
    chunk += line + "\n";
  }
  if (chunk) notice("Validation and measurements " + part, chunk.trimEnd());
}
