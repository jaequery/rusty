---
title: Writing posts
date: 2026-12-08
description: Front matter fields, the Markdown that renders, and how posts reach the page.
---

The index lists posts newest first, by `date`. The `title` and `description` also become the
page's `<title>`, `<meta name="description">` and Open Graph tags.

## Supported Markdown

- Headings with `##` and `###`
- Paragraphs, **bold**, *italic* and `inline code`
- Bulleted and numbered lists
- Quotes, fenced code blocks and horizontal rules
- Links like [the docs](/AGENTS.md)

> HTML inside a post is shown as text, never run. Posts are safe to render even when
> an agent writes them.

---

### How it works

1. `build.rs` embeds every `content/posts/*.md` file into the binary.
2. `src/posts.rs` splits the front matter from the body.
3. `src/markdown.rs` turns the body into HTML with Tailwind classes.

Because posts are compiled in, the same blog runs natively, in Docker and on Cloudflare
Workers.
