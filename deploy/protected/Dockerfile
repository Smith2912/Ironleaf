# Protected M90 runtime image. This definition contains no application execution.
FROM --platform=linux/amd64 rust:1.99.0-trixie@sha256:d3ba1ad5d5b5a180ca8428b4fab8543a1b3933b32a8a7ad90a7ebbaf5497203a AS distribution

FROM --platform=linux/amd64 debian:trixie-slim@sha256:918311b7b6c4c6f68b232ba516584925f6c78ad82b6fd534b98979df6438e483
ARG IRONLEAF_PACKAGE_COMMIT
ARG IRONLEAF_PACKAGE_TREE
ARG IRONLEAF_PACKAGE_PROVENANCE_SHA256
LABEL org.ironleaf.package.commit=$IRONLEAF_PACKAGE_COMMIT \
      org.ironleaf.package.tree=$IRONLEAF_PACKAGE_TREE \
      org.ironleaf.package.provenance-sha256=$IRONLEAF_PACKAGE_PROVENANCE_SHA256 \
      org.ironleaf.product.commit=7af0a06c48bea2d45f46c413cf7577c1d183f882 \
      org.ironleaf.guard.manifest=fc5152cf15b5f27496c8bc27b77351758046b835c301d78f2929d2900be3bb1d
ENV PATH=/usr/bin:/bin
COPY --from=distribution /usr/lib/x86_64-linux-gnu/libgcc_s.so.1 /usr/lib/x86_64-linux-gnu/libgcc_s.so.1
COPY --from=distribution /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
COPY input/native/ /opt/ironleaf/native/openssl-3.5.9/
COPY --chmod=0555 input/bin/ironleaf-playtest-host /usr/local/bin/ironleaf-playtest-host
COPY --chmod=0555 input/bin/ironleaf-playtest-supervisor /usr/local/bin/ironleaf-playtest-supervisor
COPY --chmod=0644 input/legal/LICENSE input/legal/THIRD_PARTY_NOTICES.md /usr/share/doc/ironleaf/
COPY --chmod=0644 input/legal/M81_LOCKED_DEPENDENCY_LICENSES.md input/legal/PROVENANCE.md input/legal/PACKAGE_PROVENANCE.json input/legal/CONTEXT_SHA256SUMS /usr/share/doc/ironleaf/docs/
COPY input/notices/ /usr/share/doc/ironleaf/third-party/
COPY --chown=2626:2626 --chmod=0600 input/world/.ironleaf-placeholder /var/lib/ironleaf-playtest/.ironleaf-placeholder
USER 2626:2626
WORKDIR /var/lib/ironleaf-playtest
ENTRYPOINT ["/usr/local/bin/ironleaf-playtest-supervisor"]
CMD []
