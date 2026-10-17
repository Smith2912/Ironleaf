# Original mutation envelope v0.1

This envelope connects the current foundation crates; it is not a Minecraft
packet or a Java/Bedrock registry mapping. Frame/body/prefix caps are supplied by
the caller. Uncompressed frame ID zero identifies the single internal command.
Payload is exactly five big-endian signed 32-bit fields: x, y, z, expected state,
replacement state. Coordinates accept the complete signed range. State fields
accept 0..=i32::MAX, a deliberate envelope subset of the internal u32 identity
space. Extra payload bytes, negative states and unknown command IDs are errors.

Complete payload validation happens before any simulation call. Partial transport
input changes neither world nor tick. A valid command advances one logical tick;
conflict or world failure is an ordered outcome rather than a protocol error.
This is not whole-batch rollback or authorization logic. Caller supplies a
preloaded world and has responsibility for dimension context, authority, input
queue/receive budgets and event consumption. No socket/server exists.

The compiled vertical test source connects negative-coordinate framing, parsing,
ordered simulation, resident chunk mutation and conflict handling. Another source
case guards malformed/incomplete input against tick changes. These assertions
have not executed and do not establish runtime correctness or game compatibility.

M1 adds enqueue_internal_frame: complete validation precedes bounded queue
insertion, and backpressure leaves queued commands unchanged. Caller advances
the FIFO explicitly against a world. Preflight rejection retains commands; an
accepted simulation step consumes them even when individual commands conflict
or fail. Atomic snapshot restore can initialize the resident world before this
pipeline. This is an original memory-state pipeline, not persistence or networking.

M3 reserves internal frame ID 1 for a structural NBT root, parsed by
decode_internal_nbt_frame. It uses the existing bounded uncompressed frame reader
and requires exactly one root in its payload with caller-selected RootMode and
independent NbtLimits. NamedFile includes its compound root name; UnnamedNetwork
does not. Complete malformed NBT is an error, while incomplete outer framing
returns None. Outer bytes after the first frame remain for the caller; trailing
bytes inside that frame's root are rejected. Output borrows the input. This pure
parse path performs no world, tick or queue mutation and is not a release packet.

M4 adds decode_internal_nbt_view_frame on the same original ID 1. It validates
the complete root before returning typed borrowed views. Text validation is a
separate caller-selected operation, never implied by structural success. Duplicate
compound names remain in physical order; raw-byte first/unique lookup is distinct
from modified UTF-8 unit equality. No additional IDs or Minecraft mappings arise.
