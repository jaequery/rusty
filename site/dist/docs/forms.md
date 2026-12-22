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

# Forms and Server Actions

A form posts to its own page, and a Rust function in that `page.rs` handles it, like Next.js Server Actions or SvelteKit form actions. It works with JavaScript off (a normal POST, then a `303` redirect or the re-rendered page) and, with Rusty's navigation script, without a page reload. Cross-site posts are refused by default.

## A form with validation

```rust
// app/items/new/page.rs
use rusty::prelude::*;
use rusty::form::{field_error, invalid, value};

#[derive(serde::Deserialize)]
struct NewItem {
    title: String,
    #[serde(default)]
    urgent: bool, // a checkbox sends nothing when unchecked
}

pub fn page(req: &Request) -> View {
    let data = req.action_data(); // Some(..) when an action re-rendered this page
    view! {
        <form method="post">
            <input name="title" value={value(data, "title")}
                aria-invalid={invalid(data, "title")} aria-describedby="title-error" />
            {field_error(data, "title")}
            <label><input type="checkbox" name="urgent" />" Urgent"</label>
            <button>"Add"</button>
        </form>
    }
}

pub async fn action(req: &Request) -> Result<ActionResult> {
    let item: NewItem = req.form()?;
    let mut errors = FieldErrors::new();
    errors.check("title", !item.title.trim().is_empty(), "Give it a title");
    if !errors.is_empty() {
        return Ok(ActionResult::invalid(errors)); // 422: the page again, errors and values
    }
    // save it ...
    rusty::cache::revalidate_path("/items"); // if /items is cached
    Ok(ActionResult::redirect("/items"))     // 303 See Other
}
```

`rusty-build` finds `pub async fn action` (a plain POST to the page) and every fn marked `#[action]` (posted to as `?/name`, or with a `_action=name` field, e.g. `<button name="_action" value="archive">`). An action takes `()` or `(req: &Request)`; the build reports `RUSTY-E004` or `RUSTY-E009` otherwise. Actions live in `page.rs` because a failed submission shows that same page with the errors. A page with actions answers `POST`; an unknown `?/name` is a 404 (`RUSTY-E018`). `rusty routes --json` lists them under `actions`.

## What an action returns

| `ActionResult` | Response |
| --- | --- |
| `redirect("/items")` | `303 See Other` (a client navigation with JavaScript on) |
| `invalid(errors)` | the page again, `422`, with `req.action_data()` holding the errors and the submitted values |
| `fail(status, errors)` | the same with another status |
| `ok()` | the page again, `200`, `data.ok == true`; add `.message("Saved")` or `.data(&value)` |
| `json(&value)`, `response(Response)` | as is |
| `Err(error)` | the nearest `error.rs` |

`req.action_data()` gives `values` (the submitted text fields, so inputs keep what was typed; never fill a password back in), `errors`, `message`, `ok` and `data`. The helpers in `rusty::form` render them: `value(data, name)`, `invalid(data, name)` for `aria-invalid`, and `field_error(data, name)`, which renders `<p id="name-error" class="field-error" role="alert" data-rusty-error="name">`. A re-render is never cached.

## Reading forms

`req.form::<T>()` deserializes an urlencoded body, the text fields of a multipart body, or the query of a `GET`, with serde. Repeated names fill a `Vec`, `on`, `true` and `1` read as `true`, an empty field is `None` for an `Option`, and a field that may be missing needs `#[serde(default)]`. A field that does not parse is a `400` (`RUSTY-E015`), so take numbers as `String` when you want a friendly message next to the field. `req.form_fields()` gives the raw pairs.

## Uploads

```rust
// <form method="post" action="?/avatar" enctype="multipart/form-data">
#[action]
pub async fn avatar(req: &Request) -> Result<ActionResult> {
    let form = req.multipart()?;
    let Some(file) = form.file("avatar") else {
        let mut errors = FieldErrors::new();
        errors.add("avatar", "Choose an image");
        return Ok(ActionResult::invalid(errors));
    };
    let Some(ext) = file.extension().filter(|e| ["png", "jpg", "webp"].contains(e)) else {
        let mut errors = FieldErrors::new();
        errors.add("avatar", "PNG, JPEG or WebP only");
        return Ok(ActionResult::invalid(errors));
    };
    let key = format!("avatars/{}.{ext}", new_id()); // your own name, never the client's
    save(&key, file.bytes()).await?;
    Ok(ActionResult::redirect("/settings"))
}
```

A `FilePart` has `name()`, `filename()` (the last path component with control characters removed; still never a path), `content_type()` (what the client claims), `detected_type()` and `extension()` (from the file's first bytes: PNG, JPEG, GIF, WebP, AVIF, PDF, ZIP), `bytes()` and `len()`. An empty file input sends no file.

Store the bytes with `rusty::files`: an R2 bucket on Cloudflare Workers (bound as `FILES` in the `wrangler.jsonc` of a new app), a folder (`.rusty/files`, or `RUSTY_FILES`) natively. Choose the key yourself, never from the client's file name:

```rust
let kind = file.detected_type().ok_or_else(|| Error::bad_request("unknown file type"))?;
rusty::files::put(&format!("photos/{id}"), file.bytes(), kind).await?;
```

There is no public URL. Serve files back through a `route.rs` that checks who may read them: `rusty::files::get(&key).await?` gives an `Option<StoredFile>`, and `file.into_response()` sends it with its type and `nosniff` (HTML and SVG as downloads).

## Limits

| Variable | Default | Over it |
| --- | --- | --- |
| `RUSTY_MAX_BODY` | 10 MiB | `413` (`RUSTY-E014`), checked by the app and while the native and Workers servers read the body |
| `RUSTY_MAX_FILE_SIZE` | 5 MiB | `413` (`RUSTY-E016`) |

Sizes are bytes or `20m`-style. A form has at most 1000 fields or parts.

## Cross-site protection

Every HTML response gets a hidden `_rusty_csrf` field inside each `<form method="post">` that posts to this site, and the visitor gets a `__Host-rusty-csrf` cookie holding a random token signed with `RUSTY_SECRET` (on `localhost` and `127.0.0.1`, where `rusty dev` and previews run over plain http and browsers refuse `__Host-` cookies, it is `rusty-csrf` without `Secure`). The field is that token masked with a fresh pad on every response. An action runs only when:

- the field (or an `x-rusty-csrf` header) matches the cookie, compared in constant time;
- `Origin`, when the browser sends it, is this host (`Host` or `X-Forwarded-Host`), or is listed in `RUSTY_ALLOWED_ORIGINS`;
- `Sec-Fetch-Site`, when sent, is `same-origin`, so a sibling subdomain on a shared domain is refused too.

Anything else is a `403` (`RUSTY-E017`). You write nothing for it. Forms that post to another origin never get the token, and cached pages never store one (it is added after the cache). Production needs `RUSTY_SECRET`; without it every action is refused. A webhook that must post to a page opts out with `#[action(csrf = false)]`; a `route.rs` handler, which is never checked, is usually the better place for it.

## Without a reload

With JavaScript on, POST forms to this site are sent with `fetch`. While the request is pending the form has `aria-busy="true"` and `data-pending` (style it with `data-[pending]:opacity-60` in Tailwind), and a second submit is ignored. A redirect becomes a client navigation (to another origin: a full one). A re-rendered page is swapped in place, keeps the scroll position, and focuses the first `aria-invalid="true"` field. A JSON answer fires `rusty:action` on the form with `detail: { status, json }`. `data-rusty-reload` on a form submits it the normal way, and cancelling the `rusty:submit` event lets your own code take over.

### When the connection drops

If the request fails or its answer is lost, the action may still have run on the server, so Rusty never sends the form again by itself. The form stops being pending, keeps what was typed, and fires `rusty:action` with `detail: { status: 0, json: null, error }`. Nothing is shown by default, so tell the visitor and let them decide:

```js
document.addEventListener("rusty:action", (e) => {
  if (e.detail.status !== 0) return;
  document.querySelector("#form-status").textContent =
    "The connection dropped. This may have been saved already: check before sending it again.";
});
```

[← Previous

Internationalization](/docs/i18n)
[Next →

Navigation](/docs/navigation)

On this page

- [A form with validation](#a-form-with-validation)
- [What an action returns](#what-an-action-returns)
- [Reading forms](#reading-forms)
- [Uploads](#uploads)
- [Limits](#limits)
- [Cross-site protection](#cross-site-protection)
- [Without a reload](#without-a-reload)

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
