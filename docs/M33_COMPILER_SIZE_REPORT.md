# M33 installed-target compiler size report

Windows x86_64 MSVC Rust 1.97.1, dev profile, CARGO_INCREMENTAL=0, two jobs.
Library compilation with --emit=llvm-ir produced normal RETAINED_SIZES statics.
Their little-endian constants were decoded from compiler text; no binary, helper,
fixture or runtime size probe ran. These are installed-target widths, not portable
Rust layout promises. Referenced/owned heap allocations are excluded.

| Retained value | Bytes |
|---|---:|
| PlacementProposal / PlacementFailure | 176 / 216 |
| ItemPlacementProposal / ItemPlacementFailure | 320 / 368 |
| ItemAttemptError / QueuedItemPlacementResult | 368 / 480 |
| OccupiedPlacementProposal / OccupiedPlacementFailure | 432 / 480 |
| PreparedActorDebit / StagedEditorEdit | 136 / 168 |
| PreparedSessionEdit / PreparedInteraction | 200 / 328 |
| ItemPlacementReport / SessionCommandResult | 144 / 64 |
| ActorAdmissionError | 72 |
| FinishBlocked / SessionFinishBlocked | 224 / 184 |
| GenerationSchedulerBuildError / GenerationFinishBlocked | 224 / 248 |
| InteractionBuildError / InteractionFinishBlocked | 224 / 240 |
| Property / Properties | 48 / 776 |
| ServerboundLogin / ClientboundLogin | 40 / 832 |
| LoginHello / LoginGate | 32 / 32 |

The integration's conservative sum of all 21 fixed values is 5296 bytes, below its
16 KiB assertion. A full M32 256-row initialized result payload is 122880 bytes,
below 256 KiB. The pending ItemPlacementIntent product is separately checked
against 32 KiB. Every named retained value is checked against 1024 bytes. Java
login descriptors are separately bounded without adding an integration dependency.

## Generated fixed stack allocations

Static inspection summed fixed LLVM alloca payloads in the following authored
functions. Recognized allocations were fixed byte arrays, integer scalars and
pointers; none of these selected functions had unrecognized/dynamic allocas.
This sum excludes alignment, ABI spills, caller return storage, backend decisions,
library frames, exception unwinding and OS stack configuration. It is compiler
text evidence, not a machine stack-frame measurement or a runtime safety proof.

| Function | LLVM alloca payload bytes |
|---|---:|
| inspect_occupancy | 2721 |
| propose_occupied_placement | 2548 |
| OccupiedPlacementProposal::apply | 3200 |
| ItemPlacementProposal::apply / apply_inner | 736 / 4258 |
| Actors::prepare_debit | 2144 |
| ResidentInteractions::prepare_changed | 2652 |
| WorldSession::prepare_changed | 3709 |
| ChunkEditor::stage_changed | 2418 |
| ItemPlacementQueue::advance | 3460 |

The selected deeper occupied-action/world-staging caller frames total 16973 bytes
of fixed alloca payload (3200+736+4258+2652+3709+2418), before excluded helper/library
frames and alignment. Occupancy scanning and actor preparation finish before the
world staging call; request iterations reuse fixed frames. Catalogs, inventories,
snapshots and result rows are heap-backed descriptors; no stack array grows with
the 256/4096 limits and the authored path has no recursive request processing.
Retained errors have finite nesting and carry no earlier queue rows or staged
candidates. This avoids introducing an input-sized stack object to preserve error
custody, while total runtime stack headroom remains unverified. Repeat this review
after wrapper/type growth and on supported compiler/target/profile changes.
