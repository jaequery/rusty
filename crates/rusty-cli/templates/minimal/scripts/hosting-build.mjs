// `npm run build`: deploys this Rusty app without Rust. Fredrin hosting (and any other
// JavaScript-only builder) runs this, then `wrangler deploy` with wrangler.jsonc.
//
// The Worker is compiled ahead of time: `rusty build --target workers` writes deploy/
// (commit it). This script checks that deploy/ is complete and built from the sources
// in this checkout, then copies it to dist/ (dist/worker/ + dist/assets/), which is what
// wrangler.jsonc serves. Plain Node, no dependencies, no cargo.
//
//   npm run build                        check, then copy deploy/ to dist/
//   node scripts/hosting-build.mjs --check   check only (e.g. in CI)
//   RUSTY_ALLOW_STALE_BUNDLE=1 npm run build   deploy a bundle older than the sources
import { createHash } from "node:crypto";
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync } from "node:fs";
import { join } from "node:path";
import { gzipSync } from "node:zlib";

const BUNDLE = "deploy";
const DIST = "dist";
const FORMAT = 1;
// Keep in sync with `source_hash` in rusty's crates/rusty-cli/src/workers.rs.
const SOURCE_FILES = ["Cargo.toml", "Cargo.lock", "build.rs", "rusty.toml"];
const SOURCE_DIRS = ["app", "src", "public", "js", "messages", "content"];
const LOCKFILES = ["bun.lock", "package-lock.json", "pnpm-lock.yaml"];
// Fredrin hosting refuses more than this (in sync with crates/rusty-cli/src/hosting.rs).
const MAX_WORKER_GZIP = 10_000_000;
const MAX_ASSET = 25_000_000;

const rebuild = "run `rusty build --target workers` (Rust, the wasm32-unknown-unknown target and worker-build installed), then commit deploy/";

function fail(code, message) {
  console.error(`[${code}] ${message}`);
  process.exit(1);
}

function walk(dir, rel, out) {
  let entries;
  try {
    entries = readdirSync(dir, { withFileTypes: true });
  } catch {
    return;
  }
  for (const entry of entries) {
    if (entry.name.startsWith(".")) continue;
    const path = join(dir, entry.name);
    const name = `${rel}/${entry.name}`;
    if (entry.isDirectory()) walk(path, name, out);
    else if (entry.isFile()) out.push([name, path]);
  }
}

// CRLF read as LF, so a Windows checkout hashes like a Linux one.
function lf(bytes) {
  const out = Buffer.alloc(bytes.length);
  let n = 0;
  for (let i = 0; i < bytes.length; i++) {
    if (bytes[i] === 0x0d && bytes[i + 1] === 0x0a) continue;
    out[n++] = bytes[i];
  }
  return out.subarray(0, n);
}

// The same hashes `rusty build --target workers` records in deploy/rusty-bundle.json.
function sourceHash() {
  const files = [];
  for (const file of SOURCE_FILES) {
    try {
      if (statSync(file).isFile()) files.push([file, file]);
    } catch {}
  }
  for (const dir of SOURCE_DIRS) walk(dir, dir, files);
  files.sort((a, b) => Buffer.compare(Buffer.from(a[0]), Buffer.from(b[0])));
  return hashFiles(files);
}

function hashFiles(files) {
  const hash = createHash("sha256");
  for (const [rel, path] of files) {
    let bytes;
    try {
      bytes = lf(readFileSync(path));
    } catch {
      continue;
    }
    hash.update(Buffer.from(rel));
    hash.update(Buffer.from([0]));
    hash.update(String(bytes.length));
    hash.update(Buffer.from([0]));
    hash.update(bytes);
  }
  return hash.digest().subarray(0, 16).toString("hex");
}

const manifestPath = `${BUNDLE}/rusty-bundle.json`;
if (!existsSync(manifestPath)) {
  fail("RUSTY-E107", `no Worker bundle: ${manifestPath} is missing. This app is Rust and is deployed prebuilt: ${rebuild}`);
}
let manifest;
try {
  manifest = JSON.parse(readFileSync(manifestPath, "utf8"));
} catch (e) {
  fail("RUSTY-E107", `${manifestPath} is not valid JSON (${e.message}): ${rebuild}`);
}
if (manifest.format !== FORMAT) {
  fail("RUSTY-E107", `${manifestPath} has format ${manifest.format}, this script reads ${FORMAT}: update scripts/hosting-build.mjs from a new \`rusty new\` app, or ${rebuild}`);
}
const files = Array.isArray(manifest.files) ? manifest.files : [];
const missing = files.filter((f) => !existsSync(join(BUNDLE, f)));
if (!files.includes(manifest.main) || missing.length > 0) {
  fail("RUSTY-E107", `${BUNDLE}/ is incomplete (missing: ${missing.slice(0, 5).join(", ") || manifest.main}): ${rebuild}`);
}

const source = sourceHash();
// Bundles from an older rusty have no `npm` hash.
const npmChanged = manifest.npm !== undefined && manifest.npm !== hashFiles(LOCKFILES.map((f) => [f, f]));
if (source !== manifest.source || npmChanged) {
  const what = source !== manifest.source ? `sources (bundle ${manifest.source}, checkout ${source})` : "npm packages (the lockfile changed)";
  const message = `${BUNDLE}/ was built from other ${what}, so deploying it would serve old code: ${rebuild}`;
  if (process.env.RUSTY_ALLOW_STALE_BUNDLE === "1") {
    console.warn(`[RUSTY-E108] ${message} (deploying anyway: RUSTY_ALLOW_STALE_BUNDLE=1)`);
  } else {
    fail("RUSTY-E108", message);
  }
}

const mb = (bytes) => `${(bytes / 1e6).toFixed(1)} MB`;
let worker = 0;
for (const file of files) {
  const path = join(BUNDLE, file);
  if (file.startsWith("worker/")) worker += gzipSync(readFileSync(path)).length;
  else if (statSync(path).size > MAX_ASSET) {
    fail("RUSTY-E109", `${path} is ${mb(statSync(path).size)}, over the ${mb(MAX_ASSET)} limit for a static file: split it, or store it with rusty::files`);
  }
}
if (worker > MAX_WORKER_GZIP) {
  fail("RUSTY-E109", `the Worker is ${mb(worker)} compressed, over the ${mb(MAX_WORKER_GZIP)} limit: drop unused features and crates, or move data out of the binary`);
}

if (process.argv.includes("--check")) {
  console.log(`${BUNDLE}/ is up to date (${files.length} files, source ${source})`);
  process.exit(0);
}
rmSync(DIST, { recursive: true, force: true });
for (const sub of ["worker", "assets"]) {
  mkdirSync(join(DIST, sub), { recursive: true });
  if (existsSync(join(BUNDLE, sub))) cpSync(join(BUNDLE, sub), join(DIST, sub), { recursive: true });
}
console.log(`copied ${BUNDLE}/ to ${DIST}/ (${files.length} files, built by rusty ${manifest.rusty} from source ${manifest.source})`);
