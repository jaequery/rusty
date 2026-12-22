// Runs commands in a bubblewrap sandbox that holds a home directory and the toolchains, and
// nothing else of this machine: no repository, no checks, no other run, no host home, no
// host processes. Both frameworks get the same one.
import { spawn } from "node:child_process";
import { existsSync, realpathSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join } from "node:path";

const HOME = "/home/dev";
export const APP = `${HOME}/app`;
const RUSTUP = process.env.RUSTUP_HOME ?? join(homedir(), ".rustup");

export function claudeBinary() {
  const names = [process.env.CLAUDE_BIN, ...(process.env.PATH ?? "").split(":").map((d) => join(d, "claude")), join(homedir(), ".local/bin/claude")];
  const found = names.find((f) => f && existsSync(f));
  if (!found) throw new Error("no `claude` command: install Claude Code, or set CLAUDE_BIN");
  return realpathSync(found);
}

function args(home, agent) {
  const list = ["--unshare-user", "--unshare-pid", "--unshare-ipc", "--unshare-uts", "--die-with-parent", "--new-session"];
  list.push("--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp", "--ro-bind", "/usr", "/usr");
  for (const dir of ["bin", "sbin", "lib", "lib64"]) if (existsSync(`/${dir}`)) list.push("--symlink", `usr/${dir}`, `/${dir}`);
  list.push("--ro-bind", "/etc", "/etc");
  // Where /etc/resolv.conf points on systemd machines.
  if (existsSync("/run/systemd/resolve")) list.push("--ro-bind", "/run/systemd/resolve", "/run/systemd/resolve");
  list.push("--bind", home, HOME, "--ro-bind", RUSTUP, "/opt/rustup");
  // Node.js that is not under /usr (nvm and the like).
  const node = dirname(dirname(realpathSync(process.execPath)));
  if (!node.startsWith("/usr")) list.push("--ro-bind", node, "/opt/node");
  if (agent) list.push("--ro-bind", claudeBinary(), "/opt/agent/claude");
  return list;
}

/** Starts `command` in the sandbox. `cwd` is a path inside it; `agent` adds the agent's command. */
export function start(home, command, { cwd = HOME, env = {}, stdio = "pipe", agent = false } = {}) {
  return spawn("bwrap", [...args(home, agent), "--chdir", cwd, "--", ...command], {
    stdio: [stdio === "pipe" ? "ignore" : stdio, "pipe", "pipe"],
    env: {
      HOME, USER: "dev", LOGNAME: "dev", SHELL: "/bin/bash", LANG: "C.UTF-8", TERM: "dumb",
      PATH: `${HOME}/.local/bin:${HOME}/.cargo/bin:/opt/agent:/opt/node/bin:/usr/local/bin:/usr/bin:/bin`,
      CARGO_HOME: `${HOME}/.cargo`, RUSTUP_HOME: "/opt/rustup",
      NEXT_TELEMETRY_DISABLED: "1",
      ...env,
    },
  });
}

/** Runs `command` to its end: { code, output, ms }. `code` is null when it ran out of time. */
export function run(home, command, { timeout = 20 * 60_000, ...options } = {}) {
  return new Promise((resolve, reject) => {
    const began = performance.now();
    const child = start(home, command, options);
    let output = "";
    const keep = (data) => (output = (output + data).slice(-200_000));
    child.stdout.on("data", keep);
    child.stderr.on("data", keep);
    let late = false;
    const timer = setTimeout(() => ((late = true), child.kill("SIGKILL")), timeout);
    child.on("error", (error) => (clearTimeout(timer), reject(error)));
    child.on("close", (code) => {
      clearTimeout(timer);
      resolve({ code: late ? null : code, output, ms: Math.round(performance.now() - began) });
    });
  });
}
