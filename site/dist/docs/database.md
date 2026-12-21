[rusty](/)

[01 Docs](/docs) [02 Templates](/templates) [03 Changelog](/changelog) [04 Deploy](/docs/deploying)

—·—·— v0.1 · rust on the server

[▸ llms.txt](/llms.txt)

[Docs index](/docs)

Start

- [Getting started](/docs/getting-started)

Core

- [Routing](/docs/routing)
- [view! and components](/docs/view)
- [Data loading](/docs/data-loading)
- [Metadata](/docs/metadata)
- [Streaming](/docs/streaming)
- [Caching](/docs/caching)
- [Cookies and sessions](/docs/cookies-and-sessions)
- [Middleware](/docs/middleware)
- [Internationalization](/docs/i18n)
- [Forms and Server Actions](/docs/forms)
- [Navigation](/docs/navigation)
- [Islands](/docs/islands)
- [JS islands and npm](/docs/js-islands)

Build

- [Images](/docs/images)
- [Styling with Tailwind](/docs/styling)
- [Database](/docs/database)
- [Testing](/docs/testing)
- [Static generation](/docs/static-export)
- [Deploying](/docs/deploying)

Agents

- [Agent tooling](/docs/agent-tooling)
- [Error index](/docs/error-index)

Project

- [Benchmarks](/docs/benchmarks)

Docs · Build

# Database

`rusty::db` is one async API over SQLite: a local file natively, Cloudflare D1 (bound as `env.DB`) on Workers, which is what Fredrin hosting provides. The same route code runs on both.

## Turn it on

```toml
# Cargo.toml
rusty = { ..., features = ["workers", "db"] }
```

## Migrations

Write the schema as plain SQL files in `migrations/`, applied in name order and recorded in the `d1_migrations` table: `0001_init.sql`, `0002_add_tags.sql`, and so on. Never edit a migration that has shipped; add a new one.

```sql
-- migrations/0001_init.sql
CREATE TABLE notes (id INTEGER PRIMARY KEY AUTOINCREMENT, body TEXT NOT NULL);
```

| Where | Who applies them |
| --- | --- |
| native (`rusty dev`) | `rusty db migrate` |
| local Workers preview | `rusty preview --target workers` (local D1) |
| Fredrin hosting | the host, before the deploy goes live |

## Queries

```rust
// app/api/notes/route.rs
use rusty::db::{db, params};
use rusty::prelude::*;

#[derive(rusty::serde::Serialize, rusty::serde::Deserialize)]
#[serde(crate = "rusty::serde")]
pub struct Note { id: i64, body: String }

pub async fn GET() -> Result<Json<Vec<Note>>> {
    let notes = db()?.query("SELECT id, body FROM notes ORDER BY id", params![]).await?;
    Ok(Json(notes))
}

pub async fn POST(req: Request) -> Result<(u16, Json<rusty::serde_json::Value>)> {
    let body: String = req.json::<rusty::serde_json::Value>()?["body"].as_str().unwrap_or("").into();
    let done = db()?.execute("INSERT INTO notes (body) VALUES (?1)", params![body]).await?;
    Ok((201, Json(json!({ "id": done.last_insert_id }))))
}
```

## The API

- `db()?` returns the database handle (`RUSTY-E087` if it cannot be opened or `DB` is not bound).
- `query::<T>(sql, params)` returns `Vec<T>`; `query_one::<T>` returns `Option<T>`. Rows deserialize with serde from `{column: value}`, so `T` can be a struct or `rusty::serde_json::Value`.
- `execute(sql, params)` returns `Executed { rows_affected, last_insert_id }`. `execute_batch(sql)` runs several statements without parameters.
- Bind values with `?1`, `?2`... and `params![a, b]` (or `params![]`). `Option` binds `NULL`. Never format values into SQL strings.

## Native and D1 differences

- Natively the file is `.rusty/db.sqlite` (`RUSTY_DB` to change it), and a query runs on the request's thread, so keep queries short and indexed.
- On D1, integers travel as JavaScript numbers, so they are exact up to 2^53.
- On both, a float with no fractional part (`3.0`) reads back as an integer.
- Errors: `RUSTY-E086` (a query failed, naming the SQL), `RUSTY-E088` (a row does not match its type), `RUSTY-E089` (a migration failed; nothing from it was applied).

[← Previous

Styling with Tailwind](/docs/styling)
[Next →

Testing](/docs/testing)

On this page

- [Turn it on](#turn-it-on)
- [Migrations](#migrations)
- [Queries](#queries)
- [The API](#the-api)
- [Native and D1 differences](#native-and-d1-differences)

Agents: request this page with Accept: text/markdown.

[rusty](/)

A Next.js-style web framework written in Rust, built for AI coding agents. This site is a Rusty app.

Docs

- [Getting started](/docs/getting-started)
- [Routing](/docs/routing)
- [view! and components](/docs/view)
- [Data loading](/docs/data-loading)
- [Metadata](/docs/metadata)
- [Streaming](/docs/streaming)

Build and ship

- [Caching](/docs/caching)
- [Cookies and sessions](/docs/cookies-and-sessions)
- [Middleware](/docs/middleware)
- [Internationalization](/docs/i18n)
- [Forms and Server Actions](/docs/forms)

For agents

- [/llms.txt](/llms.txt) every doc, as an index
- [/docs/agent-tooling](/docs/agent-tooling) AGENTS.md, routes.json, doctor
- [/docs/error-index](/docs/error-index) every RUSTY-* code

MIT or Apache-2.0 Rendered on the server · client navigation in 4 KB of JS
