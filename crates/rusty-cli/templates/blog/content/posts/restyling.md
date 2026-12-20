---
title: Restyling with tokens
date: 2026-12-15
description: Every component reads its colors, fonts and radius from the @theme block, so one edit restyles the site.
---

The header, cards, buttons and footer come from `src/components.rs`. They only use the design
tokens declared in the `@theme` block of `app/globals.css`.

## A light theme in six lines

Change the values, keep the names:

```
--color-ink: #fafaf9;
--color-panel: #f4f4f1;
--color-line: #e2e0da;
--color-paper: #1c1b19;
--color-muted: #5f5d57;
--color-accent: #2f5bea;
```

Save, and `rusty dev` reloads the page in the new colors. Post bodies use the same tokens
through the classes in `src/markdown.rs`.
