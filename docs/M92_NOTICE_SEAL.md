# M92 exact locked dependency notice seal

This source milestone starts from reviewed M91 tip
`9ba2c004c6337017783cbe03f6a819cbad497e8f`, tree
`8938e07312f51a980bdf684f9b7197e74c5db054`. It completes the dependency-notice
input required by the protected package without relicensing third-party material.

## Exact lock binding

- Cargo.lock SHA-256:
  `b99ce3257857889b9b400ae999b4cf4b179c15d8e2852e172415ebdd7b793a0f`.
- Registry packages: 161 exact unique name/version/checksum identities, including
  optional and target-specific lock entries.
- Preserved license/notice files: 299, all nonempty.
- Notice `SHA256SUMS` SHA-256:
  `fbcdf164bcba0c9d97c6a0192ff631222894f6dd49109695bb0de72c15e89f13`.
- `NOTICE_INDEX.json` records every declaration, archive checksum, VCS record,
  copied path, origin and content hash. It exactly reconciles with all 161 rows in
  `M81_LOCKED_DEPENDENCY_LICENSES.md`; there are no missing, extra or conflicting
  declaration rows.

For 157 packages, Cargo.toml, `.cargo_vcs_info.json` and every copied legal text are
read directly from the checksum-verified crates.io `.crate` archive with strict
regular-member, path, duplication and size validation. The selector preserves
named LICENSE/LICENCE/UNLICENSE/COPYING/NOTICE/COPYRIGHT/AUTHORS/THIRD_PARTY texts
and files under explicit license directories. This includes the four previously
omitted `UNLICENSE` files and `security-framework`'s substantive `THIRD_PARTY` text.

Four exact archives declare `MIT OR Apache-2.0` but omit their workspace license
files. Their recorded `.cargo_vcs_info.json` commits bind the two copied root files:

| Package | Official repository | Exact commit |
|---|---|---|
| `jni 0.22.4` | `https://github.com/jni-rs/jni-rs.git` | `5ae9458a4ec44c5318f37ddc7569c1d4ae8a69e7` |
| `jni-macros 0.22.4` | `https://github.com/jni-rs/jni-rs.git` | `33045a124105c939d1e2cbdcb5a39e5d868ffa03` |
| `jni-sys-macros 0.4.1` | `https://github.com/jni-rs/jni-sys.git` | `64d77b7a5f119d7b55b4e2c169a4668067ff59e6` |
| `rustls-platform-verifier-android 0.2.0` | `https://github.com/rustls/rustls-platform-verifier.git` | `252e25161a91af476cbea620e29d277592d27ec7` |

The assembler verifies each exact official remote and commit, disables Git
replacement objects, accepts only regular root blobs, and records every resulting
hash. Two independent assemblies were byte-identical. No genuinely missing or
conflicting license evidence remains in the exact lock inventory. This is evidence
preservation, not a legal compatibility or clearance opinion.

## Protected native input

The ignored native stage is generated without executing OpenSSL. It binds the
previously qualified mapped `libcrypto.so.3` SHA-256
`9761787211f072a53ca6477f71a2d9ba9813456208b4f785983f74b82e8db906`, OpenSSL
license SHA-256 `7d5450cb2d142651b8afa315b5f238efc805dad827d91ba367d8516bc9d49e7a`,
and the exact 142-header path/content aggregate
`3f1325785950bc55e7219b03f3c4e1858663148ab7adcb2053d444c8322070f4`.
It contains only regular 0644 files, 0755 directories, byte-identical link/runtime
libcrypto names, the exact license and headers, an empty deliberate OpenSSL config,
and empty `lib/ossl-modules`, `lib/engines-3` and `empty-certs` directories.
`prepare-context.py` fixes `OPENSSL_LIBS=crypto`; the linked host must still prove an
exact `libcrypto.so.3` dependency and no unintended libssl dependency.

The ignored native `SHA256SUMS` SHA-256 is
`5a4101b9c7ea89ffdc8af21cf0376c021167996463bed185f2a71cdee41e07df`.
Independent notice/native review approved this exact source and bundle before the
context or image build.
No test, native library, image, controller or application path was executed while
creating this seal.
