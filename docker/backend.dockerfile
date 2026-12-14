# Must equal `rust-version` in the root Cargo.toml (checked by CI).
ARG RUST_VERSION=1.95
# Same Debian release as the runtime stage below: a newer one links against a newer glibc
FROM rust:${RUST_VERSION}-bookworm AS build-stage

WORKDIR /usr/src/macworp
COPY . .

RUN cd packages/backend \
    && cargo build -r


FROM debian:bookworm-slim

COPY --from=build-stage --chown=root:root --chmod=555 /usr/src/macworp/target/release/macworp_backend /usr/bin/macworp_backend

# CA certificates for the HTTPS fetches of the backend (workflow repositories, nf-core index, hub)
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*

# Run as a non-root user; deployments override it (`user:`) to match the owner of the shared storage.
USER 10001:10001
ENTRYPOINT ["/usr/bin/macworp_backend"]
# Migrate first with `db-migrate /config/config.toml` (one-off container), then serve.
CMD ["serve", "/config/config.toml"]
