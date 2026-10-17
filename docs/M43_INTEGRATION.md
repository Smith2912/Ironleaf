# M43 compiler-only palette integration

The original section palette borrows the M42 projection, preserving immutable
world/map custody. First-occurrence distinct opaque IDs map to private packed
indices. Width1..12, non-crossing low-first u64 lanes and zero padding follow the
explicit original contract, not a Minecraft section encoding. Uniform sections
use one bit and64 zero-valued words. No wire bytes, direct/global registry mode,
height/biome/light data, configuration transition or send permission is inferred.

Four-team complete production and seven fixture/helper source review found no
required correction. Source literals36,18056|(1<<60),34 and final4095 distinguish
palette indices from opaque IDs and prospective word/padding expectations.
All buffers reserve fallibly before conservative4096cell/16777216comparison/
820word debit. Full allowances are required even for uniform input. Static
capacity proofs cap palette4096, words820 and comparisons16777216. These are
logical work/capacity policies, not elapsed time, instruction, physical memory,
allocator fault or compiler stack guarantees. Repeated accessor/caller work is
not covered by a lifetime CPU quota. Copied values grant no later freshness.

Installed Windows Rust1.97.1/MSVC, offline dev/test profiles, two jobs and
incremental disabled: workspace formatting/check, all-target cargo check,
cargo test --workspace --no-run --offline -j2 and warnings-denied all-target
Clippy passed. Ten crates,477 authored fixture bodies:476 Windows-enabled and
one retained Unix-only body. Seven new bodies compile/link only. No fixture,
helper, assertion, geometry/provider/callback, filesystem scenario, executable,
socket, server/client/oracle, authentication/crypto/HTTP or game was executed.

M42 parent commit31174cb58eda6681f9e212a5399acb706bdad217 and exact published
M43 tree record compiler source/manifest/lock inputs. The existing unrun status
artifact remains325120 bytes, SHA256
375355826E1C8E45551442B486A8A9E3E79733D49DF5B2B9C02573701CD1E877.
Its source/policy are unchanged. No dependency/license/download/install changed.

Next separate M44 work uses a bounded factual relay for keepalive, position and
opaque chunk-with-light outer payloads. Manual section documentation remains
insufficient to connect this original palette to compatible wire sections.
Actual registries, bootstrap order, previous-mode sentinel, secure login and
configuration/play activation remain gated. Authentication fails closed;
recovery is Unsupported and loading authority blocked. Rewrite is unplayable.
Main/review branches, old local edits and Railway remain preserved; no PR,
credential, merge, release or deployment occurred.
