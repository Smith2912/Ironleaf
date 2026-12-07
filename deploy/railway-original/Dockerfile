# Prepared source for the EXISTING Railway staging service; not deployed here.
# Build only original Ironleaf. No ignored native-input or legacy server required.
# Assemble the exact source inputs without cloning the toolchain per COPY on vfs.
FROM scratch AS source
WORKDIR /build
COPY Cargo.toml Cargo.lock LICENSE THIRD_PARTY_NOTICES.md ./
COPY crates/ crates/
COPY scratch/ scratch/
COPY third_party/locked-notices/ /opt/ironleaf/notices/

FROM --platform=linux/amd64 rust:1.99.0-trixie@sha256:d3ba1ad5d5b5a180ca8428b4fab8543a1b3933b32a8a7ad90a7ebbaf5497203a AS build
WORKDIR /build
# Digest retained in committed OPENSSL_WORKSPACE_INSTALL_PLAN and independently
# checked against the existing publisher-checksummed local source archive.
ADD https://github.com/openssl/openssl/releases/download/openssl-3.5.9/openssl-3.5.9.tar.gz /tmp/openssl-3.5.9.tar.gz
# The host uses the attested default provider, never the optional kernel AFALG engine.
# Exclude that unused engine; retain the full test suite for the configured build.
RUN echo '603f5602e2eef00d77fbd429d34dcd5822bb301757a1bc9cdb24c670f1eb859a  /tmp/openssl-3.5.9.tar.gz' | sha256sum --strict --check \
    && tar -xzf /tmp/openssl-3.5.9.tar.gz -C /tmp \
    && cd /tmp/openssl-3.5.9 \
    && ./Configure linux-x86_64 shared no-afalgeng --prefix=/opt/ironleaf/native/openssl-3.5.9 --openssldir=/opt/ironleaf/native/openssl-3.5.9/ssl --libdir=lib \
    && make -j1 \
    && HARNESS_JOBS=1 make test \
    && make install_sw
ENV IRONLEAF_OPENSSL_359_PREFIX=/opt/ironleaf/native/openssl-3.5.9 \
    OPENSSL_DIR=/opt/ironleaf/native/openssl-3.5.9 OPENSSL_NO_VENDOR=1 \
    CARGO_BUILD_JOBS=1 \
    RUSTFLAGS="-C target-cpu=x86-64-v3 -C link-arg=-Wl,-rpath,/opt/ironleaf/native/openssl-3.5.9/lib"
COPY --from=source / /
COPY deploy/disposable/expiry_control.rs /build/deploy/disposable/expiry_control.rs
RUN rustc --edition=2024 --target x86_64-unknown-linux-gnu -C opt-level=2 -C debuginfo=0 \
    /build/deploy/disposable/expiry_control.rs -o /build/ironleaf-disposable-expiry
RUN sha256sum --strict --check /opt/ironleaf/notices/CARGO_LOCK_SHA256 \
    && (cd /opt/ironleaf/notices && sha256sum --strict --check SHA256SUMS) \
    && cargo build --locked --release --target x86_64-unknown-linux-gnu \
    -p ironleaf-playtest-host --features railway-playtest --bin ironleaf-railway-playtest

FROM --platform=linux/amd64 debian:trixie-slim@sha256:918311b7b6c4c6f68b232ba516584925f6c78ad82b6fd534b98979df6438e483
COPY --from=build /usr/lib/x86_64-linux-gnu/libgcc_s.so.1 /usr/lib/x86_64-linux-gnu/libgcc_s.so.1
COPY --from=build /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
COPY --from=build /opt/ironleaf/native/openssl-3.5.9/ /opt/ironleaf/native/openssl-3.5.9/
COPY --from=build /build/target/x86_64-unknown-linux-gnu/release/ironleaf-railway-playtest /usr/local/bin/ironleaf-railway-playtest
COPY --from=build /build/ironleaf-disposable-expiry /usr/local/bin/ironleaf-disposable-expiry
COPY --from=build /tmp/openssl-3.5.9/LICENSE.txt /usr/share/doc/ironleaf/openssl-LICENSE.txt
COPY --from=build /opt/ironleaf/notices/ /usr/share/doc/ironleaf/third-party/
COPY LICENSE THIRD_PARTY_NOTICES.md /usr/share/doc/ironleaf/
COPY docs/PROVENANCE.md /usr/share/doc/ironleaf/PROVENANCE.md
COPY --chmod=0755 deploy/railway-original/entrypoint.sh /usr/local/bin/ironleaf-railway-entrypoint
COPY --chmod=0755 deploy/disposable/entrypoint.sh /usr/local/bin/ironleaf-disposable-entrypoint
# Verify the standard bound/limit utilities are present; no package installation.
RUN test -x /usr/bin/env && test -x /usr/bin/timeout && test -x /usr/bin/prlimit \
    && mkdir -p /app && chown 2626:2626 /app
USER 2626:2626
WORKDIR /app
EXPOSE 25565/tcp
ENTRYPOINT ["/usr/local/bin/ironleaf-railway-entrypoint"]
