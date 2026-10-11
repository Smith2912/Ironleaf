# Finite authentication and transition follow-up

This M63 receipt is historical. [M64 Authlib corrections](M64_AUTHLIB_FACTS_RELAY.md)
supersede its HTTP/schema gaps and placeholder UUID-equality description: the
service discovers SESSION/verify, returns UUID without a name, and uses the requested
username. M64 changes only the original provider assertion contract, not LoginGate.

Parent relay from the separate researcher, private pin
70d6596173e53d4191e0b815ccc6f1af45bda098. These source-derived behaviors are
distinct from prior runtime observations. This writer receives facts only and
does not import reference bodies/artifacts or run clients, services or oracles.
Stock error ordering is compatibility evidence, never a security requirement.

## Established packet, digest and identity facts

Login IDs: SB01 EncryptionResponse, CB02 LoginSuccess, CB03 SetCompression,
SB03 LoginAcknowledged. Response has two VarInt length-prefixed byte arrays:
encrypted secret then encrypted challenge. Its codec does not force128-byte RSA
ciphertexts. Complete decoding rejects extra payload bytes.

Examined handling requires KEY state and compares a decrypted per-listener
four-byte challenge before processing the secret. Failed or mismatched challenge
does not reach authentication services. The archive does not establish challenge
unpredictability, constant-time comparison or safe uniform failures. A bare Java
RSA algorithm name delegates padding/provider details; it is not an explicit
transformation specification. Secret helper names AES without proving16-byte
validation, while cipher initialization can fail.

SHA-1 input order: ISO-8859-1 server ID bytes, secret bytes, encoded public-key
bytes. Server ID is empty in the examined handler. Render20 digest bytes as signed
two's-complement magnitude in lowercase unpadded hex, with a minus sign if negative.
Finite supplied formatting cases: all zero ->0; low byte80 with19 leading zeros
->80; all ff ->-1; high byte80 with19 zeros ->negative8 followed by39 zeros. No
digest computation or provider qualification was performed in this writer.

LoginStart includes mandatory claimed UUID. Online non-null ProfileResult supplies
the profile UUID used for admission/duplicates/Success, independently of that claim.
Dedicated online null/unavailable paths reject; explicit stock singleplayer/offline
branches have fallback behavior that this original online candidate does not adopt.
Offline stock UUID uses Java name UUID over UTF-8 OfflinePlayer:+name, preserving
case. The additional LoginSuccess UUID is separate from player identity: listener
generation is lazy, reused while connections remain and reset after the list empties.
Its downstream client meaning remains unestablished.

## Cipher, compression and transition facts

After secret processing, cipher installation precedes the authenticator thread.
An AUTHENTICATING state assignment alone does not prove installation succeeded.
Independent AES/CFB8/NoPadding inbound/outbound ciphers use IV=secret and retain
state across updates. Logical inbound order: decrypt, split frame, decompress,
decode packet. Outbound: encode packet, compress, prepend length, encrypt. The
outer prefix is encrypted too; cipher state does not reset per packet.

After profile admission, SetCompression uses the old envelope before subsequent
Success uses the new envelope. Threshold measures packet ID plus payload. Below
threshold, data-length0 prefixes raw body; at/above threshold, declared body length
prefixes compressed body. Compression resets per packet. Examined compressed
declarations enforce threshold and8388608 plus produced length. Raw threshold
symmetry, finished inflater state and remaining compressed input are not proved.
The stock failed-write callback still performs setup; Ironleaf retains fail-closed
failed control writes and must not copy that callback behavior.

No inspected code proves migration of already-buffered encrypted tail bytes from
the splitter when encryption is installed. Terminal LoginAck/configuration swaps
also leave Netty cumulation/queued delivery/callback scheduling unproved. Original
transport custody must explicitly preserve tails, avoid double transformation and
refuse failed transitions rather than infer safety from stock placement of handlers.

## External service and safety boundaries

The visible service call passes requested name, signed digest and optional address
under prevent-proxy policy. Authlib HTTP method/path/query, status mapping, TLS,
proxies, redirects, timeouts, response bounds and property/signature validation are
absent. No HTTP status semantics or reachable endpoint is inferred.

Retain reviewed application oracle resistance, uniform/redacted failure handling,
state/attempt binding and failed-write nonpromotion. Challenge-first error branches
and the proposed zero-secret-processing mismatch fixture are not automatically
Ironleaf safety requirements. Native/provider qualification, actual secret/digest
processing, service identity validation and real encrypted transitions remain work.

## Existing original implementation comparison

The current Login codec already implements the relayed IDs, two bounded arrays,
mandatory claimed UUID, separate Success UUID and complete-payload consumption.
AuthRequest/AuthResponse are untrusted provider assertion contracts. Their existing
validate_response equality rule is a documented strict placeholder requiring the
claimed name/UUID to equal the response. A real online adapter must replace that
UUID rule with returned-profile authority and reviewed name/service binding. This
placeholder has no LoginGate consumer and supplies no authenticated admission.

The extra Success UUID is opaque in the codec; no generated listener lifecycle is
implemented. No actual SHA-1 digest formatter, AES/CFB8 pipeline, compressed frame
codec or real Login transition owner exists. Existing correlation handles only
original keepalive/teleport custody; it is not auth/session UUID proof. Those gaps
remain separate from the selected core-pack manifest and its immutable preview.

## Provenance anchors only

Paths under reference/26.3/src/net/minecraft at the private pin above:
LoginProtocols.java14..19; ServerboundKeyPacket.java25..32/48; PacketDecoder.java41;
ServerLoginPacketListenerImpl.java71/123..160/147..252/261;
Crypt.java85..104/174..207; UUIDUtil.java96; ClientboundLoginFinishedPacket.java14;
ServerConnectionListener.java202/228; CipherBase.java29..47;
Connection.java337/504/553/581; PacketSendListener.java16;
CompressionEncoder.java19; CompressionDecoder.java26..79;
Varint21FrameDecoder.java42; ProtocolSwapHandler.java8;
UnconfiguredPipelineHandler.java23; Services.java20. These are factual locators,
not product code/data dependencies or independently inspected bodies here.
