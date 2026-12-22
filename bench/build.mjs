#!/usr/bin/env node
// What building costs: Rusty and Next.js on the bench apps, plus the app `rusty new` writes.
//
//   dev         `rusty dev` / `next dev` from nothing built, until GET / answers with the page
//   production  `rusty build` / `next build`: from nothing, again with no change, and after a
//               one-line edit of the page title
//   worker      `rusty build --target workers` the same three ways, and what `rusty preview`
//               builds, split into cargo and wasm-opt time (Rusty only)
//
// Every step also records the peak memory of its whole process tree and what it left on disk.
//
//   node bench/build.mjs                                      # measures this checkout ("after")
//   LABEL=before RUSTY_CHECKOUT=/path/to/older node bench/build.mjs   # a baseline to compare with
//
// Downloads stay out of the timed part: `npm ci`, `cargo fetch` and one untimed build (which
// fills the caches of the pinned tools) come first, and the timed builds run with
// CARGO_NET_OFFLINE. "Cold" means no target/, .rusty/ or .next; the crates, node_modules and
// the operating system's file cache are warm. Run nothing else on the machine.
//
// APPEND=1 adds the runs to those already recorded under LABEL: alternate short passes of two
// checkouts when the machine's speed drifts. The *_RUNS settings may be 0.
//
// Settings: LABEL (after), RUSTY_CHECKOUT (this repository), COLD_RUNS (2), WARM_RUNS (3),
// ONLY (comma list of starter,rusty,next), OUT (bench/results), WORK (scratch directory),
// PORT (4620), MACHINE_NOTES, READY=1 (WORK holds the prepared apps of an earlier run). RENDER=1 only rewrites build.md from build.json.

import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import zlib from "node:zlib";

const here = path.dirname(fileURLToPath(import.meta.url));
const LABEL = process.env.LABEL ?? "after";
const CHECKOUT = path.resolve(process.env.RUSTY_CHECKOUT ?? path.join(here, ".."));
const COLD_RUNS = Number(process.env.COLD_RUNS ?? 2);
const WARM_RUNS = Number(process.env.WARM_RUNS ?? 3);
const ONLY = (process.env.ONLY ?? "starter,rusty,next").split(",");
const OUT = process.env.OUT ?? path.join(here, "results");
const READY = process.env.READY === "1";
const PORT = Number(process.env.PORT ?? 4620);
const FILE = path.join(OUT, "build.json");

const say = (m) => console.error(`build: ${m}`);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const median = (xs) => {
  const s = [...xs].sort((a, b) => a - b);
  const m = Math.floor(s.length / 2);
  return s.length % 2 ? s[m] : Math.round((s[m - 1] + s[m]) / 2);
};

// ---- processes ------------------------------------------------------------------------

/** `pid` and everything below it: [{ name, rss_kb }]. */
function tree(pid) {
  const children = new Map();
  for (const entry of fs.readdirSync("/proc")) {
    if (!/^\d+$/.test(entry)) continue;
    try {
      // `pid (name) state ppid ...`; the name may hold spaces.
      const stat = fs.readFileSync(`/proc/${entry}/stat`, "utf8");
      const ppid = Number(stat.slice(stat.lastIndexOf(")") + 2).split(" ")[1]);
      if (!children.has(ppid)) children.set(ppid, []);
      children.get(ppid).push(Number(entry));
    } catch {
      // Gone already.
    }
  }
  const out = [];
  const queue = [pid];
  while (queue.length) {
    const p = queue.pop();
    queue.push(...(children.get(p) ?? []));
    try {
      const status = fs.readFileSync(`/proc/${p}/status`, "utf8");
      out.push({
        name: /^Name:\s*(.*)$/m.exec(status)?.[1] ?? "",
        rss_kb: Number(/^VmRSS:\s*(\d+)/m.exec(status)?.[1] ?? 0),
      });
    } catch {
      // Gone already.
    }
  }
  return out;
}

/** Watches a process tree: peak memory, and how long cargo and wasm-opt were running in it. */
function watch(pid) {
  const seen = { peak: 0, cargo: 0, wasm_opt: 0 };
  let last = performance.now();
  const timer = setInterval(() => {
    const now = performance.now();
    const processes = tree(pid);
    seen.peak = Math.max(seen.peak, processes.reduce((sum, p) => sum + p.rss_kb, 0));
    if (processes.some((p) => p.name === "cargo")) seen.cargo += now - last;
    if (processes.some((p) => p.name.startsWith("wasm-opt"))) seen.wasm_opt += now - last;
    last = now;
  }, 100);
  return () => {
    clearInterval(timer);
    return {
      peak_mb: Math.round(seen.peak / 1024),
      cargo_ms: Math.round(seen.cargo),
      wasm_opt_ms: Math.round(seen.wasm_opt),
    };
  };
}

function start(cmd, args, cwd, env) {
  const log = fs.openSync(path.join(WORK, "last.log"), "w");
  const child = spawn(cmd, args, {
    cwd,
    env: { ...process.env, NEXT_TELEMETRY_DISABLED: "1", ...env },
    stdio: ["ignore", log, log],
    detached: true, // its own process group, so everything below it can be stopped
  });
  fs.closeSync(log);
  return child;
}

const tail = () => fs.readFileSync(path.join(WORK, "last.log"), "utf8").split("\n").slice(-30).join("\n");

/** Runs a command to its end. */
async function run(cmd, args, cwd, env = {}) {
  const t0 = performance.now();
  const child = start(cmd, args, cwd, env);
  const stop = watch(child.pid);
  const code = await new Promise((r) => child.on("exit", r));
  const ms = Math.round(performance.now() - t0);
  const seen = stop();
  if (code !== 0) throw new Error(`${cmd} ${args.join(" ")} exited with ${code}\n${tail()}`);
  return { ms, ...seen };
}

/** Runs a server until GET / contains `needle`, then stops it. */
async function untilServed(cmd, args, cwd, needle, env = {}) {
  const t0 = performance.now();
  const child = start(cmd, args, cwd, env);
  let exited = false;
  const gone = new Promise((r) => child.on("exit", () => r((exited = true))));
  const stop = watch(child.pid);
  try {
    for (;;) {
      if (exited) throw new Error(`${cmd} ${args.join(" ")} exited\n${tail()}`);
      if (performance.now() - t0 > 1_800_000) throw new Error(`${cmd}: GET / never answered\n${tail()}`);
      const body = await fetch(`http://127.0.0.1:${PORT}/`, { headers: { accept: "text/html" } })
        .then((r) => (r.status === 200 ? r.text() : ""))
        .catch(() => "");
      if (body.includes(needle)) break;
      await sleep(20);
    }
    const ms = Math.round(performance.now() - t0);
    const { peak_mb } = stop();
    return { ms, peak_mb };
  } finally {
    stop();
    if (!exited) process.kill(-child.pid, "SIGTERM");
    await Promise.race([gone, sleep(5000)]);
    try {
      process.kill(-child.pid, "SIGKILL");
    } catch {
      // All stopped.
    }
    await sleep(300);
  }
}

// ---- files ----------------------------------------------------------------------------

const remove = (app, ...names) =>
  names.forEach((n) => fs.rmSync(path.join(app, n), { recursive: true, force: true }));

/** Disk use of `names` in `app`, in MB. */
function disk(app, ...names) {
  const paths = names.map((n) => path.join(app, n)).filter((p) => fs.existsSync(p));
  if (!paths.length) return 0;
  const out = execFileSync("du", ["-sck", ...paths], { encoding: "utf8" });
  return Math.round(Number(out.trim().split("\n").pop().split("\t")[0]) / 1024);
}

function copyApp(src, dest) {
  fs.cpSync(src, dest, {
    recursive: true,
    filter: (p) => !/[/\\](target|node_modules|\.next|\.rusty)([/\\]|$)/.test(p.slice(src.length)),
  });
}

/** Every file under `dir`, gzipped (as `rusty doctor --hosting` counts a Worker), in KiB. */
function gzipKib(dir) {
  let bytes = 0;
  for (const name of fs.readdirSync(dir, { recursive: true })) {
    const file = path.join(dir, name);
    if (fs.statSync(file).isFile()) bytes += zlib.gzipSync(fs.readFileSync(file), { level: 9 }).length;
  }
  return Math.round(bytes / 1024);
}

// ---- measuring ------------------------------------------------------------------------

/** The medians of `runs` and, with APPEND, of those recorded earlier. */
function summary(runs, earlier) {
  runs = [...(earlier?.runs ?? []), ...runs];
  const out = { runs };
  for (const key of ["ms", "peak_mb", "cargo_ms", "wasm_opt_ms"]) {
    const xs = runs.map((r) => r[key]).filter((x) => x !== undefined);
    if (xs.length) out[key] = { median: median(xs), min: Math.min(...xs), max: Math.max(...xs) };
  }
  return out;
}

async function repeat(name, n, before, step, earlier) {
  const runs = [];
  for (let i = 1; i <= n; i++) {
    await before(i);
    const r = await step(i);
    say(`${name} #${i}: ${(r.ms / 1000).toFixed(1)} s, peak ${r.peak_mb} MB${r.wasm_opt_ms ? `, wasm-opt ${(r.wasm_opt_ms / 1000).toFixed(1)} s` : ""}`);
    runs.push(r);
  }
  return summary(runs, earlier);
}

/** `title` in `file` becomes a new one on every call. */
function editor(file, title) {
  const original = fs.readFileSync(file, "utf8");
  if (!original.includes(title)) throw new Error(`${file}: ${title} not found`);
  let n = 0;
  const edit = () => fs.writeFileSync(file, original.replace(title, title.replace(/"$/, ` ${++n}"`)));
  edit.restore = () => fs.writeFileSync(file, original);
  return edit;
}

async function measure(name, app, spec) {
  const out = {};
  const { edit } = spec;
  const old = process.env.APPEND === "1" ? (report[LABEL]?.[name] ?? {}) : {};
  out.dev = await repeat(`${name} dev cold`, COLD_RUNS, () => remove(app, ...spec.built), spec.dev, old.dev);
  out.dev.disk_mb = COLD_RUNS ? disk(app, ...spec.built, "node_modules") : old.dev?.disk_mb;
  for (const [kind, { step, after }] of Object.entries(spec.builds)) {
    const cold = await repeat(`${name} ${kind} cold`, COLD_RUNS, () => remove(app, ...spec.built), step, old[kind]?.cold);
    const disk_mb = COLD_RUNS ? disk(app, ...spec.built, "node_modules") : old[kind]?.disk_mb;
    if (!COLD_RUNS && WARM_RUNS) await step(); // not timed: the rebuilds need a build to start from
    const same = await repeat(`${name} ${kind} no change`, WARM_RUNS, () => {}, step, old[kind]?.same);
    const edited = await repeat(`${name} ${kind} edit`, WARM_RUNS, edit, step, old[kind]?.edited);
    edit.restore();
    out[kind] = { cold, same, edited, disk_mb, ...(after?.() ?? {}) };
  }
  return out;
}

const offline = { CARGO_NET_OFFLINE: "true" };

async function rustyApp(name, app, cli, page, title, needle, builds) {
  if (!READY) {
    say(`${name}: cargo fetch and one untimed build, which downloads the pinned tools`);
    execFileSync("cargo", ["fetch", "-q"], { cwd: app, stdio: "inherit" });
    for (const args of Object.values(builds)) await run(cli, args, app);
  }
  const step = (args) => () => run(cli, args, app, offline);
  const spec = {
    built: ["target", ".rusty"],
    edit: editor(path.join(app, page), title),
    dev: () => untilServed(cli, ["dev", "--port", String(PORT)], app, needle, offline),
    builds: {},
  };
  for (const [kind, args] of Object.entries(builds)) {
    spec.builds[kind] = { step: step(args) };
    if (kind === "worker") spec.builds[kind].after = () => ({ gzip_kib: gzipKib(path.join(app, "deploy/worker")) });
  }
  return measure(name, app, spec);
}

/** The app `rusty new` writes: what a new project pays. */
async function starter(cli) {
  const app = path.join(WORK, "starter");
  if (!READY) {
    remove(WORK, "starter");
    execFileSync(cli, ["new", "starter"], { cwd: WORK, stdio: "ignore", env: { ...process.env, RUSTY_PATH: CHECKOUT } });
  }
  const builds = { production: ["build", "--no-bundle"], worker: ["build", "--target", "workers"] };
  // A build for local preview only, when this checkout's CLI has one.
  const help = execFileSync(cli, ["build", "--help"], { encoding: "utf8" });
  if (help.includes("--preview")) builds.preview = ["build", "--target", "workers", "--preview"];
  return rustyApp("starter", app, cli, "app/chart/page.rs", '.title("JS island")', "Hello, world!", builds);
}

/** bench/rusty, the same pages as bench/next. */
async function rusty(cli) {
  const app = path.join(WORK, "rusty");
  if (!READY) copyApp(path.join(here, "rusty"), app);
  const toml = path.join(app, "Cargo.toml");
  fs.writeFileSync(toml, fs.readFileSync(toml, "utf8").replaceAll("../../crates/", `${CHECKOUT}/crates/`));
  return rustyApp("rusty", app, cli, "app/page.rs", '.title("Home")', "A static page", { production: ["build"] });
}

async function next() {
  const app = path.join(WORK, "next");
  if (!READY) copyApp(path.join(here, "next"), app);
  if (!fs.existsSync(path.join(app, "node_modules"))) {
    say("next: npm ci (pinned by bench/next/package-lock.json)");
    execFileSync("npm", ["ci", "--no-audit", "--no-fund"], { cwd: app, stdio: "inherit" });
  }
  const bin = path.join(app, "node_modules/.bin/next");
  if (!READY) await run(bin, ["build"], app);
  return measure("next", app, {
    built: [".next"],
    edit: editor(path.join(app, "app/page.jsx"), 'title: "Home"'),
    dev: () => untilServed(bin, ["dev", "--port", String(PORT)], app, "A static page"),
    builds: { production: { step: () => run(bin, ["build"], app) } },
  });
}

function machine() {
  const version = (cmd, args) => {
    try {
      return execFileSync(cmd, args, { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).trim();
    } catch {
      return null;
    }
  };
  const notes = process.env.MACHINE_NOTES;
  return {
    cpu: os.cpus()[0]?.model,
    cpus: os.cpus().length,
    memory_gb: Math.round(os.totalmem() / 2 ** 30),
    os: `${os.type()} ${os.release()} ${os.arch()}`,
    rustc: version("rustc", ["--version"]),
    worker_build: version("worker-build", ["--version"]),
    wasm_opt_on_path: version("wasm-opt", ["--version"]),
    mold: version("mold", ["--version"]),
    node: process.version,
    next: JSON.parse(fs.readFileSync(path.join(here, "next/package.json"), "utf8")).dependencies.next,
    ...(notes ? { notes } : {}),
  };
}

// ---- the report -----------------------------------------------------------------------

const seconds = (s) => {
  if (!s?.ms) return "–";
  if (!s.ms.max) return "none";
  const f = (ms) => (ms >= 9950 ? (ms / 1000).toFixed(0) : (ms / 1000).toFixed(1));
  return `**${f(s.ms.median)} s** (${f(s.ms.min)}–${f(s.ms.max)})`;
};
const size = (mb) => (mb === undefined ? "–" : mb >= 1000 ? `${(mb / 1024).toFixed(1)} GB` : `${mb} MB`);

/** One side measured under both labels (Next.js does not change between them). */
function merge(a, b) {
  if (!a || !b) return a ?? b;
  if (a.runs) return { ...b, ...summary(b.runs, a) };
  const out = { ...a, ...b };
  for (const key of Object.keys(a)) if (typeof a[key] === "object" && b[key]) out[key] = merge(a[key], b[key]);
  if (a.disk_mb) out.disk_mb = b.disk_mb;
  return out;
}

function markdown(report) {
  const { before, after } = report;
  const m = (after ?? before).machine;
  const table = (head, rows) => [
    `| ${head.join(" | ")} |`,
    `|${head.map(() => "---").join("|")}|`,
    ...rows.map((r) => `| ${r.join(" | ")} |`),
    "",
  ];
  const row = (label, sides, pick, show = seconds) => [
    label,
    ...sides.map((s) => {
      const value = s && pick(s);
      return value === undefined || value === null ? "–" : show(value);
    }),
  ];
  const peak = (s) => size(s.peak_mb.median);
  const rows = (sides) => [
    row("First dev build, until `/` answers", sides, (s) => s.dev),
    row("Production build, from nothing", sides, (s) => s.production?.cold),
    row("Production build, nothing changed", sides, (s) => s.production?.same),
    row("Production build, one line edited", sides, (s) => s.production?.edited),
    row("Peak memory, first dev build", sides, (s) => s.dev, peak),
    row("Peak memory, production build", sides, (s) => s.production?.cold, peak),
    row("Disk after the first dev build", sides, (s) => s.dev.disk_mb, size),
    row("Disk after a production build", sides, (s) => s.production?.disk_mb, size),
  ];
  const lines = [
    `Measured ${[before?.date, after?.date].filter(Boolean).join(" (before) and ")}${before && after ? " (after)" : ""} with \`node bench/build.mjs\` (median, min–max; every run is in \`bench/results/build.json\`).`,
    `Machine: ${m.cpu} (${m.cpus} CPUs, ${m.memory_gb} GB), ${m.os}; ${m.rustc}; worker-build ${m.worker_build}; Node.js ${m.node}; Next.js ${m.next}${m.mold ? `; ${m.mold.split(" (")[0]}` : ""}.`,
    "",
    "The same five pages in both frameworks:",
    "",
    ...table(
      ["", "Rusty, before", "Rusty, after", `Next.js ${m.next}`],
      rows([before?.rusty, after?.rusty, merge(before?.next, after?.next)]),
    ),
    "The app `rusty new` writes:",
    "",
    ...table(["", "Before", "After"], rows([before?.starter, after?.starter])),
    "Its Cloudflare Worker (`rusty build --target workers`; before, `rusty preview` made the same build):",
    "",
  ];
  const sides = [before?.starter?.worker, after?.starter?.worker, after?.starter?.preview];
  lines.push(
    ...table(
      ["", "Before", "After", "After, for `rusty preview`"],
      [
        row("From nothing", sides, (s) => s.cold),
        row("… of which cargo", sides, (s) => s.cold.cargo_ms, (x) => seconds({ ms: x })),
        row("… of which wasm-opt", sides, (s) => s.cold.wasm_opt_ms, (x) => seconds({ ms: x })),
        row("Nothing changed", sides, (s) => s.same),
        row("One line edited", sides, (s) => s.edited),
        row("Peak memory, from nothing", sides, (s) => s.cold, peak),
        row("Worker size, gzipped", sides, (s) => s.gzip_kib, (k) => `${k} KiB`),
      ],
    ),
  );
  return lines.join("\n");
}

function render(report) {
  fs.mkdirSync(OUT, { recursive: true });
  fs.writeFileSync(FILE, JSON.stringify(report, null, 2) + "\n");
  fs.writeFileSync(path.join(OUT, "build.md"), markdown(report));
}

const report = fs.existsSync(FILE) ? JSON.parse(fs.readFileSync(FILE, "utf8")) : {};
if (process.env.RENDER !== "1") {
  if (os.platform() !== "linux") throw new Error("Linux only: memory is read from /proc");
}
const WORK = process.env.WORK ?? fs.mkdtempSync(path.join(os.tmpdir(), "rusty-build-bench-"));
if (process.env.RENDER !== "1") {
  fs.mkdirSync(WORK, { recursive: true });
  say(`building the rusty CLI of ${CHECKOUT} (release)`);
  execFileSync("cargo", ["build", "--release", "-q", "-p", "rusty-cli"], { cwd: CHECKOUT, stdio: "inherit" });
  const cli = path.join(CHECKOUT, "target/release/rusty");
  const sides = { starter: () => starter(cli), rusty: () => rusty(cli), next };
  report[LABEL] = {
    ...report[LABEL],
    date: new Date().toISOString().slice(0, 10),
    commit: execFileSync("git", ["rev-parse", "--short", "HEAD"], { cwd: CHECKOUT, encoding: "utf8" }).trim(),
    machine: machine(),
  };
  for (const side of ONLY) {
    report[LABEL][side] = await sides[side]();
    render(report); // a later failure keeps what is measured
  }
}
render(report);
say(`wrote ${path.join(OUT, "build.md")}`);
console.log(fs.readFileSync(path.join(OUT, "build.md"), "utf8"));
