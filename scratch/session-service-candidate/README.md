# Isolated sealed session service candidate

This original standalone package binds actual transport-produced discovery and verification bodies to one private requested-name/signed-hash attempt. Its public custody results are AdmissionBlocked, consuming AuthWorkComplete and bounded SessionProfile; all remain production-admission-blocked. There is no VerifiedIdentity, accepted flag, public receipt constructor, production admission consumer, LoginGate bypass, executable or automatic network operation. Explicit caller polling of the optional HTTP method is required; source publication does not authorize a service/account request.

The default Cargo feature set uses std and the original auth-json-candidate path dependency. Private original mock bodies exist only under cfg(test). They are not an alternate public receipt factory. Feature http adds the original http-candidate as a path dependency. Its 161 exact registry package entries are preserved verbatim in this package's lock; the remaining four entries are original path packages, including the new attempt-budget-candidate. No registry dependency/version was added or re-resolved by the author. M72 changes the HTTP candidate source and path graph; M66/M70 qualification receipts remain pinned to their old bytes. The optional HTTP graph includes its existing OpenSSL dependency and must not be compiled/linked/executed against this worker's unqualified system native library. Default tests invoke no HTTP/native code. Actual HTTP feature type/link/runtime qualification belongs to the separately qualified receiver.

ServiceOwner contains the original ConnectionOwner, with private exclusively borrowed one-shot request custody. Caller name and canonical signed lowercase hex text are REQUEST VALUES ONLY. No native SHA1 computation, public-key/secret association, cryptographic authenticity or service authority follows from accepting their syntax. Name caps are 48 UTF8 bytes/16 UTF16 units; hash shape is canonical zero or nonzero signed lower hex, at most 40 digits plus optional minus. No IP override is supplied. Invalid input or invalid start does not burn an attempt. A successfully created request burns one nonwrapping attempt even when dropped or refused. Generation/reset/attempt nonwrapping rules are delegated unchanged to the M69 ConnectionOwner (whose private MAX fixture is separately validated); this wrapper introduces no new counter or numeric connection identity. The caller must attach the owner to the real connection.

The http-only async obtain_candidate method uses one absolute Instant deadline accepted by ConnectionOwner, at most ten seconds from start. It calls only CandidateTransport::discovery_candidate, holds that UntrustedBody, validates its bytes with the unchanged strict discovery parser, and derives the exact verify destination from THAT parsed body. The private selection cannot be replaced by caller endpoint assertions or validUris fallback. It then calls only verification_candidate with that destination, the same privately copied name/hash, no IP, and the same persistent cancellation object. The transport's fixed HTTPS routes, status/head/body policy and roots remain unchanged. M72 creates one AttemptBudget with the same absolute deadline and persistent cancellation, checks it before client construction, and passes that same budget to both routes. Transport sends and chunk reads are supervised by wakeable cancellation and an absolute Tokio timer; each request also receives only the remaining library timeout. Retained bodies clone the same deadline/cancellation without refreshing them. This source closes the missing deadline-propagation seam; actual wake timing/HTTP behavior remain receiver qualification work. Synchronous work within a poll and detached DNS/NSS are not interrupted.

The wrapper checks its absolute deadline before/after each await and parse. Every held body is rechecked through UntrustedBody::as_bytes, including the discovery body when receiving/parsing verification. The original bound-profile guard checks its own same deadline before and after successful parsing. An internal private stamped wrapper carries the exact generation/attempt/name/hash and endpoint role; staged role/stamp mismatches or duplicates cannot replace retained bodies. The final profile is matched to the same request generation/attempt. Only successful consumption of this one-shot guard can create AdmissionBlocked. Public caller bytes can never supply a service receipt. Private mock stamps test wrong-attempt/name/hash/role rejection without asserting TLS provenance.

The result retains BOTH actual UntrustedBody owners plus the bound-profile owner borrow. Therefore both transport permits remain charged until discard/drop even after cancellation/deadline; at two permits per complete candidate the existing eight-slot transport permits allow at most four simultaneously completed held candidates. Partial/in-flight attempts can consume those slots differently; no global bound on all client calls, resolver work, raw bodies held outside this wrapper or repeated Rust calls is claimed. The wrapper duplicates no response bodies. It owns fixed request-name/hash arrays and otherwise reuses the bounded parser. Neither these logical bounds nor semaphore slots certify resident memory, actual NSS termination, native allocation or a scheduler-independent cancellation or resolver termination guarantee.

Before candidate_uuid or requested_name access the wrapper rechecks both held bodies and absolute deadline, followed by the bound profile's own deadline check. A returned UUID copy or name borrow cannot be retroactively revoked when time expires; no escaped value carries freshness or authentication. AdmissionBlock::QualificationIncomplete is constant, even after expiration. Metadata and redacted Debug convey no acceptance. Consuming discard exports no receipt/provenance bytes. Syntax/schema/cancellation/expiry errors remain refusals; this is not a complete application timing/oracle proof.

Default fixtures are seven private original mock bodies: successful blocked result/two retained leases, syntax failures, wrong stamps, duplicate/order refusal, dropped/cancelled/expired custody, each held body rechecked, and invalid inputs/independent-owner names. Two default compile-fail docs demonstrate private owner/result construction. A third compile-fail doc on the http-only method checks that a live future blocks reconnect; it requires the qualified HTTP-feature compiler and is NOT a locally validated default borrow test. The existing M69 auth package separately tests the underlying request/result borrow conflicts and nonwrapping boundary. Default format/check/Rust no-run linking/Clippy and seven mock bodies/two constructor compile-fail doctests passed in the source worker, recorded in the [M70 handoff](../../docs/M70_AUTH_COMPOSITION_HANDOFF.md). The HTTP feature has no local type/link/runtime qualification.

Remaining admission requirements are explicit: qualified actual HTTP feature graph and authenticated service response provenance; DNS/NSS completion and pre-allocation header resource policy; cooperative cancellation/attempt expiration; remaining Gson property edge cases and downstream ProfileAction handling; M73 now retains bounded known properties/actions without signature verification or action bans, while unknown/malformed/Gson edge cases remain explicit strict refusal policies; native startup/provider/current implicit-rejection/RNG/digest/SPKI/cipher qualification; Login framing/cipher/compression cutovers and actual one-shot identity/admission consumer. This wrapper narrows source custody, while all production admission and authenticated-network gates remain closed.

M72 source validation and finite loopback qualification scope are recorded in [M72 deadline handoff](../../docs/M72_SERVICE_DEADLINE_HANDOFF.md). The unchanged M70 qualification input is not shifted to this revision. Network admission remains closed.

M73 exposes deadline/body-checked profile properties/actions/optional returned-name
and service generation/attempt metadata for the new isolated private composition.
Exact-case returned-name matching, when present, is original policy; missing name
is not service name attestation. These getters accept no evidence constructor,
identity grant or production consumer. Eight default original mocks and two private
constructor doctests pass; the new metadata test retains both leases through cancel
and verifies every getter refuses afterward. The native-http composition derives
its private hash from its own native pair and calls this service privately; arbitrary
strings accepted by this standalone wrapper cannot manufacture that composition's
public diagnostic candidate. See [M73 handoff](../../docs/M73_PRIVATE_ADMISSION_HANDOFF.md).

The actual HTTP path now owns a fresh, nonclone `AuthAttemptTransport`, with the
same fixed HTTPS GET policy and exactly one discovery followed by one verification.
It burns each stage before await. Failure, cancellation, timeout, dropped future or
wrong order cannot mint request completion or reuse that owner. Shared diagnostic
transport remains separate and cannot furnish this completion.

`AdmissionBlocked::release()` consumes both bodies and local permits into opaque
`AuthWorkComplete` (`ReleasedProfile` is an alias). It moves the same sealed
`BoundProfile`, original request stamp, and actual `CompletedAuthRequests` custody;
checks the same auth deadline/cancellation before and after synchronous buffer
cleanup; and exports no copied identity authority. Its supplemental signed hash
allows the native owner to compare this exact request against its retained pair.

Only actual HTTP completion can consume `AuthWorkComplete::into_session` into
`SessionProfile`. Pure mock lifetime variants are refused. The syntax profile and
original cancellation move once into the caller's immutable whole deadline,
declared before the first cipher update and validated by the actual native owner.
No now-plus-play duration is created here. Session profile getters check that same
whole deadline and cancellation; original auth deadline remains immutable audit
metadata. Public admission stays `QualificationIncomplete`.

The approved service-only contract attests these successful owned requests and
local Rust-body/permit cleanup. Default GAI jobs are awaited before connection;
Happy Eyeballs races inline TCP futures over the completed address list; pool-zero
bypasses background connection races. HTTP/1 dispatcher residual remains charged
to the same worker until final qualified kill/reap/empty-domain cleanup. Neither
completion type attests native NSS/global cleanup, dispatcher termination, external
capacity, host resource domains or production readiness. Failed/dropped resolver
work still requires that final domain cleanup and yields no successful transfer.
