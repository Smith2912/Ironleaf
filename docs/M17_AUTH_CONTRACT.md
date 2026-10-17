# M17 pure authentication provider planning and correlation contract

## Scope and frozen API

`auth_contract.rs` is independently authored from the parent's approved interface
requirements. It declares a future AuthenticationProvider trait with availability,
evidence and verify signatures but supplies no implementation and makes no provider
invocation. There is no HTTP, crypto, credential/key generation, dependency, service
call, timer, socket or login-success integration. LoginGate stays at
AuthenticationBlocked and has no consumer of CheckedProviderClaim.

AuthEvidence has ten individually named EvidenceStatus flags: RSA key/padding,
challenge freshness/binding, digest inputs/formatting, service request schema,
service response/errors, identity binding, transfer/unauthenticated policy, cipher
activation, compression activation and reviewed dependencies. Default marks every
requirement Unverified. Verified means a caller assertion about planning custody,
not tested release applicability, authentic identity or cryptographic proof.
first_unverified uses a fixed reporting order, not protocol execution order.
contract_readiness first reports unavailable, then missing evidence; all asserted
flags yield CallerAssertedContractComplete, never authentication permission.

The provider trait likewise returns assertions. Its verify name is an interface
role, not existing verification behavior. Availability or an all-Verified evidence
record cannot bypass the gate. No callback/provider method is executed during
authoring or source review, and no production caller/implementation is supplied.

## Bounded host seam and original policies

AuthLimits independently caps name UTF-8 bytes, UTF-16 units and opaque context
bytes. Valid bounds are bytes1..48, units1..16 and context1..i32::MAX; name limits
can reduce the M15 Hello candidate maximum. Nonempty name/context are original
admission policy, not demonstrated release/service requirements. Context has no
assigned digest, secret, challenge, credential or service wire format. Only borrowed
data is retained; request construction performs no heap allocation or I/O.

RequestBinding contains manager-local connection slot, nonzero generation and
nonzero attempt. Slot zero is permitted. The caller owns association with the
originating manager and must issue/revoke attempts without unchecked wrap or
reuse. This type neither allocates attempts nor verifies actual slot occupancy.
Public bindings can be forged and identical values in another manager can refer
to another owner. No cryptographic capability or cross-manager identity is claimed.

AuthRequest::new validates limits, binding, bounded nonempty LoginHello name and
context before construction. The UUID remains an untrusted sixteen-byte claim;
no account/name grammar, Unicode normalization or UUID semantics are enforced.
AuthResponse::new validates limits/binding and response shape: Verified requires
one bounded identity, while Unverified/Rejected/Unavailable require no identity.
Response contains no context echo. A response identity validated under broader
limits is rechecked against the originating request's limits during correlation.
The opaque context is not echoed or cryptographically bound by these checks;
matching binding/name/UUID says nothing about challenge, digest or service origin.

validate_response requires exact binding first, then a Verified provider assertion,
then bounded name and exact original name bytes/UUID equality against the request.
Success returns private-field CheckedProviderClaim. It means shape and correlation
only, not authenticated identity, cryptographic verification or release semantics.
Correlation does not consult provider availability or evidence flags; those are
separate planning metadata and neither their presence nor absence changes the
meaning of this shape check.
Current case/canonical-name/online UUID binding rules remain unverified; the strict
comparison is deliberate original policy and may reject legitimate service results.
Duplicate/stale/replay response custody and external cancellation remain the caller's
responsibility; correlation does not consume a request or track attempts.

Errors return without modifying request, response, gate or world state. String unit
count uses checked subtraction after a byte cap; no unbounded traversal or integer
addition is used. All structs store bounded borrowed data/fixed scalars. Debug for
request/checked claim redacts contents; response Debug exposes verdict only. Public
accessors intentionally expose caller-owned data and do not provide logging policy,
secret erasure or privacy guarantees. ProviderFailure is a fixed enum with no
credential/service diagnostic text.

Borrowed type limits bound admitted field lengths, not provider memory, I/O work,
wall time, callback cost, retries or concurrent verification. A future provider
and its caller must independently enforce those limits. Even availability/evidence
trait methods are declaration-only and never invoked by current production.

## Evidence custody and remaining security requirements

No new public source was necessary for this original interface; none was fetched.
The parent's discovery/historical handoff dated2026-10-11 is retained in
[M15_LOGIN_EVIDENCE.md](M15_LOGIN_EVIDENCE.md) and
[PACKET_EVIDENCE_LEDGER.md](PACKET_EVIDENCE_LEDGER.md). The first-party
[client discovery metadata](https://discovery.minecraftservices.com/minecraft/client)
declares session.verify and session.join endpoint locations only, per the parent;
this worker has not retrieved it or called either endpoint. It does not establish
methods, schemas, error behavior, identity binding or access authorization.

The parent's [historical Protocol Encryption revision13871](https://c4k3.github.io/wiki.vg/Protocol_Encryption.html)
and [historical 1.12.2 Login](https://c4k3.github.io/wiki.vg/Protocol.html#Login)
relay support historical design questions, not modern26.3 auth choices. Parent
OracleBigInteger/RFC8017 guidance is general and lacks exact supplied locators here.
All ten modern requirement flags default Unverified. Current RSA/key/challenge,
digest/service identity, transfer/false-auth modes, security dependencies and
partial-write cipher/compression switch rules remain unresolved; no historical
agreement or generated-layout repository license resolves them.

Any future real provider requires separately authorized service/credential/privacy
scope, bounded request/response/deadline/concurrency/retry policy, reviewed crypto
and service dependencies with license/security evidence, exact identity/challenge
binding, explicit error disposition and verified release transition timing. Neither
this trait nor source/compile evidence establishes those conditions. The pure seam
is meaningful request/correlation structure for future integration, not an empty
success marker and not an authentication implementation.

## Review and validation status

Protocol team authored this source/document; lead owns module wiring and independent
fixture source/compile checks. World and simulation independently read the frozen
source and found no required correction; lead also reviewed the source. No tests,
provider/callback execution, crypto, authentication, runtime, imports or installs
were performed by this worker. The lead's four authored bodies in
`crates/ironleaf-java/tests/auth_contract.rs` and public module export were read
independently, with no required correction. Fixtures cover each evidence flag,
availability precedence, independent request limits/bindings, response shape and
correlation/mismatch ordering, original case-sensitive equality, broader response
versus narrower request caps, redacted request/checked output, and a connected
all-asserted result that leaves LoginGate AuthenticationBlocked. They declare no
provider implementation or callback invocation. Source fixtures are not proof of
authentication, external binding, privacy, replay protection or execution behavior;
compile validation belongs separately to the lead. M16 is published separately;
this work must
not alter or extend its world-generation scope. Authored work is GPL-3.0-only;
prior exposure is in PROVENANCE.md without a legal clean-room claim.
