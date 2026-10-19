# Explicit controlled-yard compatibility

The existing eight-capacity tool-yard save can resume under an explicitly
matching Legacy8 template. The new Material64 template retains the corrected
cobblestone capacity. Both use the original assembly, source ledger, inventory,
motion and v3 record owners. Resume preserves the saved capacity and never
derives a new ledger, converts the record, refills items or regenerates the yard.

The dedicated test worker's source now accepts one trusted operator setting:

| IRONLEAF_YARD_PROFILE | Selected source policy |
| --- | --- |
| omitted or `legacy8` | Legacy8, preserving the existing profile |
| `material64` | Material64, requiring an explicit operator choice |
| any other value | Refused before template construction or storage/runtime startup |

Parsing is exact and case sensitive. Empty, numeric, whitespace-padded and
non-Unicode values refuse. Only code-owned labels appear in diagnostics.
Generic configuration and GameplayMode defaults remain GroundOnly. The existing
library ResourceYard/config/assembly APIs continue to select Material64; an
additional named Legacy8 mode and finite policy API provide compatibility.
No client packet, saved record or observed item count selects the policy.

This code change on an isolated branch changes no current service variable,
main branch, deployment, saved state or running worker. Any future rollout must
review the selected policy and retained save together. Legacy8 keeps an existing
eight-profile checkpoint compatible. The current test save is in temporary
`/app` storage: container replacement can discard it. Preserving those physical
bytes across a future deployment needs a separately approved retention/transfer
plan; this source change supplies none. It has not read, copied or exported the
live checkpoint. Choosing Material64
does not convert that state; it requires a separately authorized compatible
save/root plan. No destructive reset, new storage or spending is authorized.

Legacy8 retains its known eight-item merge limit. Material64 supplies the new
64-item behavior on a matching profile. Neither mode grants tool stacks above
one, extra starter units, a new material budget or additional authentication,
network, session, generation or registry authority. Both retain eight starter
material units, one tool, material budget791 and tool budget1. Existing clocks,
wear, destroyed material and original source counters remain bound on resume.

The native source boundary recognizes only the two exact known tool profiles.
Recognition does not allow a profile replacement: template binding first
requires saved-profile equality, and every successor checkpoint still requires
the captured profile, original budgets and monotonic counter lineage. Saved8
with template64 and saved64 with template8 both refuse while retaining custody,
the prior checkpoint bytes and writer reconciliation fence. An incompatible
record must not be replaced by a fresh constructor after refusal.

Tests use original private fixture owners. Unix cases require actual confirmed
save/reopen barriers and exercise profile8 preservation, both mismatch
directions, output failure and temporary-file refusal. Portable cases cover
the pure selection/assembly and borrowed-record guards. Windows directory
confirmation remains explicitly unsupported; the existing refusal/custody tests
stay active. Scripted transports and codec checks do not establish a real
Minecraft-client playtest. Final immutable-commit qualification remains required.

The MiningTiming14/199 delayed-completion policy, full-cube physics and limited
tool/entity behavior retain their existing qualification limits. Crafting,
general item effects, moving-item physics and exact vanilla generation remain
unfinished. This compatibility work uses original source and the already
documented finite facts; no new reference read or execution is involved.
