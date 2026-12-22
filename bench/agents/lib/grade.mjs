// Builds an app for production, starts it and runs a task's checks against it from outside.
import { randomBytes } from "node:crypto";
import { mkdirSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { chromium } from "playwright";
import { sleep } from "./config.mjs";
import { frameworks } from "./frameworks.mjs";
import * as sandbox from "./sandbox.mjs";

const SKIP = new Set(["node_modules", "target", ".git"]);

/** Deletes what the task promises to delete: databases left from the agent's own testing. */
function deleteDatabases(dir) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) {
      if (!SKIP.has(entry.name)) deleteDatabases(path);
    } else if (/\.(db|sqlite|sqlite3)(-wal|-shm|-journal)?$/.test(entry.name)) rmSync(path);
  }
}

const plain = (text) => text.replace(/\x1b\[[0-9;]*m/g, "");

async function get(base, path, headers = {}) {
  const response = await fetch(base + path, { redirect: "manual", headers, signal: AbortSignal.timeout(10_000) });
  return { status: response.status, headers: response.headers, body: await response.text() };
}

/** Grades the app in `home` and returns { passed, checks: [{ id, ok, error }], build_ms }. */
export async function grade(home, id, task, port) {
  const { checks, files = {} } = (await import(`../checks/${task}.mjs`)).default;
  const framework = frameworks[id];
  const app = join(home, "app");
  const secret = () => randomBytes(32).toString("hex");
  const env = { SESSION_SECRET: secret(), RUSTY_SECRET: secret() };
  const base = `http://localhost:${port}`;
  const results = [];
  const record = (check, error) =>
    results.push({ id: check, ok: !error, ...(error ? { error: String(error.message ?? error).split("\n").map((l) => l.trim()).join(" ").slice(0, 1200) } : {}) });
  const failRest = (reason) => {
    for (const check of checks.slice(results.length - 2)) record(check.id, reason);
    return { passed: false, checks: results, build_ms: build.ms };
  };

  deleteDatabases(app);
  for (const [name, content] of Object.entries(files)) {
    mkdirSync(dirname(join(app, name)), { recursive: true });
    writeFileSync(join(app, name), content);
  }
  const build = await sandbox.run(home, framework.build, { cwd: sandbox.APP, env });
  record("build", build.code === 0 ? null : `the production build failed: ${plain(build.output).slice(-1200)}`);
  if (build.code !== 0) {
    record("start", "not built");
    return failRest("not built");
  }

  let server;
  const stop = async () => {
    const closed = new Promise((r) => server.once("close", r));
    server.kill("SIGTERM"); // bwrap ends, and with it every process inside.
    await closed;
  };
  const serve = async () => {
    server = sandbox.start(home, framework.start(port), { cwd: sandbox.APP, env });
    let log = "";
    for (const stream of [server.stdout, server.stderr]) stream.on("data", (d) => (log = (log + d).slice(-2000)));
    for (const deadline = Date.now() + 60_000; Date.now() < deadline; await sleep(100)) {
      if (server.exitCode !== null) break;
      if (await get(base, "/").catch(() => null)) return;
    }
    throw new Error(`the server did not answer: ${plain(log).slice(-1200)}`);
  };
  if (await get(base, "/").catch(() => null)) throw new Error(`something else is listening on port ${port}`);
  const browser = await chromium.launch();
  try {
    try {
      await serve();
      record("start");
    } catch (error) {
      record("start", error);
      return failRest("not started");
    }
    for (const check of checks) {
      const contexts = [];
      const page = async () => {
        const context = await browser.newContext();
        contexts.push(context);
        const opened = await context.newPage();
        opened.setDefaultTimeout(10_000);
        return opened;
      };
      const ctx = { base, page, get: (path, headers) => get(base, path, headers), restart: async () => (await stop(), await serve()) };
      let timer;
      const limit = new Promise((_, no) => (timer = setTimeout(() => no(new Error("the check took over 90 s")), 90_000)));
      await Promise.race([check.run(ctx), limit]).then(() => record(check.id), (error) => record(check.id, error));
      clearTimeout(timer);
      await Promise.all(contexts.map((c) => c.close().catch(() => {})));
    }
  } finally {
    await browser.close();
    if (server?.exitCode === null) await stop();
  }
  return { passed: results.every((r) => r.ok), checks: results, build_ms: build.ms };
}
