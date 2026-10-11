# Parent qualification and Authlib relay: exact M70

Parent reports qualification completed ONLY for M70
c020dd2d9f5ab3b563bf230c5cf28614866e0b6c. Source worker did not perform these
native/HTTP operations. This receipt does not cover M71/M72 source or graphs.

All39 candidate hashes and67 dependency blobs were unchanged. Default/native/HTTP
offline compile/link passed, optional Clippy/header ABI and all68 symbol exports
passed; service's161 registry blocks were preserved. Native-default14, cutover6
and service7 tests passed; three HTTP compile-fail doctests and a separate E0499
borrow probe passed. One native smoke passed,14 filtered/four keys, covering
SHA1 abc/RSA/CFB8.

Separate public-owner correspondence passed for both1024/2048 modes, each in a
fresh worker. Full162/294-byte DER consumption/canonical re-encoding, modulus and
exponent65537, public-integer encryption of known synthetic inputs and full signed
SHA1(secret + EXACT request DER) comparison passed. No private export occurred.
The qualified mapped libcrypto SHA256 was
9761787211f072a53ca6477f71a2d9ba9813456208b4f785983f74b82e8db906.
Network-none/finite-resource execution used three containers, all removed.

Actual service HTTP, native cutover/fault injection/ERR faults, DNS lifetime,
prompt cancellation, oracle resistance and erasure remain unqualified. M72's new
timer/watch supervision requires its own exact-pin compiler and loopback evidence.

## Finite Authlib10.0.77 static facts relayed by parent

PropertyMap.Serializer.deserialize offsets5–146 accepts object keys with array
values and creates unsigned properties;149–291 accepts an array of objects with
name/value/optional signature. Unknown object members are ignored, nonobject array
elements skipped, absent signature construction supplies null, name/value have no
fallback. Repeated names produce repeated builder puts without explicit refusal.
Duplicate JSON/coercion/null-exception semantics remain Gson unknowns. These facts
are not a copied implementation or a complete schema/error compatibility claim.

ProfileAction is a record with type. ProfileActionType declares FORCED_NAME_CHANGE
and USING_BANNED_SKIN. extractProfileActionTypes offsets0–27 maps types;
hasJoinedServer132–153 returns them in ProfileResult and does not itself reject.
Parent's separate research is tracing downstream handling. No action-ban policy
is inferred. The candidate parser still deliberately refuses non-null properties
and nonempty actions as its original restrictive policy, not observed Authlib
rejection behavior. This milestone does not broaden that policy or admission.

Parent additionally relays the bounded downstream finding: exact
ServerLoginPacketListenerImpl lines210–217 extracts result.profile() and calls
startClientVerification(GameProfile), discarding ProfileResult/actions. That
inspected login path neither branches nor warns on the two action types.
LoginFinished's ByteBufCodecs248–265 encoder forwards GameProfile properties and
optional signature strings without cryptographic verification there. This does
not prove behavior absent across all server paths; admission/player-info tracing
and absence scope are still being qualified. Action refusal/property-signature
verification are not claimed as observed requirements. No reference code was
copied or executed by this source worker.

Final downstream relay pin:70d6596173e53d4191e0b815ccc6f1af45bda098,
reference/26.3/src/net/minecraft/. The traced dedicated login path ignores both
known action values, with no action-specific refusal/warning/name change/skin
removal. ServerLoginPacketListenerImpl stores/transfers GameProfile at61,
142–173,264–268. PlayerList351–376 checks user ban/whitelist/IP ban/player limit
using UUID/name, without actions; configuration179–186 repeats admission.
ProfileResolver37–40 also discards actions. This is traced-path evidence only.

Post-Authlib property signatures are forwarded without cryptographic validation
in inspected paths. ByteBufCodecs248–265 caps16 properties, name64/value32767/
optional signature1024 string limits, no textures-specific filter. LoginFinished
12–14 and PlayerInfoUpdate ADD_PLAYER112–130 use that codec; GameProfile remains
with the player. Parent's original compact32-hex-ID fixtures with empty properties
and either/both known action records follow ordinary GameProfile admission when
Authlib result is non-null. Unknown/missing Gson enum handling is unverified.
Candidate canonical36-ID/null-properties/empty-actions policy remains deliberately
stricter, with no observed-server-requirement or full Gson compatibility claim.
