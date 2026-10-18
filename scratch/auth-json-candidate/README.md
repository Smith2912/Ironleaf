# Isolated original auth JSON/profile candidate: M73

Std-only bounded parser and exclusively borrowed connection custody. No output
attests TLS/service authenticity, crypto, socket attachment or player admission.
Production LoginGate remains closed. No reference implementation was copied.
Parent facts and their bounded scope are preserved in
[M70/Authlib relay](../../docs/M72_PINNED_M70_QUALIFICATION_RELAY.md).

Discovery matches the Oct18 first-party metadata shape: outer environment/product
and all five endpoint families remain mandatory; nested discovery.product is
optional legacy metadata and must match if present. Endpoint descriptors require
uri, validUris, or both, with strict types and no unknown keys. Select only
prod/minecraft and the exact fixed HTTPS session.verify.uri; validUris never
substitutes for verify.uri or grants fallback authority. Duplicate decoded keys,
wrong product/environment/destination, malformed/unknown/missing family data and
all existing JSON bounds remain fail-closed. The captured public metadata fixture
and negative regressions are in tests/discovery_current.rs and tests/fixtures/.

M73 profiles require id/properties/profileActions and permit optional name metadata.
UUID accepts exact lowercase compact32 hex or canonical36 with conventional hyphens;
no version/variant validity or general Gson coercion compatibility is asserted.
Null properties or empty object/array mean empty. Object properties map names to
arrays of string values, producing unsigned entries; array properties contain
name/value/optional string signature. Ordered repeated property names are retained,
no textures-specific filter or cryptographic signature validation exists. Actions
are records with known FORCED_NAME_CHANGE/USING_BANNED_SKIN types, retained in order
including duplicates. They cause no action-specific refusal, warning or mutation.

Original strict deviations: unknown members/types, nonobject property-array values,
explicit null signatures, nonstring/coerced values, unknown/missing action type,
missing mandatory fields and duplicate decoded JSON keys refuse. This is stricter
than relayed skipping/ignoring behavior; Gson null/error/unknown-enum semantics are
unverified. At most16 properties/actions; names64UTF16 units/256UTF8 bytes,
values4096UTF8 bytes, signatures1024UTF16 units/4096UTF8 bytes. Value/collectiveJSON
caps are deliberately smaller than the relayed32767 wire value limit. Optional
returned name must be nonempty and fit16UTF16 units/48UTF8 bytes. Binding additionally
requires exact-case equality when name is present; this is original policy, not
an observed Authlib name-matching rule. Missing name supplies no fallback or
returned-name attestation; requested name remains a distinct private request value.

JSON input64KiB/depth16/tokens512/decoded8KiB/string4096 and duplicate-comparison
credit1MiB remain unchanged, with fallible arenas and no partial output. Profile
semantics are completely preflighted before fallibly reserving/copying ordered
properties/actions/name. Logical output string storage is bounded by decoded8KiB
plus at most16*256 repeated object-name bytes and conservative48name bytes; vectors
are capped16. These are not allocator/RSS/CPU-instruction or erasure guarantees.
Debug redacts document/profile/property/owner content.

ConnectionOwner still has private physical Rust identity, checked nonwrapping
counter, exclusive Request, borrowed BoundProfile and Rc thread confinement. Each
successful start burns its attempt even on error/drop; invalid start leaves state
unchanged. Fresh next-numbered attempts after dropped custody are allowed in the
same generation; reconnect increments generation/reset attempt only with no live
borrow. Finish and data getters check one absolute future<=10s deadline; property,
action and returned-name getters also recheck. Names/UUIDs/properties/signatures,
actions and counter copies never carry continuing freshness/authentication.

M73 default validation passed16 runtime bodies and2 E0499 borrow doctests, format,
locked offline all-target check/Rust no-run link/Clippy. New bodies cover both
property forms/duplicates/signatures, known actions, caps/refusals, compact UUID and
optional exact-name policy; private expiry fixture checks all new getters. No HTTP,
native or reference operation ran. Older M69/M70 receipts keep their exact old
parser scope; see the new [M73 handoff](../../docs/M73_PRIVATE_ADMISSION_HANDOFF.md).

M80 adds consuming BoundProfile::into_session -> SessionBoundProfile, preserving
the private connection borrow and moving the existing ParsedProfile. Transfer
checks original auth freshness; session getters use the supplied absolute whole
expiry, with original auth expiry retained as audit metadata. This syntactic
primitive supplies no HTTP/cleanup/admission authority. The actual sealed wrapper
consumes AuthWorkComplete and takes its deadline only from the preinstalled cipher
plan. Three new unit and three compile-fail fixtures cover deadline/owner custody,
forging and replay. [M80 source handoff](../../docs/M80_BOUNDED_SESSION_SOURCE_HANDOFF.md).
