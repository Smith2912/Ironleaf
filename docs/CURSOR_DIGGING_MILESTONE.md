# Cursor sequencing and controlled digging yard

This followup starts from deployed f8050228 on the non-default branch
`codex/cursor-digging-milestone-20261019`. The human confirmed reconnect preserved
a placed block and the inventory total, then reported cursor-to-storage snap-back
and inadequate breaking targets on the stone slab. These are actual acceptance
findings, not covered by the previous simulated green checks.

## Cursor repair

One regression reproduced closing during a pending movement correction followed
by reopening before the next server tick: the delayed close could return a newly
picked-up cursor. The close now settles before a reopened click and publishes a
complete post-close correction before that click can retry.

Rapid clicks previously carried an older menu state while the preceding snapshot
was still in flight. The followup derives each transaction from current owned
inventory and permits a bounded recent issued state only when every predicted
changed slot and carried item/count exactly verifies that candidate. Full semantic
history rejects repeated operations, including replay after a complete cycle.
History exhaustion and incompatible claims resynchronize. Nonempty component
patches and unsupported drag/shift/drop/crafting/equipment modes do not qualify.
No claim supplies items, bypasses authentication or grants correction readiness.
Read-only refusal labels distinguish sequencing from unsupported modes in the
next test, with at most eight extra progress lines per connection.

## Controlled world fixture

Fresh assembly reuses the original flat initializer, chunk editor, projection,
inventory, action sequence and Play bootstrap. It constructs three foundation
layers at y=-2..0 and fifteen stone targets at x=11, z=6..10, y=1..3. The existing
spawn stays [8,1,8]; targets are reachable at fixed ground height. Breaking the
targets can now exercise start, cancel and finish without first placing them or
removing the player's own support. Breaking still produces no drops. Walking
into full blocks remains refused. Vertical travel/jumping remains unsupported.

The coherent record codec is unchanged. Its controlled world-entry allowance is
now1024, shared by native storage, terminal custody and bootstrap restoration.
The783 initial entries and eight starter placements fit. Earlier slab saves stay
readable. Resume projects saved blocks exactly: it never regenerates targets,
replaces prior edits, or grants another starter stack. A new fixture is visible
only in a fresh world; any later deployment proposal must disclose whether it
starts a fresh container-local /app world.

This yard is an explicit artificial test fixture. It does not provide natural
terrain, a complete survival world, vanilla lighting or exact same-seed generation.
Vanilla reference execution, genuine fixtures and terrain/noise/biome/surface/
cave/aquifer/structure/feature/neighbor parity remain unfinished separately.

## Verification gates

Original offline tests exercise the exact assembly's foundation and target cells,
cancel without block mutation, finish without item gain, replay refusal, selected
placement debit and coherent world/player record restoration. These are simulated
payload/model checks. Final Linux full tests, lint, format, release and independent
review must qualify the sealed followup commit before proposing promotion.

Actual client acceptance still needs slow and rapid cursor transfer, split/merge,
close during a movement correction, reopen, digging start/cancel/finish, selected
placement and reconnect conservation. No new merge or deployment is authorized
by the preceding f805 approval.
