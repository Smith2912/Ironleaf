# M77 current-pin private handover

This private handover is rooted at reviewed source commit
`1427b04040af77c35c10e3c016ed60e4127bc0c7`. It contains harness source,
compile-only recipes, lockfiles, manifests, receipts, and independent review
records. It contains no vendor tree, Cargo cache, compiler target directory,
credentials, account data, reference implementation, game archive, generated
registry dataset, container image, or live-server configuration.

## Exact reviewed package

The matching private prerelease asset is:

- `M77-CURRENT-SOURCE-PACKAGE-1427b040.tar.gz`
- 39,528,717 bytes
- SHA-256 `01329eba3ade76296a953522709954bd40f85095d3fc3e86433ed884678563d8`

The asset contains the exact independently reviewed build-only bytes. Its
manifest says `build_provenance_complete: true`,
`runtime_executed: false`, and `runtime_qualified: false`.

## Rebuild route

Use the already saved reviewed vendor Library item
`libfile_e591556c36e88191899e36e311269211`, version 0,
`file_00000000806c8230bbe9727d1d138d4e`. Verify its exact 41,127,615-byte
archive and SHA-256
`e820c03c14b424867a85e6ac8932513f9e25f127c977de0c2dd03fd0c0544b2b`,
then safely extract its `vendor/` tree into a fresh consumer-owned directory.

Set `M77_VENDOR_DIR` to that extracted `vendor/` directory and run:

1. `python3 compile-worker.py`
2. `python3 compile-link-m77.py`
3. Independently review the new receipts and emitted bytes.
4. Compile `fixture/cfb8.c` using the exact command recorded in
   `CFB8_COMPILE_RECEIPT.json`.
5. Run static ELF/source review only; do not execute binaries or fixtures.

The recipes use isolated targets, `--locked`, `--offline`, at most two
compiler jobs, and record `runtime_executed: false`.

A successful rebuild establishes source/lock/vendor equivalence. It does not
guarantee byte-for-byte binary identity because compiler binaries, host linker,
filesystem paths, build IDs, timestamps, environment, and other toolchain inputs
may differ. Use the private prerelease asset when the exact independently
reviewed bytes are required.

## Qualification boundary

The four superseded cases remain uncounted. The replacement module only prepares
the current production configuration, bootstrap, and `SessionPlan` contracts.
No production-path runtime observation exists. No public/private admission,
deployment, server, container, native/auth runtime test, or branch integration is
authorized by this handover.

The root proprietary notice and `THIRD_PARTY_NOTICES.md` remain authoritative.
Third-party vendor sources and native libraries stay outside Git and retain their
own licenses and notices.
