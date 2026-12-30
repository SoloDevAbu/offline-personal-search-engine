import { execFileSync } from "node:child_process";
const run = (cmd, ...args) => execFileSync(cmd, args, { stdio: "inherit" });
run(
  "cargo",
  "build",
  "--release",
  "--locked",
  "--features",
  "vector-timing",
  "-p",
  "search-core",
  "--example",
  "workload",
  "--example",
  "monitor",
  "--example",
  "pdf",
  "--example",
  "ocr",
  "--example",
  "preview",
  "--example",
  "meaning",
  "--example",
  "vision",
  "--example",
  "smart",
);
run(
  process.platform === "win32" ? "python" : "python3",
  "scripts/benchmarks/test_samples.py",
);
run(
  process.platform === "win32" ? "python" : "python3",
  "scripts/benchmarks/search.py",
  process.argv[2],
);
run(
  process.platform === "win32" ? "python" : "python3",
  "scripts/benchmarks/monitor.py",
  process.argv[2],
);
run(
  process.platform === "win32" ? "python" : "python3",
  "scripts/benchmarks/pdf.py",
  process.argv[2],
);
run(
  process.platform === "win32" ? "python" : "python3",
  "scripts/benchmarks/ocr.py",
  process.argv[2],
);
run(
  process.platform === "win32" ? "python" : "python3",
  "scripts/benchmarks/preview.py",
  process.argv[2],
);
run(
  process.platform === "win32" ? "python" : "python3",
  "scripts/benchmarks/meaning.py",
  process.argv[2],
);
run(
  process.platform === "win32" ? "python" : "python3",
  "scripts/benchmarks/meaning.py",
  process.argv[2],
  "vision",
);
run(
  process.platform === "win32" ? "python" : "python3",
  "scripts/benchmarks/meaning.py",
  process.argv[2],
  "smart",
);
