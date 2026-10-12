# Exact-f821 M89 qualification harness

This directory preserves the source-only harness reviewed for the four bounded
`run_prepared_replacement` cases at product commit
`f82188f0e27b217c2e0dc4fb333c8cec02754db1` (tree
`a4e1c29c6db003e3a5390c04f97b78969e647c62`).

The current immutable external review package was sealed as
`87e792788dae085de6be69e836f0d494e75c5613794937f2082cd6ff328bdb49`.
That package also covered locally built binaries and the preinstalled OpenSSL
3.5.9 inputs, which are intentionally excluded from this source-only branch.

The checked-in harness sources are byte-for-byte copies of the reviewed source
entries. `Cargo.toml` therefore retains the external package's `../Ironleaf`
dependency paths. Materialize this directory beside an exact-f821 `Ironleaf`
checkout before rebuilding and reseal all generated artifacts before execution.

The harness is limited to isolated synthetic qualification. Its receipts do not
grant admission, startup, client-compatibility, gameplay, or public-readiness
authority.
