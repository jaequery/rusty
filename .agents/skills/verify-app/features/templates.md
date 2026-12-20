# Templates, starter components and Docker

## Every template at once

```sh
bash scripts/check-templates.sh          # or: bash scripts/check-templates.sh blog
```

For each of `minimal`, `blog`, `api-sqlite`: `rusty new`, `cargo build`, start the binary, `GET /` = 200,
`--healthcheck` exits 0 while serving and 1 after stop. Blog: `/blog/hello-world` has its front-matter
title, an unknown slug is 404. api-sqlite: `POST /api/items` 201 → listed by `GET /api/items` and `/` →
`DELETE` 204 → 404. This is what CI runs.

## In `rusty dev`

```sh
TEMPLATE=blog bash .agents/skills/verify-app/scripts/launch.sh
curl -s $URL/blog/hello-world | grep -o '<title>[^<]*</title>'     # <title>Hello, world · demo</title>
curl -s -o /dev/null -w '%{http_code}\n' $URL/blog/nope             # 404
printf -- '---\ntitle: New\ndate: 2026-12-31\ndescription: x\n---\n\nHi.\n' > "$APP/content/posts/new.md"
# dev.log: "Added content/posts/new.md → reloaded"; then /blog/new is 200 and listed on /

TEMPLATE=api-sqlite bash .agents/skills/verify-app/scripts/launch.sh
grep applied $VERIFY_DIR/dev.log                                    # rusty: applied migrations/0001_init.sql
curl -s -X POST $URL/api/items -H 'content-type: application/json' -d '{"title":"x"}'   # 201
curl -s $URL/api/items                                              # lists it, newest first
curl -s -o /dev/null -w '%{http_code}\n' -X POST $URL/api/items -d 'title=form'          # 303 (HTML form)
```

Screenshot `/` of each template (desktop 1280 and mobile 390): the starter components (Nav, Hero,
Card, FeatureGrid, CtaBand, Footer) should match the welcome page's look. To check restyling, change
`--color-accent` in `$APP/app/globals.css`: buttons, links and highlights change on the next CSS event.

## Docker

```sh
cd $APP && rusty docker            # prints docker build / docker run (with --build-context for path deps)
eval "$(rusty docker | grep '^docker build')"
docker run -d --name demo -p 3000:3000 demo && sleep 3
curl -s -o /dev/null -w '%{http_code}\n' localhost:3000/          # 200
docker inspect --format '{{.State.Health.Status}}' demo            # healthy (after ~30 s)
docker image ls demo --format '{{.Size}}'                          # report the image size
```

Without a Docker daemon, rehearse the stages natively: `cargo install cargo-chef --locked --version 0.1.71`,
`cargo chef prepare` / `cargo chef cook --release`, `cargo build --release`, the Dockerfile's Tailwind
download with `sha256sum -c`, then run the binary with `HOST=0.0.0.0 PORT=3000 RUSTY_ROOT=<out>
RUSTY_DB=data/db.sqlite` and request `/`. Say plainly that no image was built.
