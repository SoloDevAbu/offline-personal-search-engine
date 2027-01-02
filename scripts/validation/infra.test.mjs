import { execFileSync } from "node:child_process";
import { test } from "node:test";
import assert from "node:assert/strict";
import { checkBundle, checkInventory } from "../packaging/notices.mjs";
import { scope } from "./impact.mjs";
import { policy } from "./policy.mjs";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import yaml from "js-yaml";
const load = (name) =>
  yaml.load(fs.readFileSync("docs/ci-templates/" + name + ".yml", "utf8"));
const pr = load("public-pr"),
  manual = load("manual");
test("public PRs have stable checks and cancel superseded revisions only", () => {
  assert.deepEqual(pr.on, {
    pull_request: {
      types: ["opened", "synchronize", "reopened", "ready_for_review"],
    },
  });
  assert.match(
    pr.jobs.verify.if,
    /visibility == 'public' && github.event.repository.private == false/,
  );
  assert.deepEqual(pr.jobs.verify.strategy.matrix.os, [
    "ubuntu-24.04",
    "windows-2025",
    "macos-15",
  ]);
  assert.equal(
    pr.concurrency.group,
    "public-pr-${{ github.event.pull_request.number }}",
  );
  assert.equal(pr.concurrency["cancel-in-progress"], true);
  policy();
});
test("manual verification is for explicit default-branch requests", () => {
  assert.deepEqual(manual.on.workflow_dispatch.inputs.platform.options, [
    "both",
    "windows",
    "macos",
    "acceptance",
  ]);
  assert.equal(manual.on.workflow_dispatch.inputs.package.default, false);
  assert.equal(manual.concurrency["cancel-in-progress"], false);
  assert.match(manual.jobs.native.if, /default_branch/);
});
test("private mode rejects even manual files and unknown visibility fails closed", (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "ci-policy-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  fs.mkdirSync(dir + "/.github/workflows", { recursive: true });
  policy(dir);
  for (const trigger of [
    "push",
    "schedule",
    "pull_request",
    "workflow_dispatch",
  ]) {
    fs.writeFileSync(dir + "/.github/workflows/new.yaml", "on: " + trigger);
    assert.throws(() => policy(dir), /private mode/);
  }
});
test("review copies cannot authorize unsafe job changes", (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "ci-review-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  fs.mkdirSync(dir + "/.github/workflows", { recursive: true });
  fs.writeFileSync(dir + "/.github/ci-mode", "public");
  const copies = [".github/workflows", "docs/ci-templates"];
  for (const folder of copies)
    fs.cpSync("docs/ci-templates", dir + "/" + folder, { recursive: true });
  policy(dir);
  for (const visibility of ["private", "internal", "unknown"])
    assert.throws(() => policy(dir, visibility));
  const content = fs.readFileSync("docs/ci-templates/public-pr.yml", "utf8");
  for (const [from, to] of [
    ["ubuntu-24.04", "ubuntu-larger"],
    ["macos-15", "macos-15-intel"],
    ["windows-2025", "self-hosted"],
    ["pull_request:", "pull_request_target:"],
    ["contents: read", "contents: write"],
    ["cancel-in-progress: true", "cancel-in-progress: false"],
    ["pnpm policy", "gh release create"],
    ["pnpm policy", "actions/upload-artifact"],
    ["persist-credentials: false", "persist-credentials: true"],
    ["actions/checkout@", "actions/checkout@main"],
  ]) {
    for (const folder of copies)
      fs.writeFileSync(
        dir + "/" + folder + "/public-pr.yml",
        content.replace(from, to),
      );
    assert.throws(() => policy(dir), from);
  }
});
test("unknown changes and milestones retain full coverage", () => {
  const plan = (files, event = {}, os = "darwin") => scope(files, event, os);
  assert.deepEqual(plan(["docs/TESTING.md"]), {
    full: false,
    installer: false,
  });
  assert.deepEqual(plan(["src/App.tsx"]), { full: true, installer: false });
  for (const files of [
    [],
    ["Cargo.lock"],
    ["docs/a.md", "scripts/build.mjs"],
    ["src-tauri/src/lib.rs"],
  ])
    assert.deepEqual(plan(files), { full: true, installer: true });
  assert(
    plan(["README.md"], {
      pull_request: {
        head: { ref: "ci/phase-1-2-native-platform-validation" },
      },
    }).installer,
  );
  assert(plan([], { inputs: { platform: "acceptance" } }).installer);
  assert(!plan([], {}, "linux").installer);
});
test("Windows validation preserves MSVC command resolution and all acceptance flags", () => {
  for (const job of [pr.jobs.verify, manual.jobs.native]) {
    const launch = job.steps.filter((step) =>
      step.run?.includes("pnpm verify:full"),
    );
    assert.equal(launch.length, 2);
    const [unix, windows] = launch;
    assert.match(unix.if, /runner.os != 'Windows'/);
    assert.match(windows.if, /runner.os == 'Windows'/);
    assert.equal(windows.shell, "pwsh");
    assert.match(windows.run, /Get-Command link.exe/);
    assert.match(windows.run, /exit \$LASTEXITCODE/);
    assert.deepEqual(windows.env, unix.env);
    assert.equal(
      windows.env.VERIFY_INSTALLER,
      "${{ steps.scope.outputs.installer }}",
    );
  }
});
test("desktop allows local resources and no plugin permissions", () => {
  const read = (name) =>
    JSON.parse(fs.readFileSync("src-tauri/" + name, "utf8"));
  assert.deepEqual(fs.readdirSync("src-tauri/capabilities"), ["main.json"]);
  assert.deepEqual(read("capabilities/main.json").permissions, []);
  const security = read("tauri.conf.json").app.security;
  assert.deepEqual(Object.keys(security), ["csp"]);
  assert.equal(
    security.csp,
    "default-src 'none'; script-src 'self'; connect-src 'self' ipc: http://ipc.localhost; style-src 'self'; img-src 'self'; media-src blob: localmedia://localhost http://localmedia.localhost; base-uri 'none'; object-src 'none'",
  );
});

test("retains filtered integration failures ahead of a full set of benchmark notices", () => {
  const cwd = fs.mkdtempSync(path.join(os.tmpdir(), "validation-"));
  try {
    const reports = path.join(cwd, "reports");
    fs.mkdirSync(reports);
    fs.writeFileSync(
      path.join(reports, "validation.json"),
      JSON.stringify({
        results: [{ check: "test:integration", result: "FAILED", ms: 300 }],
      }),
    );
    fs.writeFileSync(
      path.join(reports, "validation.log"),
      "  test privacy::ownership ... FAILED\r\nerror: token=synthetic-private\r\nError: https://invalid.example/\r\n",
    );
    fs.writeFileSync(
      path.join(reports, "search.json"),
      JSON.stringify({
        tiers: Array.from({ length: 600 }, (_, count) => ({
          count,
          privacy: { reportMs: 1 },
        })),
      }),
    );
    const output = execFileSync(
      process.execPath,
      [path.resolve("scripts/validation/summary.mjs")],
      {
        cwd,
        encoding: "utf8",
        env: {
          ...process.env,
          GITHUB_ACTIONS: "true",
          GITHUB_STEP_SUMMARY: path.join(cwd, "summary.md"),
        },
      },
    );
    const annotations = output
      .split(/\r?\n/)
      .filter((line) => line.startsWith("::"));
    assert.ok(annotations.length > 10);
    assert.equal(
      annotations[0],
      "::error title=Validation diagnostics::test privacy::ownership ... FAILED",
    );
    assert.doesNotMatch(output, /synthetic-private|invalid\.example/);
    assert.match(output, /Privacy 599 reportMs=1/);
  } finally {
    fs.rmSync(cwd, { recursive: true, force: true });
  }
});

test("main ruleset requires PRs and every reviewed native check from GitHub Actions", () => {
  const settings = JSON.parse(
    fs.readFileSync("docs/main-ruleset.json", "utf8"),
  );
  assert.equal(settings.target, "branch");
  assert.equal(settings.enforcement, "active");
  assert.deepEqual(settings.conditions.ref_name, {
    include: ["refs/heads/main"],
    exclude: [],
  });
  assert.deepEqual(settings.bypass_actors, []);
  const [review, checks] = settings.rules;
  assert.equal(review.type, "pull_request");
  assert.equal(review.parameters.required_review_thread_resolution, true);
  assert.equal(checks.type, "required_status_checks");
  assert.equal(checks.parameters.strict_required_status_checks_policy, true);
  assert.deepEqual(
    checks.parameters.required_status_checks,
    pr.jobs.verify.strategy.matrix.os.map((os) => ({
      context: "verify (" + os + ")",
      integration_id: 15368,
    })),
  );
});

test("production notices cover the current graph and installed resources match byte for byte", (t) => {
  checkInventory();
  checkBundle();
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "notices-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  for (const name of fs
    .readdirSync("src-tauri")
    .filter((f) => f.endsWith("-NOTICES.txt"))) {
    fs.copyFileSync(path.join("src-tauri", name), path.join(dir, name));
  }
  checkBundle(dir);
  fs.writeFileSync(path.join(dir, "RUST-NOTICES.txt"), "partial");
  assert.throws(() => checkBundle(dir), /Installed notice mismatch/);
  fs.unlinkSync(path.join(dir, "FRONTEND-NOTICES.txt"));
  assert.throws(() => checkBundle(dir), /FRONTEND-NOTICES/);
});
