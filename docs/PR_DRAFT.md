<!-- Follow the Conventional Commits spec: <https://www.conventionalcommits.org/en/v1.0.0/> -->
<!-- Empty or bad descriptions are not welcome. Don't waste my time -->

## Description

The original rewrite now dispatches collision-aware movement serially against
fresh authority and positions left by prior accepted moves. One finite batch
ledger bounds authority, world geometry and actor geometry across all requests.
Whole admission preserves pending work on refusal; accepted late failures retain
proposal custody and earlier commits. Cancellation affects pending intent only.

A connected mixed actor-intent queue orders guarded movement and checked inventory
transfers with exact caller revisions, plus bounded original frame admission.
Token/revision fields remain separate trusted host inputs. Original integer
geometry/contact/tie policies establish no Minecraft physics or packet parity.
The source/baseline remains isolated; login and recovery/loading stay blocked.
Current developer status describes authored subsystems and playable limitations.

## Testing

Four-team independent production/helpers/fixture review found no required
correction. Formatting/check, offline two-job all-target checking, fixture
linking with --no-run and warnings-denied Clippy passed. Eighteen new M37/M38
fixture bodies compile only;428 total,427 Windows-enabled plus one Unix-only.
Compiler LLVM text records448-byte errors,528-byte rows and48-byte pending
intents without executing a probe. M38_INTEGRATION.md records build inputs,
current unrun executable hash, finite batch bounds and future acceptance criteria.
No tests/helpers/geometry/callbacks/FS scenarios/binaries/network/localhost/auth/
recovery/server/client/oracle/gameplay/install/credentials/Railway/main/PR actions.

Please follow our [Coding Guidelines](https://github.com/Pumpkin-MC/Pumpkin/blob/master/CONTRIBUTING.md#coding-guidelines)

> This description was drafted by an AI agent (Codex, GPT-6).
