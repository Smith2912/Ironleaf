# Conditional crypto/HTTPS adapter feasibility, 2026-10-11

This is a technical assessment requested after M49/M50, not an implemented
adapter, dependency approval, security clearance or login activation. Existing
authentication fails closed. No manifest/lockfile, native installation, global
toolchain, credential or auth endpoint changed. No crypto/HTTP operation ran.
Parent supplied the shortlist; root checked public library documentation and
limited local build/cache metadata, without game implementations or data.

An optional adapter crate/feature, disabled by default and disconnected from
LoginGate, is technically plausible. Its safe wrappers would keep finite input,
output and key-material lifecycle contracts and call reviewed library operations.
Compile/link checks could verify API usage, but cannot establish constant-time
application behavior, active provider, live session validation or Java26.3 parity.

The candidate is openssl binding 0.10.81 linked to specifically verified OpenSSL
3.5.9. The binding requires native headers and libraries. Windows detection can
use vcpkg or explicit OPENSSL_DIR/include/lib paths; vendored builds require a C
compiler, Perl and make and their native version can change independently of the
binding. Prefer an explicit approved native package over silently enabling
vendored. The release page lists 3.5.9 as the current 3.5 LTS release. Record the
selected native package hashes, headers, architecture, MSVC runtime/link mode,
linker/import metadata and build-script version observations. Cargo's binding
version alone cannot attest those inputs or a runtime-loaded provider.
[Binding build requirements](https://docs.rs/openssl/0.10.81/openssl/),
[OpenSSL releases](https://openssl-library.org/source/).

The proposed API surface includes EVP Decrypter/Encrypter with PKCS1 padding,
PKey SPKI DER input/output and separate retained AES-128-CFB8 Crypter contexts
for incoming/outgoing streams. Contexts continue across updates; output sizes,
fallible RNG and digest errors need explicit bounded handling. DER/key bytes and accepted modulus limits must be bounded before native parsing; native allocation and operation time remain outside Rust logical quotas. Parent's SHA1
signed-hex login formatting remains a historical candidate, not established
26.3 authentication behavior.
[Decrypter](https://docs.rs/openssl/latest/openssl/encrypt/struct.Decrypter.html),
[PKey](https://docs.rs/openssl/latest/openssl/pkey/struct.PKey.html),
[Crypter](https://docs.rs/openssl/latest/openssl/symm/struct.Crypter.html).

OpenSSL documents implicit rejection for default-provider PKCS1 v1.5 decryption
since 3.2. Preserve it and separately review application length, challenge,
comparison and error behavior; other providers require separate handling. The
actual default-provider selection and native linkage are unverified here.
RustCrypto rsa remains excluded for network-observable private-key operations:
the advisory lists no patched versions. Uniform application errors alone are
not evidence of repaired private-key timing.
[OpenSSL decryption warning](https://docs.openssl.org/3.5/man3/EVP_PKEY_decrypt/),
[RSA advisory](https://rustsec.org/advisories/RUSTSEC-2023-0071.html).

Reqwest 0.13.5 is a conditional HTTPS candidate. Its already cached manifest
declares Rust1.85 and MIT OR Apache-2.0; public features include rustls, stream,
query and json. Proposed minimal selection is default-features=false plus
explicit rustls/stream/query, with any parser dependency separately recorded.
Inspect the actual resolved graph and require rustls >=0.23.45 for the cited
advisory. The rustls feature selects AWS-LC; its native build path must also be
reviewed. Current AWS-LC docs require C/C++ compilation and describe Windows
NASM/prebuilt-object choices; no FIPS claim or silent provider substitution is
proposed. Cached packages do not establish a complete offline-resolvable graph.
[Reqwest](https://docs.rs/reqwest/0.13.5/reqwest/),
[Rustls advisory](https://rustsec.org/advisories/RUSTSEC-2026-0285.html),
[AWS-LC build requirements](https://docs.rs/aws-lc-rs/latest/aws_lc_rs/).

A future original HTTPS adapter would use a fixed endpoint, no redirects,
certificate/hostname verification, finite connect/read/total timeouts and bounded
streaming before parsing. No default unbounded body collection. Validate the
complete hasJoined response against acquired release facts before any admission.
Reqwest defaults are insufficient: redirects and absent timeouts require explicit
configuration. The exact endpoint response, rates/errors, key/challenge sizes
and encryption/compression transition evidence remain unresolved.
[ClientBuilder](https://docs.rs/reqwest/0.13.5/reqwest/struct.ClientBuilder.html).

Local metadata: installed Rust1.97.1/MSVC already compiles this project; Visual
Studio18 includes nmake and CMake, and Git includes a Perl executable. Those
helpers were located, not executed or qualified for native builds. No OpenSSL
development package or vcpkg tree was found in PATH/the five checked conventional
locations; no selected OPENSSL/VCPKG override was configured. This is a limited
lookup, not proof of machine-wide absence. OpenSSL binding/sys/src and AWS-LC
packages were not found in the inspected Cargo cache. Reqwest0.13.5 and
rustls0.23.45 were cached, alongside older rustls versions. NASM was not found
in PATH. No dependency resolution, download or native-adapter compilation was
attempted.

Concrete prerequisite for an adapter build is an approved OpenSSL3.5.9 MSVC
headers/library package with verifiable provenance, or a separately approved
native source-build plan, plus approved resolved registry dependencies/licenses
and Windows TLS-provider build inputs. Report any needed installation before
changing the host. Even a successful compile-only adapter would leave LoginGate,
configuration and play activation closed pending release-specific facts,
side-channel review and separately authorized runtime evidence.

## Later cloud-native approval and acquisition blocker

The owner explicitly approved workspace-local official OpenSSL3.5.9 installation.
Normal executor HTTPS to openssl-library.org then failed proxy CONNECT403; the
managed acquisition path stopped before archive download, build or qualification.
Installed Debian3.5.7 remains preserved. The
[precise scoped plan and publisher digest](OPENSSL_WORKSPACE_INSTALL_PLAN.md)
separate approved installation, verified publisher metadata, pending downloaded
hash verification and native/link/provider/application qualification. No binding,
HTTPS graph, lockfile or authentication gate changed in M55. The
[minimal join fact contract](MINIMAL_JOIN_FACT_CONTRACT.md) records unresolved
release-specific authentication and encrypted/compressed transition inputs.

## M60 implementation sequence and original body staging

[M60's plan](M60_AUTH_ADAPTER_IMPLEMENTATION_PLAN.md) separates installed metadata,
pinned native/provider qualification, binding API coverage, application rejection
composition, exact cipher/compression cutovers, bounded HTTPS and verified identity.
The context-qualified RSA/provider-query wrapper path remains a design gate.
Only an original dependency-independent streamed-body collector is implemented;
no native adapter, HTTP client, dependency graph or activation capability is added.
