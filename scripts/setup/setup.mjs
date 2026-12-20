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
  run("rustup", "show", "active-toolchain");
  run("rustup", "component", "add", "rustfmt", "clippy");
  pnpm("install", "--frozen-lockfile");
  const host = execFileSync("rustc", ["-vV"], { encoding: "utf8" }).match(
    /host: (.+)/,
  )[1];
  run("cargo", "fetch", "--locked", "--target", host);
  if (!existsSync("/usr/bin/chromium"))
    pnpm("exec", "playwright", "install", "chromium");
  pnpm("run", "doctor");
} catch (e) {
  console.error(
    "Check rustup, native SDKs, Python psutil and registry access. See docs/ENVIRONMENT_SETUP.md.",
    e.message,
  );
  process.exitCode = 1;
}
