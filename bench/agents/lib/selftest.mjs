// The parts of the harness that decide the outcome, on made-up runs: no agent, no network.
import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { metrics, redact } from "./agent.mjs";
import { FRAMEWORKS, TASKS, say } from "./config.mjs";
import { complete, decide } from "./report.mjs";

/** Nine runs per side: how many passed, and in how many minutes each. */
function runs(rusty, next) {
  const side = (framework, [passed, wall_ms]) =>
    TASKS.flatMap((task, t) => [1, 2, 3].map((round, r) => ({ framework, task, round, passed: t * 3 + r < passed, wall_ms })));
  return [...side("rusty", rusty), ...side("next", next)];
}

export function selftest() {
  const cases = [
    ["as reliable and 20% faster", [9, 8], [9, 10], "rusty"],
    ["as reliable and 19% faster", [9, 8.1], [9, 10], "inconclusive"],
    ["faster but less reliable", [8, 1], [9, 10], "inconclusive"],
    ["22 points more reliable and 20% slower", [9, 12], [7, 10], "rusty"],
    ["22 points more reliable and 21% slower", [9, 12.1], [7, 10], "inconclusive"],
    ["11 points more reliable and slower", [9, 11], [8, 10], "inconclusive"],
    ["the other side never passes", [2, 99], [0, 1], "rusty"],
    ["nobody passes", [0, 1], [0, 2], "inconclusive"],
    ["one pass against none", [1, 1], [0, 2], "inconclusive"],
  ];
  const reversed = { rusty: "next", next: "rusty", inconclusive: "inconclusive" };
  for (const [name, a, b, expected] of cases) {
    assert.equal(decide(runs(a, b)), expected, name);
    assert.equal(decide(runs(b, a)), reversed[expected], `${name}, reversed`);
  }

  const all = runs([9, 1], [9, 1]);
  complete(all, 3);
  assert.throws(() => complete(all.slice(1), 3), /2 of 3 runs/);
  assert.throws(() => complete(all, 1), /at least 3 runs/);
  assert.equal(all.length, 3 * TASKS.length * FRAMEWORKS.length);

  const dir = mkdtempSync(join(tmpdir(), "agents-selftest-"));
  const file = join(dir, "transcript.ndjson");
  const call = (id, command) => ({ type: "assistant", message: { id: `m${id}`, usage: { input_tokens: 1, output_tokens: 10 }, content: [{ type: "tool_use", id, name: "Bash", input: { command } }] } });
  const answer = (id, content, is_error = false) => ({ type: "user", message: { content: [{ type: "tool_result", tool_use_id: id, content, is_error }] } });
  const events = [
    [0, { type: "system", subtype: "init", tools: ["Bash"] }],
    [1000, call("a", "rusty build")],
    [1500, call("b", "cargo check 2>&1 | tail -5")],
    [3000, answer("b", "error[E0382]: borrow of moved value")],
    [4000, answer("a", "Exit code 1\n[RUSTY-E070] x", true)],
    [5000, call("c", "ls")],
    [6000, answer("c", "app")],
    [7000, call("d", "npm run build")],
    [9000, answer("d", [{ type: "text", text: "Compiled successfully" }])],
  ];
  const write = (list) => writeFileSync(file, list.map(([at, e]) => JSON.stringify({ at, line: JSON.stringify(e) })).join("\n"));
  write(events);
  const cut = metrics(file);
  assert.deepEqual([cut.build_ms, cut.build_attempts, cut.build_failures, cut.ended], [5000, 3, 2, null]);
  assert.deepEqual(cut.failure_causes, { "rustc E0382": 1, "RUSTY-E070": 1 });
  assert.deepEqual([cut.tokens.output, cut.turns, cut.cost_usd, cut.reads_benchmark], [40, 4, null, false]);
  const usage = { m: { inputTokens: 5, outputTokens: 6, cacheReadInputTokens: 7, cacheCreationInputTokens: 8 } };
  write([...events, [9500, { type: "result", subtype: "success", num_turns: 12, total_cost_usd: 0.5, modelUsage: usage }]]);
  const whole = metrics(file);
  assert.deepEqual([whole.tokens, whole.turns, whole.cost_usd, whole.ended], [{ input: 5, output: 6, cache_read: 7, cache_write: 8 }, 12, 0.5, "success"]);
  rmSync(dir, { recursive: true });

  assert.equal(redact(`key ${"sk"}-ant-abcdefghijklmnopqrst end`), "key [redacted] end");
  say("selftest: ok");
}
