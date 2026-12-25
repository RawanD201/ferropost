# The Ferropost core image, built from this repository's source:
#
#   docker compose build core     (images.sh does it when it cannot download it)
#
# The build context is the repository root, and .dockerignore lets in only
# what is copied below: on a server that folder also holds the mail, the
# databases and the keys.
#
# Only classic instructions are used, so the image builds with BuildKit and
# with Docker's classic builder (Compose falls back to it without buildx).

# The tests on GitHub read the versions of Node.js, pnpm and Rust from here
# (.github/actions). Written out in FROM, so that Dependabot finds them.

FROM alpine:3.25 AS runtime

# --- The web console ------------------------------------------------------------------------
FROM node:26-slim AS console
ARG PNPM_VERSION=12.28.0
# pnpm's install script only puts its native binary in place of the launcher
# (saving a Node.js start per call); the launcher runs that same binary.
RUN npm install --global --ignore-scripts pnpm@${PNPM_VERSION}
WORKDIR /src/core/frontend
# Dependencies first: this layer is reused until the lockfile changes.
COPY core/frontend/package.json core/frontend/pnpm-lock.yaml core/frontend/pnpm-workspace.yaml ./
RUN pnpm install --frozen-lockfile
COPY core/frontend/ ./
# A console without its pages or icons builds just as well: look for them.
RUN pnpm build && grep -rqF '"/mailbox"' dist/static/js && grep -rqF 'un-icon' dist/static/css

# --- The crates' manifests -----------------------------------------------------------------
# Only every crate's Cargo.toml, whatever crates there are: the dependency
# layer below is reused until one of them changes.
FROM runtime AS manifests
COPY core-rs/crates /crates
RUN find /crates -type f ! -name Cargo.toml -delete && find /crates -type d -empty -delete

# --- The Rust core --------------------------------------------------------------------------
# Dependencies first, compiled against empty crates: this stage is reused
# until Cargo.lock or a manifest changes, so a code change compiles only
# Ferropost's own crates. images.yml keeps it between its runs.
FROM rust:1.100-alpine AS dependencies
RUN apk add --no-cache musl-dev
WORKDIR /src/core-rs
COPY core-rs/Cargo.toml core-rs/Cargo.lock ./
COPY --from=manifests /crates crates
RUN for crate in crates/*/; do mkdir -p "${crate}src" && touch "${crate}src/lib.rs"; done \
    && echo 'fn main() {}' > crates/server/src/main.rs \
    && cargo build --release --locked --bin ferropost \
    && rm -rf crates/*/src

FROM dependencies AS core
COPY core-rs/crates crates
# The copied files can be older than the empty crates built above; touch
# them so that cargo compiles the real ones.
RUN find crates -name '*.rs' -exec touch {} + \
    && cargo build --release --locked --bin ferropost \
    && mv target/release/ferropost /usr/local/bin/ferropost \
    && rm -rf target

# --- The image ------------------------------------------------------------------------------
FROM runtime

LABEL org.opencontainers.image.title="Ferropost core" \
      org.opencontainers.image.description="Ferropost's web console, API and background jobs" \
      org.opencontainers.image.licenses="AGPL-3.0-only" \
      org.opencontainers.image.source="https://github.com/RawanD201/ferropost"

ENV LANG=C.UTF-8
ENV LC_ALL=C.UTF-8

# "upgrade": the base image can be older than Alpine's security updates
RUN apk upgrade --no-cache && apk add --no-cache \
    bash \
    ca-certificates \
    curl \
    supervisor \
    rsyslog \
    tzdata \
    fail2ban \
    iptables \
    ipset \
    && rm -rf /var/cache/apk/*

COPY LICENSE NOTICE /opt/ferropost/
COPY Dockerfiles/core/stop-supervisor.sh /stop-supervisor.sh
COPY Dockerfiles/core/core.sh /core.sh
COPY Dockerfiles/core/restart_fail2ban.sh /restart_fail2ban.sh
COPY Dockerfiles/core/supervisord.conf /etc/supervisor/supervisord.conf
COPY Dockerfiles/core/fail2ban.conf /etc/fail2ban/fail2ban.conf
# manifest: the console version shown in Settings
COPY core/manifest /opt/ferropost/core/manifest
COPY core/languages /opt/ferropost/core/languages
COPY core/template /opt/ferropost/core/template
COPY core/public/html /opt/ferropost/core/public/html
COPY --from=console /src/core/frontend/dist /opt/ferropost/core/public/dist
# cargo made the binary executable already.
COPY --from=core /usr/local/bin/ferropost /opt/ferropost/core/ferropost
RUN chmod +x /stop-supervisor.sh /core.sh /restart_fail2ban.sh

ENTRYPOINT ["/core.sh"]
CMD ["/usr/bin/supervisord", "-c", "/etc/supervisor/supervisord.conf"]
