# {{name}}

A Rusty blog: Markdown posts in `content/posts/*.md`, an index at `/` and one page per post at
`/blog/<slug>`.

```sh
rusty dev      # http://localhost:3000, reloads on save (also when a post changes)
rusty build    # release binary + minified CSS
rusty start    # run the release build
rusty docker   # print the docker build / docker run commands
```

Add a post: create `content/posts/my-post.md` with `title`, `date` and `description` front matter.
`AGENTS.md` documents the conventions for coding agents (and for people).
