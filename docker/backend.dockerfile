FROM rust:1.89 AS build-stage

WORKDIR /usr/src/macworp
COPY . .

RUN cd packages/backend \
    && cargo build -r


FROM debian:bookworm-slim

COPY --from=build-stage --chown=root:root --chmod=555 /usr/src/macworp/target/release/macworp_backend /usr/bin/macworp_backend
