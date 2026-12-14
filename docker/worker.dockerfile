# Must equal `rust-version` in the root Cargo.toml (checked by CI).
ARG RUST_VERSION=1.95
# Same Debian release as the runtime stage below: a newer one links against a newer glibc
FROM rust:${RUST_VERSION}-bookworm AS build-stage

WORKDIR /usr/src/macworp
COPY . .

RUN cd packages/worker \
    && cargo build -r


FROM debian:bookworm-slim

COPY --from=build-stage --chown=root:root --chmod=555 /usr/src/macworp/target/release/macworp_worker /usr/bin/macworp_worker
