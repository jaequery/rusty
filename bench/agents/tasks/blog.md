A blog called **Field Notes**, whose posts are Markdown files.

Posts are the files `content/posts/<slug>.md`. Each starts with front matter:

```
---
title: The title
date: 2026-01-31
description: One sentence.
---
```

Adding a file to `content/posts/` and building again must be enough to publish it. Create these three posts:

1. `tidal-pools.md`: title `Reading tidal pools`, date `2026-03-14`, description
   `What an hour at low tide shows you.` Its body has a level-2 heading `What to bring`, a bulleted list
   with the items `Boots`, `A hand lens` and `Patience`, and a paragraph with the words `low tide` in bold.
2. `night-trains.md`: title `Notes from night trains`, date `2026-05-02`, description
   `Three borders, one bunk, no sleep.` Its body has a paragraph with a link, text `the timetable`, to
   `https://example.com/timetable`.
3. `sourdough-log.md`: title `A sourdough log`, date `2026-01-20`, description
   `Flour, water, salt & a notebook.` Its body has a fenced code block containing the line
   `if (temp < 24 && hours > 12) { fold(); }`.

Pages:

- `/` lists every post, newest first. Each entry shows the title, the date as `YYYY-MM-DD` and the
  description, and its title links to `/blog/<slug>`. The page's `<title>` contains `Field Notes`, and it has a
  non-empty `<meta name="description">`.
- `/blog/<slug>` shows one post: the title as the page's only `<h1>`, the date as `YYYY-MM-DD`, and the body
  rendered from Markdown to HTML. Support at least headings, paragraphs, bold, links, bulleted lists and
  fenced code blocks (`<pre><code>`). Its `<title>` contains the post's title, `<meta name="description">` is
  the post's description, and `<meta property="og:title">` contains the post's title.
- Any other URL, including `/blog/<slug>` for a post that does not exist, answers with status 404 and a page
  that contains the text `Page not found` and a link to `/`.
