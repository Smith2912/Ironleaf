# Independent early Play Chat Session Update review

Reviewed `fix/early-play-notification-20261018` against base
`6204e1f47f64265c69729c0d851ec5d6e593697f` on 2026-10-18. A separate reviewer
agent reviewed the new codec and fixtures, module registration, driver handler
and regression changes, implementation document and provenance append. No
blocking finding was identified in the reviewed source or documentation.

## Protocol evidence

Independent queries verified the existing official outer and nested archive
hashes recorded in the implementation document before inspection. Constant-pool
order was initially treated only as corroboration. A subsequent narrow query at
instruction boundaries verified the serverbound registration routine's sequential
packet-type, stream-codec and addPacket bindings: Chat Session Update is index 10,
followed by Chunk Batch Received at index 11.

The finite serialization wiring confirms UUIDUtil.STREAM_CODEC delegates to a
UUID reader using two fixed longs (16 bytes). INSTANT maps the LONG codec, whose
decoder reads one fixed long (8 bytes). PUBLIC_KEY is wired from byteArray(512);
ProfilePublicKey.Data combines INSTANT, PUBLIC_KEY and byteArray(4096). Named
packet/data metadata establishes their composition. This was a narrow static
registration/format/constant query, with no class execution, full implementation
translation or reference implementation imported into product code.

Reviewer evidence remains outside the product tree:
`/workspace/IRONLEAF_EARLY_PLAY_CHAT_SESSION_REVIEW_FACTS.json` and
`/workspace/IRONLEAF_EARLY_PLAY_SERIALIZATION_REVIEW.json`. These record exact
class hashes and finite metadata facts. The 834-byte original fixture is a size
match, not an observation of the live UUID, expiry, key or signature bytes.

## Source, bounds and trust review

The new API returns only unit success/failure and allocates nothing. It borrows
the input while checking fixed-width fields, canonical nonnegative VarInt array
lengths, local nonempty minimums, field bounds, complete fields and exact EOF.
No key/session data is returned, retained, logged or imported into a crypto
provider. Empty-field and canonicality refusal are correctly documented as
stricter authored policies rather than verified vanilla minimums.

Success establishes only the selected structural framing policy. Opaque key and
signature bytes are deliberately not checked for DER/RSA validity, authenticity,
expiry, account/session association or secure-chat authority. The synthetic
non-key fixtures reinforce this distinction. The implementation document and
provenance appendix state this limitation accurately.

Only packet 0x0a takes this new nonprogressing path. Unknown packet IDs retain
their existing refusal policy. Before loading, the notification cannot set
loaded/batch/ready, acknowledge a teleport, advance gameplay or grant identity.
After Play begins, it spends the original envelope/native-hook charge before
validation, including malformed payloads. The 17th notification still fails at
the original 16-envelope cap. Configuration/coalesced-input restrictions remain.

The 512-byte key and 4096-byte signature field caps are subordinate to the total
4095-byte payload cap and existing 4096-byte framed body cap. In particular, a
4096-byte signature cannot fit and is not admitted by its field maximum. No IO,
frame, poll, work, deadline, native quota, authentication or cleanup limit was
raised. Error output uses the fixed chat-session-malformed category and exposes
no raw notification fields.

## Independent verification

Ran the following original offline tests with locked dependencies and one build
job, using the installed Rust toolchain:

```text
cargo test --offline --locked -j 1 -p ironleaf-java --test play_chat_session -p ironleaf-host --test diagnostic_connection
```

All 37 tests passed: 33 connection tests (6.61 seconds) and four codec tests.
The tests cover every truncated prefix, invalid/noncanonical/negative lengths,
local empty-field refusal, oversized fields, trailing bytes and the exact total
cap. Critical frame/field splits of the 834-byte fixture preserve pending loading
and teleport state; subsequent loading controls, teleport ACK and movement work.
Malformed notifications close once without loading progress. Post-ready
notifications retain the original envelope refusal. Existing unknown-packet and
configuration/custody regressions also passed.

No game/reference/native-helper execution, account/network request, merge, push
or deployment occurred in this review. Root workspace, Railway-feature, Clippy
and historical-baseline regression results are separate evidence.

## Reviewed SHA256 values

| File | SHA256 |
| --- | --- |
| crates/ironleaf-java/src/play_chat_session.rs | 825aaa339b07cc6229640db663aff6de0bcd083a03a7e44c194932841e54dc53 |
| crates/ironleaf-java/tests/play_chat_session.rs | d3fc839cdf84973b42dbd2312ba298ae4c4c9f386795cd398729edccdadc6fd1 |
| crates/ironleaf-java/src/lib.rs | 757e4addabd0e31c5574ba560fe808a877c9981a5f2c5966d35a7af5799d6ba6 |
| crates/ironleaf-host/src/diagnostic_connection.rs | ea29d003fe52d1c78c4403539131b6bb2f3c1485bf10bcd41ce2be5266471e0a |
| crates/ironleaf-host/tests/diagnostic_connection.rs | c0cc839e0b1c8c15c4c356b03bae69718259f8fe12d1753338c67546e698ad18 |
| docs/EARLY_PLAY_CHAT_SESSION.md | 0e9ae7b5f1f0b385ae9c9fe6277b94bc2cb0aaef8974772dcc7b2d944e8db1ed |
| docs/PROVENANCE.md | 3a850d72843184153f9989e4d0404a372a0a812629fda731989ce02eb9a7b1d9 |

## Remaining gate

The supplied live diagnostic identifies the previous unsupported early 0x0a
rejection after configuration ACK. This repair's offline evidence does not prove
the actual opaque notification would pass structural validation, nor that a
later packet, finite budget or unsupported gameplay requirement will not stop
the connection. A fresh authorized client run must establish further loading,
world visibility and supported gameplay. No successful spawn, secure-chat
implementation, clean-room clearance or merge/deployment authority is claimed.
