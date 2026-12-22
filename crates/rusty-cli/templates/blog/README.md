# {{name}}

A Rusty blog: Markdown posts in `content/posts/*.md`, an index at `/` and one page per post at
`/blog/<slug>`.

```sh
rusty dev      # http://localhost:3000, reloads on save (also when a post changes)
rusty build    # release binary + minified CSS; prerenders every post into .rusty/cache
rusty start    # run the release build
rusty build --static   # the whole blog as plain files in dist/, for any static host
rusty docker   # print the docker build / docker run commands
```

Add a post: create `content/posts/my-post.md` with `title`, `date` and `description` front matter.
`app/blog/[slug]/page.rs` lists every post in `generate_static_params()`, so each post is built ahead of
time.
`AGENTS.md` documents the conventions for coding agents (and for people).

To deploy on Fredrin hosting, commit and push. The host has no Rust: it serves the prebuilt `deploy/`, which
the pre-commit hook rebuilds (`rusty build --target workers`). `rusty doctor --hosting fredrin` checks the rest.
