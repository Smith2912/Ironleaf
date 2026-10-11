# Source-built Ironleaf staging image. Existing root Dockerfile is unchanged.
FROM rust:1.97.1-bookworm@sha256:0e2bcaef56d041a486784e54104a81aebe0da44bd03019bd70bc0401e42e4a97 AS builder
WORKDIR /source
COPY Cargo.toml Cargo.lock LICENSE ./
COPY crates ./crates
COPY tools ./tools
COPY assets ./assets
ENV CARGO_INCREMENTAL=0
RUN cargo +1.97.1 build --locked --release -p pumpkin --jobs 1

FROM debian:bookworm-slim@sha256:7c7b2c966bc9ee8cedfeef67e0e279108992c77681fa595db4a9d65c06ccc587
ARG RAILWAY_GIT_COMMIT_SHA=unknown
LABEL org.opencontainers.image.source="https://github.com/Smith2912/Ironleaf" \
      org.opencontainers.image.revision="${RAILWAY_GIT_COMMIT_SHA}"
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates libgcc-s1 gosu netcat-openbsd && rm -rf /var/lib/apt/lists/* \
    && groupadd --gid 2613 pumpkin \
    && useradd --uid 2613 --gid 2613 --create-home --home-dir /pumpkin pumpkin
COPY --from=builder /source/target/release/pumpkin /usr/local/bin/pumpkin
COPY --from=builder /source/LICENSE /usr/share/licenses/ironleaf/LICENSE
COPY deploy/ironleaf/pumpkin.toml /opt/ironleaf/pumpkin.toml
COPY deploy/ironleaf/entrypoint.sh /usr/local/bin/ironleaf-entrypoint
RUN chmod 0755 /usr/local/bin/ironleaf-entrypoint
WORKDIR /pumpkin
USER 2613:2613
ENV RUST_BACKTRACE=1
EXPOSE 25565/tcp
STOPSIGNAL SIGTERM
ENTRYPOINT ["/usr/local/bin/ironleaf-entrypoint"]
HEALTHCHECK --interval=30s --timeout=3s --retries=3 CMD nc -z 127.0.0.1 25565 || exit 1
