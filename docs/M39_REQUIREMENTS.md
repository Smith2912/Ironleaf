# M39 bounded pure configuration subset

Implement only the finite parent-provided reference-candidate payload table in
M39_CONFIGURATION_EVIDENCE: nine serverbound and thirteen clientbound roles.
CB02 component disconnect explicitly fails UnsupportedComponent; disputed and
unsupplied IDs fail UnknownPacketId. Packet payload helpers exclude ID/framing.
No LoginGate, target resolver, session phase or transport uses them implicitly.

ConfigurationLimits independently bounds full payload, custom remaining bytes,
cookie bytes and list count. Payload is 1..i32MAX; rest/cookie caps cannot exceed
payload; cookie cap cannot exceed5120; list cap cannot exceed256. Zero field caps
are allowed. Identifiers uses hard256 entries; KnownPacks hard64 entries (original
CB policy). Count admission precedes traversal. Each string has independent byte
and UTF-16 caps; settings enum domains and resource-result status are checked.
Signed view distance, model bit byte and big-endian numeric fields preserve bits.
Port and Identifier grammar receive no inferred semantic/trust validation.

Decode borrows immutable payload, consumes it exactly and allocates no heap.
Identifiers/KnownPacks retain private validated encoded entry sub-slices; callers
can construct only through complete validation. Iteration re-reads the validated
immutable fields, preserving order and duplicates without normalization. No raw
unsupported payload passthrough or user-created unvalidated descriptor is offered.

Encoding first validates/counts complete payload and all fields before fallible
exact Vec reservation. The second pass renders the same immutable values into
reserved capacity. Boolean writes are canonical; list/string lengths canonical.
No output vector escapes on error. Errors mutate no session/owner state; no
allocation or catastrophic OOM recovery proof is claimed.

Ten independent prospective fixture bodies use literal ordered bytes, signed
extremes, Boolean normalization, enums, optionals/empty cookies,5120 boundaries,
rest borrowing/caps, duplicate list order/hard limits, known-pack tuples/64,
UUID/status values, wide text/UTF-16 and complete truncation/cap failures. This
team executes no fixture/helper/compiler/runtime/network/provider/authentication.
