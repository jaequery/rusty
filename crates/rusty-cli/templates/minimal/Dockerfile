# syntax=docker/dockerfile:1
#
# {{name}}: the native server in a small image.
#
#   docker build -t {{name}} .
#   docker run --rm -p 3000:3000 {{name}}
#
# `rusty docker` prints the exact commands for this project, including the extra
# flags needed when Cargo.toml points at a local Rusty checkout.
#
# Stages: chef (Rust + cargo-chef) → planner (dependency recipe) → esbuild (the pinned
# esbuild, checksum-verified) → js (npm packages from the lockfile, js/ bundled like
# `rusty build`) → builder (dependencies in their own cached layer, then the app, with the
# JS bundles) → css (the pinned Tailwind CLI, checksum-verified) → runtime (distroless,
# non-root, no shell).

# A local Rusty checkout, for projects whose Cargo.toml uses `path = ...` for rusty:
# `rusty docker` passes --build-context rusty-src=<checkout> --build-arg RUSTY_SRC=<checkout>.
# Otherwise this stage is empty and nothing is copied.
FROM scratch AS rusty-src

FROM rust:1-bookworm AS chef
RUN cargo install cargo-chef --locked --version 0.1.71
ARG RUSTY_SRC=/opt/rusty-src
COPY --from=rusty-src / ${RUSTY_SRC}/
WORKDIR /app

FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

# esbuild {{esbuild_version}}, the version `rusty build` uses: the npm registry tarball,
# checked against its SHA-256 before it is unpacked.
FROM chef AS esbuild
ARG TARGETARCH
RUN case "$TARGETARCH" in \
      arm64) p=linux-arm64; sum={{esbuild_sha256_linux_arm64}} ;; \
      *) p=linux-x64; sum={{esbuild_sha256_linux_x64}} ;; \
    esac \
 && curl -fsSL -o /tmp/esbuild.tgz "https://registry.npmjs.org/@esbuild/$p/-/$p-{{esbuild_version}}.tgz" \
 && echo "$sum  /tmp/esbuild.tgz" | sha256sum -c - \
 && tar -xzf /tmp/esbuild.tgz -C /tmp package/bin/esbuild \
 && mv /tmp/package/bin/esbuild /usr/local/bin/esbuild

# JS islands: npm packages exactly as the committed lockfile says, then every
# js/<name>.{js,mjs,jsx,ts,tsx} bundled with the same flags as `rusty build`, plus
# .rusty/js/manifest.json (read by the app's build.rs). Nothing when there is no js/.
FROM node:22-bookworm-slim AS js
WORKDIR /app
COPY --from=esbuild /usr/local/bin/esbuild /usr/local/bin/esbuild
COPY . .
RUN mkdir -p .rusty/js \
 && entries=$(find js -maxdepth 1 -type f \( -name '*.js' -o -name '*.mjs' -o -name '*.jsx' -o -name '*.ts' -o -name '*.tsx' \) ! -name '_*' ! -name '.*' ! -name '*.d.ts' 2>/dev/null | sort) \
 && if [ -n "$entries" ]; then \
      if [ -f package-lock.json ]; then npm ci --no-fund --no-audit; \
      elif [ -f pnpm-lock.yaml ]; then corepack enable && pnpm install --frozen-lockfile; \
      elif [ -f package.json ]; then npm install --no-fund --no-audit; fi \
      && esbuild $entries --bundle --format=esm --splitting --platform=browser --target=es2020 \
           --minify --entry-names='[name]-[hash]' --chunk-names='chunks/[name]-[hash]' \
           --asset-names='assets/[name]-[hash]' --public-path=/_rusty/js/ \
           '--define:process.env.NODE_ENV="production"' --log-level=error \
           --loader:.png=file --loader:.jpg=file --loader:.jpeg=file --loader:.gif=file \
           --loader:.webp=file --loader:.avif=file --loader:.svg=file --loader:.ico=file \
           --loader:.woff=file --loader:.woff2=file --loader:.ttf=file --loader:.eot=file \
           --outdir=.rusty/js --metafile=.rusty/js-meta.json \
      && node -e 'const fs=require("fs"),p=".rusty/js/",r=s=>s.startsWith(p)?s.slice(p.length):s,m=JSON.parse(fs.readFileSync(".rusty/js-meta.json")),entries={},files=[];for(const[k,o]of Object.entries(m.outputs)){files.push(r(k));if(o.entryPoint){entries[o.entryPoint.replace(/^js\//,"").replace(/\.[^.]+$/,"")]={js:r(k),css:o.cssBundle?r(o.cssBundle):null}}}fs.writeFileSync(p+"manifest.json",JSON.stringify({url_prefix:"/_rusty/js/",entries,files:files.sort(),profile:"release",esbuild:"{{esbuild_version}}"},null,2))'; \
    fi

FROM chef AS builder
COPY --from=planner /app/recipe.json recipe.json
# Dependencies only: this layer is reused until Cargo.toml or Cargo.lock change.
RUN cargo chef cook --release --recipe-path recipe.json
COPY . .
COPY --from=js /app/.rusty/js .rusty/js
RUN cargo build --release --bin {{name}} \
 && mkdir -p /out/.rusty /out/data \
 && cp -r .rusty/js /out/.rusty/js \
 && cp target/release/{{name}} /out/server \
 && for p in public migrations AGENTS.md; do if [ -e "$p" ]; then cp -r "$p" /out/; fi; done

# Tailwind v{{tailwind_version}}, the version `rusty build` uses, checked against its SHA-256.
FROM chef AS css
ARG TARGETARCH
RUN case "$TARGETARCH" in \
      arm64) asset=tailwindcss-linux-arm64; sum={{tailwind_sha256_linux_arm64}} ;; \
      *) asset=tailwindcss-linux-x64; sum={{tailwind_sha256_linux_x64}} ;; \
    esac \
 && curl -fsSL -o /usr/local/bin/tailwindcss "https://github.com/tailwindlabs/tailwindcss/releases/download/v{{tailwind_version}}/$asset" \
 && echo "$sum  /usr/local/bin/tailwindcss" | sha256sum -c - \
 && chmod +x /usr/local/bin/tailwindcss
COPY . .
RUN mkdir -p .rusty && tailwindcss --input app/globals.css --output .rusty/globals.css --minify

FROM gcr.io/distroless/cc-debian12:nonroot AS runtime
WORKDIR /app
COPY --from=builder --chown=nonroot:nonroot /out/ /app/
COPY --from=css --chown=nonroot:nonroot /app/.rusty/globals.css /app/.rusty/globals.css
ARG PORT=3000
# RUSTY_DB keeps the SQLite file (apps using rusty::db) in /app/data: mount a volume there.
ENV HOST=0.0.0.0 \
    PORT=${PORT} \
    RUSTY_ROOT=/app \
    RUSTY_DB=data/db.sqlite
EXPOSE ${PORT}
USER nonroot
# The app binary checks itself: GET / on 127.0.0.1:$PORT must answer 2xx or 3xx.
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
  CMD ["/app/server", "--healthcheck"]
ENTRYPOINT ["/app/server"]
