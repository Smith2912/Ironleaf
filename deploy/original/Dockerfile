# Independently packaged original source. Guarded startup remains unrun and requires outer qualification.
FROM --platform=linux/amd64 rust:1.99.0-trixie@sha256:d3ba1ad5d5b5a180ca8428b4fab8543a1b3933b32a8a7ad90a7ebbaf5497203a AS build
WORKDIR /build
COPY deploy/original/notice-input/ /opt/ironleaf/notices/
RUN cd /opt/ironleaf/notices && sha256sum --strict --check SHA256SUMS
COPY deploy/original/native-input/ /opt/ironleaf/native/openssl-3.5.9/
ENV IRONLEAF_OPENSSL_359_PREFIX=/opt/ironleaf/native/openssl-3.5.9 \
    OPENSSL_DIR=/opt/ironleaf/native/openssl-3.5.9 OPENSSL_NO_VENDOR=1 \
    CARGO_BUILD_JOBS=2 \
    RUSTFLAGS="-C link-arg=-Wl,-rpath,/opt/ironleaf/native/openssl-3.5.9/lib"
RUN cd /opt/ironleaf/native/openssl-3.5.9 && sha256sum --strict --check SHA256SUMS
COPY Cargo.toml Cargo.lock LICENSE THIRD_PARTY_NOTICES.md ./
RUN sha256sum --strict --check /opt/ironleaf/notices/CARGO_LOCK_SHA256
COPY docs/M81_LOCKED_DEPENDENCY_LICENSES.md docs/PROVENANCE.md docs/
COPY crates/ crates/
COPY scratch/ scratch/
RUN cargo build --locked --release --target x86_64-unknown-linux-gnu \
    -p ironleaf-playtest-host --features guarded-launch \
    --bin ironleaf-playtest-host --bin ironleaf-playtest-supervisor

FROM --platform=linux/amd64 debian:trixie-slim@sha256:918311b7b6c4c6f68b232ba516584925f6c78ad82b6fd534b98979df6438e483 AS runtime
# No apt installation or OpenSSL stack rebuild. Numeric identity needs no NSS account.
RUN mkdir -p /var/lib/ironleaf-playtest /etc/ssl/certs \
    && chown 2626:2626 /var/lib/ironleaf-playtest
COPY --from=build /usr/lib/x86_64-linux-gnu/libgcc_s.so.1 /usr/lib/x86_64-linux-gnu/libgcc_s.so.1
COPY --from=build /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
COPY --from=build /opt/ironleaf/native/openssl-3.5.9/ /opt/ironleaf/native/openssl-3.5.9/
COPY --from=build /build/target/x86_64-unknown-linux-gnu/release/ironleaf-playtest-host /usr/local/bin/ironleaf-playtest-host
COPY --from=build /build/target/x86_64-unknown-linux-gnu/release/ironleaf-playtest-supervisor /usr/local/bin/ironleaf-playtest-supervisor
COPY --chmod=0644 LICENSE THIRD_PARTY_NOTICES.md /usr/share/doc/ironleaf/
COPY --chmod=0644 docs/M81_LOCKED_DEPENDENCY_LICENSES.md docs/PROVENANCE.md /usr/share/doc/ironleaf/docs/
COPY --from=build /opt/ironleaf/notices/ /usr/share/doc/ironleaf/third-party/
RUN chmod 0755 /usr/share/doc/ironleaf /usr/share/doc/ironleaf/docs
USER 2626:2626
WORKDIR /var/lib/ironleaf-playtest
ENTRYPOINT ["/usr/local/bin/ironleaf-playtest-supervisor"]
