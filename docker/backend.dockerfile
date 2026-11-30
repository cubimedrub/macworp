# Must equal `rust-version` in the root Cargo.toml (checked by CI).
ARG RUST_VERSION=1.95
FROM rust:${RUST_VERSION} AS build-stage

WORKDIR /usr/src/macworp
COPY . .

RUN cd packages/backend \
    && cargo build -r


FROM debian:bookworm-slim

COPY --from=build-stage --chown=root:root --chmod=555 /usr/src/macworp/target/release/macworp_backend /usr/bin/macworp_backend
