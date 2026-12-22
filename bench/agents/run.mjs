#!/usr/bin/env node
// Does an AI coding agent build apps better in Rusty or in Next.js? See README.md.
//
//   node bench/agents/run.mjs             # the experiment: 18 runs, then results/latest.{json,md}
//   SMOKE=1 node bench/agents/run.mjs     # one run per framework, and an estimate for the 18
//   node bench/agents/run.mjs validate    # the checks against the known-good apps (no agent)
//   ONLY=next/blog,rusty node bench/agents/run.mjs validate    # some of them
//   node bench/agents/run.mjs selftest    # the decision rule and the metrics (no agent, seconds)
//
// Finished runs are kept in WORK, so the same command continues after an interruption.
import { execFileSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import { join } from "node:path";
import { cliVersion, credential, metrics, redact, runAgent } from "./lib/agent.mjs";
import { FRAMEWORKS, PORT, RUNS, SMOKE, TASKS, WORK, fingerprint, here, repo, say, settings } from "./lib/config.mjs";
import { copyHome, frameworks, image, prepare } from "./lib/frameworks.mjs";
import { grade } from "./lib/grade.mjs";
import { publish } from "./lib/report.mjs";
import * as sandbox from "./lib/sandbox.mjs";
import { selftest } from "./lib/selftest.mjs";

function requirements() {
  const missing = [];
  const works = (command, args) => {
    try {
      execFileSync(command, args, { stdio: "ignore" });
      return true;
    } catch {
      return false;
    }
  };
  if (process.platform !== "linux") missing.push("Linux");
  if (!works("bwrap", ["--ro-bind", "/", "/", "--unshare-user", "--unshare-pid", "true"])) missing.push("bubblewrap (`apt install bubblewrap`), allowed to make user namespaces");
  if (!works(join(process.env.CARGO_HOME ?? join(os.homedir(), ".cargo"), "bin/rustup"), ["--version"])) missing.push("Rust from https://rustup.rs with the wasm32-unknown-unknown target");
  if (missing.length) throw new Error(`this machine lacks: ${missing.join("; ")}`);
}

/** Nothing outside the sandbox's own home may be visible in it. */
async function checkSandbox() {
  const home = join(WORK, "runs", "sandbox-check");
  mkdirSync(home, { recursive: true });
  const hidden = [repo, WORK, os.homedir(), "/root"].filter((p) => p !== "/home/dev");
  const script = [
    ...hidden.map((p) => `[ ! -e '${p}' ] || echo 'visible: ${p}'`),
    `[ "$(ls /home)" = dev ] || echo "visible: $(ls /home)"`,
    "[ $(ls -d /proc/[0-9]* | wc -l) -lt 10 ] || echo 'visible: host processes'",
    "echo done",
  ].join("\n");
  const { output } = await sandbox.run(home, ["bash", "-c", script]);
  rmSync(home, { recursive: true, force: true });
  if (output.trim() !== "done") throw new Error(`the sandbox leaks:\n${output}`);
  say("sandbox: ok, it holds only its own home");
}

/** One harness at a time: two would delete each other's files and share the machine's time. */
function lock() {
  const file = join(WORK, "lock");
  mkdirSync(WORK, { recursive: true });
  const owner = existsSync(file) ? readFileSync(file, "utf8") : "";
  if (owner && existsSync(`/proc/${owner}/cmdline`) && readFileSync(`/proc/${owner}/cmdline`, "utf8").includes("run.mjs"))
    throw new Error(`process ${owner} is already using ${WORK}`);
  rmSync(file, { force: true });
  writeFileSync(file, String(process.pid), { flag: "wx" });
  process.on("exit", () => rmSync(file, { force: true }));
}

const slug = ({ framework, task, round }) => `${task}-${framework}-${round}`;

/** Every run in the order it is made: which framework goes first alternates. */
function plan() {
  const tasks = SMOKE ? [process.env.SMOKE_TASK ?? "blog"] : TASKS;
  const list = [];
  for (let round = 1; round <= RUNS; round++)
    tasks.forEach((task, i) => {
      const order = (round + i) % 2 ? FRAMEWORKS : [...FRAMEWORKS].reverse();
      for (const framework of order) list.push({ framework, task, round });
    });
  return list;
}

async function measure(run, cwd) {
  const home = join(cwd, "home");
  copyHome(image(run.framework), home);
  const transcript = join(cwd, "transcript.ndjson");
  const agent = await runAgent(home, run.framework, run.task, transcript);
  const found = metrics(transcript);
  const capped = agent.timed_out ? "time" : found.ended === "error_max_turns" ? "turn" : null;
  // No answer from the agent for another reason than a cap says nothing about a framework.
  if (!capped && (found.api_error || found.ended !== "success"))
    throw new Error(`the agent did not run to its end (${found.api_error ?? found.ended ?? `exit ${agent.code}`}): ${found.message || agent.stderr.slice(-500)}`);
  say(`${slug(run)}: the agent ${capped ? `hit the ${capped} cap` : "finished"} after ${(agent.wall_ms / 60_000).toFixed(1)} min; grading`);
  // Its sources, to read afterwards: grading adds and deletes files.
  cpSync(join(home, "app"), join(cwd, "app"), { recursive: true, filter: (p) => !/\/(node_modules|target|\.next|\.rusty|\.git)$/.test(p) });
  const graded = await grade(home, run.framework, run.task, PORT);
  rmSync(home, { recursive: true, force: true });
  const passed = graded.passed && !capped && !found.reads_benchmark;
  const checks = graded.checks.map((c) => (c.error ? { ...c, error: redact(c.error) } : c));
  return { ...run, passed, capped, wall_ms: agent.wall_ms, checks, metrics: found };
}

function machine() {
  const rustc = execFileSync(join(process.env.CARGO_HOME ?? join(os.homedir(), ".cargo"), "bin/rustc"), ["--version"], { encoding: "utf8" }).trim();
  const notes = process.env.MACHINE_NOTES;
  return {
    cpu: os.cpus()[0]?.model, cpus: os.cpus().length, memory_gb: Math.round(os.totalmem() / 2 ** 30),
    os: `${os.type()} ${os.release()} ${os.arch()}`, rustc, node: process.version, ...(notes ? { notes } : {}),
  };
}

async function experiment() {
  if (!credential()) throw new Error("the agent has no credential: set ANTHROPIC_API_KEY, or CLAUDE_CODE_OAUTH_TOKEN from `claude setup-token`");
  const agent = cliVersion();
  await checkSandbox();
  const prepared = {};
  for (const id of FRAMEWORKS) prepared[id] = await prepare(id);
  const set = join(WORK, "runs", `${SMOKE ? "smoke-" : ""}${fingerprint(agent)}`);
  const runs = [];
  for (const [i, run] of plan().entries()) {
    const id = slug(run);
    const cwd = join(set, id);
    const file = join(cwd, "run.json");
    if (!existsSync(file)) {
      say(`${id} (${i + 1} of ${plan().length})`);
      rmSync(cwd, { recursive: true, force: true });
      const result = { id, started: new Date().toISOString(), ...(await measure(run, cwd)) };
      writeFileSync(`${file}.part`, `${JSON.stringify(result, null, 2)}\n`);
      renameSync(`${file}.part`, file);
    }
    const result = JSON.parse(readFileSync(file, "utf8"));
    say(`${id}: ${result.passed ? "passed" : "FAILED"}, ${result.checks.filter((c) => c.ok).length}/${result.checks.length} checks, ${(result.wall_ms / 60_000).toFixed(1)} min`);
    runs.push(result);
  }
  if (SMOKE) return estimate(runs);
  const report = { date: new Date().toISOString().slice(0, 10), agent, settings, runs_per_cell: RUNS, machine: machine(), frameworks: prepared, verdict: null, runs };
  say(`verdict: ${publish(report)}. Written to results/latest.md`);
}

/** The smoke runs, scaled to three tasks with three runs each. One easy task: a rough guess. */
function estimate(runs) {
  const total = (pick) => 9 * runs.reduce((n, r) => n + pick(r), 0);
  const tokens = ["input", "output", "cache_read", "cache_write"].map((k) => `${Math.round(total((r) => r.metrics.tokens[k]) / 1000)}k ${k}`);
  const cost = runs.every((r) => r.metrics.cost_usd !== null) ? `, $${total((r) => r.metrics.cost_usd).toFixed(2)}` : "";
  console.log(`Estimate for all 18 runs: ${tokens.join(", ")} tokens${cost}, ${(total((r) => r.wall_ms) / 3_600_000).toFixed(1)} hours of agent time.`);
}

/** Checks of the checks: every known-good app passes all of them, every untouched starter fails. */
async function validate() {
  await checkSandbox();
  let bad = 0;
  const home = (id, kind) => join(WORK, "runs", `validate-${id}-${kind}`);
  const one = async (id, task, port, kind) => {
    const good = kind !== "starter";
    const { passed, checks } = await grade(home(id, kind), id, task, port);
    const failed = checks.filter((c) => !c.ok);
    if (passed !== good) bad++;
    say(`${passed === good ? "ok " : "BAD"} ${id} ${task} ${good ? "known-good" : "starter"}: ${checks.length - failed.length}/${checks.length} checks passed`);
    if (good) for (const c of failed) say(`      ${c.id}: ${c.error}`);
  };
  const only = process.env.ONLY?.split(",");
  const wanted = (id, task) => !only || only.includes(id) || only.includes(task) || only.includes(`${id}/${task}`);
  for (const id of FRAMEWORKS) if (TASKS.some((task) => wanted(id, task))) await prepare(id);
  // Nothing is timed here, so both sides run at once.
  await Promise.all(FRAMEWORKS.map(async (id, i) => {
    const tasks = TASKS.filter((task) => wanted(id, task));
    if (!tasks.length) return;
    // The starter is graded once per task without being touched: one copy will do.
    copyHome(image(id), home(id, "starter"));
    for (const task of tasks) await one(id, task, PORT + 1 + i, "starter");
    rmSync(home(id, "starter"), { recursive: true, force: true });
    for (const task of tasks) {
      const overlay = join(here, "reference", id, task);
      const app = join(home(id, task), "app");
      copyHome(image(id), home(id, task));
      cpSync(overlay, app, { recursive: true });
      // Cargo.toml names the Rusty commit, so a known-good app adds only features to it.
      if (existsSync(join(overlay, "features"))) {
        const [manifest, feature] = [join(app, "Cargo.toml"), readFileSync(join(overlay, "features"), "utf8").trim()];
        writeFileSync(manifest, readFileSync(manifest, "utf8").replace('"workers"', `"workers", "${feature}"`));
      }
      await one(id, task, PORT + 1 + i, task);
      rmSync(home(id, task), { recursive: true, force: true });
    }
  }));
  if (bad) throw new Error(`${bad} result${bad === 1 ? "" : "s"} not as expected`);
  say("validate: every known-good app passes, every untouched starter fails");
}

try {
  const command = process.argv[2] ?? "experiment";
  if (command === "selftest") selftest();
  else {
    requirements();
    lock();
    if (command === "validate") await validate();
    else if (command === "experiment") await experiment();
    else throw new Error(`unknown command ${command}: use none, validate or selftest`);
  }
} catch (error) {
  say(error.message);
  process.exitCode = 1;
}
