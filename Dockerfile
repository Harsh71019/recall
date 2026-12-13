# syntax=docker/dockerfile:1.7
# One build for the three runtime images: `api`, `worker` and `web`.
#   docker build --target api -t recall-api .

FROM rust:1.100-bookworm AS rust
WORKDIR /src
RUN rustup target add wasm32-unknown-unknown
COPY Cargo.toml Cargo.lock ./
COPY crates crates
COPY vendor vendor
COPY migrations migrations
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --locked --release -p recall-api -p recall-worker \
 && CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS='--cfg getrandom_backend="unsupported"' \
    cargo build --locked --release --target wasm32-unknown-unknown -p recall-wasm \
 && mkdir -p /out \
 && cp target/release/recall-api target/release/recall-worker /out/ \
 && cp target/wasm32-unknown-unknown/release/recall_wasm.wasm /out/recall-scheduler.wasm

FROM node:24-bookworm-slim AS web-build
WORKDIR /src/web
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY web ./
COPY --from=rust /out/recall-scheduler.wasm public/recall-scheduler.wasm
# The scheduler WASM comes from the rust stage, so skip the npm prebuild hook.
RUN npx tsc --noEmit && npx vite build

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates tzdata \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 --home /nonexistent --shell /usr/sbin/nologin recall
USER recall
ENV RECALL_API_BIND=0.0.0.0 RECALL_API_PORT=8080

FROM runtime AS api
COPY --from=rust /out/recall-api /usr/local/bin/recall-api
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/recall-api"]

FROM runtime AS worker
COPY --from=rust /out/recall-worker /usr/local/bin/recall-worker
ENTRYPOINT ["/usr/local/bin/recall-worker"]

FROM nginx:1.29-alpine AS web
COPY deployment/docker/nginx.conf /etc/nginx/conf.d/default.conf
COPY --from=web-build /src/web/dist /usr/share/nginx/html
EXPOSE 80
