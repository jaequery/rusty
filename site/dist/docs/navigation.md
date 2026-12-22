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

# Navigation

Rusty apps navigate like a single-page app by default. Clicking a same-site link fetches the next page and swaps it in without reloading the document. The layouts both pages share stay on screen, and so do the islands in them, with their state. Pages are still rendered on the server, and with JavaScript off every link is a normal link.

## What happens on a click

1. Every HTML page loads one small module, `/_rusty/nav.js` (about 4 KB gzipped, cached forever by version).
2. A plain left click on a same-site `<a href>` (no modifier key, no `target`, no `download`, not a `#fragment` of the page on screen) fetches the page with the header `x-rusty-nav: 1`.
3. The server renders it as usual, buffered: `<Suspense>` sections are resolved in place, so the swapped-in HTML is complete.
4. The client keeps every layout both pages share and replaces what is below the deepest one. It updates `<title>`, the `metadata()` tags (description, canonical, Open Graph…) and `<html lang>`, then pushes the URL.
5. It scrolls to the top (or to the `#fragment`), moves focus to `<main>`, and announces the new title to screen readers. Browsers with View Transitions animate the swap, unless the visitor prefers reduced motion.

Build internal links with `href!` or the generated `routes` module (see [Routing](/docs/routing#typed-links)): they are checked at compile time, so a soft navigation never lands on a 404 because a page moved.

## Layouts that stay

Each layout's children are wrapped in two comment markers:

```html
<!--rusty-layout:app/dashboard/layout.rs:3f1c9a…-->  …the page…  <!--/rusty-layout:app/dashboard/layout.rs:3f1c9a…-->
```

The hash covers the layout's own markup, without its children. Two pages whose layout renders the same HTML share it, and it stays. A layout that renders differently on the new page (an active nav link, a breadcrumb) gets a new hash and is replaced with the server's version. You never see a stale layout. Comments do not affect CSS, so `space-y-*` and `>` selectors keep working.

## Prefetching

Links are fetched ahead when the pointer rests on them, when they get keyboard focus, or on touch. The result is kept for 30 seconds and used by the click. Add `data-rusty-prefetch` to prefetch a link as soon as it scrolls into view; `data-rusty-prefetch="false"` never prefetches. Nothing is prefetched with Save-Data on, for `rel="nofollow"` links, or for other origins.

A successful [Server Action](/docs/forms) (a redirect or a 2xx answer) drops every prefetched page, including those still loading, so the next click shows the data the action changed. A `422` re-render or any other error answer keeps them. A submission your own `rusty:submit` listener takes over does not drop them.

## Back and forward

Back and forward show the page from memory when it was visited in this tab, or fetch it again, and restore the scroll position of that entry.

## Islands

Islands outside the swapped region keep their state. Islands in the new HTML hydrate through the usual loader (it is loaded on the first page that needs it). Islands that are removed are disposed: their effects and listeners are cleaned up.

## Forms

GET forms navigate the same way (`/search?q=…`). POST forms to this site are sent with `fetch` and answered by a [Server Action](/docs/forms): a redirect becomes a client navigation and a re-rendered page with errors is swapped in place. If the connection drops, the form is not sent again: it fires [`rusty:action` with `status: 0`](/docs/forms#when-the-connection-drops). Other methods submit normally. Before any non-GET submission, the form dispatches a cancelable `rusty:submit` event (`detail: { form, submitter, method, action }`); a listener that cancels it takes the submission over.

## When it falls back

For links and GET forms, these all do a normal full navigation: a 5xx response, a response that is not HTML, a network error, links to files (`/report.pdf`), and pages whose `<html>` or `<body>` has `data-rusty-reload`. Redirects are followed and the final URL is shown. A POST form never falls back this way, because that would send it twice.

## Opting out

- One link or form: `<a href="/legacy" data-rusty-reload>`.
- A section of the app: `data-rusty-reload` on any element around the links, or on `<body>` in a layout.
- The whole app: `rusty::run(app().spa(false))` serves no navigation script.

## From JavaScript

`window.rusty.navigate(url, { replace })` navigates, `window.rusty.prefetch(url)` prefetches, and `window.rusty.render(html, url)` shows HTML you already fetched. After each swap, `document` receives a `rusty:navigate` event with `{ url, status }`.

[← Previous

Forms and Server Actions](/docs/forms)
[Next →

Islands](/docs/islands)

On this page

- [What happens on a click](#what-happens-on-a-click)
- [Layouts that stay](#layouts-that-stay)
- [Prefetching](#prefetching)
- [Back and forward](#back-and-forward)
- [Islands](#islands)
- [Forms](#forms)
- [When it falls back](#when-it-falls-back)
- [Opting out](#opting-out)
- [From JavaScript](#from-javascript)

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
