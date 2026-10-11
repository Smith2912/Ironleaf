# M50 world-team correlation review

Read the entire final `crates/ironleaf-java/src/correlation.rs`, the entire
affected `delivery.rs`, all twelve prospective fixture bodies and complete
helpers initially in `../m50-draft/correlation.rs` and finally promoted at
`crates/ironleaf-java/tests/correlation.rs`, and `M50_CONTRACT.md`. No remaining
correction was found after the one-time claim repair below. No compiler, helper,
assertion, callback, transport, filesystem scenario, crypto provider or runtime
was executed by this reviewer. No external implementation or game data was read.

Initial review identified that another correlator could be constructed for the
same delivery generation and reset its signed-ID history. Final construction
uses a mutable DeliveryOwner claim that checks Closed before AlreadyBound, sets
one private permanent flag and returns its opaque generation. No release, Drop
reset or public bypass exists. Constructing a second correlator, including after
the first is lexically dropped, is refused. No allocation or fallible action
follows successful claim installation. Other delivery admission, progress,
acknowledgement and cleanup behavior remains unchanged; fresh delivery owners
receive different checked process identities. Host association with an actual
connection remains the caller's responsibility, not network authentication.

Two fixed records and two per-kind signed highwater values bound correlation
state. Checked deadline, clock, occupancy and strictly increasing IDs precede
frame construction and delivery admission. Failed encoding/admission preserves
the record, highwater and clock. Successful admission installs those inline
fields only after the delivery owner accepts its privately constructed frame.
No returned error or allocation follows that live installation.

Synchronization stages both records and never equates removed tokens with
delivery: stale queued/partial progress returns MissingEvidence with neither
record nor clock committed. Completion requires the same open generation, exact
private stored token, original length and allocation capacity, a not-yet-terminal
record before its deadline, and removed membership in that owner. Merely
fabricating matching metadata while a row is queued or partial yields
ReceiptPending. Public receipts remain trusted host reports, not peer proof or
unforgeable completion capabilities.

Echo acceptance requires exact current kind/ID and FullyWritten before the
deadline. Response position/rotation bits are deliberately ignored; no actor or
world mutation, correction arithmetic, authentication or authority follows.
Cancellation disables eligibility without deleting queued bytes; their eventual
receipt cannot restore eligibility. Close aborts only the bound owner and marks
active records closed, preserving already terminal states. A closed-owner sync
likewise invalidates active records. At the exact deadline, acceptance/completion
refuse without changing status; explicit expire records expiration. Ticks are
monotonic caller values, not measured elapsed time. Errors do not advance clock.

All twelve bodies and helpers were read: permanent/closed claim construction;
literal signed keepalive and partial/missing/whole evidence; receipt metadata,
foreign and unknown tokens; independent teleport raw bits; signed ordering,
occupied/cancelled byte retention and maximum teleport ID; clock/timeout/overflow
and exact-deadline behavior; admission failure preserving IDs; atomic two-record
sync; foreign close and owner closure; scheduler partial-to-whole handoff; and
later fault/cancellation/fresh-generation refusal. Their scripts were never
invoked. The preceding M49 full-source review also covered all 26 affected old
and new delivery/scheduler fixture bodies; M50's claim seam introduces no change
to those ownership operations.

Also read the complete parent `AUTH_ADAPTER_FEASIBILITY.md` against its supplied
finite public-documentation and local-metadata relay. No correction was required:
located native helpers are not qualified builds, cache presence is not resolved
dependency readiness, checked conventional locations are not machine-wide absence,
and implicit rejection is not proof of whole-application timing safety. The
assessment is conditional, with no manifest, install, linkage, endpoint call or
authentication activation. A future adapter must bound accepted key/DER/modulus
inputs and separately account native-provider allocation/blocking limitations.
This reviewer performed no external checks or native/crypto operations and does
not independently attest those dependency versions or providers.

Parent owns promotion, compile/link/lint evidence and publication. Correlation
closes a local receipt/echo lifecycle gap only. Authentication, configuration/play
activation, executable bootstrap, registry association, meaningful wire sections
and runtime interoperability remain outside this milestone.

Final followup reread the entire formatted correlation and delivery sources,
all twelve promoted correlation bodies/helpers, and all eighteen affected
existing bodies/helpers in `delivery_tests.rs` (eight), `delivery_chunk_tests.rs`
(two) and `delivery_receipts.rs` (eight). No remaining correction was found.
The permanent claim does not alter frame ownership, partial acknowledgement,
receipt preflight or terminal cleanup. Parent reports passed compile-only gates;
this reviewer did not invoke them or independently attest the rebuilt artifact.

Also reviewed current M50 integration, contract, README, developer status,
connection roadmap, remaining-capability map, relevant provenance/contract
updates and PLAYABLE_SLICE_CRITICAL_PATH.md. The historical M46 next-work
sentence now distinguishes delivered M47-M50 work from current playable gates.
The native DER/modulus and resource-cost caveat accurately separates finite
Rust inputs from native allocation and operation-time limits. No unsupported
playable date, authentication activation or runtime acceptance claim was found.

The narrow world/storage source audit confirms existing resident snapshots,
bounded projection, original lighting and ordered per-record checkpoints are
useful foundations. M16 terrain is random-column, so a tiny flat scene still
needs an explicit original fixed-fill snapshot initializer; it must not be
assumed to follow from that generator. Actor records contain no authenticated
UUID association. Coordinated checkpoints stop after a failure, can leave
earlier records visible, and Windows DirectoryUnconfirmed retains dirty custody.
Clean restart therefore needs an explicit uncertain-save/load policy or stronger
verified durability capability; visible receipts alone cannot establish it.
These are next-slice gates, not defects in the current declared contracts.

Authentication/dependency and lawful bootstrap/registry/section facts can be
researched in parallel with fixed scene construction, fractional action mapping
and identity/persistence association design. Phase activation and user-run
join/visibility/place-break/reconnect/restart acceptance depend on those gates.
Full vanilla terrain, broad entities, Bedrock, mod API and crash recovery can be
deferred for this small acceptance slice. Unknown external facts and runtime
acceptance durations preclude an evidence-backed completion date.
