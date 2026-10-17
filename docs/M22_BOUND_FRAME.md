# M22 host-bound original frame admission

The exact original ID2 operation frame is unchanged. BindingToken and expected
actor revision are separate trusted host arguments. Neither is decoded from
the payload; printed identifiers, player names, UUID-shaped values and byte
fields never establish authority. The host must make its permission decision
before granting a binding and keep the private token under its own custody.

Admission acknowledges one validated frame only after bounded queue admission.
Incomplete, malformed, unknown and full-queue input gives no consumption receipt.
Admission does not resolve authority or mutate actors. Each dispatch resolves
the token again against the live registry and actor owner, so revocation also
invalidates intent already admitted. Results still require host-owned correlation;
there is no invented release reply, authentication or reconnect protocol.

Two prospective pure frame scenarios compile only. No runtime result, socket,
account credential, permission integration or actual online authentication is
provided. LoginGate stays AuthenticationBlocked. M20's direct actor-handle queue
remains an internal trusted caller interface without this revocation registry;
it must not be treated as the connected-player path.
