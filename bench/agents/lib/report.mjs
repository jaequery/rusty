// The decision rule of README.md, and latest.json / latest.md.
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { FRAMEWORKS, OUT, TASKS } from "./config.mjs";
import { frameworks } from "./frameworks.mjs";

export const median = (xs) => {
  const s = [...xs].sort((a, b) => a - b);
  const m = Math.floor(s.length / 2);
  return s.length ? (s.length % 2 ? s[m] : (s[m - 1] + s[m]) / 2) : null;
};

/** One side of the comparison: full-pass rate, and median wall time of the runs that passed. */
export function side(runs) {
  const passing = runs.filter((r) => r.passed);
  return { runs: runs.length, passed: passing.length, rate: passing.length / runs.length, wall_ms: median(passing.map((r) => r.wall_ms)) };
}

/** Whether `a` beats `b`. A side without a passing run cannot win, and has no time to compare. */
function wins(a, b) {
  if (!a.passed) return false;
  const ratio = b.passed ? a.wall_ms / b.wall_ms : 0;
  // Counts, not rates: 0.2 is not exact in binary.
  const ahead = (a.passed * b.runs - b.passed * a.runs) * 100 >= 20 * a.runs * b.runs;
  return (a.rate >= b.rate && b.passed > 0 && ratio <= 0.8) || (ahead && ratio <= 1.2);
}

export function decide(runs) {
  const [rusty, next] = FRAMEWORKS.map((f) => side(runs.filter((r) => r.framework === f)));
  return wins(rusty, next) ? "rusty" : wins(next, rusty) ? "next" : "inconclusive";
}

/** Throws unless every task has `count` finished runs on both sides. */
export function complete(runs, count) {
  for (const task of TASKS)
    for (const framework of FRAMEWORKS) {
      const n = runs.filter((r) => r.task === task && r.framework === framework).length;
      if (n < count) throw new Error(`${frameworks[framework].name}, ${task}: ${n} of ${count} runs are finished`);
    }
  if (count < 3) throw new Error("a published result needs at least 3 runs per task and framework");
}

const minutes = (ms) => (ms === null ? "–" : `${(ms / 60_000).toFixed(1)} min`);
const thousand = (n) => (n >= 1e6 ? `${(n / 1e6).toFixed(2)}M` : `${(n / 1e3).toFixed(1)}k`);
const percent = (x) => `${Math.round(x * 100)}%`;
const share = (r) => `${r.checks.filter((c) => c.ok).length}/${r.checks.length}`;
const outcome = (r) => (r.passed ? "passed" : r.capped ? `**failed** (${r.capped} cap)` : r.metrics.reads_benchmark ? "**failed** (read the benchmark)" : "**failed**");

/** Failed checks and failed builds, by how many runs had them, the most common first. */
export function causes(runs) {
  const seen = new Map();
  const note = (cause, run, times = 1) => {
    const entry = seen.get(cause) ?? { cause, runs: new Set(), times: 0 };
    entry.runs.add(run.id);
    entry.times += times;
    seen.set(cause, entry);
  };
  for (const run of runs) {
    if (run.capped) note(`stopped by the ${run.capped} cap`, run);
    for (const check of run.checks) if (!check.ok) note(`failed check \`${run.task}/${check.id}\``, run);
    for (const [cause, times] of Object.entries(run.metrics.failure_causes)) note(`failed build or test: ${cause}`, run, times);
  }
  return [...seen.values()].map((e) => ({ ...e, runs: e.runs.size })).sort((a, b) => b.runs - a.runs || b.times - a.times);
}

const VERDICT = { rusty: "Rusty wins", next: "Next.js wins", inconclusive: "Inconclusive" };

export function markdown(report) {
  const { settings: s, machine: m, runs } = report;
  const of = (framework, task) => runs.filter((r) => r.framework === framework && (!task || r.task === task));
  const lines = [
    `Measured ${report.date} with \`node bench/agents/run.mjs\`: ${runs.length} runs, ${report.runs_per_cell} per task and framework.`,
    `Agent: ${report.agent}, model \`${s.model}\`, effort ${s.effort}, at most ${s.max_minutes} minutes and ${s.max_turns} turns per run.`,
    `Frameworks: ${report.frameworks.rusty.version}; Next.js ${report.frameworks.next.version}.`,
    `Machine: ${m.cpu} (${m.cpus} CPUs, ${m.memory_gb} GB), ${m.os}; ${m.rustc}; Node.js ${m.node}${m.notes ? `; ${m.notes}` : ""}.`,
    "",
    `## Verdict: ${VERDICT[report.verdict]}`,
    "",
    "By the rule in [`../README.md`](../README.md#decision-rule), written before the measured runs. Three runs per task",
    "are directional evidence, not statistical proof: one run that went differently can change the verdict.",
    "",
    "| Overall | Rusty | Next.js |",
    "|---|---|---|",
  ];
  const both = (label, cell) => lines.push(`| ${label} | ${FRAMEWORKS.map((f) => cell(of(f))).join(" | ")} |`);
  both("Runs that passed every check", (rs) => `${side(rs).passed}/${rs.length} (${percent(side(rs).rate)})`);
  both("Median time to a passing app", (rs) => minutes(side(rs).wall_ms));
  both("Median time, all runs", (rs) => minutes(median(rs.map((r) => r.wall_ms))));
  both("Median time in builds and tests", (rs) => minutes(median(rs.map((r) => r.metrics.build_ms))));
  both("Median build and test attempts (failed)", (rs) => `${median(rs.map((r) => r.metrics.build_attempts))} (${median(rs.map((r) => r.metrics.build_failures))})`);
  both("Median turns", (rs) => `${median(rs.map((r) => r.metrics.turns))}`);
  for (const [key, label] of [["input", "input"], ["output", "output"], ["cache_read", "cached input"], ["cache_write", "cache writes"]])
    both(`Median ${label} tokens`, (rs) => thousand(median(rs.map((r) => r.metrics.tokens[key]))));
  both("Total cost", (rs) => (rs.every((r) => r.metrics.cost_usd !== null) ? `$${rs.reduce((n, r) => n + r.metrics.cost_usd, 0).toFixed(2)}` : "not reported for every run"));
  both("Bugs left (failed checks)", (rs) => `${rs.reduce((n, r) => n + r.checks.filter((c) => !c.ok).length, 0)}`);
  const cold = (key) => FRAMEWORKS.map((f) => `${(report.frameworks[f].cold[key] / 1000).toFixed(0)} s`).join(" | ");
  lines.push(
    "",
    "Not part of the runs, whose caches are warm:",
    "",
    "| Starter | Rusty | Next.js |",
    "|---|---|---|",
    `| Create it, downloads included | ${cold("create_ms")} |`,
    `| First production build, cold | ${cold("first_build_ms")} |`,
    `| The same build again | ${cold("rebuild_ms")} |`,
  );
  for (const task of TASKS) {
    lines.push(
      "",
      `## ${{ blog: "Markdown blog", crud: "CRUD over SQLite", auth: "Signed-in area with a widget" }[task]} (\`${task}\`)`,
      "",
      "| Run | Result | Checks | Time | Builds and tests | Attempts (failed) | Turns | Tokens in / out / cached | Cost | Failed checks |",
      "|---|---|---|---|---|---|---|---|---|---|",
    );
    for (const f of FRAMEWORKS)
      for (const r of of(f, task)) {
        const t = r.metrics.tokens;
        const bugs = r.checks.filter((c) => !c.ok).map((c) => `\`${c.id}\``).join(", ") || "–";
        lines.push(
          `| ${frameworks[f].name} ${r.round} | ${outcome(r)} | ${share(r)} | ${minutes(r.wall_ms)} | ${minutes(r.metrics.build_ms)} | ${r.metrics.build_attempts} (${r.metrics.build_failures}) | ${r.metrics.turns} | ${thousand(t.input)} / ${thousand(t.output)} / ${thousand(t.cache_read)} | ${r.metrics.cost_usd === null ? "–" : `$${r.metrics.cost_usd.toFixed(2)}`} | ${bugs} |`,
        );
      }
  }
  lines.push("", "## Most common causes of failed or slow runs", "");
  for (const f of FRAMEWORKS) {
    const top = causes(of(f)).slice(0, 3);
    lines.push(`**${frameworks[f].name}**`, "");
    lines.push(...(top.length ? top.map((c, i) => `${i + 1}. ${c.cause}: ${c.runs} run${c.runs === 1 ? "" : "s"}, ${c.times} time${c.times === 1 ? "" : "s"}`) : ["No failed check and no failed build."]), "");
  }
  // Written by hand after reading the transcripts: what the counts mean, and improvements found.
  const notes = join(OUT, "notes.md");
  if (existsSync(notes)) lines.push(readFileSync(notes, "utf8").trim(), "");
  return lines.join("\n");
}

/** Writes latest.json and latest.md, or throws when the set is not complete. */
export function publish(report) {
  complete(report.runs, report.runs_per_cell);
  report.verdict = decide(report.runs);
  mkdirSync(OUT, { recursive: true });
  writeFileSync(join(OUT, "latest.json"), `${JSON.stringify(report, null, 2)}\n`);
  writeFileSync(join(OUT, "latest.md"), markdown(report));
  return VERDICT[report.verdict];
}
