# M89 f335 closed qualification harness

This directory preserves the source and sealed review evidence for the bounded,
synthetic four-case qualification of Ironleaf commit
`f335b2ee4cec1d2539a8eb44cd8c65c0d1dcff18` (tree
`4ceb94a8e7787bd11682206ebc2afef777760647`). The exact reviewed
`REVIEW_INPUTS.json` SHA-256 is
`fc5152cf15b5f27496c8bc27b77351758046b835c301d78f2929d2900be3bb1d`.

The runtime binaries are intentionally excluded from Git. Their sealed hashes are:

- `qualified-worker`: `c2ab5408b5719c60fa1961a2d8fe739ef086c76d7fdbc701e273785befa2d00f`
- `cfb8.so`: `1be165f991ea891e4a5ff25926b62e22ba58538f736d29c2a6e385276e7312ef`
- `BUILD_PROVENANCE.json`: `6da167a6105d9c9aff1387c7aa09f2e0e90dbe92131f7834631b21d62223abc5`

The Cargo path dependencies and seal paths record the reviewed sibling-worktree
layout. Reproduction therefore requires materializing this directory as a sibling
of a clean checkout named `Ironleaf-f335`, using the prequalified OpenSSL 3.5.9
prefix, rebuilding the omitted artifacts, and producing a new manifest and review.
The committed manifest is evidence for its exact sealed package; it must not be
reused to authorize rebuilt bytes.

This harness provides evidence only for four closed synthetic cases. It does not
open `LaunchPermit`, expose a listener, use a live account or production world,
qualify a client join, or establish public or deployment readiness.

The reviewed package subsequently ran once as runtime
`4c6cee8fa2b947a88338db2aaeedc059`. All four cases passed. The committed matrix
receipt SHA-256 is
`1834e19d33e5854c799f59d61c910ba62a50ad62d28503833df799c2cbb36a61`.
See `RUNTIME_RESULT.md` for the bounded result and cleanup evidence.
