#!/usr/bin/env node
// The dev loop: time from saving a file to the dev server serving the updated HTML, on the
// bench apps' `/` page. Two edits, each repeated RUNS times:
//
//   markup  the <h1> text ("A static page" → "A static page m3"): `view!` markup in Rusty
//           (hot-patched, no cargo build), JSX text in Next.js (Fast Refresh / Turbopack).
//   code    the page title in `metadata()` ("Home" → "Home c3"): Rust code outside `view!`
//           (a cargo build and restart), a JS expression in Next.js.
//
// Each side runs in a scratch copy of bench/rusty or bench/next with its own dev server
// (`rusty dev --json`, `next dev`). The clock starts right before the file is written and
// stops when `GET /` returns HTML containing the new text (polled every POLL_MS, then every 50 ms). Rusty's
// own `timing` from the `--json` build event is recorded too.
//
//   node bench/devloop.mjs                 # Rusty and Next.js, writes results/devloop.{json,md}
//   NEXT=0 node bench/devloop.mjs          # Rusty only
//   LABEL=before RUSTY_CHECKOUT=/path/to/older node bench/devloop.mjs   # a baseline, kept in the results
//
// APPEND=1 adds the runs to those already recorded under LABEL: alternate short passes of two
// checkouts when the machine's speed drifts.
//
// Settings: RUNS (9), POLL_MS (5), OUT (bench/results), RENDER=1 (only rewrite devloop.md), RUSTY_PORT (4610), NEXT_PORT (4611),
// WORK (a temp directory; reuse one to skip the first cargo build), MACHINE_NOTES.

import { spawn, execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import readline from "node:readline";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const LABEL = process.env.LABEL ?? "after";
const root = path.resolve(process.env.RUSTY_CHECKOUT ?? path.join(here, ".."));
const RUNS = Number(process.env.RUNS ?? 9);
const POLL_MS = Number(process.env.POLL_MS ?? 5);
const OUT = process.env.OUT ?? path.join(here, "results");
const RUSTY_PORT = Number(process.env.RUSTY_PORT ?? 4610);
const NEXT_PORT = Number(process.env.NEXT_PORT ?? 4611);
const WITH_NEXT = process.env.NEXT !== "0";
const WORK = process.env.WORK ?? fs.mkdtempSync(path.join(os.tmpdir(), "rusty-devloop-"));

const say = (m) => console.error(`devloop: ${m}`);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const median = (xs) => {
  const s = [...xs].sort((a, b) => a - b);
  const m = Math.floor(s.length / 2);
  return s.length % 2 ? s[m] : Math.round((s[m - 1] + s[m]) / 2);
};

async function get(port) {
  try {
    const res = await fetch(`http://127.0.0.1:${port}/`, { headers: { accept: "text/html" } });
    return { status: res.status, body: await res.text() };
  } catch {
    return { status: 0, body: "" };
  }
}

/**
 * Polls `GET /` until the body contains `needle` (and the status is 200): every POLL_MS at
 * first, every 50 ms after 200 ms, so the polling does not take the CPU a build needs.
 */
async function waitFor(port, needle, timeoutMs) {
  const start = Date.now();
  const deadline = start + timeoutMs;
  while (Date.now() < deadline) {
    const { status, body } = await get(port);
    if (status === 200 && body.includes(needle)) return true;
    await sleep(Date.now() - start < 200 ? POLL_MS : 50);
  }
  return false;
}

/** Copies `src` to `dest`, skipping build output and dependencies. */
function copyApp(src, dest) {
  fs.cpSync(src, dest, {
    recursive: true,
    filter: (p) => !/[/\\](target|node_modules|\.next|\.rusty)([/\\]|$)/.test(p.slice(src.length)),
  });
}

function edit(file, from, to) {
  const text = fs.readFileSync(file, "utf8");
  if (!text.includes(from)) throw new Error(`${file}: "${from}" not found`);
  fs.writeFileSync(file, text.replace(from, to));
}

/** The source text after edit `i` (0: as committed), and what the page then contains. */
const source = (original, edited, i, needle) => ({ to: i === 0 ? original : edited, needle });

/** Runs the two edits RUNS times against a dev server on `port`. */
async function measure(name, port, page, edits, events) {
  const results = { markup: [], code: [] };
  for (let i = 1; i <= RUNS; i++) {
    for (const kind of ["markup", "code"]) {
      // Every edit is a new text: nothing is put back, so each one has a change to show.
      const { to: from } = edits[kind](i - 1);
      const { to, needle } = edits[kind](i);
      events?.clear();
      const t0 = performance.now();
      edit(page, from, to);
      const ok = await waitFor(port, needle, 180_000);
      const ms = Math.round(performance.now() - t0);
      if (!ok) throw new Error(`${name} ${kind} edit ${i}: "${needle}" never showed up`);
      const event = events ? await events.next(5000) : null;
      results[kind].push({ ms, kind: event?.kind, timing: event?.timing });
      say(`${name} ${kind} #${i}: ${ms} ms${event ? ` (${event.kind})` : ""}`);
      await sleep(300); // let the server settle
    }
  }
  return results;
}

/** The `build` events `rusty dev --json` prints. */
function buildEvents(child) {
  let queue = [];
  let waiting = null;
  readline.createInterface({ input: child.stdout }).on("line", (line) => {
    let ev;
    try {
      ev = JSON.parse(line);
    } catch {
      return;
    }
    if (ev.event !== "build" || !ev.ok) return;
    if (waiting) {
      waiting(ev);
      waiting = null;
    } else queue.push(ev);
  });
  return {
    clear: () => (queue = []),
    next: (timeout) =>
      queue.length
        ? Promise.resolve(queue.shift())
        : new Promise((resolve) => {
            waiting = resolve;
            setTimeout(() => resolve(null), timeout);
          }),
  };
}

async function rusty() {
  say("building the rusty CLI (release)");
  execFileSync("cargo", ["build", "--release", "-q", "-p", "rusty-cli"], { cwd: root, stdio: "inherit" });
  const cli = path.join(root, "target/release/rusty");
  const app = path.join(WORK, "rusty");
  copyApp(path.join(here, "rusty"), app);
  // Path dependencies on this checkout.
  const toml = path.join(app, "Cargo.toml");
  fs.writeFileSync(
    toml,
    fs.readFileSync(toml, "utf8").replaceAll("../../crates/", path.join(root, "crates") + "/"),
  );
  say(`starting rusty dev in ${app} (the first build compiles dependencies)`);
  const child = spawn(cli, ["dev", "--json", "--port", String(RUSTY_PORT)], {
    cwd: app,
    stdio: ["ignore", "pipe", "inherit"],
  });
  const events = buildEvents(child);
  try {
    if (!(await waitFor(RUSTY_PORT, "A static page", 900_000))) throw new Error("rusty dev did not start");
    await sleep(1000);
    events.clear();
    const page = path.join(app, "app/page.rs");
    return await measure("rusty", RUSTY_PORT, page, {
      markup: (i) => source('<h1>"A static page"</h1>', `<h1>"A static page m${i}"</h1>`, i, `<h1>A static page m${i}</h1>`),
      code: (i) => source('.title("Home")', `.title("Home c${i}")`, i, `<title>Home c${i} · Bench</title>`),
    }, events);
  } finally {
    child.kill("SIGTERM");
    await sleep(500);
  }
}

async function next() {
  const app = path.join(WORK, "next");
  copyApp(path.join(here, "next"), app);
  if (!fs.existsSync(path.join(app, "node_modules"))) {
    say("npm ci (Next.js 16.4.6, pinned by bench/next/package-lock.json)");
    execFileSync("npm", ["ci", "--no-audit", "--no-fund"], { cwd: app, stdio: "inherit" });
  }
  say("starting next dev");
  const child = spawn(path.join(app, "node_modules/.bin/next"), ["dev", "--port", String(NEXT_PORT)], {
    cwd: app,
    stdio: ["ignore", "ignore", "inherit"],
    env: { ...process.env, NEXT_TELEMETRY_DISABLED: "1" },
  });
  try {
    if (!(await waitFor(NEXT_PORT, "A static page", 300_000))) throw new Error("next dev did not start");
    await sleep(1000);
    const page = path.join(app, "app/page.jsx");
    return await measure("next", NEXT_PORT, page, {
      markup: (i) => source("<h1>A static page</h1>", `<h1>A static page m${i}</h1>`, i, `<h1>A static page m${i}</h1>`),
      code: (i) => source('title: "Home"', `title: "Home c${i}"`, i, `<title>Home c${i}</title>`),
    });
  } finally {
    child.kill("SIGTERM");
    await sleep(500);
  }
}

function summary(results) {
  const out = {};
  for (const [kind, runs] of Object.entries(results)) {
    const ms = runs.map((r) => r.ms);
    out[kind] = { median_ms: median(ms), min_ms: Math.min(...ms), max_ms: Math.max(...ms) };
  }
  return out;
}

function machine() {
  const version = (cmd, args) => {
    try {
      return execFileSync(cmd, args, { encoding: "utf8" }).trim();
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
    node: process.version,
    mold: version("mold", ["--version"]),
    ...(notes ? { notes } : {}),
  };
}

function markdown(report) {
  const { before, after } = report;
  const latest = after ?? before;
  const counts = [before && `${before.runs} before`, after && `${after.runs} after`].filter(Boolean).join(", ");
  const lines = [
    `Measured ${latest.date} with \`node bench/devloop.mjs\` (runs per edit: ${counts}; median, min–max).`,
    `Machine: ${latest.machine.cpu} (${latest.machine.cpus} CPUs, ${latest.machine.memory_gb} GB), ${latest.machine.os}; ${latest.machine.rustc}; Node.js ${latest.machine.node}${latest.machine.mold ? `; ${latest.machine.mold.split(" (")[0]}` : ""}.`,
    "",
    "| Edit on `/` | Rusty, before | Rusty, after | Next.js 16 (`next dev`) |",
    "|---|---|---|---|",
  ];
  const cell = (s) => (s ? `**${s.median_ms} ms** (${s.min_ms}–${s.max_ms})` : "–");
  const label = {
    markup: "Markup: the `<h1>` text (Rusty: hot patch, no build)",
    code: "Code: the page title in `metadata()` (Rusty: cargo build + restart)",
  };
  const next = after?.next ?? before?.next;
  for (const kind of ["markup", "code"]) {
    lines.push(
      `| ${label[kind]} | ${cell(before?.rusty.summary[kind])} | ${cell(after?.rusty.summary[kind])} | ${cell(next?.summary[kind])} |`,
    );
  }
  const t = latest.rusty.runs.markup.map((r) => r.timing).filter(Boolean);
  const c = latest.rusty.runs.code.map((r) => r.timing).filter(Boolean);
  if (t.length && c.length) {
    const med = (xs, k) => median(xs.map((x) => x[k] ?? 0));
    lines.push(
      "",
      "Rusty's own step timing (`rusty dev --json`, medians):",
      "",
      `- markup: classify ${med(t, "classify_ms")} ms (50 ms debounce included) · patch ${med(t, "patch_ms")} ms · first byte ${med(t, "first_byte_ms")} ms`,
      `- code: classify ${med(c, "classify_ms")} ms · build ${med(c, "build_ms")} ms · restart ${med(c, "restart_ms")} ms · first byte ${med(c, "first_byte_ms")} ms`,
    );
  }
  lines.push(
    "",
    "The clock starts right before the file is written and stops when `GET /` returns the new text",
    `(polled every ${latest.poll_ms} ms, every 50 ms after the first 200), so it includes each tool's file watching and debounce.`,
    "",
  );
  return lines.join("\n");
}

const file = path.join(OUT, "devloop.json");
const all = fs.existsSync(file) ? JSON.parse(fs.readFileSync(file, "utf8")) : {};
const earlier = process.env.APPEND === "1" ? all[LABEL] : undefined;
/** `runs` after the ones recorded earlier for `side`. */
const append = (side, runs) =>
  Object.fromEntries(Object.entries(runs).map(([k, v]) => [k, [...(earlier?.[side]?.runs[k] ?? []), ...v]]));

if (process.env.RENDER === "1") {
  fs.writeFileSync(path.join(OUT, "devloop.md"), markdown(all));
  process.exit(0);
}

const report = {
  date: new Date().toISOString().slice(0, 10),
  runs: RUNS,
  poll_ms: POLL_MS,
  machine: machine(),
};
const r = append("rusty", await rusty());
report.rusty = { summary: summary(r), runs: r };
if (WITH_NEXT) {
  try {
    const n = append("next", await next());
    report.next = { summary: summary(n), runs: n };
  } catch (e) {
    say(`Next.js not measured: ${e.message}`);
  }
}
fs.mkdirSync(OUT, { recursive: true });
report.runs = r.code.length;
if (!report.next && earlier?.next) report.next = earlier.next;
all[LABEL] = report;
fs.writeFileSync(file, JSON.stringify(all, null, 2) + "\n");
fs.writeFileSync(path.join(OUT, "devloop.md"), markdown(all));
say(`wrote ${path.join(OUT, "devloop.md")}`);
console.log(markdown(all));
