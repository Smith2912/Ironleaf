# M41 pure candidate frame boundary

The explicit clientbound configuration frame helper combines reviewed
uncompressed first-frame framing with M39 simple and M41 nested payload codecs.
It routes only the supplied CB07/08/09/0e/10 IDs to the nested subset, and other
IDs to M39's typed subset/unsupported result. Both configured policies validate
before incomplete input or family selection. Complete malformed payloads return
errors, incomplete transport returns None, and only a complete valid first frame
returns its consumption count. Coalesced trailing input remains caller-owned.

This pure helper owns no stream reader, session, authentication, transport,
registry install or world. Reader/owner failure is transactional by construction:
it cannot acknowledge consumption or publish a partial packet on error. A parsed
Finish is merely a value, never a phase-switch instruction or bootstrap proof.
No profile resolver, LoginGate, Session or driver calls the helper implicitly.

Three prospective literal fixture bodies cover every truncated prefix of a
CB08 optional UUID frame, first-only coalesced input, M39 Finish/keepalive values,
complete malformed nested input, unknown/disputed IDs and policy validation
before incomplete/other-family input. They compile/link only; no frame helper,
fixture, stream/phase, socket or runtime is executed. Candidate source evidence
does not establish Java26.3 conformance or in-game acceptance.
