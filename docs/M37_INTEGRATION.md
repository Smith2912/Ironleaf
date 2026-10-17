# M37 integration and compiler-only evidence

The serial collision-motion FIFO captures each request against current live
Actors/Bindings and readonly world/catalogs, including every earlier accepted
movement. Exact caller revisions are never rebased. Whole count/checked step/
configured incoming work/request credit/result reservation precede effects.
The single five-pool work ledger is shared for the entire accepted batch; no
request resets it. Later failures preserve earlier commits and retain inline
action proposals. Pending request cancellation drains with explicit custody,
retains reserved capacity and cannot undo live effects.

Hard batch caps:256 requests, authority768, world cells65536/world pairs1048576,
actor slots65536/actor pairs262144. Caller limits may be lower. Oversized incoming
work refuses the entire batch even when empty; insufficient remaining work later
produces ordered per-request refusal. Individual M35/M36 geometric caps remain.
All required mappings/residency/contact/tie rules are retained original host
policies, not vanilla movement rules. Request caps also bound uncharged readonly
admission/preflight observations; logical quotas are not CPU/heap/stack deadlines.

Four-team source review found no required correction. Formatting/check, offline
all-target check, --no-run fixture linking, warnings-denied Clippy and compiler
LLVM emission passed on Windows Rust1.97.1/MSVC, two jobs, incrementaldisabled.
Ten new source bodies compiled, never ran:8connected+2private.420 authored,
419 Windows-enabled+1retainedUnix-only. Compiler immutable static text gives
attempt448/row528/intent48 bytes, maximum256-row payload135168/pending12288 bytes.
Assertions cap individualerrors/rows1024, rowpayload256KiB andpending32KiB. These
exclude allocation overhead, referenced owners/catalogs, retained prior batches
and physical stackheadroom; no runtime probe executed.

M38 drafts remain outside Cargo during separate M37 publication. The previous
world review received a documentation-only promoted-fixture path correction.
M23 source and protected crates/manifests/lock/licence remain unchanged; current
unrun324608-byte statusexe SHA256
D2FD3EFE6CAD1E9642D518C0A6E7ACA6474C80ACB05CCAB5C42A7760010D0586.
Build inputs: reviewed workspace, Cargo.toml8cd397a4be490d6567d40e98c4514c1225a51911,
Cargo.lock51aa1f36ed2e48d7fb74abe08ec552da8299441e, installed Rust1.97.1/MSVC,
offline dev/test, twojobs, incrementaldisabled. Ordinary unrun rebuilds permitted.
Auth failclosed/recoveryUnsupported/loadingblocked, partial persistentreceipts
explicit. No tests/helpers/geometry/callbacks/FS scenarios/binaries/network/auth/
server/client/oracle/gameplay/install/credentials/Railway/main/PR actions.
Vanilla parity, runtime acceptance, memory/timing and real durability unverified.
Next coherent source slice: mixed body-aware motion/inventory FIFO and bounded
original frame admission with the same shared ledger and current authority.
