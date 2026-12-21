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

Docs · Core

# Cookies and sessions

Rusty has no built-in login, like Next.js. It gives you the pieces every app with accounts, carts or preferences needs: a cookie API with secure defaults, signed and encrypted cookies, sessions stored in a cookie or in the database, and password hashing. Everything works in pages, layouts, `metadata()` and `route.rs` handlers, on the native server and on Cloudflare Workers.

## Read and set cookies

```rust
use rusty::prelude::*;

pub fn page(req: &Request) -> View {
    let theme = req.cookie("theme").unwrap_or_else(|| "light".into());
    // Next.js `cookies().set`: added to this page's response.
    req.set_cookie(Cookie::new("last-visit", "today").max_age(60 * 60 * 24 * 30));
    view! { <body class={theme}>"…"</body> }
}
```

In a handler you can also set cookies on the response itself. Each cookie becomes its own `Set-Cookie` header, on every runtime and in streamed responses:

```rust
// app/api/prefs/route.rs
pub async fn POST(req: Request) -> Response {
    Response::new(204)
        .set_cookie(Cookie::new("theme", "dark"))
        .delete_cookie("legacy")
}
```

| Call | What it does |
| --- | --- |
| `req.cookie(name)` | the decoded value; if the browser sent the name twice, the first one |
| `req.cookies()` | every `(name, value)` pair, in order |
| `req.set_cookie(cookie)` / `req.delete_cookie(name)` | adds `Set-Cookie` to this request's response |
| `Response::set_cookie(cookie)` / `.delete_cookie(name)` | the same, on a response you build |

`Cookie::new(name, value)` starts with `Path=/`, `HttpOnly`, `SameSite=Lax` and `Secure` (left out only under `rusty dev`, which serves plain http). Change them with `.max_age(secs)`, `.expires_at(unix_secs)`, `.path(..)`, `.domain(..)`, `.secure(..)`, `.http_only(..)` and `.same_site(SameSite::Strict)`. Values are percent-encoded for you. Names starting with `__Host-` or `__Secure-` are always `Secure`, and `__Host-` cookies must keep `Path=/` and no `Domain`. A cookie Rusty cannot send safely (a name with spaces or `;`, a `;` in `Path`) is dropped and `RUSTY-E098` is logged.

On a shared host (Fredrin hosting serves many apps under `fredrin.dev`), give session, auth and CSRF cookies a `__Host-` name: a page on a sibling subdomain cannot set or overwrite them.

## Signed and encrypted cookies

Both need `RUSTY_SECRET`: one or more random secrets of at least 32 bytes, comma-separated, newest first.

```bash
openssl rand -base64 48                  # make one
wrangler secret put RUSTY_SECRET         # on Workers
```

```rust
req.set_cookie(Cookie::new("__Host-cart", cart_id).signed()?);    // readable, cannot be changed
req.set_cookie(Cookie::new("__Host-prefs", json).encrypted()?);   // cannot be read or changed

let cart = req.signed_cookie("__Host-cart");        // None if missing or tampered with
let prefs = req.encrypted_cookie("__Host-prefs");
```

Signed values carry an HMAC-SHA256 of the cookie name and value; encrypted values use XChaCha20-Poly1305 with the name as associated data, so a value cannot be moved to another cookie. Signatures are checked in constant time. To rotate, put a new secret first (`RUSTY_SECRET=new,old`): new cookies use it, old ones still verify; drop the old secret once its cookies have expired.

Without `RUSTY_SECRET` the server logs `RUSTY-E095` when it starts and every signed cookie or session fails closed. `rusty dev` and `rusty preview` use a random secret instead (sessions end when they stop). A secret shorter than 32 bytes stops the server with `RUSTY-E096`.

## Sessions

```rust
// app/page.rs
use rusty::prelude::*;

pub async fn page(req: &Request) -> Result<View> {
    let session = req.session().await?;
    let visits = session.get::<u64>("visits").unwrap_or(0) + 1;
    session.insert("visits", &visits)?;
    Ok(view! { <p>"You have been here " {visits} " times."</p> })
}
```

| Method | What it does |
| --- | --- |
| `get::<T>(key)` | the value, if set and of type `T` |
| `insert(key, &value)` | stores any serde-serializable value |
| `remove(key)`, `contains(key)` |  |
| `regenerate_id()` | same data under a new ID; call it on sign in, sign out and role changes |
| `clear()` | signs out: drops the data, the stored session and the cookie |
| `is_new()` | no valid session came with this request |

The session is loaded on the first `req.session()` of a request and saved after the page shell (or the handler), just before the response head is sent. A session with no data sets no cookie. The cookie is `__Host-rusty-session`: `Secure`, `HttpOnly`, `SameSite=Lax`.

| Variable | Default | Meaning |
| --- | --- | --- |
| `RUSTY_SESSION_STORE` | `cookie` | `cookie` or `db` |
| `RUSTY_SESSION_MAX_AGE` | 30 days | seconds a session lives after it was created |
| `RUSTY_SESSION_IDLE` | 7 days | seconds without a request before it ends (`0`: never) |

### Stores

-
   **`cookie`** (default): the whole session, encrypted, in the cookie. Nothing to set up, but it holds about 3 KB at most (`RUSTY-E097` beyond that) and `clear()` cannot revoke a copy that was stolen.
-
   **`db`**: a random 256-bit ID in a signed cookie, the data in the `rusty_sessions` table of [`rusty::db`](/docs/database): SQLite natively, D1 on Workers. The table stores a SHA-256 of each ID, never the ID. Turn on the `db` feature, then:
```bash
rusty db add-sessions     # writes migrations/NNNN_rusty_sessions.sql
rusty db migrate          # natively; Workers hosts apply migrations/ on deploy
```
   Prefer it for logins: signing out really ends the session everywhere.
-
   **Your own**: implement `rusty::session::SessionStore` (`load`, `insert`, `update`, `delete`; `update` must never re-create a deleted session) and call `rusty::session::set_store(MyStore)` in `main` before `rusty::run`.

### Sessions and the page cache

Reading a cookie or the session, or setting a cookie, marks a page as personal: a page with `REVALIDATE` answers `x-rusty-cache: BYPASS` and is never stored, so one visitor's session never reaches another. In a streamed page, set cookies and change the session in the page body: a `<Suspense>` section runs after the head was sent, so its cookies and session changes are dropped (`RUSTY-E098`).

## Passwords

Turn on the `auth` feature (`features = ["workers", "auth"]`):

```rust
let hash = rusty::auth::hash_password(&password)?;          // Argon2id, random salt: store this
if rusty::auth::verify_password(&password, &user.hash) {     // constant-time
    let session = req.session().await?;
    session.regenerate_id()?;
    session.insert("user_id", &user.id)?;
}
```

Hashes use OWASP's Argon2id parameters (19 MiB, 2 passes) and take tens of milliseconds on purpose: call them on sign-up, sign-in and password changes only.

[← Previous

Caching](/docs/caching)
[Next →

Middleware](/docs/middleware)

On this page

- [Read and set cookies](#read-and-set-cookies)
- [Signed and encrypted cookies](#signed-and-encrypted-cookies)
- [Sessions](#sessions)
- [Passwords](#passwords)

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
