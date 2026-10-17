# Pinned native declarations and review inventory

All implementation/control flow is original. Manual declarations are limited to
public OpenSSL3.5.9 ABI facts; no OpenSSL implementation/header file is vendored.
No game source, JAR, reference implementation, dataset or secret is an input.

The target is Linux x86_64 GNU only. Public opaque types appear only as pointers;
their memory layouts are never reconstructed. C int/uint/ulong use std::ffi types;
size_t is usize, uint64_t options are u64. OSSL_PARAM alone uses its documented
repr(C) layout: key pointer, unsigned type, data pointer, size, returned size.
Unsigned type2 and UTF8 type4 are explicit. Unsigned query data begins0 and
return_size begins SIZE_MAX; returned size must exactly equal uint width4.
The get0 provider/RAND/table pointers are borrowed and never freed by Rust.

Exact pinned primary headers:
[evp.h](https://github.com/openssl/openssl/blob/openssl-3.5.9/include/openssl/evp.h),
[crypto.h.in](https://github.com/openssl/openssl/blob/openssl-3.5.9/include/openssl/crypto.h.in),
[core.h](https://github.com/openssl/openssl/blob/openssl-3.5.9/include/openssl/core.h),
[rand.h](https://github.com/openssl/openssl/blob/openssl-3.5.9/include/openssl/rand.h),
[rsa.h](https://github.com/openssl/openssl/blob/openssl-3.5.9/include/openssl/rsa.h),
[provider.h](https://github.com/openssl/openssl/blob/openssl-3.5.9/include/openssl/provider.h),
[params.h](https://github.com/openssl/openssl/blob/openssl-3.5.9/include/openssl/params.h),
[bn.h](https://github.com/openssl/openssl/blob/openssl-3.5.9/include/openssl/bn.h).

| Role | Declared symbols |
| --- | --- |
| Startup/context | OPENSSL_init_crypto, OpenSSL_version_num, OSSL_LIB_CTX_new/free, OPENSSL_thread_stop_ex |
| Provider | OSSL_PROVIDER_load/unload |
| Explicit RNG | EVP_RAND_fetch/free/get0_provider, EVP_RAND_CTX_new/free/set_params, EVP_RAND_instantiate/generate |
| RNG routing | RAND_set1_random_provider, RAND_set0_public/private, RAND_get0_public/private, RAND_get_rand_method, RAND_OpenSSL |
| RSA ownership | EVP_PKEY_CTX_new_from_name/new_from_pkey/free/get0_provider, EVP_PKEY_keygen_init/generate/free/get0_provider/get_bits/get_bn_param, BN_num_bits/is_negative/bn2bin/free |
| RSA policy | EVP_PKEY_CTX_set_params/decrypt_init/set_rsa_padding/gettable_params/get_params, OSSL_PARAM_locate_const |
| Paired decrypt | EVP_PKEY_decrypt, CRYPTO_memcmp |
| Cipher | EVP_CIPHER_fetch/free/get0_provider/get_block_size/get_key_length/get_iv_length, EVP_CIPHER_CTX_new/free/set_padding, EVP_CipherInit_ex2, EVP_CipherUpdate |
| Private native fixture only | EVP_PKEY_encrypt_init, EVP_PKEY_encrypt |

Operation initializer precedes actual provider query. Fixed key bits1024/2048
and exponent65537 are verified on the generated key. This is provider-selected
EVP keygen, not a legacy RSA constructor. Explicit queries/fixed symbol inventory
are source facts, not receiver attestation of what was linked/executed.
Exponent verification requires nonnegative17-bit BN then exactly3 magnitude
bytes01/00/01. No configuration-dependent BN_ULONG return ABI is declared.

[Pinned rand_lib.c](https://github.com/openssl/openssl/blob/openssl-3.5.9/crypto/rand/rand_lib.c)
shows that a nondefault legacy method can bypass context routing and that a
configured random provider can bypass thread-local DRBGs. The candidate clears
the latter on its fresh context, checks the former, and installs/checks exact
owned children. set0 takes ownership on success, leaving it with the caller on
failure; cleanup detaches children before their seed. These observations are
conditional on controlled startup/exclusivity, not a proof against arbitrary
foreign code mutating global state between checks.

[EVP_RAND lifecycle](https://docs.openssl.org/3.5/man3/EVP_RAND/) and
[CTR-DRBG](https://docs.openssl.org/3.5/man7/EVP_RAND-CTR-DRBG/)
describe fetched algorithm/context and parent-entropy use.
[RNG getters/setters](https://docs.openssl.org/3.5/man3/RAND_get0_primary/)
describe thread-local public/private ownership. Exact source-path qualification
for all internal RSA keygen/blinding/implicit-rejection random calls remains a
receiver review item; this list is not an exhaustive internal native callgraph.

[RSA decrypt](https://docs.openssl.org/3.5/man3/EVP_PKEY_decrypt/) and
[provider asymmetric cipher](https://docs.openssl.org/3.5/man7/provider-asym_cipher/)
describe PKCS1 implicit rejection and provider parameters. The candidate rejects
unmodified successful queries, nonunsigned answers and false/invalid widths
before either decrypt. Native synthetic plaintext is never separately reported.
Aggregate fixed expected lengths and native4-byte memcmp still do not establish
whole-application timing/oracle resistance.

[CipherUpdate](https://docs.openssl.org/3.5/man3/EVP_EncryptInit/)
permits stream output matching input size. This candidate additionally checks
actual fetched block size1/key16/IV16 before using an exactly-sized output slice
for CFB8; no generic block cipher API is exposed. Returned length is checked;
any transform failure discards that direction. Runtime CFB8/provider consistency
and partial-write fixtures need the receiver, not metadata-only compilation.

Remaining startup trust inventory: native package and provider hashes/options,
ABI/export availability including deprecated RAND-method queries, actual loader
resolution, fresh-worker first-call ordering, no config/foreign initialization,
entropy/system-call containment, native allocation limits, CPU/time limits and
cleanup failures. Source provides no retrospective detector, FIPS guarantee,
constant-time Rust guarantee or secret-erasure guarantee.


## M70 reviewed source additions

ERR_clear_error is declared from pinned err.h.in as void(void); private Rc-marked
call frames destructively clear the owned current-thread queue on entry/drop,
only after successful first NO_LOAD_CONFIG. Each paired decrypt has its own
frame, with an outer first-response frame; used retries call nothing. This does
not normalize initial-init failure or every later native destructor/foreign call.

New pinned evp.h declarations: EVP_MD_fetch/free/get0_provider/get_size,
EVP_MD_CTX_new/free/get0_md, EVP_DigestInit_ex2/Update/Final_ex. Actual initialized
method provider/size20 are checked before the fixed production inputs, bounded
by three segments/310bytes. Context drops before method; final64bytes must return20.
The same existing positive-bignum APIs export only public n into at most256bytes
for original fixed SPKI assembly; exponent65537 was already qualified on the key.

The newer source now has68 declared symbols. M69's parent smoke qualified its57
original declarations only. New DER/SHA1/ERR effects and the revised native unit's
RFC3174 abc vector need a separately pinned receiver.
Primary sources: [err.h.in](https://github.com/openssl/openssl/blob/openssl-3.5.9/include/openssl/err.h.in),
[EVP digest](https://docs.openssl.org/3.5/man3/EVP_DigestInit/),
[error queue](https://docs.openssl.org/3.5/man3/ERR_clear_error/),
[RFC3174 finite vector](https://www.rfc-editor.org/rfc/rfc3174#section-7.3).
