> **Archived Handoff (2026-10-11)**: Historical snapshot preserved under `docs/handoffs/`; see [README.md](../../README.md) and [AGENTS.md](../../AGENTS.md) for current repository guidance.

# Desktop-to-cloud rewrite handoff, 2026-10-11

Current source recovery (2026-10-12): follow
[M80 bounded-session source handoff](docs/M80_BOUNDED_SESSION_SOURCE_HANDOFF.md),
[M80 completion contract proposal](docs/M80_COMPLETED_ATTEMPT_CONTRACT_PROPOSAL.md),
[M79 source policy and local release](docs/M79_SOURCE_POLICY_AND_LOCAL_RELEASE.md)
and [M78 migration](docs/M78_SOURCE_MIGRATION_HANDOFF.md). The M50 setup,
Java25/Mojang readiness and old status-matrix instructions below are historical;
they do not govern current source work. The successful-attempt cleanup/lifetime
contract is now reviewed and implemented in M80.
Actual source transfer is bounded and public admission remains closed. Native
runtime qualification remains unrun; the separate M77 verification task was
platform-blocked and must not be recreated here. No Railway mutation is authorized.

The user requested cloud continuation before powering off the PC. Desktop edits
are paused after publication of this handoff. This document prepares a resume;
it does not claim that a cloud environment is attached, populated or validated.
Parent owns environment selection, deployment and the cloud writer handoff.

## Exact baseline and scope

Repository: Smith2912/Ironleaf. Branch:
`rewrite/ironleaf-original-foundation-20261011`.
The last source commit is `5c30cbe7a8687c942c11af979ffa7b7fc7a66d34` (M50),
with tree `ba2b147ff7bda6d53212930991ad3e15f5d4aa11`.
M49 is `ab1ab0abf70df38a929e34ddb866078a6e2f21d4`.
This document is published as a later documentation-only commit; the parent
reports its exact final remote SHA. Fetch that SHA and verify before any edits.
Do not reset another checkout or overwrite local work to obtain it.

Read AGENTS.md, BRANCH_REVIEW.md, their retained governance references,
docs/ARCHITECTURE.md, docs/DEVELOPER_STATUS.md, docs/PLAYABLE_SLICE_CRITICAL_PATH.md,
docs/AUTH_ADAPTER_FEASIBILITY.md and docs/PROVENANCE.md. Retained policy is superseded where the user's original-only and
compile-only direction conflicts. Use the applicable managed-cloud runtime
skill before cloud work, and sol-system-architect for contract/review routing.
Continue the existing four-team division when the destination supports it.

No Pumpkin implementation, game source, decompiled code, JAR, archive, extracted
asset, registry dataset, secret or credential is a handoff input. Prior reference
exposure is documented; no legal clean-room claim. Do not inspect/import old-fork
implementation or checkout main as a development baseline. No main/review merge,
agent-opened PR, public release or Railway change. All compatibility is unverified;
LoginGate, configuration/play activation, recovery and loading remain closed.

## Resume and compile-only commands

Use a platform-provided original-branch checkout if available. Otherwise obtain
only this branch through authorized Git access; do not add or expose credentials.
Verify `git status --short`, `git branch --show-current`, `git rev-parse HEAD`,
`git rev-parse 'HEAD^{tree}'` and remote branch SHA against the parent's handoff.
Inspect any changed paths before proceeding; never discard unexplained changes.

Desktop used installed rustc1.97.1 (8bab26f4f 2026-07-14), cargo1.97.1
(c980f4866 2026-06-30), stable-x86_64-pc-windows-msvc and Visual Studio18/MSVC.
Workspace declares edition2024/MSRV1.85; actual MSRV1.85 and Linux compilation
have not been established. No rust-toolchain.toml or custom .cargo/config.toml
exists. Use the destination's already configured approved runtime; if an
additional toolchain/native install is needed, report it before installation.
Current manifests/lockfile have only standard-library and internal workspace
crates, with no registry dependencies. Do not silently add dependencies.

After toolchain metadata checks, run only formatting and compile/link checks,
with incremental compilation disabled and at most two compiler jobs:

```sh
export CARGO_INCREMENTAL=0
cargo fmt --all -- --check
cargo check --workspace --all-targets --offline -j2
cargo test --workspace --no-run --offline -j2
cargo clippy --workspace --all-targets --offline -j2 -- -D warnings
```

PowerShell equivalent: `$env:CARGO_INCREMENTAL='0'` then the same cargo commands.
Stop on a failure and diagnose source/build inputs. An offline failure is not
permission to install arbitrary tools. Never run tests, helpers, callbacks,
scenarios, executables, servers, clients, oracles, joins, crypto operations,
HTTP/session endpoints or localhost probes. User performs in-game acceptance.
No Docker/WSL/Railway CLI or new software installation is authorized here.

M50's first Windows pipeline passed. Four teams reviewed whole production,
twelve new fixture bodies/helpers and eighteen affected existing bodies.
545 authored bodies exist; 544 Windows-enabled plus one retained Unix-only body.
Linux must compile its applicable source separately before claiming a passed
cloud build. The ignored desktop target tree is not uploaded or required.
The unrun status artifact was 325120 bytes, SHA256
DBAFFE79EA627E29457C85758F54C1C2E914B829F0AEF73492A1C63C549DE0FE.
This is neither runtime nor reproducibility evidence.

## Paused next work: no M51 source edits exist

The priority is the smallest secure playable slice, not further general
framework milestones. No supported completion date or full effort range exists.

- Protocol team: native dependency feasibility. Read-only lookup found no
  qualified OpenSSL3.5.9 development package or vcpkg in the checked conventional
  locations. Git includes openssl.exe/Perl and VS18 includes native build helpers;
  their existence does not qualify a headers/library package or active provider.
  No resolver, download, package installation, graph or manifest mutation ran.
  Require approved pinned native headers/libraries with package hashes,
  architecture/compiler/CRT/linkage/provider inputs, or an approved workspace-local
  source-build plan. Cloud Linux needs its own native inventory, not MSVC inputs.
  Reqwest's async runtime and native TLS-provider build graph must be explicit;
  review proxy disabling, redirects, bounded streaming and finite timeouts.
  Reputable registry dependencies are authorized only after pinned source/advisory
  review and lockfile inspection. RustCrypto rsa remains excluded. No actual
  adapter, vetted dependency graph or security clearance exists yet.
- World team: proposed pure bounded flat initializer, not implemented. One
  explicit fixed-fill 16x16 slab, height0..16, caller-supplied opaque default/fill
  state mappings and dimension/biome context; checked global coordinates/Y bounds,
  at most4096 examined/output cells, preflight work/output credits, fallible owned
  staging before charge and canonical snapshot order. No inferred game IDs,
  wire ordering, registry validity or actual biome storage. Connect to original
  ChunkSnapshot/store custody and document any mapping aliases. Review the
  contract before implementation; proposed draft paths do not exist.
- Simulation team: proposed bounded UUID-to-actor-slot associations pinned to
  exact actor-record generation, not implemented. Identity inputs remain explicit
  trusted-host assertions, never fabricated verified identities or promotion of
  provider planning claims. Persist no live ActorHandle, BindingToken or auth
  verdict; reconnect uses fresh handles and revocable grants. Reject missing,
  mismatched, dirty or DirectoryUnconfirmed/unknown save inputs. Resolve whether
  the first slice includes the actual file-owner seam or only original snapshot
  custody before calling it persistent reconnect. LoginGate remains unchanged.
- Integration/root: settle these finite contracts, actual thin-slice dependency
  order and data/native gates; review every complete new/affected production and
  fixture helper/body through all four teams. Own promotion/exports/Cargo changes,
  bounded compile-only pipeline and isolated publication with expected-SHA lease.

Next release gates remain authenticated connection/cipher boundaries, lawful
configuration/bootstrap inputs, actual sections/light, fractional-position Java
action mapping and authoritative updates, identity-safe checkpoint/reconnect,
then owner-run acceptance. Original terrain is random-column, not flat.
Windows DirectoryUnconfirmed checkpoints retain dirty custody; visible files are
not automatically durable. Bedrock, mod API, vanilla worldgen, mobs/AI, broad
physics and crash recovery can wait. Omit optional protocol features only with
release evidence establishing that omission is valid.

## Local paths and preservation inventory

Desktop checkout:
`<local-checkout>/ironleaf-rewrite`.
No source/fixture/doc/dependency edits were started for M51 by any team. Only this
handoff document was added after the clean published M50 tree. After its verified
publication, the original repository has no uncommitted or unpushed paths.
Ignored `target/` contains local unrun build products and is excluded.

Older draft directories remain outside the repository under the same task root.
They are historical original work, unnecessary for cloud resume; committed source
is authoritative. No M51 draft directory exists. These paths are not uploaded:

```text
m28-draft/bound_block_intents_tests.rs
m28-draft/bound_block_intents.rs
m30-draft/M30_PLACEMENT.md
m30-draft/placement_tests.rs
m30-draft/placement.rs
m32-draft/item_placement_queue_tests.rs
m32-draft/item_placement_queue.rs
m34-draft/occupied_placement_queue_tests.rs
m34-draft/occupied_placement_queue.rs
m36-draft/actor_sweep.rs
m36-draft/body_collision_motion_tests.rs
m36-draft/body_collision_motion.rs
m38-draft/body_actor_frame.rs
m38-draft/body_actor_intents_tests.rs
m38-draft/body_actor_intents.rs
m42-draft/section_projection_tests.rs
m44-draft/play_tests.rs
m45-draft/chunk_builder_frame_tests.rs
m45-draft/chunk_builder_tests.rs
m46-draft/section_light_tests.rs
m47-draft/delivery_chunk_tests.rs
m47-draft/delivery_tests.rs
m48-draft/scheduler_tests.rs
m49-draft/receipts.rs
m50-draft/correlation.rs
```

Old fork at `<local-checkout>/ironleaf-integration/source`
is preserved separately on `codex/ironleaf-anvil-record-length-review` with three
pre-existing dirty paths, never uploaded by this handoff:
`crates/pumpkin-world/src/chunk/format/anvil.rs`,
`crates/pumpkin-world/src/chunk/io/file_manager.rs`,
`crates/pumpkin-world/src/data/player_data.rs`.
Only its Git status metadata was inspected. It is not a cloud input.

Protected remote refs were verified unchanged: main 6b553ead0b476cd25d76955b0638b362c6035997;
wave04 e699c53d1b466ac1501791ba724ef8d95f5029c5;
wave05 246de17ab308d5a810621ffed48b7e5c6d1da871;
wave03 ee3ae336cafe02e6c751cd01553fe28a5dac823e;
wave01 4121d8d1aa9a1c8c6b611bda8c9abbe14e5be4db.
Parent owns Railway's separate wave04 baseline. Desktop writers remain paused
until the parent explicitly authorizes any return to desktop work.
