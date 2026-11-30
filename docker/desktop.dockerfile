# Must equal `rust-version` in the root Cargo.toml (checked by CI).
ARG RUST_VERSION=1.95
FROM rust:${RUST_VERSION} AS build-stage

RUN curl -L --proto '=https' --tlsv1.2 -sSf https://raw.githubusercontent.com/cargo-bins/cargo-binstall/main/install-from-binstall-release.sh | bash
RUN cargo binstall dioxus-cli

WORKDIR /usr/src/macworp
COPY . .

RUN cd packages/web \
    && dx build --release


FROM caddy:2

COPY docker/web/Caddyfile /etc/caddy/Caddyfile
COPY --from=build-stage /usr/src/macworp/target/dx/macpepdb_web/release/web/public /usr/share/caddy
