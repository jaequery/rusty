// The benchmark harness: run by bench/run.sh after both apps are built. It starts each
// app's production server, measures cold start, bytes shipped and, per page, throughput,
// latency, peak memory and CPU, and writes bench/results/latest.{json,md}.
//
// Settings (environment): RUNS, DURATION, WARMUP (seconds), CONCURRENCY, COLD_STARTS,
// SERVER_CPUS / LOAD_CPUS (taskset lists, "" to not pin), OHA (path), OUT (results dir).
// Linux only: memory and CPU are read from /proc.

import { spawn, execFileSync } from "node:child_process";
import { readFileSync, writeFileSync, mkdirSync, mkdtempSync, readdirSync, rmSync } from "node:fs";
import { gzipSync } from "node:zlib";
import { cpus, totalmem, tmpdir, release } from "node:os";
import { join, dirname } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { setTimeout as sleep } from "node:timers/promises";

const here = dirname(new URL(import.meta.url).pathname);
const env = process.env;
const num = (name, fallback) => (env[name] ? Number(env[name]) : fallback);

const config = {
  runs: num("RUNS", 3),
  durationS: num("DURATION", 10),
  warmupS: num("WARMUP", 3),
  concurrency: num("CONCURRENCY", 50),
  coldStarts: num("COLD_STARTS", 5),
  serverCpus: env.SERVER_CPUS ?? "",
  loadCpus: env.LOAD_CPUS ?? "",
};
const OHA = env.OHA ?? "oha";
const OUT = env.OUT ?? join(here, "results");
const PORT = num("BENCH_PORT", 4600);
const CLK_TCK = Number(execFileSync("getconf", ["CLK_TCK"]).toString().trim());

const PAGES = [
  { path: "/", name: "Static page" },
  { path: "/items/42", name: "Dynamic page (1 SQLite row)" },
  { path: "/list", name: "List of 100 rows" },
  { path: "/counter", name: "Interactive widget" },
  { path: "/api/items", name: "JSON API (100 rows)" },
];

const APPS = [
  {
    id: "rusty",
    name: "Rusty",
    // crates/rusty takes its version from the workspace.
    version: () => cargoVersion(join(here, "../Cargo.toml")),
    cwd: join(here, "rusty"),
    cmd: ["./target/release/bench-rusty"],
    env: (db) => ({ RUSTY_DB: db, RUSTY_MIGRATE: "0", RUSTY_ROOT: join(here, "rusty") }),
  },
  {
    id: "next",
    name: "Next.js",
    version: () => JSON.parse(readFileSync(join(here, "next/node_modules/next/package.json"))).version,
    cwd: join(here, "next/.next/standalone"),
    cmd: ["node", "server.js"],
    env: (db) => ({ BENCH_DB: db, HOSTNAME: "127.0.0.1", NODE_ENV: "production" }),
  },
];

function cargoVersion(manifest) {
  return readFileSync(manifest, "utf8").match(/^version\s*=\s*"([^"]+)"/m)?.[1] ?? "workspace";
}

function log(line) {
  process.stderr.write(`bench: ${line}\n`);
}

const median = (xs) => {
  const s = xs.filter((x) => Number.isFinite(x)).sort((a, b) => a - b);
  if (!s.length) return null;
  const m = Math.floor(s.length / 2);
  return s.length % 2 ? s[m] : (s[m - 1] + s[m]) / 2;
};

// ---- process tree: memory and CPU from /proc --------------------------------------

function tree(root) {
  const parent = new Map();
  for (const entry of readdirSync("/proc")) {
    if (!/^\d+$/.test(entry)) continue;
    try {
      const stat = readFileSync(`/proc/${entry}/stat`, "utf8");
      const fields = stat.slice(stat.lastIndexOf(")") + 2).split(" ");
      parent.set(Number(entry), Number(fields[1]));
    } catch {}
  }
  const pids = [root];
  for (let i = 0; i < pids.length; i++) {
    for (const [pid, ppid] of parent) if (ppid === pids[i]) pids.push(pid);
  }
  return pids;
}

/** Resident memory of the process tree, in bytes. */
function rss(root) {
  let total = 0;
  for (const pid of tree(root)) {
    try {
      const m = readFileSync(`/proc/${pid}/status`, "utf8").match(/^VmRSS:\s+(\d+) kB/m);
      if (m) total += Number(m[1]) * 1024;
    } catch {}
  }
  return total;
}

/** User + system CPU time of the process tree, in seconds. */
function cpuTime(root) {
  let ticks = 0;
  for (const pid of tree(root)) {
    try {
      const stat = readFileSync(`/proc/${pid}/stat`, "utf8");
      const f = stat.slice(stat.lastIndexOf(")") + 2).split(" ");
      ticks += Number(f[11]) + Number(f[12]); // utime, stime
    } catch {}
  }
  return ticks / CLK_TCK;
}

// ---- servers ------------------------------------------------------------------------

function freshDb(dir, id) {
  const file = join(dir, `${id}.sqlite`);
  rmSync(file, { force: true });
  const db = new DatabaseSync(file);
  db.exec(readFileSync(join(here, "seed.sql"), "utf8"));
  db.close();
  return file;
}

async function get(path, headers = {}) {
  const res = await fetch(`http://127.0.0.1:${PORT}${path}`, { headers });
  const body = Buffer.from(await res.arrayBuffer());
  return { status: res.status, body, headers: res.headers };
}

/** Starts the app and waits for `/` to answer 200. Returns the child and the time it took. */
async function start(app, db) {
  const pin = config.serverCpus ? ["taskset", "-c", config.serverCpus] : [];
  const [bin, ...args] = [...pin, ...app.cmd];
  const t0 = performance.now();
  const child = spawn(bin, args, {
    cwd: app.cwd,
    env: { ...env, PORT: String(PORT), ...app.env(db) },
    stdio: ["ignore", "ignore", "inherit"],
  });
  let exited = null;
  child.on("exit", (code) => (exited = code ?? "signal"));
  for (;;) {
    if (exited !== null) throw new Error(`${app.name} exited (${exited}) before answering`);
    if (performance.now() - t0 > 60_000) {
      child.kill("SIGKILL");
      throw new Error(`${app.name} did not answer GET / with 200 within 60 s`);
    }
    try {
      const res = await fetch(`http://127.0.0.1:${PORT}/`);
      await res.arrayBuffer();
      if (res.status === 200) return { child, ms: performance.now() - t0 };
    } catch {}
    await sleep(2);
  }
}

async function stop(child) {
  if (child.exitCode !== null || child.signalCode) return;
  const done = new Promise((r) => child.once("exit", r));
  child.kill("SIGTERM");
  const timeout = sleep(5000).then(() => child.kill("SIGKILL"));
  await Promise.race([done, timeout]);
  await done;
}

// ---- measurements -----------------------------------------------------------------

/** Every JS or WASM file a page loads on first view: `<script src>` (not `nomodule`),
 *  `<link rel=modulepreload|preload as=script>`, and framework asset paths named inside
 *  inline scripts (Rusty's islands loader imports its JS glue and WASM; Next.js lists
 *  chunks in its RSC payload). Deduplicated by path. */
function assetsOf(html) {
  const found = new Set();
  const skip = new Set();
  for (const m of html.matchAll(/<script\b([^>]*)>/gi)) {
    const src = m[1].match(/\bsrc="([^"]+)"/i)?.[1];
    if (!src) continue;
    (/\bnomodule\b/i.test(m[1]) ? skip : found).add(src);
  }
  for (const m of html.matchAll(/<link\b([^>]*)>/gi)) {
    const a = m[1];
    const href = a.match(/\bhref="([^"]+)"/i)?.[1];
    if (href && (/rel="modulepreload"/i.test(a) || (/rel="preload"/i.test(a) && /as="script"/i.test(a)))) {
      found.add(href);
    }
  }
  for (const m of html.matchAll(/\/(?:_next|_rusty)\/[A-Za-z0-9_.\/-]+\.(?:m?js|wasm)(?:\?v=[0-9a-f]+)?/g)) {
    found.add(m[0]);
  }
  return [...found].filter((p) => p.startsWith("/") && !skip.has(p)).sort();
}

const gz = (buf) => gzipSync(buf, { level: 6 }).length;

async function bytesShipped(path) {
  const page = await get(path, { "accept-encoding": "identity" });
  const html = page.body.toString("utf8");
  const isHtml = (page.headers.get("content-type") ?? "").includes("text/html");
  const files = [];
  for (const asset of isHtml ? assetsOf(html) : []) {
    const res = await get(asset, { "accept-encoding": "identity" });
    if (res.status !== 200) throw new Error(`${asset} answered ${res.status}`);
    files.push({ path: asset, bytes: res.body.length, gzip: gz(res.body) });
  }
  const sum = (key, filter = () => true) => files.filter(filter).reduce((n, f) => n + f[key], 0);
  return {
    status: page.status,
    documentBytes: page.body.length,
    documentGzip: gz(page.body),
    jsGzip: sum("gzip", (f) => !f.path.split("?")[0].endsWith(".wasm")),
    wasmGzip: sum("gzip", (f) => f.path.split("?")[0].endsWith(".wasm")),
    files,
  };
}

function oha(path, seconds) {
  const pin = config.loadCpus ? ["taskset", "-c", config.loadCpus] : [];
  const [bin, ...args] = [
    ...pin,
    OHA,
    "-z", `${seconds}s`,
    "-c", String(config.concurrency),
    "--no-tui",
    "--output-format", "json",
    // Both servers send the same uncompressed bytes (Rusty leaves compression to the
    // proxy in front; Next.js gzips by default when asked).
    "-H", "accept-encoding: identity",
    `http://127.0.0.1:${PORT}${path}`,
  ];
  return new Promise((resolve, reject) => {
    const child = spawn(bin, args, { stdio: ["ignore", "pipe", "inherit"] });
    let out = "";
    child.stdout.on("data", (d) => (out += d));
    child.on("error", reject);
    child.on("exit", (code) => {
      if (code !== 0) return reject(new Error(`oha exited with ${code}`));
      try {
        resolve(JSON.parse(out));
      } catch (e) {
        reject(new Error(`oha printed no JSON: ${e.message}`));
      }
    });
  });
}

async function load(pid, path) {
  await oha(path, config.warmupS);
  let peak = 0;
  const sampler = setInterval(() => (peak = Math.max(peak, rss(pid))), 100);
  const cpu0 = cpuTime(pid);
  const report = await oha(path, config.durationS);
  const cpu1 = cpuTime(pid);
  clearInterval(sampler);
  peak = Math.max(peak, rss(pid));
  const codes = report.statusCodeDistribution ?? {};
  const ok = codes["200"] ?? 0;
  const total = Object.values(codes).reduce((a, b) => a + b, 0);
  return {
    rps: report.summary.requestsPerSec,
    p50Ms: report.latencyPercentiles.p50 * 1000,
    p99Ms: report.latencyPercentiles.p99 * 1000,
    peakRssMB: peak / 2 ** 20,
    cpuUsPerReq: ok ? ((cpu1 - cpu0) / ok) * 1e6 : null,
    requests: total,
    non200: total - ok,
  };
}

// ---- the run ------------------------------------------------------------------------

function machine() {
  const sh = (cmd, args) => {
    try {
      return execFileSync(cmd, args, { stdio: ["ignore", "pipe", "ignore"] }).toString().trim();
    } catch {
      return null;
    }
  };
  const os = sh("sh", ["-c", ". /etc/os-release && echo \"$PRETTY_NAME\""]);
  let cpu = cpus()[0]?.model ?? "unknown";
  if (cpu === "unknown") {
    // Some sandboxes (gVisor) hide the model name: fall back to vendor, family and model.
    const info = readFileSync("/proc/cpuinfo", "utf8");
    const field = (k) => info.match(new RegExp(`^${k}\\s*:\\s*(.+)$`, "m"))?.[1];
    cpu = `${field("vendor_id") ?? "unknown CPU"} family ${field("cpu family")} model ${field("model")}`;
  }
  return {
    cpu,
    cores: cpus().length,
    memoryGB: Math.round((totalmem() / 2 ** 30) * 10) / 10,
    os,
    kernel: release(),
    node: process.version,
    rustc: sh("rustc", ["--version"]),
    oha: sh(OHA, ["--version"]),
    notes: env.MACHINE_NOTES ?? null,
  };
}

async function benchApp(app, dir) {
  log(`${app.name}: cold start (${config.coldStarts}×)`);
  const db = freshDb(dir, app.id);
  const cold = [];
  // One start that is not counted: it pulls the binary and its files into the page cache.
  await stop((await start(app, db)).child);
  let idleRss = [];
  for (let i = 0; i < config.coldStarts; i++) {
    const { child, ms } = await start(app, db);
    cold.push(ms);
    await sleep(500);
    idleRss.push(rss(child.pid) / 2 ** 20);
    await stop(child);
  }

  log(`${app.name}: bytes shipped`);
  const shipped = {};
  {
    const { child } = await start(app, db);
    try {
      for (const page of PAGES) {
        shipped[page.path] = await bytesShipped(page.path);
        if (shipped[page.path].status !== 200) {
          throw new Error(`${app.name} ${page.path} answered ${shipped[page.path].status}`);
        }
      }
    } finally {
      await stop(child);
    }
  }

  const runs = Object.fromEntries(PAGES.map((p) => [p.path, []]));
  for (let r = 1; r <= config.runs; r++) {
    const { child } = await start(app, db);
    try {
      for (const page of PAGES) {
        log(`${app.name}: run ${r}/${config.runs} ${page.path}`);
        runs[page.path].push(await load(child.pid, page.path));
      }
    } finally {
      await stop(child);
    }
  }

  return {
    app: app.id,
    name: app.name,
    version: app.version(),
    coldStartMs: { median: median(cold), samples: cold },
    idleRssMB: median(idleRss),
    pages: PAGES.map((page) => {
      const rs = runs[page.path];
      const pick = (k) => median(rs.map((x) => x[k]));
      return {
        path: page.path,
        name: page.name,
        rps: pick("rps"),
        p50Ms: pick("p50Ms"),
        p99Ms: pick("p99Ms"),
        peakRssMB: pick("peakRssMB"),
        cpuUsPerReq: pick("cpuUsPerReq"),
        non200: rs.reduce((n, x) => n + x.non200, 0),
        ...shipped[page.path],
        runs: rs,
      };
    }),
  };
}

// ---- output -------------------------------------------------------------------------

const fmt = {
  int: (x) => (x == null ? "–" : Math.round(x).toLocaleString("en-US")),
  ms: (x) => (x == null ? "–" : x < 10 ? x.toFixed(2) : x.toFixed(1)),
  mb: (x) => (x == null ? "–" : x.toFixed(1)),
  kb: (x) => (x == null ? "–" : x === 0 ? "0" : (x / 1024).toFixed(1)),
};

/** "3.2× Rusty" style: which side is better and by how much. */
function ratio(rusty, next, higherIsBetter) {
  if (rusty == null || next == null) return "–";
  if (rusty === next) return "same";
  if (rusty === 0 || next === 0) return higherIsBetter === (rusty > next) ? "Rusty" : "Next.js";
  const rustyWins = higherIsBetter ? rusty > next : rusty < next;
  const r = rusty > next ? rusty / next : next / rusty;
  return `${r >= 10 ? r.toFixed(0) : r.toFixed(1)}× ${rustyWins ? "Rusty" : "**Next.js**"}`;
}

export function markdown(data) {
  const [rusty, next] = ["rusty", "next"].map((id) => data.results.find((r) => r.app === id));
  const m = data.machine;
  const c = data.config;
  const lines = [];
  const row = (cells) => lines.push(`| ${cells.join(" | ")} |`);

  lines.push(`Rusty ${rusty.version} vs Next.js ${next.version}, measured ${data.generatedAt.slice(0, 10)}.`);
  lines.push("");
  lines.push("**Throughput and latency** (higher req/s and lower latency are better)");
  lines.push("");
  row(["Page", "Rusty req/s", "Next.js req/s", "Rusty p50 / p99 ms", "Next.js p50 / p99 ms", "Throughput"]);
  row(["---", "---:", "---:", "---:", "---:", "---"]);
  for (const [i, p] of rusty.pages.entries()) {
    const q = next.pages[i];
    row([
      `${p.name} \`${p.path}\``,
      fmt.int(p.rps),
      fmt.int(q.rps),
      `${fmt.ms(p.p50Ms)} / ${fmt.ms(p.p99Ms)}`,
      `${fmt.ms(q.p50Ms)} / ${fmt.ms(q.p99Ms)}`,
      ratio(p.rps, q.rps, true),
    ]);
  }
  lines.push("");
  lines.push("**Server cost under load** (lower is better)");
  lines.push("");
  row(["Page", "Rusty peak RSS MB", "Next.js peak RSS MB", "Rusty CPU µs/req", "Next.js CPU µs/req", "CPU per request"]);
  row(["---", "---:", "---:", "---:", "---:", "---"]);
  for (const [i, p] of rusty.pages.entries()) {
    const q = next.pages[i];
    row([
      `\`${p.path}\``,
      fmt.mb(p.peakRssMB),
      fmt.mb(q.peakRssMB),
      fmt.int(p.cpuUsPerReq),
      fmt.int(q.cpuUsPerReq),
      ratio(p.cpuUsPerReq, q.cpuUsPerReq, false),
    ]);
  }
  lines.push("");
  lines.push("**Bytes shipped on first view** (HTML or JSON document, plus the scripts it loads; gzip level 6, KB; lower is better)");
  lines.push("");
  row(["Page", "Rusty document", "Next.js document", "Rusty JS + WASM", "Next.js JS", "Total"]);
  row(["---", "---:", "---:", "---:", "---:", "---"]);
  for (const [i, p] of rusty.pages.entries()) {
    const q = next.pages[i];
    const rustyCode = p.wasmGzip ? `${fmt.kb(p.jsGzip)} + ${fmt.kb(p.wasmGzip)}` : fmt.kb(p.jsGzip);
    row([
      `\`${p.path}\``,
      fmt.kb(p.documentGzip),
      fmt.kb(q.documentGzip),
      rustyCode,
      fmt.kb(q.jsGzip + q.wasmGzip),
      ratio(
        p.documentGzip + p.jsGzip + p.wasmGzip,
        q.documentGzip + q.jsGzip + q.wasmGzip,
        false,
      ),
    ]);
  }
  lines.push("");
  lines.push("**Startup and idle memory** (lower is better)");
  lines.push("");
  row(["", "Rusty", "Next.js", ""]);
  row(["---", "---:", "---:", "---"]);
  row([
    "Cold start to first 200 (ms, median)",
    fmt.ms(rusty.coldStartMs.median),
    fmt.ms(next.coldStartMs.median),
    ratio(rusty.coldStartMs.median, next.coldStartMs.median, false),
  ]);
  row([
    "Idle RSS after start (MB)",
    fmt.mb(rusty.idleRssMB),
    fmt.mb(next.idleRssMB),
    ratio(rusty.idleRssMB, next.idleRssMB, false),
  ]);
  lines.push("");
  const non200 = data.results.flatMap((r) => r.pages.filter((p) => p.non200).map((p) => `${r.name} ${p.path}: ${p.non200}`));
  if (non200.length) {
    lines.push(`Non-200 responses during load: ${non200.join(", ")}.`);
    lines.push("");
  }
  lines.push(
    `Machine: ${m.cpu}, ${m.cores} cores, ${m.memoryGB} GB, ${m.os ?? "Linux"} (kernel ${m.kernel}); ` +
      `${m.node}, ${m.rustc ?? "rustc"}, ${m.oha ?? "oha"}.` +
      (m.notes ? ` ${m.notes}` : ""),
  );
  lines.push("");
  lines.push(
    `Method: ${c.runs} run${c.runs === 1 ? "" : "s"} per page, each on a freshly started server; ${c.warmupS} s warmup then ${c.durationS} s ` +
      `at ${c.concurrency} concurrent keep-alive connections; medians across runs. ` +
      (c.serverCpus
        ? `Server pinned to CPUs ${c.serverCpus}, load generator to ${c.loadCpus || "the rest"}. `
        : "No CPU pinning. ") +
      `Cold start: median of ${c.coldStarts} starts.`,
  );
  return lines.join("\n") + "\n";
}

async function main() {
  const dir = mkdtempSync(join(tmpdir(), "rusty-bench-"));
  const results = [];
  try {
    for (const app of APPS) results.push(await benchApp(app, dir));
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
  const data = {
    schema: 1,
    generatedAt: new Date().toISOString(),
    machine: machine(),
    config,
    pages: PAGES,
    results,
  };
  mkdirSync(OUT, { recursive: true });
  writeFileSync(join(OUT, "latest.json"), JSON.stringify(data, null, 2) + "\n");
  writeFileSync(join(OUT, "latest.md"), markdown(data));
  log(`wrote ${join(OUT, "latest.json")} and latest.md`);
  process.stdout.write(markdown(data));
}

if (process.argv[1] === new URL(import.meta.url).pathname) {
  main().catch((e) => {
    log(`error: ${e.message}`);
    process.exit(1);
  });
}
