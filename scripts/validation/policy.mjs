import fs from "node:fs";
import assert from "node:assert/strict";
import yaml from "js-yaml";
import { pathToFileURL } from "node:url";

const approved = ["manual.yml", "public-pr.yml"];
export function policy(root = ".", visibility) {
  const dir = root + "/.github/workflows";
  const files = fs.existsSync(dir)
    ? fs
        .readdirSync(dir)
        .filter((f) => /\.ya?ml$/i.test(f))
        .sort()
    : [];
  const modeFile = root + "/.github/ci-mode";
  const mode = fs.existsSync(modeFile)
    ? fs.readFileSync(modeFile, "utf8").trim()
    : "private";
  assert(["public", "private"].includes(mode), "Unknown CI policy");
  if (mode === "private" || (visibility && visibility !== "public")) {
    assert.deepEqual(files, [], "Hosted workflows forbidden in private mode");
    return;
  }
  assert.deepEqual(files, approved, "Only reviewed workflows are allowed");
  for (const name of files) {
    const file = dir + "/" + name;
    assert(fs.lstatSync(file).isFile());
    const content = fs.readFileSync(file, "utf8");
    assert.equal(
      content,
      fs.readFileSync(root + "/docs/ci-templates/" + name, "utf8"),
      "Workflow differs from review copy",
    );
    const doc = yaml.load(content);
    const pr = name === "public-pr.yml";
    assert.deepEqual(Object.keys(doc.on), [
      pr ? "pull_request" : "workflow_dispatch",
    ]);
    assert.deepEqual(doc.permissions, { contents: "read" });
    assert.deepEqual(Object.keys(doc.jobs), [pr ? "verify" : "native"]);
    const job = doc.jobs[pr ? "verify" : "native"];
    const guard =
      "github.event.repository.visibility == 'public' && github.event.repository.private == false";
    assert.equal(
      job.if,
      pr
        ? guard
        : guard +
            " && github.ref == format('refs/heads/{0}', github.event.repository.default_branch)",
    );
    assert.equal(job["runs-on"], "${{ matrix.os }}");
    assert.deepEqual(Object.keys(job.strategy.matrix), ["os"]);
    const labels = ["ubuntu-24.04", "windows-2025", "macos-15"];
    if (pr) assert.deepEqual(job.strategy.matrix.os, labels);
    else
      assert.equal(
        job.strategy.matrix.os,
        `${"$"}{{ fromJSON(inputs.platform == 'acceptance' && '["ubuntu-24.04","windows-2025","macos-15"]' || inputs.platform == 'both' && '["windows-2025","macos-15"]' || inputs.platform == 'windows' && '["windows-2025"]' || '["macos-15"]') }}`,
      );
    assert(
      !job.permissions && !job.environment && !job.container && !job.services,
    );
    assert.equal(doc.concurrency["cancel-in-progress"], pr);
    assert(job["timeout-minutes"] > 0 && job["timeout-minutes"] <= 60);
    assert.doesNotMatch(
      content,
      /pull_request_target|secrets\s*[.[]|write-all|upload[-_]|publish|gh release|actions\/cache|workflow_run|self-hosted/i,
    );
    for (const step of job.steps) {
      if (!step.uses) continue;
      assert.match(
        step.uses,
        /^(actions\/(checkout|setup-node|setup-python)|ilammy\/msvc-dev-cmd)@[a-f0-9]{40}$/,
      );
      if (step.uses.startsWith("actions/checkout"))
        assert.equal(step.with["persist-credentials"], false);
    }
  }
}
if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const visibility =
    process.env.GITHUB_ACTIONS === "true"
      ? JSON.parse(fs.readFileSync(process.env.GITHUB_EVENT_PATH)).repository
          .visibility
      : process.env.CI_VISIBILITY;
  policy(".", visibility);
  console.log("Workflow policy passed");
}
