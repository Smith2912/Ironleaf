# M8 bounded original operator library review

## Scope and required contract

The operator boundary is an original library over the one-resident lifecycle,
simulation and storage slice. It introduces no process, CLI/stdin, socket,
Minecraft command or packet contract. The caller retains mutable ownership of
the lifecycle and explicitly handles finish separately. No compiler, test body,
filesystem fixture, runtime or installation is executed by this reviewer; no
game implementation, mapping or release data is imported.

Input bytes, individual line bytes and command count are independently bounded.
The entire input must parse before execution, so an invalid suffix cannot leave
effects from a valid prefix. A first parsing pass validates and counts actual
commands without mutation; allocation is fallibly reserved for that actual count
before the second pass materializes commands. The grammar is exact ASCII with
checked i32/u32 conversion and explicit arity:

| Command | Fields |
| --- | --- |
| status | none |
| create | i32 chunk x, i32 chunk z, u32 default state |
| load | i32 chunk x, i32 chunk z |
| edit | i32 block x/y/z, u32 expected/replacement state |
| checkpoint | none |
| unload | clean or discard |

No caller paths or finish command are accepted. Input lexical/whitespace policy
is authored and must be documented; it does not inherit Minecraft syntax.

Runner command count and outcome storage must preflight the complete batch before
any lifecycle operation. After that preflight, commands execute in order and
operation errors are recorded while execution continues. This is deliberately
not transactional batch execution: an earlier successful edit/checkpoint remains
when a later command fails. A checkpoint captures a fresh token at its command
position, and unload preserves the explicit clean/discard choice. Parsing failure
is different: it prevents every operation in that supplied input.

## Source review

Reviewed frozen `crates/ironleaf-host/src/parser.rs` and its shared command/error
types read-only. No blocking parser bound or grammar finding:

- Complete input cap precedes splitting. Each raw line cap includes a terminal
  CR and whitespace but excludes its LF delimiter; even blank lines are capped.
  Blank/space/tab-only lines yield no command and do not consume command count.
- Lines require ASCII. Space/tab separate tokens; at most one terminal CR is
  stripped, and all remaining controls except tab are rejected. A fixed six-token
  array rejects excess fields before conversion, and exact command-pattern arity
  is checked before integer validation.
- Coordinates allow an optional minus only; states contain digits only. Integer
  parse range-checks i32/u32. Leading zeros and coordinate `-0` are accepted;
  plus, radix prefixes, decimals and signed states are rejected original policy.
- The first pass validates all commands and bounds actual count without heap
  allocation; only then does fallible exact reservation occur. The immutable
  input and same parser make second-pass command materialization deterministic.
  An invalid suffix prevents command output and therefore any runner operation.

Reviewed `crates/ironleaf-host/src/runner.rs` read-only; no blocking algorithm
finding. `run_commands` validates whole-batch count and fallibly reserves actual
result capacity before entering the execution loop. Each command yields one
zero-based indexed result, including lifecycle errors, and later commands still
execute. Status only reads the resident; checkpoint prepares its token immediately
before committing. `run_input` completes parsing before invoking this runner.
Neither function owns, drops, finishes or implicitly unloads its borrowed lifecycle.

Reviewed five `host/tests/parser.rs` and four `host/tests/runner.rs` fixture bodies
as source. Parser fixtures exercise exact grammar/extrema, independent bounds,
blank lines/large configured count, arity/controls/non-ASCII, forbidden finish,
sign/range errors and invalid suffix rejection. Runner fixtures describe continued
ordered errors and edit failure events, checkpoint/reload with both durability
outcomes, count rejection preserving token/disk, invalid suffix preventing an edit,
and empty/status-only batches. Their disposable directory creation has bounded
collision retries. No fixture was executed; source assertions do not demonstrate
allocation failure recovery or filesystem/crash behavior.

Reviewed the two `host/tests/operator.rs` connected fixture bodies after delivery.
They connect raw input to edits/checkpoint/status/unload/reload under either
durability outcome, and verify invalid suffix/count/control rejection leaves the
caller-owned lifecycle and snapshot unchanged. The dirty finish fixture recovers
the complete blocked lifecycle before explicit discard. Continued operation errors
are consistent with runner semantics; no implicit discard is asserted. No final
production or fixture blocker remains in this source review.

## Inherited limitations and completeness

One resident chunk, independent resident/record entry caps, fallible host buffers,
standard allocator caveats for world snapshots, trusted stable local filesystem,
cooperating writer exclusion, external path races and manual stale-lock/temp
recovery remain unchanged. Rename errors can require visibility reconciliation;
successful Windows replacement returns directory-unconfirmed acknowledgement and
retains dirty status. Dropping caller state or ignoring a blocked finish still
loses pending memory. See [M6_PERSISTENCE_REVIEW.md](M6_PERSISTENCE_REVIEW.md) and
[M7_LIFECYCLE_REVIEW.md](M7_LIFECYCLE_REVIEW.md).

The concrete original create/edit/checkpoint/load/unload operator flow is distinct
from Minecraft behavior. Official Java 26.3 metadata establishes protocol/world
identity, not a connection schema. Release profile activation remains blocked by
packet IDs/fields/sequencing/limits evidence. Transport, login/authentication,
configuration, registries/data packs, play synchronization/rules, world generation
and vanilla persistence remain absent or unverified. No compile/source evidence
proves runtime, gameplay or crash parity; detailed gaps remain in M7's table.

## Next precise original milestone

M9 should be a bounded two-chunk world session with cross-boundary edits and
explicit per-chunk checkpoints. Resident count, aggregate sparse entries and
per-chunk limits should be explicit. Dirty eviction/replacement must retain the
existing deliberate policy; a multi-chunk checkpoint must report each visible
commit and uncertainty without suggesting a filesystem-wide transaction. This
advances the existing original world slice, not generic codec utility growth or
unverified Minecraft packet support. Runtime authorization remains separate.
