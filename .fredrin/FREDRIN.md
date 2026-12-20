# FREDRIN.md

Fredrin is the desktop kanban for running many AI-coding tickets in parallel.
This editable, ticket-agnostic manual is a hub: read it **once per session** — if the
launcher already supplied its contents, do not re-read it. Resolve it in the current repository:
`.fredrin/FREDRIN.md`, then legacy `FREDRIN.md`; never `~/.fredrin/FREDRIN.md`. The Context tab's **Reset to defaults** restores it.

## Start here

- One **Ticket**, one **Worker**, one branch and **worktree**; parallelism is across Tickets.
- Backlog → Running → Review → Completed, with Blocked beside Running.
- Read `.fredrin/WORKFLOW.md` if present and follow repository instructions
  (`AGENTS.md` / `CLAUDE.md`, `CONTEXT.md`). Explicit human instructions apply.
- Fetch the current Ticket once with `./.fredrin/fredrin ticket get` unless its
  current contents were already supplied. Build to its description and existing plan.
- When this project has Fredrin Memory on, run `./.fredrin/fredrin ticket context`
  before changing code — it prints the relevance-scoped pack for this Ticket; read
  what it points to. `fredrin projects context "<query>"` searches it with no Ticket
  in hand. If it reports Memory off: nothing to read, and nothing to write.
- Follow the selected workflow. **None** adds no plan, checklist or verification
  steps; existing runnable acceptance checks and explicit project rules still apply.
- Never echo or log `./.fredrin/fredrin`: the wrapper contains a credential.
- Change files only in this worktree: read another checkout by absolute path or `git -C <path>`, never `cd` into it; the project fence's third refusal in a session ends the run. Scratch files, logs and captured command output go under `./.fredrin/tmp/` (git-ignored), never `..` or the worktrees folder.

## Deliver and declare

- Ask a human through your runtime's synchronous picker and wait for the real
  answer. In **Claude Code**, call `AskUserQuestion`. In **Codex**, call the
  synchronous `request_user_input`, never `request_user_input_async`. A default,
  elapsed time, an empty response or a status change is not approval.
- Finish authorized work in the same turn: commit all code changes, then
  `./.fredrin/fredrin ticket finish '{"checks":[],"summary":"..."}'` to push and
  open a PR (or record local-git Review). The run ends now — nothing after this command runs. Fredrin watches CI; do not poll `gh pr checks`. **Never merge or deploy.**
- A decision goes through that picker, never prose; `ticket blocked "<reason>"` is for other blocks.
  Broken execution: `ticket error '{"reason":"..."}'`. Never mix finish/ship and error.
- Content-only: `ticket upload <file>`, then `ticket comment`; no PR. App and report
  Tickets use `ticket publish-app` / `ticket publish-report` — see `fredrin-ticket`.
- A turn end reaches Review only when the run declared completion and left a reviewable
  result; undeclared lands in Blocked — except while a subagent you started is still running:
  then end the turn, the Ticket stays Running and its completion notice resumes you.
  Other waits: `fredrin-ticket` → `references/waiting.md`.

## Skills carry the procedures

Open the skill for what you are about to do. Claude Code loads them from Fredrin's
plugin; Codex finds them in `.agents/skills/`. Verbs: `./.fredrin/fredrin ticket --help`;
`./.fredrin/fredrin browser …` (the Fredrin Browser) and every global noun run `fredrin --help`'s CLI.

| Before… | Skill |
|---|---|
| Planning, building, verifying, asking a human, shipping this Ticket | `fredrin-ticket` |
| Creating Tickets/Goals, wiring dependencies, reading the user's words | `fredrin` |
| Explaining how Fredrin works | `fredrin-guide` |
| Memory, only when on — `./.fredrin/fredrin project memory` says where it lives | `fredrin-memory` |

## Team guidelines

Customize this section for your project — coding standards, review expectations,
definition of done, branch naming, and anything every Worker should know. Durable
knowledge about your own app's domain belongs in Memory when it is on, not here.
