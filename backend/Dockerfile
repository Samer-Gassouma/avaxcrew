# syntax=docker/dockerfile:1

# MERCURY backend: Rust release binary + Foundry forge in a slim Debian runtime,
# so Mode A EVM verification (forge test on temp projects) runs inside the container.

# Service binary name — must match the crate name in Cargo.toml.
ARG BINARY_NAME=mercury-backend

############################
# Stage 1: Rust release build
############################
FROM rust:1-bookworm AS builder

ARG BINARY_NAME
WORKDIR /app

# Cache crates.io dependencies: build a stub main first so the registry is only
# re-fetched when Cargo.toml / Cargo.lock change. Cargo.lock must be committed.
COPY Cargo.toml Cargo.lock ./
RUN mkdir -p src \
 && printf '%s\n' 'fn main() { println!("mercury backend placeholder"); }' > src/main.rs \
 && cargo build --release \
 && rm -rf src

# Real sources; touch invalidates the cached stub build.
COPY src ./src
RUN touch src/main.rs && cargo build --release

############################
# Stage 2: Foundry toolchain (forge for EVM verification)
############################
FROM ghcr.io/foundry-rs/foundry:latest AS foundry

############################
# Stage 3: slim Debian runtime
############################
FROM debian:bookworm-slim AS runtime

ARG BINARY_NAME

# ca-certificates for Fuji RPC / HTTPS, curl for forge's svm solc downloads,
# git for forge temp projects.
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl git \
 && rm -rf /var/lib/apt/lists/*

COPY --from=foundry /usr/local/bin/forge /usr/local/bin/forge
COPY --from=builder /app/target/release/${BINARY_NAME} /usr/local/bin/mercury-backend

RUN useradd --system --uid 10001 --create-home merc
USER merc
WORKDIR /app

ENV PORT=8000
EXPOSE 8000

CMD ["mercury-backend"]
