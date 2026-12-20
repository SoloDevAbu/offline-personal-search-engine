import { execFileSync } from "node:child_process";
import { existsSync } from "node:fs";
const run = (file, ...args) => execFileSync(file, args, { stdio: "inherit" });
const pnpm = (...args) =>
  run(process.execPath, process.env.npm_execpath, ...args);
if (
  process.version !== "v24.22.3" ||
  !process.env.npm_config_user_agent?.startsWith("pnpm/11.25.0 ")
)
  throw Error("Use Node 24.22.3 and pnpm 11.25.0");
try {
  // rustup resolves the project pin and components from rust-toolchain.toml.
  const host = execFileSync("rustc", ["-vV"], {
    encoding: "utf8",
    stdio: ["ignore", "pipe", "inherit"],
  })
    .match(/host: (.+)/)[1]
    .trim();
  const installed = execFileSync(
    "rustup",
    ["component", "list", "--installed"],
    { encoding: "utf8" },
  );
  const missing = ["rustfmt", "clippy"].filter(
    (name) => !installed.includes(name + "-"),
  );
  if (missing.length) run("rustup", "component", "add", ...missing);
  // Let the package managers check manifests and integrity even on warm runs.
  pnpm("install", "--frozen-lockfile", "--prefer-offline");
  run("cargo", "fetch", "--locked", "--target", host);
  if (
    !existsSync("/usr/bin/chromium") &&
    !existsSync((await import("@playwright/test")).chromium.executablePath())
  )
    pnpm("exec", "playwright", "install", "--no-shell", "chromium");
  await import("./doctor.mjs");
} catch (e) {
  console.error(
    "Check rustup, native SDKs, Python psutil and registry access. See docs/ENVIRONMENT_SETUP.md.",
    e.message,
  );
  process.exitCode = 1;
}
