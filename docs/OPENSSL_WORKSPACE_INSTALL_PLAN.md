# Approved workspace-local OpenSSL3.5.9 plan, acquisition blocked

Historical plan only. The supplied OpenSSL3.5.9 prefix and separately owned
qualification now supersede the acquisition/static-link steps below. M81's
normal native-http source build uses that explicit shared-library prefix with
vendoring disabled; it neither installs a stack nor executes qualification.
See `M81_PRODUCTION_LAUNCHER_SOURCE_HANDOFF.md` and `deploy/original/README.md`.

Parent relayed the owner's explicit installation approval on2026-10-11:
"proceed" to official-source OpenSSL3.5.9 within the cloud workspace. No system
library replacement, global toolchain mutation or security configuration change
is authorized or required. Authentication remains fail-closed.

## Current evidence and exact network blocker

Normal executor HTTPS to `https://openssl-library.org/source/` failed at proxy
CONNECT with403 Forbidden: a managed egress denial. The acquisition path stopped;
no alternate executor host/transport, archive download, extraction, build,
installation or crypto probe followed. Setup must first allow the denied
`openssl-library.org` official host. The publisher-linked checksum host is
`github.com`; downstream asset/CDN redirect hosts have not been observed and
must be resolved through normal approved HTTPS rather than guessed/wildcarded.

Separate read-only web publisher metadata lists release3.5.9/2026-09-29 and
archive `openssl-3.5.9.tar.gz` with SHA256:

```text
603f5602e2eef00d77fbd429d34dcd5822bb301757a1bc9cdb24c670f1eb859a
```

This is the archive digest from
[official expanded release assets](https://github.com/openssl/openssl/releases/expanded_assets/openssl-3.5.9),
not verification of downloaded bytes. The official source page links
[the release checksum](https://github.com/openssl/openssl/releases/download/openssl-3.5.9/openssl-3.5.9.tar.gz.sha256).
The corresponding archive route is
`https://github.com/openssl/openssl/releases/download/openssl-3.5.9/openssl-3.5.9.tar.gz`;
it is inferred from the publisher asset route, not fetched in this executor.
Reconfirm the exact publisher links/checksum before acquisition.

## Bounded build and qualification after setup

1. Download only the verified official archive/checksum through normal approved
   HTTPS, with explicit redirect-host inspection, finite connect/total timeout
   and64MiB archive cap. Compare downloaded SHA256 against publisher evidence
   before extraction. Refuse unexpected member roots, absolute/traversal paths
   and escaping link targets. Keep archive/source outside the repository.
2. Use fresh owned directories below `/workspace/tooling/openssl-3.5.9/`:
   `src`, `prefix`, `logs` and `probes`. Inventory already reports GCC14.2.0-19,
   Make4.4.1 and Perl5.40.1. Text::Template is absent, but the tagged upstream
   [Perl build notes](https://raw.githubusercontent.com/openssl/openssl/openssl-3.5.9/NOTES-PERL.md)
   document a bundled fallback. No helper/package installation is proposed.
3. Configure `linux-x86_64 no-shared no-module no-autoload-config no-tests`,
   explicit prefix, prefix-local openssldir and `--libdir=lib`. Build with at most
   two jobs, incremental native state confined to that owned source root, bounded
   memory/output and a finite build timeout. Install only via the explicit
   prefix. Retain the configure command, compiler version, source hash, generated
   configuration, build/install logs and installed header/archive hashes.
4. Inspect ELF/archive architecture and link metadata. Compile a small original
   probe against explicit prefix headers and static `libcrypto.a`; inspect its
   actual dependencies to exclude accidental system libcrypto/libssl resolution.
   Compare compile-time version and linked `OpenSSL_version`/version number:
   both must identify3.5.9. CLI version alone is insufficient.
5. In a dedicated library context with explicit prefix environment/configuration
   boundaries, load/fetch only the default provider and verify fetched RSA,
   AES-128-CFB8, digest and RNG provider names. Query PKCS1-v1.5 decryption's
   implicit-rejection parameter after operation initialization: require enabled
   behavior, do not override it. Run finite local generated-key/cipher tests only
   after source/build review, with bounded sizes and outer timeouts. No service
   endpoint or live account is involved. Provider metadata/test success cannot
   prove application-wide constant-time behavior.
6. Qualify a disabled optional adapter against that exact installation. Review
   pinned binding0.10.81 plus its actual openssl-sys/transitive lockfile sources,
   checksums, licenses and current advisories before compilation. Add no vendored
   native build or silent3.5.7 fallback. Native linkage/version/provider mismatch
   must refuse use. HTTPS dependencies require their own approved resolved graph
   (the earlier reqwest0.13.5/rustls>=0.23.45/AWS-LC shortlist is not qualification).

Rust crate API/linking checks, native provider tests and application side-channel
review are separate gates. Preserve finite DER/key/cipher input/output and secret
custody; native allocation/latency are not bounded by Rust logical quotas. Review
all padding/challenge/length/comparison/error paths, including implicit rejection
synthetic plaintext, before any network-observable private-key operation.

No adapter/dependency graph was added in this step: the required installed
OpenSSL3.5.9 remains absent because acquisition is denied. Existing Debian3.5.7
headers/libraries are preserved. Native approval permits implementation work
within this plan after acquisition, but does not establish exact26.3 challenge,
cipher/compression boundaries, service contracts or permission for live accounts.
