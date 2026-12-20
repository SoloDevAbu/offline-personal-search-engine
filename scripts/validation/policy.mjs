import fs from "node:fs";
const path = ".github/workflows";
for (const file of fs.existsSync(path) ? fs.readdirSync(path) : []) {
  if (!/\.ya?ml$/i.test(file)) continue;
  process.exitCode = 1;
  console.error("Active workflows prohibited:", file);
  const content = fs.readFileSync(path + "/" + file, "utf8");
  for (const [label, re] of Object.entries({
    automatic:
      /push|pull_request|workflow_run|create|release|repository_dispatch/i,
    schedule: /cron|schedule/i,
    runner: /runs-on|runner_group/i,
    upload: /upload-artifact|upload-release/i,
    publish: /gh release|action-gh-release|publish|releases\/create/i,
  }))
    if (re.test(content)) console.error(label);
}
if (!process.exitCode) console.log("No active GitHub workflows");
