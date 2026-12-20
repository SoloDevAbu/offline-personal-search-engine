import fs from "node:fs";
import { execFileSync } from "node:child_process";
import { pathToFileURL } from "node:url";

export function scope(files, event, platform) {
  const manual = event.inputs;
  const milestone =
    event.pull_request?.head.ref ===
      "ci/phase-1-2-native-platform-validation" ||
    event.pull_request?.labels?.some(({ name }) => name === "full-acceptance");
  const docs = /^(README\.md|docs\/.+\.md)$/;
  const isolated = /^(src\/.+\.(tsx?|css)|tests\/e2e\/.+\.ts)$/;
  const full = Boolean(
    manual || milestone || !files.length || files.some((f) => !docs.test(f)),
  );
  const installer =
    platform !== "linux" &&
    full &&
    Boolean(
      manual
        ? manual.platform === "acceptance" || String(manual.package) === "true"
        : milestone ||
            !files.length ||
            files.some((f) => !docs.test(f) && !isolated.test(f)),
    );
  return { full, installer };
}
if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const event = JSON.parse(fs.readFileSync(process.env.GITHUB_EVENT_PATH));
  if (
    event.repository.visibility !== "public" ||
    event.repository.private !== false
  )
    throw Error("Public CI only");
  let files = [];
  if (event.pull_request) {
    // The default checkout is GitHub's test merge. Verify its first parent.
    try {
      const git = (...args) => execFileSync("git", args, { encoding: "utf8" });
      if (git("rev-parse", "HEAD^1").trim() === event.pull_request.base.sha)
        files = git(
          "diff",
          "--no-renames",
          "--name-only",
          "-z",
          "HEAD^1",
          "HEAD",
        )
          .split("\0")
          .filter(Boolean);
    } catch {
      console.warn("Incomplete change information, running acceptance");
    }
  }
  const result = scope(files, event, process.platform);
  for (const [key, value] of Object.entries(result))
    fs.appendFileSync(process.env.GITHUB_OUTPUT, key + "=" + value + "\n");
  console.log(result);
}
