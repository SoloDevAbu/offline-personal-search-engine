// Maintainer-only regeneration with a fully cached lockfile. Ordinary validation
// only needs the current platform. Never fetch license texts during installation.
import { createHash } from "node:crypto";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";

const read = (name) => fs.readFileSync(name, "utf8").replaceAll("\r\n", "\n");
const json = (name) => JSON.parse(read(name));
const clean = (text) => text.replace(/[ \t]+$/gm, "").trim();
const inventory = "docs/rust-licenses.txt";
const native = "src-tauri/RUST-NOTICES.txt";
const web = "src-tauri/FRONTEND-NOTICES.txt";
const cargo = (...args) =>
  execFileSync("cargo", [...args, "--offline", "--locked"], {
    encoding: "utf8",
    maxBuffer: 16e6,
  });

// Resolve from each importer so this also covers pnpm's nested scheduler.
export function frontend() {
  const seen = new Map();
  function visit(name, importer) {
    const entry = createRequire(importer).resolve(name);
    const dir = path.dirname(entry);
    const manifest = path.join(dir, "package.json");
    const info = json(manifest);
    assert.equal(info.name, name);
    assert(
      ["MIT", "Apache-2.0 OR MIT"].includes(info.license),
      "Review license for " + name,
    );
    const id = name + " " + info.version;
    if (seen.has(id)) return;
    const license = clean(
      read(path.join(dir, info.license === "MIT" ? "LICENSE" : "LICENSE-MIT")),
    );
    assert.match(license, /Permission is hereby granted/);
    seen.set(id, license);
    for (const child of Object.keys(info.dependencies ?? {}))
      visit(child, manifest);
  }
  const root = path.resolve("package.json");
  for (const name of Object.keys(json(root).dependencies)) visit(name, root);
  return (
    [
      "Frontend runtime notices • MIT license option",
      ...[...seen.keys()].sort().map((id) => id + "\n\n" + seen.get(id)),
    ].join("\n\n") + "\n"
  );
}

function graph(all) {
  const rows = cargo(
    "tree",
    "--workspace",
    "--edges",
    "normal",
    "--prefix",
    "none",
    "--format",
    "{p} {l}",
    ...(all ? ["--target", "all"] : []),
  );
  return [
    ...new Set(
      rows
        .split(/\r?\n/)
        .map((line) =>
          line
            .trim()
            .replace(" (proc-macro)", "")
            .replace(/ \(\*\)$/, "")
            .trim(),
        )
        .filter(
          (line) => line && !/^[\w-]+ v\S+ \((\/|[A-Za-z]:[\\/])/.test(line),
        ),
    ),
  ].sort();
}

function fallback(name, shared) {
  // Crates that publish the license at workspace level only. See
  // docs/DEPENDENCIES.md for reviewed origins and alternate license choices.
  const bundled = (id) =>
    clean(read("scripts/packaging/licenses/" + id + ".txt"));
  if (name === "alloc-stdlib") return [bundled(name)];
  if (["dlopen2", "dlopen2_derive"].includes(name)) return [bundled("dlopen2")];
  if (/^webview2-com(-sys|-macros)?$/.test(name))
    return [bundled("webview2-rs")];
  if (name === "clipboard-win") return [shared.boost];
  if (name === "selectors") return [shared.mpl];
  if (["objc2", "block2", "objc2-encode", "objc2-foundation"].includes(name))
    return [bundled("objc2"), shared.objcMit];
  if (name.startsWith("objc2-") || name === "dispatch2")
    return [bundled("objc2"), shared.apache];
  if (
    [
      "jni-sys-macros",
      "ndk",
      "ndk-context",
      "ndk-sys",
      "r-efi",
      "winapi-i686-pc-windows-gnu",
      "winapi-x86_64-pc-windows-gnu",
    ].includes(name)
  )
    return [shared.apache];
  throw Error("Missing license text for " + name);
}
function lockDigest() {
  return (
    "Cargo.lock SHA-256 " +
    createHash("sha256").update(read("Cargo.lock")).digest("hex")
  );
}
function rust(rows) {
  const { packages } = JSON.parse(cargo("metadata", "--format-version", "1"));
  const dirs = new Map(
    packages
      .filter((p) => p.source)
      .map((p) => [p.name + " v" + p.version, path.dirname(p.manifest_path)]),
  );
  const source = (id, file) => clean(read(path.join(dirs.get(id), file)));
  const shared = {
    apache: source("tauri v2.13.1", "LICENSE-APACHE-2.0"),
    boost: source("error-code v3.4.0", "LICENSE"),
    mpl: source("cssparser v0.38.0", "LICENSE"),
    objcMit: clean(read("scripts/packaging/licenses/objc2-mit.txt")),
  };
  const groups = new Map();
  for (const row of rows) {
    const [name, version] = row.split(" ");
    const id = name + " " + version;
    const dir = dirs.get(id);
    assert(dir, "Missing package " + id);
    const texts = [];
    for (const file of fs.readdirSync(dir, { withFileTypes: true })) {
      if (
        !/^(unlicen[sc]e|licen[sc]e|copyright|copying|notice)/i.test(file.name)
      )
        continue;
      if (file.isFile()) texts.push(source(id, file.name));
      if (file.isDirectory())
        for (const nested of fs.readdirSync(path.join(dir, file.name)))
          texts.push(source(id, path.join(file.name, nested)));
    }
    for (const text of texts.length ? texts : fallback(name, shared)) {
      assert(
        text.length > 0 && !text.includes("\uFFFD"),
        "Invalid text in " + id,
      );
      if (!groups.has(text)) groups.set(text, new Set());
      groups.get(text).add(id);
    }
  }
  const sections = [...groups.keys()]
    .sort()
    .map((text) => [...groups.get(text)].join(", ") + "\n\n" + text);
  return (
    [
      "Rust dependency notices • all supported targets and platform alternatives",
      "Identical license texts are grouped below. A package may have several notices.\nFor MPL-2.0 covered files, obtain the unmodified source for each listed version\nfrom https://crates.io/crates/<name>/<version> or the distributor.",
      lockDigest(),
      rows.join("\n"),
      ...sections,
    ].join("\n\n--------------------\n\n") + "\n"
  );
}

export function checkHostGraph() {
  const documented = new Set(read(inventory).trim().split("\n"));

  for (const line of graph(false))
    assert(documented.has(line), "Update Rust inventory for " + line);
}
// Markdown-only jobs have no Rust SDK or crate cache.
export function checkInventory() {
  const shipped = read(native);
  assert(
    shipped.includes(lockDigest()),
    "Cargo.lock changed. Review Rust notices.",
  );
  assert(
    shipped.includes("\n" + read(inventory) + "\n"),
    "Shipped Rust inventory is stale",
  );
  assert.equal(read(web), frontend(), "Regenerate frontend notices");
}
export function checkBundle(resources) {
  const config = json("src-tauri/tauri.conf.json").bundle.resources;
  const files = [
    "PDF-NOTICES.txt",
    "OFFICE-NOTICES.txt",
    "IMAGE-NOTICES.txt",
    "OCR-NOTICES.txt",
    "SEMANTIC-NOTICES.txt",
    "VISUAL-NOTICES.txt",
    "LAUNCHER-NOTICES.txt",
    "LICENSE-NOTICES.txt",
    "FRONTEND-NOTICES.txt",
    "RUST-NOTICES.txt",
  ];
  assert.deepEqual(
    config.filter((f) => f.endsWith("-NOTICES.txt")).sort(),
    [...files].sort(),
  );
  for (const name of files) {
    assert(fs.statSync("src-tauri/" + name).size > 0, "Empty notice " + name);
    if (resources)
      assert(
        fs
          .readFileSync(path.join(resources, name))
          .equals(fs.readFileSync("src-tauri/" + name)),
        "Installed notice mismatch for " + name,
      );
  }
}
if (import.meta.main) {
  const rows = graph(true);
  const files = [
    [inventory, rows.join("\n") + "\n"],
    [web, frontend()],
    [native, rust(rows)],
  ];
  for (const [name, contents] of files) {
    if (process.argv[2] === "--write") fs.writeFileSync(name, contents);
    else assert(read(name) === contents, "Stale " + name);
  }
  console.log(
    "Verified all-target inventory and notices for",
    rows.length,
    "external Rust packages",
  );
}
