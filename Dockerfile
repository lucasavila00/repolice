# The image of repolice-server.
FROM node:24-slim AS web
RUN npm install --global pnpm@10.34.9
WORKDIR /repolice
COPY package.json pnpm-workspace.yaml pnpm-lock.yaml ./
COPY packages/repolice-web/package.json packages/repolice-web/
RUN pnpm install --frozen-lockfile --filter repolice-web
COPY packages/repolice-web packages/repolice-web
RUN pnpm --filter repolice-web build

FROM rust:1.100.1-slim-bookworm AS build
# The toolchain of the image, and not a new download of rust-toolchain.toml.
ENV RUSTUP_TOOLCHAIN=1.100.1 SQLX_OFFLINE=true
RUN rustup target add x86_64-unknown-linux-musl
WORKDIR /repolice
# Cargo reads the web framework from git. The server has C code (aws-lc-rs), which musl-gcc compiles.
RUN apt-get update && apt-get install --yes --no-install-recommends git ca-certificates musl-tools && rm -rf /var/lib/apt/lists/*
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/repolice/target \
    cargo build --release --locked --package repolice-server --target x86_64-unknown-linux-musl \
    && cp target/x86_64-unknown-linux-musl/release/repolice-server /

FROM alpine:3.23@sha256:469c9ea410b9215eaee7976ba6c0639039b444be8e5d638f7abbada189971eb2
RUN apk add --no-cache ca-certificates tini~0.19
COPY --from=build /repolice-server /usr/local/bin/
COPY --from=web /repolice/packages/repolice-web/dist /usr/local/share/repolice
ENV WEB_APP=/usr/local/share/repolice
# GitHub links the package of the image to this repository.
LABEL org.opencontainers.image.source=https://github.com/lucasavila00/repolice
USER 1000:1000
EXPOSE 8787
ENTRYPOINT ["/sbin/tini", "--", "repolice-server"]
