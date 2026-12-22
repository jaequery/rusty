# {{name}}

A Rusty app in two languages: English at `/`, French at `/fr`. The locales are listed in
`rusty.toml`, the text lives in `messages/en.toml` and `messages/fr.toml`, and pages read it with
`t!("home.title")`, checked at compile time against every locale.

```sh
rusty dev      # http://localhost:3000 and http://localhost:3000/fr, reloads on save
rusty build    # release binary + minified CSS
rusty start    # run the release build
rusty build --static   # every page in every locale as plain files in dist/
```

Add a language: add its tag to `locales` in `rusty.toml` and create `messages/<tag>.toml` with the
same keys. Add a message: add the key to every file, then use `t!("section.key")`.
`AGENTS.md` documents the conventions for coding agents (and for people).

To deploy on Fredrin hosting, commit and push. The host has no Rust: it serves the prebuilt `deploy/`, which
the pre-commit hook rebuilds (`rusty build --target workers`). `rusty doctor --hosting fredrin` checks the rest.
