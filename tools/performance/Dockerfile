# Disposable, loopback-only measurement. No production entrypoint or volume.
FROM rust:1.99.0-trixie@sha256:d3ba1ad5d5b5a180ca8428b4fab8543a1b3933b32a8a7ad90a7ebbaf5497203a AS build
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY crates/ crates/
COPY scratch/ scratch/
ENV RUSTFLAGS="-Ctarget-cpu=x86-64-v3"
RUN cargo test --locked --jobs 2 --release --target x86_64-unknown-linux-gnu \
        --lib -p ironleaf-playtest-host --no-run \
    && set -- $(find target/x86_64-unknown-linux-gnu/release/deps -maxdepth 1 \
        -name 'ironleaf_playtest_host-*' -type f -executable) \
    && test "$#" -eq 1 && cp "$1" /opt/ironleaf-tests

FROM debian:trixie-slim@sha256:918311b7b6c4c6f68b232ba516584925f6c78ad82b6fd534b98979df6438e483
RUN apt-get update \
    && apt-get install -y --no-install-recommends python3 util-linux libgcc-s1 \
    && apt-get clean && rm -rf /var/lib/apt/lists/*
COPY --from=build /opt/ironleaf-tests /opt/ironleaf-tests
COPY LICENSE THIRD_PARTY_NOTICES.md docs/PROVENANCE.md /usr/share/doc/ironleaf/
COPY third_party/locked-notices/ /usr/share/doc/ironleaf/third-party/
COPY tools/performance/socket_load.py /opt/socket_load.py
USER 65534:65534
ENTRYPOINT ["python3", "-I", "-B", "-u", "/opt/socket_load.py", "/opt/ironleaf-tests"]
CMD ["--qualify"]
