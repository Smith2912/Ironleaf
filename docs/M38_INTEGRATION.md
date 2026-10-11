# M38 integration and compiler-only evidence

M37 separately published/verified6956a103ea725b3b7c2ce0a667973a029994e556,
tree1c77fda44f104c21bdd419cf368ed4cb720f0b02 before M38 promotion.
Mixed host-bound ActorIntent movement and inventory transfer now run serially
with exact supplied revisions, fresh revocable authority and the same five-pool
batch ledger. Moves reuse the full world/actor sweep helper; transfer consumes
one authority query and its existing prechecked inventory operation, no geometry.
Earlier accepted movements/transfers survive later failures. Whole admission
retains pending/credits/owners; accepted rows preserve requests and failed-motion
proposal custody. Allocation-free Drain cancellation is pending-only. Original
ID2/13-byte frame admission carries no identity/revision in bytes and acknowledges
only the successfully queued first complete frame. No Minecraft packet/profile,
vanilla movement/inventory, login or playable-server claim follows.

Four-team complete production/adapter/helpers/eight fixture source review found
no required correction. A rationale comment for inline large-enum custody was
added before final review. No behavioral or compiler correction was required.
Formatting/check, offline all-target checking, --no-run fixture linking and
warnings-denied Clippy passed on WindowsRust1.97.1/MSVC, incrementaldisabled,
twojobs. Eight new bodies compile only;428 authored,427Windows-enabled+1Unix-only.
Compiler-emitted immutable LLVM text gives error448/row528/intent48 bytes; enforced
individual1024/256-row256KiB/pending32KiB ceilings, logical initialized maxima
135168/12288 bytes. These exclude referenced owners/catalogs, allocator overhead,
retained earlier batches and physical stackheadroom. No executable/probe ran.

Prospective assertions include move-transfer-move seven authorityqueries and
16worldcells/8worldpairs/8actorslots/4actorpairs, final actorrev3/position(3,1,3)
and inventory1+1; transfer preserved after stale/colliding1/2 movement; invalid
transfer followed by unchanged-revision motion; three late depleted pool failures
with nested proposal retry; count/work/request/cancel/revoked/empty custody;
every fragmented prefix, wrongkind/envelope, short/trailing/capped payload,
coalesced first-only admission and unsignedMAX fields; complete frame-to-dispatch.
None is observed runtime acceptance. M37 hard aggregate caps remain authority768,
worldcells65536/worldpairs1048576/actorslots65536/actorpairs262144, requests256.
No per-request reset or implicit refill. Domain policy and physical-memory/time
bounds remain distinct. No new private M38 sequence-exhaustion/allocator fault
fixture is claimed; checked sequence arithmetic is source-reviewed only.

M23 source remains unchanged; current unrun324608-byte statusexeSHA256
D2FD3EFE6CAD1E9642D518C0A6E7ACA6474C80ACB05CCAB5C42A7760010D0586.
Inputs: reviewed workspace source, Cargo.tomlblob8cd397a4be490d6567d40e98c4514c1225a51911,
Cargo.lockblob51aa1f36ed2e48d7fb74abe08ec552da8299441e, installedRust1.97.1/MSVC,
offline dev/test, twojobs/incrementaldisabled. Ordinary unrun rebuild/link permitted;
no reproducible obsolete-bytes claim. No dependency/install/credential change.
No fixture/helper/geometry/provider/callback/FS scenario/executable/socket/network/
localhost/auth/recovery/server/client/oracle/gameplay execution. Auth failclosed;
recoveryUnsupported/loadingblocked; partial persistentreceipts explicit.
Baseline/main/review/old dirtyfork/Railway stay outside mutation scope. No PR/merge.

Current user-facing status and concrete unexecuted acceptance scenario:
DEVELOPER_STATUS.md. Candidate is this reviewed M38 source and compiled
move_transfer_move_serial_successors_share_work_and_preserve_world fixture.
Future pass evidence requires ordered move/transfer/move reports, actorrev3,
position(3,1,3), inventory1+1, worldstep1, exact shared ledger and late-refusal
custody with earlier commits intact. Current permission permits no execution.
Next development slice: bounded interleaving of body-aware actor intents and
occupied item/world placement within one shared simulation-step owner/account.
Runtime acceptance, Java26.3/Bedrock parity, real auth and durability unverified.
