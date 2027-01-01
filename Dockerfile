# The image of repolice-server.
FROM node:24-slim AS web
RUN npm install --global pnpm@10.34.9
WORKDIR /repolice/packages/repolice-web
COPY packages/repolice-web/package.json packages/repolice-web/pnpm-lock.yaml ./
RUN pnpm install --frozen-lockfile
COPY packages/repolice-web ./
RUN pnpm build

FROM rust:1.100.1-slim-bookworm AS build
# The toolchain of the image, and not a new download of rust-toolchain.toml.
ENV RUSTUP_TOOLCHAIN=1.100.1 SQLX_OFFLINE=true
WORKDIR /repolice
# Cargo reads the web framework from git.
RUN apt-get update && apt-get install --yes --no-install-recommends git ca-certificates && rm -rf /var/lib/apt/lists/*
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/repolice/target \
    cargo build --release --locked --package repolice-server && cp target/release/repolice-server /

FROM debian:12-slim
RUN apt-get update && apt-get install --yes --no-install-recommends ca-certificates tini && rm -rf /var/lib/apt/lists/*
COPY --from=build /repolice-server /usr/local/bin/
COPY --from=web /repolice/packages/repolice-web/dist /usr/local/share/repolice
ENV WEB_APP=/usr/local/share/repolice
# GitHub links the package of the image to this repository.
LABEL org.opencontainers.image.source=https://github.com/lucasavila00/repolice
USER 1000:1000
EXPOSE 8787
ENTRYPOINT ["tini", "--", "repolice-server"]
