# M34 compiler retained-size and allocation evidence

Installed Windows x86_64 MSVC Rust 1.97.1, dev profile, incremental disabled and
two jobs. Library --emit=llvm-ir compilation produced ordinary immutable static
constants, read as text. No binary, test, fixture or runtime size probe executed.

| Value or product | Bytes |
|---|---:|
| OccupiedAttemptError | 480 |
| QueuedOccupiedPlacementResult | 592 |
| ItemPlacementIntent | 56 |
| 256 initialized occupied result rows | 151552 |
| 256 pending intents | 14336 |
| M33 fixed-object sum plus occupied error/row | 6368 |

Assertions enforce 1024-byte error/row, 256 KiB result, 32 KiB pending and expanded
16 KiB fixed-object budgets. Owned/referenced heap data, allocator overhead and
previous retained batches are excluded. Layout is target-specific; repeat compile
validation and compiler review after type, target or profile changes.

OccupiedPlacementQueue::advance has 4388 bytes of fixed LLVM alloca payload.
Every inspected allocation there was a fixed byte array, scalar or pointer; no
unrecognized/dynamic alloca occurred. Adding it to M33's selected deeper occupied
action/world-staging caller frame payload gives 21361 bytes. This excludes helper
and standard-library frames, alignment, spills, ABI return storage, exception
unwinding and OS stack configuration. It is not a measured machine stack bound.

Request iterations reuse fixed frames; all rows live in reserved Vec storage,
without an input-sized stack result array or recursive dispatch. Finite nested
failure custody retains no prior rows or prepared candidates. Scoped enum/error
allowances retain this allocation-order contract, and the assertions catch value
and count growth. Total runtime stack headroom and allocator fault behavior remain
unverified. M33_COMPILER_SIZE_REPORT.md records the unchanged joint caller path.
