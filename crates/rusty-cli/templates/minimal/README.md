# {{name}}

A Rusty app.

```sh
rusty dev      # http://localhost:3000, reloads on save
rusty build    # release binary + minified CSS
rusty start    # run the release build
rusty docker   # print the docker build / docker run commands
```

Pages live in `app/**/page.rs`, API routes in `app/api/**/route.rs`, static files in `public/`.
`AGENTS.md` documents the conventions for coding agents (and for people).

To deploy on Fredrin hosting, commit and push. The host has no Rust: it serves the prebuilt `deploy/`, which
the pre-commit hook rebuilds (`rusty build --target workers`). `rusty doctor --hosting fredrin` checks the rest.
