# M15 original bounded login codec and gate review

## Scope

Independent read-only review covers codec representation, bounds and error-state
custody plus the separate fail-closed LoginGate. Evidence and unresolved security
contracts are in [M15_LOGIN_EVIDENCE.md](M15_LOGIN_EVIDENCE.md). This worker makes
no production edit and performs no test/compiler/callback/runtime, socket/service
operation, dependency install or new schema/implementation retrieval.

## Required contract

Borrowed fields must have independent string/byte/array limits, checked lengths
and exact consumption. Decode failure or incomplete input must not commit reader
or gate state. Encoding must preflight complete length/capacity and fallible
allocation before exposing output or transition. Directional IDs/layouts need
the finite parent evidence, not historical inference. Identity parsing is not
authentication, and a Finished builder must not grant gate progression.

General/status login rejection remains unchanged. The pure gate accepts only its
initial validated Hello and then enters the AuthenticationBlocked phase; there is no host
override marking authentication complete. Transfer, crypto, compression,
configuration/play and session-service validation remain absent.

## Source and fixture review

Read-only review covered lead `login_gate.rs`, its three literal fixture bodies
and [M15_LOGIN_GATE.md](M15_LOGIN_GATE.md). No gate source blocker was found.
Read-only codec review also covered frozen `login.rs`, public module exports and
all eleven independent codec fixture bodies in `tests/login.rs`. No source blocker
or required fixture correction was found. The final gate fixture error-reporting
change was reread and preserves assertions. Compile evidence belongs separately
to the lead. No executed-conformance claim is implied.

The production codec contract in [M15_LOGIN_CODECS.md](M15_LOGIN_CODECS.md) was
also read and matches the representation/resource scope. Final rustfmt and the
scoped large-enum lint allowance preserve the fixed inline property design;
portable serialization sizes do not follow from native Rust layout diagnostics.

The gate validates limits before construction and has private phase/limit fields.
Initial receive decodes an exact serverbound payload before requiring Hello and
committing AwaitHello to AuthenticationBlocked. Unknown/malformed/trailing or
valid non-Hello payloads preserve initial phase. Once blocked, rejection precedes
payload decoding, so another Hello, Key or Acknowledged cannot advance it. Logical
close is terminal/idempotent. There is no host authentication-success, reset,
offline shortcut or Finished transition method.

Returned name is borrowed and UUID is a copied sixteen-byte identity claim; the
gate retains neither identity nor a secret. LoginHello Debug redacts its claim.
That scope does not certify all codec payloads/caller logs are redacted. The three
literal bodies cover the blocked claim transition, malformed and valid unexpected
initial traffic preserving phase, redacted event output and terminal close/invalid
constructor. They were read, not executed. No transport handoff or authentication
service permission follows from the successful parsing result.

## Codec representation and bounds

All eleven directional roles match the finite relay, with pure payload APIs
accepting a separate ID and emitting no ID/outer frame prefix. Decode validates
limits and total payload bytes first, uses a local borrowed Reader, then requires
exact consumption. Incomplete/negative/unknown/trailing/limit/UTF-8 errors return
without exposing partially decoded data or mutating caller state. Rest fields
consume the complete remainder only when present; absent optionals reject a
trailing remainder. Nonzero Boolean inputs normalize to canonical zero/one on
encode, so value roundtrip is separate from byte-lossless reencoding.

Strings enforce byte and UTF-16 unit caps independently. Identifier and JSON
fields are bounded valid UTF-8 text without namespace/path, JSON grammar or text
component validation; Hello names are not account/name-policy validation. Signed
transaction/threshold VarInts are represented, not acted on. UUID preserves the
sixteen-byte layout; no identity/authentication meaning is inferred. There is no
alternate Key response, imposed 512 key cap or guessed crypto length.

Properties owns a private fixed sixteen-slot array of borrowed fields, preserving
order with bounded access. Construction checks count; field strings are checked
when encoding. Finished decode checks the count before iterating and requires
the final sixteen-byte session UUID. No heap allocation occurs during decode.
Cookie arrays use `min(operator_array_cap, 5120)`; array/rest caps remain separate
from whole-payload admission. Zero array/rest caps still permit empty values.

Encoding first renders a checked length/count pass with every field and payload
cap, then fallibly reserves the actual payload size before a deterministic fill
over immutable borrowed values. Only complete output returns. Checked addition
and i32 length conversion prevent overflow; the unit-byte multiplier uses fixed
known constants, not caller-sized unchecked values. Custom Debug for both packet
enums and Property omits payload/identity/secret fields; Properties reveals only
count. Public fields/accessors and caller logging remain external custody.

The eleven codec bodies cover eleven literal layouts and signed VarInts, mandatory
session UUID, Boolean normalization, truncated fixed payloads/trailing/unknown
IDs, independent arrays and cookie5120 boundaries, string unit/byte/invalid-UTF8
edges, fixed properties/count/order, optional/rest behavior, invalid/exact/short
payload policies, the separate large disconnect string cap and independently
assembled wide name/Identifier/property value/signature exact/over limits. Literal values
and a shared original VarInt primitive provide source fixtures, not an external
capture or implementation oracle. Allocation failure and every maximum field
combination are not executed/proven by these sources. Gate/source compile is not
authenticated login, compression/security installation or client acceptance.
