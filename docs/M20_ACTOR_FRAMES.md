# Original frame admission into actor intent

The original internal envelope ID2 carries only the thirteen-byte M20 operation
payload. It is never advertised as a Minecraft packet number, Java release format,
or authenticated command. Existing internal ID0 block/ID1 NBT envelopes are distinct.

`enqueue_internal_actor_intent_frame` receives the caller-selected private
ActorHandle and expected revision as separate host arguments. Neither is decoded
from input. The host must establish identity and permission before calling this
seam; possession of a process-local handle does not prove either. This library
provides no host authentication, authorization decision or socket input path.

One bounded uncompressed frame is decoded, its original envelope ID is checked,
and its payload is parsed exactly before queue admission. Incomplete input returns
None without effects. Unknown envelope, malformed operation or full queue returns
an error without consumption acknowledgement. Prior pending intent is preserved.
Success acknowledges only the admitted frame's bytes, even when more frames follow.
Input ownership and receive-buffer bounds remain the caller's responsibility.

Admission acknowledges pending intent, not successful actor mutation. A stale
handle/revision can enter the queue and fail during dispatch. Dispatch whole-work
rejection retains that queue entry even though earlier transport admission was
acknowledged. An accepted individual failure consumes it with an explicit result.
No reply packet, correlation/sequence wire field, retry or deduplication rule is
invented. The trusted caller must associate results with the appropriate source.

Two independent root-authored fixture bodies cover the literal fifteen-byte
envelope, one-frame acknowledgement from coalesced input, explicit different host
bindings for identical payloads, incomplete/unknown/empty/trailing payload rejection
and full-queue preservation. They are compiled source only and never executed.
Original format and collision policies establish no release interoperability.
No dependencies, game data, credentials, authentication or runtime are introduced.
