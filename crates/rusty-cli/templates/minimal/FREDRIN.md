# Working on this app with Fredrin

This is a Rusty app (Rust, server-rendered) hosted by Fredrin on Cloudflare Workers. Read
`AGENTS.md` for the framework; `.fredrin/FREDRIN.md`, when present, covers tickets.

**Before you commit, run one command and commit what it writes:**

```sh
rusty build --target workers    # refreshes deploy/; the pre-commit hook does the same for you
```

- The host has no Rust: it runs `npm run build`, which copies the committed `deploy/` to `dist/`. A
  stale `deploy/` fails that build (`RUSTY-E108`), so never edit it by hand and never leave it out.
- In a fresh clone or worktree, turn the hook on: `git config core.hooksPath .githooks`.
- `rusty doctor --hosting fredrin` checks every hosting rule and names the fix.
- This is not a Next.js app: do not add OpenNext, `next` or a Rust `build.command`.
- Data: `rusty::db` (D1, `migrations/0001_name.sql`), never `DATABASE_URL`. Files: `rusty::files`
  (R2), never the local disk. Sessions: `rusty::session`; other login cookies need a `__Host-` name.
- Forms, sessions and signed cookies need the secret `RUSTY_SECRET` on the host
  (`openssl rand -base64 48`). Ask the person to set it; never commit it.
