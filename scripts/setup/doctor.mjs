import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { createRequire } from "node:module";
const require = createRequire(import.meta.url);
const { platform, arch } = process;
const linux = platform === "linux",
  windows = platform === "win32";
process.env.RUSTUP_AUTO_INSTALL = "0";
const cmd = (file, ...args) => spawnSync(file, args, { encoding: "utf8" });
const ok = (...args) => cmd(...args).status === 0;
const rust = cmd("rustc", "-vV").stdout || "";
const has = (name) => {
  try {
    return !!require.resolve(name);
  } catch {
    return false;
  }
};
const frontend =
  process.version === "v24.22.3" &&
  process.env.npm_config_user_agent?.startsWith("pnpm/11.25.0 ") &&
  has("vite") &&
  has("react");
const backend =
  rust.startsWith("rustc 1.95.0 ") &&
  ok("cargo", "-V") &&
  ok("cargo", "fmt", "--version") &&
  ok("cargo", "clippy", "-V");
const system = linux
  ? ok("pkg-config", "--exists", "webkit2gtk-4.1", "gtk+-3.0", "openssl") &&
    ok("cc", "--version")
  : windows
    ? ok("where", "link.exe") && ok("where", "rc.exe")
    : platform === "darwin" && ok("xcode-select", "-p");
const desktop = backend && frontend && system && has("@tauri-apps/cli");
const sqlite =
  backend &&
  existsSync("Cargo.lock") &&
  ok(
    "cargo",
    "metadata",
    "--offline",
    "--locked",
    "--format-version",
    "1",
    "--no-deps",
  );
const browser =
  has("@playwright/test") &&
  (existsSync("/usr/bin/chromium") ||
    existsSync(require("@playwright/test").chromium.executablePath()));
const native =
  desktop &&
  ok(windows ? "python" : "python3", "-c", "import psutil") &&
  (!linux ||
    ((!!process.env.DISPLAY || ok("which", "xvfb-run", "Xvfb", "xauth")) &&
      ok("which", "import") &&
      (!process.env.WEBKIT_OVERLAY || ok("which", "bwrap"))));
const packaging =
  desktop &&
  ((windows &&
    arch === "x64" &&
    rust.includes("host: x86_64-pc-windows-msvc")) ||
    (platform === "darwin" &&
      arch === "arm64" &&
      rust.includes("host: aarch64-apple-darwin") &&
      ok("which", "hdiutil")));
console.log(
  platform,
  arch,
  process.version,
  rust.split("\n")[0],
  cmd("cargo", "-V").stdout,
);
for (const [name, value] of Object.entries({
  frontend,
  backend,
  desktop,
  sqlite,
  browser,
  native,
  packaging,
}))
  console.log(
    name,
    value
      ? "Prerequisites detected"
      : "Unavailable — see docs/ENVIRONMENT_SETUP.md",
  );
if (!(frontend && backend && desktop && sqlite && browser && native))
  process.exitCode = 1;
