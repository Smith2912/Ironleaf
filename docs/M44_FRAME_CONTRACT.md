# M44 pure outbound candidate framing

The explicit play_frame adapter connects candidate payloads to this original
tree's bounded uncompressed frame encoder/decoder. Both directions are pure:
no stream, socket, session, simulation, binding, authentication or phase changes.
Explicit use selects only the pinned candidate packet table; a valid returned
frame supplies no send permission, client acceptance or bootstrap authority.
Compression/encryption are outside this helper.

Decode validates PlayLimits before inspecting framing, including incomplete
input. Incomplete outer frames return None with no acknowledgement; malformed
complete payloads return errors with no acknowledgement. Successful decode
reports only the first frame's consumed bytes; remaining coalesced input stays
caller-owned. Unsupported join-game32 fails closed. ID roles are direction-specific.

Encode first obtains a fully validated bounded payload in a private fallibly
allocated Vec, then uses existing checked frame construction. Payload and final
frame buffers can coexist, each under its independent cap. Frame refusal returns
no partial public output; work already spent on payload construction is not
rolled back or claimed as an aggregate allocator quota. Current chunk encoding
revalidates the private captured outer payload under current limits and preserves
its encoded representation; callers cannot forge a ChunkData. Constructed scalar
payloads use canonical VarInts and fixed big-endian raw float bits.

Three prospective fixture bodies cover literal signed keepalive framing,
fragmentation and coalescing; malformed/unsupported payloads, independent frame
caps and invalid policy before incomplete framing; and outbound/inbound raw-bit
position candidate round trips. Negative teleport IDs retain their signed VarInt
bits because semantic ranges are unproved. Negative zero, NaN payloads, infinities
and all32 flag bits are preserved without executing correction mathematics.
Source literals give CBposition66 body bytes and SBaccept38 for five-byte IDs.
No fixture, assertion, helper, binary or transport runs in this environment.

The M43 palette is independent and never silently substituted for opaque section
bytes. No typed world-to-chunk outer builder, compatible section serialization,
actual registry contents, heightmap/light interpretation, previous-mode sentinel,
login authentication or configuration/play activation follows from these helpers.
