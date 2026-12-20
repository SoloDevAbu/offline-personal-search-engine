import { execFileSync } from "node:child_process";
const run = (cmd, ...args) => execFileSync(cmd, args, { stdio: "inherit" });
run(
  "cargo",
  "build",
  "--release",
  "--locked",
  "-p",
  "search-core",
  "--example",
  "workload",
);
run(
  process.platform === "win32" ? "python" : "python3",
  "scripts/benchmarks/search.py",
  process.argv[2],
);
