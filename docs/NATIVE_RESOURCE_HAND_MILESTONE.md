# Explicit native hand-resource reservation and persistence

The original hand-only resource host can now be assembled explicitly through
`assemble_resource_hand_motion`. No existing launcher, environment variable or
default selects this mode. The caller supplies the original motion/timing and
resource policies; they are not claimed Minecraft26.3 constants.

Fresh assembly first finishes the existing synthetic yard and actual starter
inventory, then captures one ledger over that owned world, inventory and cursor.
The current finite yard has783 material blocks and8 starting items, giving a
material budget of791. It has zero tools and no ground entities. This is an
authored test fixture, not vanilla world generation.

Resume projection borrows the authoritative saved SessionCustody. Missing
resource/motion state, a different profile, tools or ground entities refuse.
Private staging copies retain all inventory roles, cursor, motion and paired
resource state. Both clocks restore from the saved resource tick, never the
fresh template's zero tick. No resume path calls fresh ledger initialization.

Preauthentication reservation and postauthentication projection derive their
mode/profile from the same untouched bootstrap template. The existing sealed
service UUID, membership, saved identity and reserved-output ceiling checks
remain before Play. The ground-only and ordinary motion projection functions
retain their explicit resource refusal; no packet or saved record selects this
mode on its own.

The SessionStore retains independent resource authority from the fresh template
or loaded record. It binds profile and budgets, forbids regressing ledger/loss
counters and clocks, and forbids ground history changes in this hand-only mode.
The existing inventory/cursor ceiling remains a separate no-refill restriction.
Full coherent-record validation still checks world/item/resource equations.

Resource authority distinguishes legacy, hand-only and unsupported resource
states. Unsupported state cannot become an absent resource section during save.
A resource-bound store refuses a legacy template or terminal handback, including
repeated reservations while no decoded resume owner is present. Failed
projection/checkpoint retains custody and the original writer fence. Exact
epoch, namespace, deadline and confirmed file/directory synchronization remain
required; Windows directory durability is still unsupported.

Resource-specific framed transport tests use the original configuration and
loading/correction path, bounded scripted transport, sampled packet splits,
coalesced input, late output faults and actual terminal record construction.
They retain the16-envelope limit and preserve all36 prior transport regressions.
They simulate transport; they do not authenticate an account or prove a real
client session. Native save tests separately exercise model policy and Unix
filesystem barriers. Tools, dropped-item packets, general resource native mode,
qualified target-version physics and actual-client hand-resource acceptance
remain unfinished. The live inventory build remains separate.
