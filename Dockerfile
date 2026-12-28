# syntax=docker/dockerfile:1

# ---------------------------------------------------------------------------
# Stage 1: Build the embedded Rune-Web JavaScript runtime
# ---------------------------------------------------------------------------
FROM node:22-bookworm-slim AS rune-web-builder
WORKDIR /src/runtime/rune-web

COPY runtime/rune-web/package.json runtime/rune-web/package-lock.json ./
RUN npm ci

COPY runtime/rune-web/ ./
COPY runtime/rune-emulator/src /src/runtime/rune-emulator/src
COPY runtime/shared /src/runtime/shared
RUN npm run build

# ---------------------------------------------------------------------------
# Stage 2: Compile the headless Vectrune release binary (no native audio)
# ---------------------------------------------------------------------------
FROM rust:1-bookworm AS builder
WORKDIR /src

# Pre-compile dependencies for fast incremental builds
COPY Cargo.toml Cargo.loc[k] ./
RUN mkdir -p src \
    && printf 'fn main() {}\n' > src/main.rs \
    && printf '' > src/lib.rs \
    && printf 'fn main() {}\n' > build.rs \
    && cargo build --release --no-default-features --bin vectrune \
    && rm -rf src build.rs

# Copy application sources and compile the real binary
COPY build.rs LICENSE ./
COPY src ./src
COPY knowledge ./knowledge
COPY native ./native
COPY runtime ./runtime
COPY --from=rune-web-builder /src/runtime/rune-web/dist ./runtime/rune-web/dist

RUN touch build.rs src/main.rs src/lib.rs \
    && cargo build --release --no-default-features --bin vectrune \
    && strip target/release/vectrune

# ---------------------------------------------------------------------------
# Target: full (Vectrune + Node.js 22 + Python 3 + uv + git)
# ---------------------------------------------------------------------------
FROM node:22-bookworm-slim AS full

RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        ca-certificates \
        git \
        python3 \
        python3-pip \
        python3-venv \
    && rm -rf /var/lib/apt/lists/*

COPY --from=ghcr.io/astral-sh/uv:latest /uv /uvx /usr/local/bin/
COPY --from=builder /src/target/release/vectrune /usr/local/bin/vectrune

RUN groupadd --system vectrune \
    && useradd --system --gid vectrune --create-home --home-dir /home/vectrune vectrune \
    && mkdir -p /app \
    && chown vectrune:vectrune /app

ENV PYTHONDONTWRITEBYTECODE=1 \
    PYTHONUNBUFFERED=1 \
    PIP_NO_CACHE_DIR=1 \
    PIP_BREAK_SYSTEM_PACKAGES=1 \
    VECTRUNE_HOST=0.0.0.0

WORKDIR /app
USER vectrune

EXPOSE 3000
ENTRYPOINT ["vectrune"]
CMD ["app.rune"]

# ---------------------------------------------------------------------------
# Target: slim (default / :latest — minimal binary-only runtime)
# ---------------------------------------------------------------------------
FROM debian:bookworm-slim AS slim

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*

COPY --from=builder /src/target/release/vectrune /usr/local/bin/vectrune

RUN groupadd --system vectrune \
    && useradd --system --gid vectrune --create-home --home-dir /home/vectrune vectrune \
    && mkdir -p /app \
    && chown vectrune:vectrune /app

ENV VECTRUNE_HOST=0.0.0.0

WORKDIR /app
USER vectrune

EXPOSE 3000
ENTRYPOINT ["vectrune"]
CMD ["app.rune"]
