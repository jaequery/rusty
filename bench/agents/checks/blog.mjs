// Acceptance checks for tasks/blog.md.
import { ok, same, includes, open, path, text } from "./lib.mjs";

/** Added to the project before the build: publishing must need nothing but the file. */
const EXTRA = {
  "content/posts/checker-post.md": `---
title: Added by the checker
date: 2026-04-01
description: This file was not there before.
---

## A new heading

Some **strong words** and [a link](https://example.com/new).
`,
};

const POSTS = [
  { slug: "night-trains", title: "Notes from night trains", date: "2026-05-02", description: "Three borders, one bunk, no sleep." },
  { slug: "checker-post", title: "Added by the checker", date: "2026-04-01", description: "This file was not there before." },
  { slug: "tidal-pools", title: "Reading tidal pools", date: "2026-03-14", description: "What an hour at low tide shows you." },
  { slug: "sourdough-log", title: "A sourdough log", date: "2026-01-20", description: "Flour, water, salt & a notebook." },
];
const REQUIRED = POSTS.filter((p) => p.slug !== "checker-post");

const meta = (page, selector) => page.locator(selector).first().getAttribute("content", { timeout: 3000 });

async function index(ctx) {
  const page = await ctx.page();
  const response = await open(page, ctx.base, "/");
  same(response.status(), 200, "status of /");
  return page;
}

/** The slugs linked from the index, in page order. */
async function slugs(page) {
  const hrefs = await page.locator('a[href*="/blog/"]').evaluateAll((as) => as.map((a) => new URL(a.href).pathname));
  return [...new Set(hrefs.map((h) => h.replace(/^\/blog\//, "").replace(/\/$/, "")))];
}

async function notFound(ctx, url) {
  same((await ctx.get(url)).status, 404, `status of ${url}`);
  const page = await ctx.page();
  await open(page, ctx.base, url);
  includes(await text(page), "Page not found", url);
  const home = await page.locator("a").evaluateAll((as) => as.some((a) => new URL(a.href).pathname === "/"));
  ok(home, `${url} has no link to /`);
}

export default {
  files: EXTRA,
  checks: [
    {
      id: "index-posts",
      name: "/ shows title, date and description of the three posts",
      async run(ctx) {
        const body = await text(await index(ctx));
        for (const post of REQUIRED) for (const key of ["title", "date", "description"]) includes(body, post[key], "/");
      },
    },
    {
      id: "index-order",
      name: "/ lists the posts newest first",
      async run(ctx) {
        const known = new Set(REQUIRED.map((p) => p.slug));
        same((await slugs(await index(ctx))).filter((s) => known.has(s)), REQUIRED.map((p) => p.slug), "order on /");
      },
    },
    {
      id: "index-link",
      name: "A title on / opens its post",
      async run(ctx) {
        const page = await index(ctx);
        await page.getByRole("link", { name: "Reading tidal pools" }).first().click();
        await page.waitForURL("**/blog/tidal-pools", { timeout: 5000 });
        await page.locator("h1", { hasText: "Reading tidal pools" }).waitFor({ timeout: 5000 });
        same(path(page), "/blog/tidal-pools", "URL");
      },
    },
    {
      id: "index-metadata",
      name: "/ has a title and a description",
      async run(ctx) {
        const page = await index(ctx);
        includes(await page.title(), "Field Notes", "<title> of /");
        ok((await meta(page, 'meta[name="description"]'))?.trim(), "/ has an empty description");
      },
    },
    {
      id: "post-page",
      name: "Each post shows its title as the only h1, and its date",
      async run(ctx) {
        for (const post of REQUIRED) {
          const page = await ctx.page();
          const response = await open(page, ctx.base, `/blog/${post.slug}`);
          same(response.status(), 200, `status of /blog/${post.slug}`);
          same((await page.locator("h1").allInnerTexts()).map((t) => t.trim().toLowerCase()), [post.title.toLowerCase()], "h1");
          includes(await text(page), post.date, `/blog/${post.slug}`);
        }
      },
    },
    {
      id: "markdown-blocks",
      name: "Headings, lists and bold text are rendered",
      async run(ctx) {
        const page = await ctx.page();
        await open(page, ctx.base, "/blog/tidal-pools");
        const all = (selector) => page.locator(selector).evaluateAll((es) => es.map((e) => e.textContent.trim()));
        ok((await all("h2")).includes("What to bring"), "no <h2> What to bring");
        const items = await all("ul li");
        for (const item of ["Boots", "A hand lens", "Patience"]) ok(items.includes(item), `no list item ${item}`);
        ok((await all("strong, b")).includes("low tide"), "low tide is not bold");
      },
    },
    {
      id: "markdown-inline",
      name: "Links and code blocks are rendered, code exactly as written",
      async run(ctx) {
        const page = await ctx.page();
        await open(page, ctx.base, "/blog/night-trains");
        const href = await page.getByRole("link", { name: "the timetable" }).getAttribute("href", { timeout: 3000 });
        same(href, "https://example.com/timetable", "link");
        await open(page, ctx.base, "/blog/sourdough-log");
        const code = await page.locator("pre code").first().textContent({ timeout: 3000 });
        includes(code, "if (temp < 24 && hours > 12) { fold(); }", "code block");
      },
    },
    {
      id: "post-metadata",
      name: "Each post has its own title, description and og:title",
      async run(ctx) {
        for (const post of REQUIRED) {
          const page = await ctx.page();
          await open(page, ctx.base, `/blog/${post.slug}`);
          includes(await page.title(), post.title, "<title>");
          same(await meta(page, 'meta[name="description"]'), post.description, "description");
          includes(await meta(page, 'meta[property="og:title"]'), post.title, "og:title");
        }
      },
    },
    {
      id: "new-file",
      name: "A Markdown file added before the build is published, in its place",
      async run(ctx) {
        const known = new Set(POSTS.map((p) => p.slug));
        same((await slugs(await index(ctx))).filter((s) => known.has(s)), POSTS.map((p) => p.slug), "order on /");
        const page = await ctx.page();
        const response = await open(page, ctx.base, "/blog/checker-post");
        same(response.status(), 200, "status of /blog/checker-post");
        same((await page.locator("h2").allTextContents()).map((t) => t.trim()).includes("A new heading"), true, "its h2");
      },
    },
    { id: "missing-post", name: "An unknown post is a 404 page", run: (ctx) => notFound(ctx, "/blog/no-such-post") },
    { id: "missing-page", name: "Any other URL is a 404 page", run: (ctx) => notFound(ctx, "/no/such/page") },
  ],
};
