// The two sides: how each starter is made, built and started, and the home directory with
// warm caches that every run starts from a copy of.
import { execFileSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { WORK, say, settings } from "./config.mjs";
import * as sandbox from "./sandbox.mjs";

const { APP } = sandbox;

export const frameworks = {
  rusty: {
    name: "Rusty",
    create: ["rusty", "new", "app"],
    build: ["rusty", "build"],
    start: (port) => ["rusty", "start", "--port", String(port)],
    // Compiled dependencies for each profile the CLI uses.
    warm: [["rusty", "test"], ["cargo", "check"], ["rusty", "build", "--target", "workers"]],
    version: () => `${execFileSync(join(cli(), "bin/rusty"), ["--version"], { encoding: "utf8" }).trim()}`,
  },
  next: {
    name: "Next.js",
    create: ["npx", "--yes", `create-next-app@${settings.next_version}`, "app", "--typescript", "--yes"],
    build: ["npm", "run", "build"],
    start: (port) => ["npm", "run", "start", "--", "--port", String(port)],
    warm: [["npx", "tsc", "--noEmit"], ["npm", "run", "lint"]],
    version: () => JSON.parse(readFileSync(join(image("next"), "app/node_modules/next/package.json"), "utf8")).version,
  },
};

const cli = () => join(WORK, "tools", `rusty-${settings.rusty_ref.slice(0, 12)}`);
export const image = (id) => join(WORK, "images", id === "rusty" ? `rusty-${settings.rusty_ref.slice(0, 12)}` : `next-${settings.next_version}`);

/** Copies a home directory, keeping times: cargo rebuilds what looks newer. */
export function copyHome(from, to) {
  rmSync(to, { recursive: true, force: true });
  mkdirSync(join(to, ".."), { recursive: true });
  execFileSync("cp", ["-a", "--reflink=auto", from, to]);
}

/** Installs the `rusty` command the way the README tells its users to. */
function installCli() {
  if (existsSync(join(cli(), "bin/rusty"))) return;
  say(`installing the rusty command at ${settings.rusty_ref.slice(0, 7)} (about five minutes)`);
  const cargo = join(process.env.CARGO_HOME ?? join(homedir(), ".cargo"), "bin/cargo");
  const source = ["--git", "https://github.com/jaequery/rusty", "--rev", settings.rusty_ref, "rusty-cli"];
  execFileSync(cargo, ["install", "--locked", "--root", cli(), ...source], { stdio: "inherit" });
}

/** Makes the starter in an empty home, times its first build, then warms the caches. */
export async function prepare(id) {
  const framework = frameworks[id];
  const home = image(id);
  const record = `${home}.json`;
  if (existsSync(home) && existsSync(record)) return JSON.parse(readFileSync(record, "utf8"));
  if (id === "rusty") installCli();
  const building = `${home}.part`;
  rmSync(building, { recursive: true, force: true });
  mkdirSync(join(building, ".local/bin"), { recursive: true });
  mkdirSync(join(building, ".cargo"), { recursive: true });
  // The Rust commands are on both sides; only what is on the Rusty side is Rusty.
  cpSync(join(process.env.CARGO_HOME ?? join(homedir(), ".cargo"), "bin"), join(building, ".cargo/bin"), {
    recursive: true,
    verbatimSymlinks: true,
    filter: (path) => !/\/rusty$/.test(path),
  });
  if (id === "rusty") cpSync(join(cli(), "bin/rusty"), join(building, ".local/bin/rusty"));
  writeFileSync(join(building, ".gitconfig"), "[user]\n\tname = Dev\n\temail = dev@example.com\n[init]\n\tdefaultBranch = main\n");

  const step = async (command, cwd) => {
    say(`${framework.name}: ${command.join(" ")}`);
    const result = await sandbox.run(building, command, { cwd, timeout: 40 * 60_000 });
    if (result.code !== 0) throw new Error(`${framework.name}: \`${command.join(" ")}\` failed\n${result.output.slice(-3000)}`);
    return result.ms;
  };
  const cold = { create_ms: await step(framework.create, "/home/dev") };
  cold.first_build_ms = await step(framework.build, APP);
  cold.rebuild_ms = await step(framework.build, APP);
  for (const command of framework.warm) await step(command, APP);
  rmSync(home, { recursive: true, force: true });
  renameSync(building, home);
  const version = framework.version();
  writeFileSync(record, JSON.stringify({ version, cold }));
  return { version, cold };
}
