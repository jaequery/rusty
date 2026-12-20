# {{name}}

A Rusty app with a CRUD API over SQLite (`rusty::db`): `app/api/items/` plus a page at `/` that lists
the rows. Natively the database is `.rusty/db.sqlite`; on Cloudflare Workers it is D1 (`env.DB`).

```sh
rusty dev      # http://localhost:3000; applies migrations/ on start
curl -s -X POST localhost:3000/api/items -H 'content-type: application/json' -d '{"title":"hello"}'
curl -s localhost:3000/api/items
rusty preview --target workers   # the same app on a local D1
rusty docker   # print the docker build / docker run commands
```

The schema lives in `migrations/`. `AGENTS.md` documents the conventions for coding agents (and for people).
