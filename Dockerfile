# syntax=docker/dockerfile:1.7

FROM node:24-bookworm-slim AS web
WORKDIR /src/web
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY web/ ./
RUN npm run build

FROM rust:1.100.1-bookworm AS build
# aws-lc-sys memakai CMake saat membangun TLS rustls.
# hadolint ignore=DL3008
RUN apt-get update     && apt-get install -y --no-install-recommends cmake     && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY Cargo.toml Cargo.lock rust-toolchain.toml build.rs ./
COPY src ./src
COPY migrations ./migrations
COPY --from=web /src/web/dist ./web/dist
RUN cargo build --release --locked

FROM debian:bookworm-slim
ARG VERSION=dev
LABEL org.opencontainers.image.title="Observust" \
      org.opencontainers.image.description="Monitoring host, layanan HTTP, log, dan Docker untuk satu VPS Linux" \
      org.opencontainers.image.source="https://github.com/krisnaepras/observust" \
      org.opencontainers.image.licenses="MIT" \
      org.opencontainers.image.version="${VERSION}"
# Versi paket Debian mengikuti snapshot image; pinning per patch membuat rebuild rapuh.
# hadolint ignore=DL3008
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl systemd \
    && rm -rf /var/lib/apt/lists/*

COPY --from=build /src/target/release/observust /usr/local/bin/observust
COPY packaging/config.docker.toml /etc/observust/config.toml

RUN mkdir -p /data
EXPOSE 61234
VOLUME ["/data"]
STOPSIGNAL SIGTERM
HEALTHCHECK --interval=30s --timeout=3s --start-period=5s --retries=3 \
    CMD ["sh", "-c", "curl -fsS http://127.0.0.1:61234/api/v1/healthz || exit 1"]

ENTRYPOINT ["observust", "run", "--config", "/etc/observust/config.toml"]
