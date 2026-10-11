# M41 nested candidate source review

This worker independently read all production in
`crates/ironleaf-java/src/configuration_nested.rs` and
`crates/ironleaf-java/src/configuration_frame.rs`, and the entire helpers and three
frame bodies in `crates/ironleaf-java/tests/configuration_frame.rs`, plus all ten
complete nested bodies/helpers in
`crates/ironleaf-java/tests/configuration_nested.rs`. No required correction was
found. This records source review only: no compiler, helper,
fixture, assertion, callback, filesystem scenario, provider, network or runtime
was executed.

The finite parent relay is read as derived-reference candidate facts, not valid
registry data, component schema, bootstrap permission or authenticated identity.
Registry/tag iteration preserves raw order and duplicates without interpreting
numeric IDs. URLs, hashes, resource-pack requirements and prompt structures are
not fetched or trusted. Unnamed NBT structural validation and compatible modified
UTF-8 acceptance preserve source bytes without asserting a typed component or
registry meaning. Unsupplied/disputed roles remain unsupported. No session,
login, configuration phase or transport state progresses on parsing.

Decode bounds the supplied payload and shares aggregate entries, text bytes,
NBT bytes/nodes and logical work through the complete scan. Counts are rejected
before traversal; private validated immutable views retain only exact sub-slices.
NBT work is charged conservatively from the bounded parse window and depth
before the first structural parse. Full structure validation precedes typed
recursive text/name traversal under the hard64-depth limit. Names/strings are
validated under the explicit DataInputCompatible policy; repeated public view
inspection is separate caller work, not a global cumulative quota.

Encoder rendering reads private captured bytes with the **current** Sink budget,
rather than invoking view iterators with their old captured validation policy.
Current text/count/NBT/work limits therefore apply before current traversal.
Count-pass and fill-pass share one remaining logical work account: after counting,
the encoder proves the identical immutable second pass fits before allocation,
then carries the remainder into filling. Per-payload structural/text/count limits
remain checked in both passes. Fallible exact output reservation precedes output
writes, and no partial output escapes on error. Allocator overhead, repeated
external calls, physical CPU time and catastrophic OOM recovery are not claimed.

The explicit frame decoder validates both simple and nested policies before even
incomplete/other-family frames. Only the first complete uncompressed frame is
borrowed; exact payload parsing must succeed before a consumed count is returned.
The three frame fixtures cover every prefix of the19-byte CB08 body/presence/UUID
envelope, coalesced first-only custody followed by a parsed empty Finish value,
trailing/disputed/incomplete/empty-frame refusal, both-policy rejection before
parsing, and signed big-endian keepalive minimum. A successful consumed count is
parsing acknowledgement, never a send permission, phase acceptance or actor grant.

The world connection remains separate: M42 uses only explicit caller-declared
opaque mappings and resident reads. Neither candidate registry/tag framing nor
projection validates actual game registry membership or enables a chunk packet.
Only original repository source, local policy and finite parent facts were read;
no game archive, external implementation, generated data or oracle was imported.

All ten nested source bodies cover Boolean registry presence independently of
TAG_End, exact borrowed NBT bytes and duplicate entry order; aggregate roots,
nodes, bytes and text across a packet; aggregate group/tag/ID counts retaining
signed numeric bits and duplicate names; removal presence/UUID independently of
scope semantics; addition canonical outer Booleans with a borrowed structural
prompt; modified UTF-8 compound names/strings, compatible raw zero and unpaired
surrogate units without normalization;32-report count and independent key/value
UTF-16 caps using explicit supplementary escapes; exact shared work boundaries;
all truncated registry/tag prefixes and invalid policies/unknown families; and
root depth/string/hash bounds. No valid registry or component meaning is asserted.

Manual work derivation agrees with the literals: registry rendering consumes
three text bytes plus two entry units and a two-byte root window times
depth8+3, totaling27 units. Decode27 succeeds/26 refuses; complete two-pass
encoding54 succeeds/53 refuses before output allocation. Tag rendering consumes
one group, two tags and three IDs plus three text bytes, totaling nine per pass;
encoding18 succeeds/17 refuses. These are inspected authored expectations,
not measured results. Current-policy readers and one two-pass remaining account
are exercised by encoding previously validated views under tighter limits.
