# Original fail-closed login boundary

LoginGate is a pure payload boundary separate from the M11-M14 status candidate.
Construction validates original resource limits. AwaitHello decodes an exact
serverbound payload; malformed/unknown/trailing data and valid unexpected roles
leave phase unchanged. A valid Hello returns a borrowed claimed name and UUID and
advances only to AuthenticationBlocked. These values are untrusted identity claims,
not verified accounts. Debug output redacts them and the gate retains no identity.

Every subsequent receive returns AuthenticationUnavailable before decoding. There
is no authenticated-success, offline-mode, configuration or reset method. Explicit
logical close is terminal and idempotent, with no transport or server-side effects.
Existing candidate/general profile paths still reject login and stay disabled.
Clientbound Finished/compression encoders represent fields only; their presence
does not permit emitting them as an authenticated session or installing security.

No crypto, credential/key generation, HTTP/session request, authentication token,
secret storage, compression switch or transport integration is implemented. Online
security will require separately evidenced identity binding, challenge/key/crypto
choices, service verification, negotiation ordering and reviewed dependencies.
Unsupported stages fail honestly; no offline shortcut is supplied. The original
transition policy is not an observed Java26.3 transition-order claim.

Lead independently authored this boundary and three literal fixture bodies from
the parent's bounded requirements. Other teams independently review it. Validation
is source/compile only: no tests, callbacks, authentication or gameplay execution.
Derived-layout evidence and uncertainty are in M15_LOGIN_EVIDENCE.md; provenance
and prior exposure remain explicit without legal clean-room or compatibility claims.
