# M30 independent placement draft review

Read-only reviewed the parent prototype at `task/m30-draft/placement.rs`, initially outside Git/Cargo pending M29 publication, against `M30_PLACEMENT_REQUIREMENTS.md`, frozen actor/binding/interactions contracts and the original M29 geometry source. No required production correction was found. This records uncompiled source review by this worker; no test, compiler, callback, fixture filesystem scenario, provider, executable or runtime was executed. Parent owns promotion and validation evidence.

After separately verified M29 publication 83e18fcff684a07e2902f9c692fe3ead3dec030c, independently reread promoted `integration/src/placement.rs`, the public resident selection wrapper, eight protocol fixture bodies and the placement contract document. No required correction. The wrapper delegates the same readonly resident adapter and unchanged exact selection; promotion adds no authority or execution evidence.

## Selection and private observations

PlacementIntent separates host-supplied token/revision/delta from copied trusted PlacementPolicy. Proposal fields are private and contain the borrowed immutable catalog, copied policy/intent, existing checkpoint session owner identity, exact actor position, full hit, adjacent target and captured expected state. Public getters expose observations and replacement state without a command extractor or field constructor. Session identity is existing checked process ownership, not authorization or a durable serialized identity.

Proposal selection prechecks actor/target credits, debits actor allowance before live authorization, verifies exact revision, actor-cell residence and delta reach, then performs bounded full selection. A missing hit, inside-origin face None, checked adjacent overflow, target out of reach/unavailable or nonreplaceable state returns a typed refusal. Target allowance is debited only when queried. The host supplies opaque replaceable/replacement states; no air, item cost, actor overlap, support rule, shape occupancy or vanilla placement semantics are inferred.

Delta reach compares unsigned magnitudes against u64 cell cap times 1024, which safely fits u64. Adjacent target reach widens both signed i32 operands before subtraction/abs. Face adjustment uses checked arithmetic on exactly one cell coordinate. M29 center and local-unit conventions are retained. No saturating coordinate, floating fraction or narrow signed absolute value can manufacture a reachable target.

## Revalidation, credits and custody

Action rejects a different session owner before debit. It prechecks actor/action credits and spends actor allowance before live token/revision/availability validation. Exact saved actor position must still match, then target reach is explicitly rechecked. Immutable Actors/Bindings and exclusive resident owner borrowing preserve that synchronous authority through one action; revocation before action is observed, while concurrent interruption is not claimed. Block edits themselves do not advance actor revision. Updated draft uses the shared TICKS_PER_CELL constant and a scoped documented argument-count lint allowance; no new behaviour or authority follows from those source changes.

Full selection reruns the stored original segment against the same borrowed catalog and copied policy, consuming its own bounded readonly credits. Equality of the entire hit catches nearer occlusion, changed anchor state, face, box index or fraction; missing/unmapped/unavailable geometry remains an error. Equality is a current observation, not an ABA history or world epoch proof. A changed selected anchor cannot be accepted solely because the target remains replaceable.

The captured target expected state is never queried again or refreshed during action; it remains the guard in one explicit M27 CAS. A target whose altered empty-shape state leaves selection unchanged therefore yields ordinary CAS conflict, rather than automatic replacement with a new expectation. Full-selection changes may refuse earlier. Only actual changed CAS creates dirty world revisions and seven notices. There is no actor/inventory mutation, automatic drain, load/save, recovery or success notice for a conflict/no-op.

Apply consumes the proposal. Every preaccepted error returns that exact proposal inline in PlacementFailure, while already spent readonly actor/geometry work is not refunded. M27 whole preflight/allocation/session errors preserve effects and action credit, but can follow charged readonly work. Successful M27 dispatch spends action credit and consumes the proposal even for individual conflict/failure results. The original Vec of exactly one SessionCommandResult is returned without allocation after effects. The lifecycle is an accepted-attempt contract, not external permission proof.

## Eight independent prospective fixture bodies

Reviewed protocol fixture source for readonly proposal then explicit accepted placement, unchanged actor inventory/revision and stale dirty-token rejection; revoked/regranted token recovery and fresh capture; independent inventory revision invalidation; changed anchor and nearer occlusion with no target effects; empty mapped target changes yielding preserved-expected CAS conflict; foreign session and zero action credit before debit; unmapped/unloaded/reach/inside/nonreplaceable refusals; and notice-capacity rejection recovering a proposal for explicit retry with additional readonly work.

The literal anchor is two cells beyond the center-origin actor, giving an exact 3/4 entry fraction and target on its negative-X side. Each full selection covers three cells. Proposal plus action spend six selection cells; a rejected full-notice action followed by retry spends nine total while action allowance is charged only for accepted dispatch. Revocation/revision failures spend actor allowance but not later geometry/action allowance. Empty-shape target state changes preserve the selected hit and return CAS conflict expected 0/actual 2 without notices or actor mutation. Source assertions match these semantics. No helper or scenario was executed.

Prospective filesystem roots use a canonical parent, checked process counter, at most 32 exclusive child acquisition attempts and verified owned direct-child cleanup. These authored guards are not observed filesystem evidence. All eight bodies are independent source evidence, not successful test runs.

## Remaining review gates

Compile-only outcomes are separately recorded by the lead; this source review does not manufacture them. Actor-position defense, direct no-hit and adjacent-overflow placement branches and private owner exhaustion remain source-reviewed where not individually exercised by the eight authored bodies. Allocator faults, runtime scheduling, filesystem scenario behaviour and gameplay interoperability remain unproved. M25/M26 mutation/loading authority stays blocked.
