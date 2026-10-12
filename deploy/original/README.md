# Independent image packaging, admission closed

This is a prepared source recipe, not a built, tested, published or deployed image.
The normal `ironleaf-playtest-host` release binary is the sole application. Its
`--serve` gate exits 78 before network/native/world effects while runtime and
cleanup qualification are incomplete. No environment variable or deployment
SUCCESS can grant gameplay authority. The recipe has no listener healthcheck,
EXPOSE, automatic restart or service selector. Do not use check-config as health.

Image inputs are the full repository context with the root allowlist `.dockerignore`,
original crates and only their declared scratch dependencies. No historical code,
assets, account fixture, Git directory, tools, credential or legacy world enters
the image. Cargo uses the root lock, `--release`, GNU x86_64, native-http and two
jobs. Both Linux amd64 base manifests were resolved read-only on 2026-10-12:

- Rust 1.99.0 trixie: `sha256:d3ba1ad5d5b5a180ca8428b4fab8543a1b3933b32a8a7ad90a7ebbaf5497203a`.
- Debian trixie-slim: `sha256:918311b7b6c4c6f68b232ba516584925f6c78ad82b6fd534b98979df6438e483`.

Primary catalog: https://raw.githubusercontent.com/docker-library/official-images/master/library/rust
Registry metadata: https://registry-1.docker.io/v2/library/rust/manifests/1.99.0-trixie
and https://registry-1.docker.io/v2/library/debian/manifests/trixie-slim . No
image was pulled or executed. Digest metadata establishes identity, not runtime
qualification. Runtime receives CA trust data from the pinned build image and
copies libgcc_s.so.1 from that same pinned builder; no apt installation or native
stack rebuild occurs. Readelf-only inspection found libcrypto needs GLIBC_2.38
(libssl needs at most GLIBC_2.34), ruling out bookworm glibc 2.36. Trixie libc6
is 2.41: https://packages.debian.org/trixie/libc6 . Metadata compatibility is
not loader execution proof. No OpenSSL CLI/package stack is copied.

## Offline native input

Stage the already supplied OpenSSL 3.5.9 prefix without native execution:

```sh
python3 deploy/original/stage-native.py \
  --prefix /workspace/tooling/openssl-3.5.9 \
  --license /workspace/tooling/native/openssl-3.5.9/LICENSE.txt
```

The generated `native-input` is ignored and never committed. Copying hashes is
not new native qualification. Staging refuses overwrites and source escapes,
allows only headers, four shared-library names and the declared license, and
materializes internal library aliases as regular bytes. Staging inspects ELF64,
x86_64 and GLIBC version metadata with readelf and refuses requirements above
2.41. It normalizes directory/file modes to 0755/0644 for the nonroot reader. Every copied regular
file and the deliberate empty OpenSSL config gets SHA256SUMS. No openssl CLI,
legacy provider, engine, system config, certificate private key or credential is
copied. The default provider is built into libcrypto; unused provider modules
are absent and OPENSSL_MODULES names the packaged empty directory.

Build-time OPENSSL_DIR and IRONLEAF_OPENSSL_359_PREFIX both name the exact image
prefix `/opt/ironleaf/native/openssl-3.5.9`, with vendoring disabled. The entrypoint
checks all declared hashes before application exec, rejects ambient loader hooks
and overrides, then selects only that explicit native directory and config. These
are packaging controls, not evidence that the loader was exercised. The GNU OS
loader remains responsible for normal libc/GNU dependencies. No fallback native
stack is intentionally shipped.

The fixed start command is `ironleaf-playtest-host --serve --bind 0.0.0.0:25565
--fresh-world /var/lib/ironleaf-playtest/fresh-world`. Literal bind intent does not
open a socket while the application gate is closed. USER 2626 is nonroot. Only
its new parent world directory is prepared; the run root remains absent until a
qualified application owns creation. There is no VOLUME or legacy mount access.
Do not attach, modify, convert or chown the existing Anvil volume.

`railway.toml` is an independent proposed path configuration only. Do not apply
it to the existing service before all gates and rollback/backup checks pass.
Preserve existing deployment `2b4dc527-6e1c-4fdc-8be6-8d936c185939`, legacy source
`e699c53d1b466ac1501791ba724ef8d95f5029c5` and its original volume/config mappings
as rollback inputs; their retention/restore evidence must be rechecked later.

Remaining gates: image build and loader inspection, permitted exact-pin runtime
and worker cleanup qualification, successful authenticated same-socket play,
and user client validation. The platform-blocked M77 fixture is not reproduced
by these files and must not be routed around. No Docker build/run, live auth,
listener exposure, Railway change or new resource is performed by this task.
