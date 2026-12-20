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
# Stages: chef (Rust + cargo-chef) → planner (dependency recipe) → builder
# (dependencies in their own cached layer, then the app) → css (the pinned Tailwind
# CLI, checksum-verified) → runtime (distroless, non-root, no shell).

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

FROM chef AS builder
COPY --from=planner /app/recipe.json recipe.json
# Dependencies only: this layer is reused until Cargo.toml or Cargo.lock change.
RUN cargo chef cook --release --recipe-path recipe.json
COPY . .
RUN cargo build --release --bin {{name}} \
 && mkdir -p /out/.rusty /out/data \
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
