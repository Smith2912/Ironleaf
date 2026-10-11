# M65 native boundary decision proposal

Historical M65 proposal. M69 later received explicit user authorization for an
isolated source candidate with a private unsafe boundary; see
[M69 scope and evidence](M69_ISOLATED_AUTH_NATIVE_HANDOFF.md). Production forbid
remains unchanged, and no native runtime qualification is inferred.

Recommend a narrow original isolated adapter if the existing mandatory native
qualification outcome remains unchanged. This document proposes the review and
approval boundary only. It implements no unsafe code, dependency, native build,
installation, environment change or authentication consumer.

## Existing evidence and required outcome

The parent reports an exact safe openssl0.10.81/openssl-sys0.9.117 qualification
against fixed OpenSSL3.5.9: a17-package subset of the161-package lock, retained
AES output across partial writes, and RSA1024/2048 dummy fixtures. Reported invalid
padding decryptions succeeded with synthetic lengths44/0. Those are parent
receipts, not native executions or linkage inspection performed by this author.
The17-package subset is not qualification of all161 packages or a production
authentication path. Synthetic plaintext and length never establish validity.

The [M60 plan](M60_AUTH_ADAPTER_IMPLEMENTATION_PLAN.md) and
[native installation plan](OPENSSL_WORKSPACE_INSTALL_PLAN.md) require an owned
library context, explicit algorithm/provider selection, queries of the initialized
RSA operation's implicit-rejection setting, and controlled initialization/config.
The new receipt does not silently replace these requirements. Successful decrypt,
version string, library hash or retained default-provider handle cannot identify
the provider actually selected for a particular operation or its current setting.

Targeted local source inspection of exact openssl0.10.81 found:

- encrypt.rs Decrypter::new and pkey_ctx.rs PkeyCtx::new construct
  EVP_PKEY_CTX_new(key,NULL), without explicit libctx/property arguments.
- lib_ctx.rs exposes LibCtx::new; Cipher::fetch and Md::fetch support context
  selection. These useful pieces do not establish the complete operation path.
- rand.rs rand_bytes/rand_priv_bytes call ffi::init and RAND_bytes/RAND_priv_bytes
  without a caller-owned context. PkeyCtx's nonce_type query is specific to
  DSA/ECDSA; it is not a generic implicit-rejection query.
- openssl-sys0.9.117's OpenSSL init path calls OPENSSL_init_ssl with string-loading
  and version-conditional NO_ATEXIT flags; it does not request NO_LOAD_CONFIG.

These are targeted API observations, not a complete native callgraph audit.
Sources reside in the reviewed local Cargo registry; no wrapper implementation
is copied into Ironleaf. Future review must pin their checksums and exact enabled
configuration, rather than treating latest documentation as the pinned API.

## Can immutable safe-wrapper inputs provide equivalent proof?

In principle an immutable executable/callgraph, exact native source/build and
startup boundary can prove routing and initialization premises. That requires
reviewing every prior initializer, key creation/import, provider fetch, default
mutation, engine/method override and configuration path, with actual executing
library/module custody. A fixed environment alone cannot prove that OpenSSL was
not initialized earlier. The parent receipt alone supplies none of that proof.

Even a complete routing proof would not perform the currently required query of
the initialized private operation. If reviewers accept an equivalent static proof
instead, they must explicitly amend that mandatory outcome and document its
premises; it cannot be inferred from synthetic decrypt success. No such amendment
or complete immutable proof is supplied here. Keep qualification closed under
the present requirements and choose the isolated adapter design below.

The security outcome is stable approved provider selection and enabled implicit
rejection for every admitted private operation, rather than an API spelling. An
equivalent static proof could satisfy that outcome only if it establishes exact
native/provider source and build, every operation's routing/parameters, immutable
configuration/module inputs, no earlier initialization and no later mutation across
the full executable and enabled features. The targeted wrapper observations and
parent receipts do not establish those premises. In particular, suppressed default
config files plus fixed library hashes cannot establish earlier-initializer absence
or current operation parameters. The adapter recommendation addresses these actual
proof gaps, as well as preserving the plan's explicit query requirement. No weaker
provider or oracle-resistance assurance is proposed.

OpenSSL documents that nondefault initialization must precede other OpenSSL
calls, and NO_LOAD_CONFIG suppresses automatic configuration loading. Therefore
the proposed adapter must own startup ordering, not merely call this option after
a safe wrapper has initialized the library. A dedicated controlled worker process
is a concrete way to isolate that ownership; launcher configuration/mappings
still require review. [Exact3.5.9 initialization documentation](https://raw.githubusercontent.com/openssl/openssl/openssl-3.5.9/doc/man3/OPENSSL_init_crypto.pod).

## Proposed minimal safe public boundary

Use one new isolated crate with one private FFI module. Safe callers receive typed
owners, fixed bounded buffers and redacted error enums; no raw pointers, native
handles, arbitrary algorithm/provider/property/config strings or callbacks escape.
Do not set host environment variables or process-global default contexts from a
library. Do not accept arbitrary paths as a public algorithm-selection interface.

The proposed initialization owner checks exact linked/header versions under the
receiver's immutable library custody, performs reviewed no-config initialization,
creates a private OSSL_LIB_CTX, and loads only the approved default provider.
Context and provider loading are distinct operations; a null context selects
default context, and provider search paths can otherwise depend on environment.
Fixed module/search behavior must be audited before approval, including built-in
versus external module selection. [Library contexts](https://docs.openssl.org/3.5/man3/OSSL_LIB_CTX/),
[provider loading and names](https://docs.openssl.org/3.5/man3/OSSL_PROVIDER/).

Candidate private native operations are context/property-qualified EVP key
creation/import, EVP_PKEY_CTX_new_from_pkey, operation initialization and
EVP_PKEY_CTX_get_params/gettable_params; fetched AES-128-CFB8/SHA1 and
context-qualified RNG. Verify actual implementation provider for key/operation,
cipher, digest and RNG, not only the retained provider object. Exact symbol and
binding coverage remain a preimplementation checklist. Parameter queries must
follow operation initialization; unsupported, absent, wrong type, failed or
disabled implicit-rejection results reject before private decryption, without
overriding the setting. [Context constructor](https://raw.githubusercontent.com/openssl/openssl/openssl-3.5.9/doc/man3/EVP_PKEY_CTX_new.pod),
[parameter queries](https://docs.openssl.org/3.5/man3/EVP_PKEY_CTX_set_params/),
[RSA provider parameters](https://raw.githubusercontent.com/openssl/openssl/openssl-3.5.9/doc/man7/provider-asym_cipher.pod).

Public interfaces admit only reviewed finite key parameters, bounded public DER,
bounded modulus-sized ciphertext and initialized modulus-sized output buffers.
Initial candidate keys are1024/2048 bits with exponent65537; exact admitted policy
must be reviewed independently from dummy fixture sizes. Bound key/context count,
RNG output, SHA1 input and per-direction cipher update sizes/calls. Persistent
independent AES directions retain cipher/output custody through partial writes;
no re-encryption of retained bytes. No TLS, service requests or LoginGate promotion
belong in this adapter.

RAII releases operation contexts and keys before fetched algorithms/provider and
the library context. Review thread-local cleanup before context destruction;
initially keep owners thread-confined and do not assert Send/Sync. Handle partial
construction/null/error paths without leaks, aliasing or use after free. Secret
owners have redacted Debug/errors, no raw ErrorStack/plaintext/key logging and a
reviewed destruction policy; do not claim all stack/native copies securely erased.

Implicit rejection is a provider behavior, not proof of successful authentication.
Default-provider PKCS1-v1.5 can return synthetic plaintext on invalid padding;
other providers can differ. Application length/challenge handling, two-operation
completion, error-stack treatment, service-request eligibility and terminal cipher
publication require a separate oracle-resistance review. Fixed errors and finite
timing samples do not prove constant-time behavior.
[OpenSSL decryption warning](https://docs.openssl.org/3.5/man3/EVP_PKEY_decrypt/).

## Required scoped policy approval

Actual root Cargo.toml has workspace rust unsafe_code="forbid" and Clippy
unwrap_used/expect_used/panic/todo="deny". All ten current crate manifests inherit
[lints] workspace=true. A child allow cannot override that forbid.

After design review, a proposed new adapter crate could use an explicit custom
lint table with unsafe_code="deny", preserving all four Clippy denies, and allow
unsafe only in its one private FFI module. Every unsafe declaration/call requires
an adjacent ownership/lifetime/buffer/ABI justification and full peer review.
Safe public modules continue denying unsafe. This is a proposed scoped exception,
not approval: root/member lints remain unchanged; no blanket workspace relaxation,
existing-crate opt-out or source implementation is authorized by this document.
Approval must name the new crate, single module, exact dependencies/features/native
inputs and bounded offline qualification before any exception or native execution.

## Finite future acceptance matrix

1. Pin graph/checksums and exact header/library/module custody; independently
   inspect actual executing mappings. Reject version/header/provider mismatch,
   fallback, prior initialization or unqualified dynamic module selection.
2. Review startup ordering and all FFI invariants. Exercise every partial
   construction failure and cleanup order under bounded fault injection. Confirm
   no host environment mutation, raw pointer API or secret diagnostics.
3. Query provider/implicit-rejection before private operations. Independently
   inject missing/unsupported/disabled/wrong-provider answers and prove zero
   private decryptions occur. Query success is required, not inferred from tests.
4. For each admitted key size, use finite generated-key positive fixtures and
   invalid ciphertext representatives. Bound buffers/calls; preserve synthetic
   output without treating it as validity. No accounts, endpoints or network.
5. Exercise AES one-shot/split independent directions, retained partial writes,
   exhaustion and terminal refusal. Pin SHA1 input order/signed formatting in
   separate original fixtures; random success does not prove entropy quality.
6. Run formatting, checks, linking, denied-lint checks and finite isolated native
   tests only under an approved executor handoff. Record actual results separately
   from API/source review. Native allocation/latency need process bounds; Rust
   logical capacities are not resident-memory or cancellation guarantees.

Decision ready for root review: approve this scoped design next, or explicitly
replace the mandatory query/control outcome with an equally documented immutable
proof. Until then, neither safe-wrapper receipt nor this proposal opens live auth.
