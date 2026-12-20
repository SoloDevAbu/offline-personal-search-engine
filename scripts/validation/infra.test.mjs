import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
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
  assert.equal(
    pr.jobs.verify.if,
    "github.event.repository.visibility == 'public'",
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
  assert.doesNotMatch(
    JSON.stringify(pr),
    /upload-artifact|release:check|package:windows|package:macos/,
  );
});
test("native dispatch is explicit and candidates include both platforms", () => {
  assert.deepEqual(Object.keys(manual.on), ["workflow_dispatch"]);
  assert.deepEqual(manual.on.workflow_dispatch.inputs.stage.options, [
    "validate",
    "package",
    "candidate",
  ]);
  assert.equal(manual.concurrency["cancel-in-progress"], false);
  assert.match(manual.jobs.native.if, /default_branch/);
  assert.match(
    manual.jobs.native.strategy.matrix.os,
    /inputs.stage == 'candidate' \|\| inputs.platform == 'both'\) && '\["windows-2025","macos-15"\]'/,
  );
});
test("review templates use locked actions and read-only credentials", () => {
  for (const workflow of [manual, pr]) {
    assert.deepEqual(workflow.permissions, { contents: "read" });
    assert.doesNotMatch(
      JSON.stringify(workflow),
      /secrets\.|pull_request_target|actions\/cache|gh release/,
    );
    for (const job of Object.values(workflow.jobs)) {
      assert(job["timeout-minutes"] > 0 && job["timeout-minutes"] <= 50);
      for (const step of job.steps) {
        if (!step.uses) continue;
        assert.match(
          step.uses,
          /^(actions\/(checkout|setup-node|setup-python|upload-artifact)|ilammy\/msvc-dev-cmd)@[a-f0-9]{40}$/,
        );
        if (step.uses.startsWith("actions/checkout"))
          assert.equal(step.with["persist-credentials"], false);
        if (step.uses.startsWith("actions/upload-artifact"))
          assert(step.with["retention-days"] <= 7);
      }
    }
  }
});
test("private workflow ban fails closed even on manual-only workflows", (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "ci-guard-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const workflows = path.join(dir, ".github/workflows");
  fs.mkdirSync(workflows, { recursive: true });
  const check = () =>
    spawnSync(
      process.execPath,
      [path.resolve("scripts/validation/policy.mjs")],
      { cwd: dir, encoding: "utf8" },
    );
  assert.equal(check().status, 0);
  for (const trigger of [
    "push",
    "pull_request",
    "schedule",
    "workflow_dispatch",
  ]) {
    fs.writeFileSync(path.join(workflows, "fixture.yaml"), "on: " + trigger);
    assert.equal(check().status, 1);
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
    "default-src 'none'; script-src 'self'; connect-src 'self' ipc: http://ipc.localhost; style-src 'self'; img-src 'self'; base-uri 'none'; object-src 'none'",
  );
});
