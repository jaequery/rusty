// Every setting of the experiment, and the places it uses. README.md documents them.
import { createHash } from "node:crypto";
import { readFileSync, readdirSync } from "node:fs";
import { homedir } from "node:os";
import { join, resolve } from "node:path";

const env = process.env;
const num = (name, fallback) => (env[name] ? Number(env[name]) : fallback);

export const here = resolve(import.meta.dirname, "..");
export const repo = resolve(here, "../..");
export const WORK = resolve(env.WORK ?? join(homedir(), ".cache/rusty-agents-bench"));
export const OUT = resolve(env.OUT ?? join(here, "results"));

export const SMOKE = env.SMOKE === "1";
export const TASKS = ["blog", "crud", "auth"];
export const FRAMEWORKS = ["rusty", "next"];

/** What must be equal for two runs to be comparable. Part of every run's fingerprint. */
export const settings = {
  // The last commit of `main` without this directory, so the source checkout that cargo
  // keeps for every Rusty app does not hold the checks.
  rusty_ref: env.RUSTY_REF ?? "d5e1b59bf047977fe8af985bb42c5ed393249a64",
  next_version: "16.4.6",
  model: env.MODEL ?? "claude-opus-5-6",
  effort: env.EFFORT ?? "medium",
  max_minutes: num("MAX_MINUTES", 45),
  max_turns: num("MAX_TURNS", 200),
};
export const RUNS = SMOKE ? 1 : num("RUNS", 3);
export const PORT = num("BENCH_PORT", 4700);

const sha = (text) => createHash("sha256").update(text).digest("hex").slice(0, 16);
const read = (...parts) => readFileSync(join(here, ...parts), "utf8");

export function prompt(task, frameworkName) {
  return (read("tasks", "_common.md") + read("tasks", `${task}.md`)).replaceAll("{{framework}}", frameworkName);
}

/** Changes when a setting, a task, a check or the agent CLI does: such runs are never mixed. */
export function fingerprint(cliVersion) {
  const files = ["tasks", "checks"].flatMap((dir) => readdirSync(join(here, dir)).sort().map((f) => read(dir, f)));
  return sha(JSON.stringify([settings, cliVersion, files]));
}

export const say = (message) => process.stderr.write(`agents: ${message}\n`);
export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
