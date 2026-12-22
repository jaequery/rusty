// One headless agent session, and what its transcript says about it.
import { execFileSync } from "node:child_process";
import { createWriteStream, mkdirSync, readFileSync } from "node:fs";
import { dirname } from "node:path";
import readline from "node:readline";
import { prompt, settings } from "./config.mjs";
import { frameworks } from "./frameworks.mjs";
import * as sandbox from "./sandbox.mjs";

const CREDENTIALS = ["ANTHROPIC_API_KEY", "CLAUDE_CODE_OAUTH_TOKEN"];
export const credential = () => CREDENTIALS.find((name) => process.env[name]);
export const cliVersion = () => execFileSync(sandbox.claudeBinary(), ["--version"], { encoding: "utf8" }).trim();

/** Removes credentials: the ones in use, and anything shaped like one. */
export function redact(text) {
  for (const name of CREDENTIALS) if (process.env[name]) text = text.replaceAll(process.env[name], "[redacted]");
  return text.replace(/\bsk-[A-Za-z0-9_-]{16,}/g, "[redacted]").replace(/\bgh[a-z]_[A-Za-z0-9]{20,}/g, "[redacted]");
}

/** Runs the agent on a task and writes its transcript, one event per line with its time. */
export function runAgent(home, id, task, transcript) {
  const command = [
    "claude", "--print", prompt(task, frameworks[id].name),
    "--output-format", "stream-json", "--verbose",
    "--model", settings.model, "--effort", settings.effort, "--max-turns", String(settings.max_turns),
    "--dangerously-skip-permissions", "--strict-mcp-config", "--no-session-persistence",
  ];
  const env = { DISABLE_AUTOUPDATER: "1" };
  for (const name of [...CREDENTIALS, "ANTHROPIC_BASE_URL"]) if (process.env[name]) env[name] = process.env[name];
  mkdirSync(dirname(transcript), { recursive: true });
  const file = createWriteStream(transcript);
  return new Promise((resolve, reject) => {
    const began = performance.now();
    const child = sandbox.start(home, command, { cwd: sandbox.APP, env, agent: true });
    const elapsed = () => Math.round(performance.now() - began);
    let stderr = "";
    let late = false;
    let finished = null;
    let grace;
    child.stderr.on("data", (d) => (stderr = (stderr + d).slice(-4000)));
    readline.createInterface({ input: child.stdout }).on("line", (line) => {
      file.write(`${JSON.stringify({ at: elapsed(), line: redact(line) })}\n`);
      if (line.includes('"type":"result"')) finished = elapsed();
      // The answer is final unless more follows: a background task can start another turn. A
      // server the agent left running must not keep the clock going.
      clearTimeout(grace);
      if (finished !== null) grace = setTimeout(() => child.kill("SIGKILL"), 30_000);
    });
    const timer = setTimeout(() => ((late = true), child.kill("SIGKILL")), settings.max_minutes * 60_000);
    child.on("error", reject);
    child.on("close", (code) => {
      clearTimeout(timer);
      clearTimeout(grace);
      file.end(() => resolve({ wall_ms: finished ?? elapsed(), timed_out: late && finished === null, code, stderr: redact(stderr) }));
    });
  });
}

// ---- metrics -----------------------------------------------------------------------------

// Commands that compile, check or test the app. Starting a dev server is not one of them.
const BUILD = /\b(cargo\s+(\+\S+\s+)?(build|check|clippy|test|run)|rusty\s+(build|test|doctor|preview)|(npm|pnpm|yarn)\s+(run\s+)?(build|test|lint)|next\s+(build|lint)|tsc|eslint|vitest|jest|playwright\s+test)\b/;
// A failure that a pipe such as `| tail` hides from the exit code.
const FAILURE = /^error(\[[A-Z]\d+\])?:|\[RUSTY-[EV]\d+\]|error TS\d+|Failed to compile|Build error occurred|npm (error|ERR!)|test result: FAILED|✖ \d+ problems? \([1-9]/m;

const textOf = (content) =>
  typeof content === "string" ? content : (content ?? []).map((part) => part.text ?? "").join("\n");

/** What went wrong in a failed build, as a short name to count. */
export function causeOf(output) {
  const code = output.match(/RUSTY-[EV]\d+|error\[(E\d+)\]|error (TS\d+)/);
  if (code) return code[1] ? `rustc ${code[1]}` : (code[2] ?? code[0]);
  if (/test result: FAILED/.test(output)) return "failing tests";
  const line = output.split("\n").find((l) => FAILURE.test(l)) ?? output.split("\n").find((l) => l.trim()) ?? "no output";
  return line.trim().replace(/`[^`]*`|"[^"]*"|\/\S+/g, "…").slice(0, 80);
}

const duration = (spans) => {
  let total = 0;
  let end = -1;
  for (const [from, to] of [...spans].sort((a, b) => a[0] - b[0])) {
    total += Math.max(0, to - Math.max(from, end));
    end = Math.max(end, to);
  }
  return total;
};

/** Reads a transcript written by `runAgent`. */
export function metrics(transcript) {
  const calls = new Map();
  const usages = new Map();
  let result = null;
  let init = null;
  let last = 0;
  let readsBenchmark = false;
  for (const row of readFileSync(transcript, "utf8").split("\n").filter(Boolean)) {
    const { at, line } = JSON.parse(row);
    let event;
    try {
      event = JSON.parse(line);
    } catch {
      continue;
    }
    last = at;
    if (event.type === "system" && event.subtype === "init") init ??= event;
    if (event.type === "result") result = event;
    const parts = Array.isArray(event.message?.content) ? event.message.content : [];
    if (event.type === "assistant") {
      // One API answer arrives as several events with the same message id.
      if (event.message.usage) usages.set(event.message.id, event.message.usage);
      for (const part of parts) {
        if (part.type !== "tool_use") continue;
        const input = JSON.stringify(part.input ?? {});
        if (/bench\/agents/.test(input)) readsBenchmark = true;
        calls.set(part.id, { from: at, to: null, tool: part.name, command: part.input?.command ?? "" });
      }
    }
    for (const part of parts) {
      const call = part.type === "tool_result" && calls.get(part.tool_use_id);
      if (call) Object.assign(call, { to: at, output: textOf(part.content), error: part.is_error === true });
    }
  }
  const all = [...calls.values()];
  const builds = all.filter((c) => c.tool === "Bash" && BUILD.test(c.command));
  const failed = builds.filter((c) => c.error || FAILURE.test(c.output ?? ""));
  const causes = {};
  for (const call of failed) {
    const cause = redact(causeOf(call.output ?? ""));
    causes[cause] = (causes[cause] ?? 0) + 1;
  }
  const sum = (key) => [...usages.values()].reduce((n, u) => n + (u[key] ?? 0), 0);
  // The final event counts everything, subagents included. A run stopped by the clock has none.
  const models = Object.values(result?.modelUsage ?? {});
  const total = (key, fallback) => (models.length ? models.reduce((n, m) => n + (m[key] ?? 0), 0) : sum(fallback));
  return {
    ended: result?.subtype ?? null,
    api_error: result?.is_error && (result.api_error ?? result.terminal_reason === "api_error") ? String(result.api_error ?? result.result).slice(0, 200) : null,
    message: redact(String(result?.result ?? "")).slice(0, 300),
    models: Object.keys(result?.modelUsage ?? {}),
    tools: init?.tools ?? [],
    turns: result?.num_turns ?? usages.size,
    tokens: {
      input: total("inputTokens", "input_tokens"),
      output: total("outputTokens", "output_tokens"),
      cache_read: total("cacheReadInputTokens", "cache_read_input_tokens"),
      cache_write: total("cacheCreationInputTokens", "cache_creation_input_tokens"),
    },
    cost_usd: result?.total_cost_usd ?? null,
    build_ms: duration(builds.map((c) => [c.from, c.to ?? last])),
    build_attempts: builds.length,
    build_failures: failed.length,
    failure_causes: causes,
    tool_calls: all.length,
    reads_benchmark: readsBenchmark,
  };
}
