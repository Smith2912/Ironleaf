# M64 finite Authlib facts and original admission contract

Parent relay from static inspection of bundled com.mojang:authlib:10.0.77,
152645 bytes, SHA256 521672866582633a412c82171d3cfa416ecaccdf05a43baf809c16f9aec07068.
Outer server SHA256 d052f14d7a173734fba553711e5b570162e2f2a313267ee31a21b975a679be64.
Eight classes, 221488 total inspected bytes within the parent's eight-class/1MiB
budget. Parent reports owned extracted JAR/disassemblies removed. This source
writer receives facts, copies no library bodies/artifacts and performs no service,
target-library or native execution. Prior exposure remains documented; no legal
clean-room guarantee follows.

## Established behavior and bounds of the inspection

MinecraftServicesDiscoveryService selects MinecraftServicesSessionService.
hasJoinedServer obtains discovery service SESSION endpoint key verify; a fixed
historical sessionserver/hasJoined URL is not established. Inputs are username,
serverId and optional InetAddress.getHostAddress() IP. The selected client is
unauthenticated; request preparation adds Authorization only for an access token.

HasJoinedMinecraftServerResponse has id UUID, properties and profileActions, no
name. Null response/null UUID gives null. A successful profile uses returned UUID
and requested username, with absent properties replaced by PropertyMap.EMPTY.
Profile action conversion dereferences its set; delegated mapper null/unknown-action
rules remain uninspected. No signature verification call occurs in the inspected
hasJoinedServer path; property parsing/downstream verification remain unknown.

HttpDiscoveryService.buildQuery performs UTF-8 Java form encoding: space becomes
plus and literal plus becomes percent2B. Entries follow map iteration order; null
values give bare keys. concatenateURL appends ampersand to a nonempty existing query
or question mark otherwise, reconstructing protocol/host/port/path/query without
userinfo or fragment. These behaviors do not approve arbitrary discovered URLs.

Discovery offline or missing endpoint maps to SERVICE_UNAVAILABLE. Endpoint
selection returns the document URI; separate getValidUris is not consulted by
hasJoinedServer. Inspected selection shows no document signature or scheme/origin
restriction. Environment-parser override rules remain uninspected. The parent
subsequently resolved the exact PROD constant and observed the public document below.

ReadServiceResponse returns null for304, otherwise reads UTF-8 below400: empty
body null, nonempty ObjectMapper.readValue. Statuses at least400 create HTTP
exceptions. I/O failures become service unavailable. Connect/read timeouts are
5000ms each, caching disabled, configured proxy passed explicitly; whole-string
reads show no local byte cap. These are source facts, not runtime TLS/redirect/proxy
or bounded transport qualification.

Case-insensitive recognized error strings precede status mapping:
ForbiddenOperationException, multiplayer.access.banned, FORCED_USERNAME_CHANGE
and InsufficientPrivilegesException convert to corresponding authentication
failures and hasJoinedServer returns null. Otherwise401 gives invalid credentials;
at least500 gives authentication unavailable and is propagated; other statuses
including403/429 give generic failure/null. Thus a recognized error at500 wins
over unavailable. Generic SERVICE_UNAVAILABLE also propagates as unavailable.
No original adapter copies stock unsafe or permissive failure behavior.

Method anchors in that immutable nested artifact: hasJoinedServer0..184;
extractProfileActionTypes0..27; getEndpoint13..100; MinecraftClient
prepareRequest6..28/createUrlConnection12..40/readServiceResponse20..188;
HttpDiscoveryService buildQuery0..123/concatenateURL0..76;
MinecraftClientHttpException.toAuthenticationException0..135.
UUID syntax, duplicate keys, null/default handling, unknown actions, property/error
mapper validation remain uninspected. This receipt contains no library code.

## Implemented assertion correction

validate_response retains exact connection slot/generation/attempt, verified
provider assertion shape, request byte/UTF16 name limits and exact requested
username. It retains the provider-returned UUID independently of LoginStart's
claimed UUID. A future provider composes that identity from returned UUID plus
requested username; it must not expect a canonical name field in this response.
CheckedProviderClaim remains a redacted shape/correlation result with no LoginGate
consumer. Caller-asserted evidence and verified verdict are not service/crypto
proof. Neither all-zero synthetic UUID bytes nor any fixture establishes an account.
Live admission still requires reviewed HTTP/crypto and private one-shot ownership.

auth_destination now provides the pure exact-selection policy for prod/minecraft
and that observed verify URI. Each raw field is capped at256 bytes before equality
checks; the privately constructed marker exposes only the fixed static URI. It
proves no discovery provenance/JSON/TLS/account or attempt binding. Literal :443,
case changes and other equivalent-looking forms are conservatively refused.
build_query checks name<=48 bytes/16 UTF16 units, canonical lowercase unpadded
signed-hex textual shape<=41 bytes, optional nonempty opaque IP<=64 bytes and exact
encoded output<=512 bytes before the sole fallible reservation. Fixed field order
is username/serverId/ip. Java form encoding passes alphanumeric/-._*, maps spaces
to plus and UTF8 bytes to uppercase percent escapes. Digest shape is not a hash or
signed numerical range proof; IP encoding does not validate an address. These
helpers have no HTTP method, service caller, response parser or LoginGate consumer.

## Proposed safe discovery validation, still closed

The parent observed https://discovery.minecraftservices.com/minecraft/client at
2026-10-11 20:37:45UTC: HTTP200,2264 bytes, SHA256
26a341b21434ddf520cba56321b09bbfc90ebef1ccde4254454e9f1da43c6275,
environment prod/product minecraft. SESSION verify URI was exactly
https://sessionserver.mojang.com/session/minecraft/hasJoined, HTTPS host
sessionserver.mojang.com/default443/exact path, with no query/fragment/userinfo.
No signature/schema-version/ETag/LastModified was observed. No account/verification
request ran. This is a dated official observation, not an immutable signed contract.

Use that fixed official HTTPS discovery URL and allow only that exact observed
verification origin/path, failing closed on changed selection. Reject mutable
environment/caller URL overrides, non-HTTPS,
userinfo, fragments, unapproved ports/origins/routes and redirects. Parse fully
with bounded document bytes, depth, tokens, strings, endpoints and duplicate-key
refusal before selecting SESSION/verify. Do not fetch a discovered URL before
validation; reject absent/offline/null or malformed selection uniformly. Validate
TLS certificates/hostname and preserve managed egress constraints; no proxy bypass.

Retain the original M60 finite body/deadline/concurrency limits and bounded
streaming; library header/chunk allocations need separate review. Response parsing
must completely validate UUID/properties/actions with duplicate-key and length
limits before creating an adapter-owned admission receipt. Do not infer parser
compatibility from Authlib's delegated mapper. No destination parser, HTTP client,
service call, signed profile proof or admission owner is implemented by this receipt.
