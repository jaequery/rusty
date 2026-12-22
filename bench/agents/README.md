# Does an AI coding agent build apps better in Rusty or in Next.js?

Rusty is built for coding agents. This measures whether that shows: the same agent gets the same three tasks in
both frameworks, and the finished apps are checked from outside. "Next.js wins" and "inconclusive" are as good a
result as "Rusty wins".

```sh
cd bench/agents && npm ci && npx playwright install chromium-headless-shell && cd -   # once
export ANTHROPIC_API_KEY=...                  # or CLAUDE_CODE_OAUTH_TOKEN, from `claude setup-token`

SMOKE=1 node bench/agents/run.mjs             # one run per framework, and an estimate for the full set
node bench/agents/run.mjs                     # the experiment: 18 runs, then results/latest.{json,md}

node bench/agents/run.mjs validate            # the checks against known-good apps; needs no credential
node bench/agents/run.mjs selftest            # the decision rule and the metrics; seconds
```

The results are in [`results/latest.md`](results/latest.md) and [`results/latest.json`](results/latest.json) once
all 18 runs exist. The harness writes neither before that. It is not part of CI.

It needs Linux, Node.js 22.13 or newer, Rust from [rustup](https://rustup.rs) with the `wasm32-unknown-unknown`
target, a C compiler, [bubblewrap](https://github.com/containers/bubblewrap), Claude Code and the network. Chromium needs its system
libraries: `sudo npx playwright install-deps chromium`.

## Decision rule

Fixed before any measured run. Over all runs of a framework, the *full-pass rate* is the share of runs that passed
every check, and the *time* is the median wall time of those runs.

- **Rusty wins** if its full-pass rate is at least as high and its time is at least 20% lower, or if its full-pass
  rate is at least 20 percentage points higher and its time is no more than 20% higher.
- **Next.js wins** under the same rule with the names swapped.
- Anything else is **inconclusive**.

A framework without a full pass has no time. It cannot win, and the other one wins only through the 20 points.

Three runs per task are directional evidence, not statistical proof.

## The tasks

One prompt each: [`tasks/_common.md`](tasks/_common.md) followed by the task. Both sides get the same text, and only
the framework's name differs. The prompt names every URL, field, text and credential that the checks use.

| Task | What it asks for |
|---|---|
| [`blog`](tasks/blog.md) | posts from Markdown files: index, post pages, 404, metadata |
| [`crud`](tasks/crud.md) | an inventory over SQLite: list, create, edit, delete, validation errors on the page |
| [`auth`](tasks/auth.md) | sign in, a protected page, sign out, and a product list filtered in the browser |

## The conditions

- **Agent.** `claude --print` with one exact model, effort, time cap and turn cap for all runs (see
  [Settings](#settings)). Its version is recorded, and runs with different versions or settings are never mixed.
- **Start.** What each framework gives a new user: `rusty new` (the `minimal` template) and
  `create-next-app@16.4.6 --typescript --yes`, with the agent files they write. Nothing is added for these tasks.
  The `rusty` command is compiled from GitHub with `cargo install`, as Rusty's README says.
- **Isolation.** Each run has its own copy of the starter's home directory and a new session, in a bubblewrap
  sandbox that holds only that home, `/usr`, `/etc`, the Rust toolchain and the agent's command. The repository, the
  checks, other runs, the host's home (with its memory and instructions) and the host's processes do not exist in it.
  The network does. Cargo keeps the Rusty source for every Rusty app, so `RUSTY_REF` is a commit from before this
  directory existed. A run whose transcript mentions `bench/agents` counts as failed.
- **Warm caches.** Before the copies are made, each starter is built, checked and tested once, so its dependencies are
  downloaded and compiled. What the agent adds costs its run time, on both sides. The first cold build is
  timed on its own and reported separately.
- **Order.** Tasks and rounds alternate which framework goes first. Runs never overlap.
- **No browser.** The agent has none in the sandbox, on either side.
- **Caps.** A run that reaches the time or turn cap counts as failed and stays in the results, with its app graded
  as it was left. An API or login error is not a result: the harness stops, and the same command makes that run again.

## The checks

[`checks/`](checks/) was written from the tasks before any measured run. After the agent finishes, the harness deletes
the databases it left, builds the app for production, starts it and uses it over HTTP and in Chromium. It never reads
the app's code. "Builds" and "starts" are checks too. A run passes when every check does.

`validate` checks the checks: each app in [`reference/`](reference/) (one per task and framework, laid over the
starter) must pass all of them, and each untouched starter must fail.

### What the tasks are hard on

Known before the runs, from writing the known-good apps. Keep it in mind when reading the results.

- **Next.js: HTTP statuses.** Its starter turns on Cache Components, so a page has sent `200` before `notFound()` or
  `redirect()` runs at request time. The documentation it ships says to use `proxy.ts`. The tasks ask for a real `404`
  and a real redirect, which are ordinary requirements, and say so in the prompt.
- **Next.js: SQLite.** Nothing is built in. The starter's `@types/node` does not know `node:sqlite`, and other
  libraries have to be installed.
- **Rusty: compile time.** Every code change is a cargo build, islands compile a second time to WebAssembly, and turning
  on the `db` or `auth` feature compiles dependencies that are not in the warm cache.
- **Rusty: unknown to the model.** Next.js is in every model's training data. The agent learns Rusty from the project's
  `AGENTS.md`, about 130 KB, which costs input tokens.

## What is recorded

For each run, in `latest.json`:

| Field | Meaning |
|---|---|
| `passed`, `checks` | every check with its error; the failed ones are the bugs left |
| `capped` | `time`, `turn` or `null` |
| `wall_ms` | from the start of the agent to its final answer |
| `metrics.build_ms` | time in commands that compile, lint or test the app (overlaps counted once) |
| `metrics.build_attempts`, `build_failures` | those commands, and the ones that failed: a non-zero exit, or a compiler or test error in the output, since agents often pipe through `tail` |
| `metrics.failure_causes` | failed ones by error code |
| `metrics.turns`, `tokens`, `cost_usd` | as the agent's command reports them; after a time cap there is no report, so tokens are summed from its messages and the cost is `null` |

Starting a dev server is not counted as a build, on either side, though both compile in it. `wall_ms` includes it.

Transcripts and the apps stay in `WORK` and are not committed. Credentials are removed from transcripts and
results as they are written.

After reading the transcripts, write what the numbers mean and which improvements they suggest in
`results/notes.md`. It is added to `latest.md`.

## Settings

| Variable | Default | |
|---|---|---|
| `MODEL`, `EFFORT` | `claude-opus-5-6`, `medium` | the agent's model (an exact ID) and effort |
| `MAX_MINUTES`, `MAX_TURNS` | 45, 200 | caps per run |
| `RUNS` | 3 | runs per task and framework; fewer than 3 are never published |
| `RUSTY_REF` | `d5e1b59…` | the Rusty commit under test |
| `SMOKE`, `SMOKE_TASK` | off, `blog` | one run per framework of one task |
| `ONLY` | all | `validate` only: `rusty`, `crud` or `next/auth`, comma-separated |
| `WORK` | `~/.cache/rusty-agents-bench` | starters, transcripts and finished runs; about 10 GB. An interrupted experiment continues from it |
| `OUT` | `bench/agents/results` | where `latest.*` go |
| `BENCH_PORT` | 4700 | port the graded app listens on |
| `CLAUDE_BIN` | from `PATH` | the agent's command |
| `MACHINE_NOTES` | | free text added to the machine line |
