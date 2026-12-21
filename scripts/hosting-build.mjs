// `npm run build` for Fredrin hosting: the hosting builder runs JavaScript pipelines
// only, so Rusty's site is exported ahead of time (scripts/export-site.sh, committed in
// site/dist/) and this copies it to dist/, the folder wrangler.jsonc serves as static
// assets. Only dist/ is served: none of the repository's source.
import { cpSync, existsSync, rmSync } from "node:fs";

const from = "site/dist";
if (!existsSync(`${from}/index.html`)) {
  console.error(`${from}/index.html is missing: run scripts/export-site.sh and commit ${from}/`);
  process.exit(1);
}
rmSync("dist", { recursive: true, force: true });
cpSync(from, "dist", { recursive: true });
console.log(`copied ${from}/ to dist/`);
