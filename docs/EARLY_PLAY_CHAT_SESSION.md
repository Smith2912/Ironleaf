# Bounded early Play Chat Session Update

The live 6204e1f4 diagnostic confirms a valid configuration ACK, followed by
bootstrap-loading-pending for Play packet ID 10 with payload length 834. At
refusal, loaded/batch/ready/Play flags were false, actions were zero and bootstrap
output was drained. This proves an unsupported early Play packet rejection, not
an action-budget hit. It does not prove spawn or disclose the packet's contents.

## Verified protocol facts

In the existing official Java 26.3 archive, the GameProtocols serverbound
registration routine's sequential addPacket bindings place CHAT_SESSION_UPDATE
at index 10 (0x0a), followed by CHUNK_BATCH_RECEIVED at 11. This was checked from
narrow instruction-boundary registration metadata, rather than assuming constant
pool order equals wire order.

ServerboundChatSessionUpdatePacket wraps RemoteChatSession.Data, whose declared
codec combines UUIDUtil.STREAM_CODEC with ProfilePublicKey.Data.STREAM_CODEC.
The latter combines INSTANT, PUBLIC_KEY and byteArray(4096). The public-key codec
is wired from byteArray(512). UUID codec wiring reads two longs, and the instant
codec reads one long. These finite facts establish:

| Field | Wire form |
| --- | --- |
| Session UUID | 16 bytes |
| Expiry | 8-byte signed long |
| Encoded public key | VarInt byte length, up to 512 bytes |
| Key signature | VarInt byte length, up to 4096 bytes |

An original fixture with key length 294 and signature length 512 is exactly
16+8+2+294+2+512 = 834 payload bytes. This is consistent with the observed size;
actual live key/signature bytes were neither available nor copied into fixtures.

## Original unsupported-chat policy

The new play_chat_session.discard_notification entry point checks the exact
bounded wire layout and returns only unit success/failure. It allocates nothing
and returns no UUID, expiry, key, signature or identity object. All fields are
untrusted; no crypto provider imports the key, and no payload is retained/logged.

The key/signature fields are opaque bytes. Success does not establish DER/RSA
validity, signature authenticity, expiry validity, account association, session
association or secure-chat admission. Fixtures deliberately use non-key bytes to
make that distinction explicit. Secure chat remains unsupported. No chat message
validation/forwarding or authentication authority is derived from this packet;
online account authentication and UUID membership remain their existing path.

Canonical nonnegative VarInt lengths, nonempty key/signature fields, field caps,
complete fields and exact end of payload are required. Canonicality and nonempty
minimums are original stricter local policies, not claims about vanilla codec
minimums. Truncated, overflow/negative/noncanonical lengths, excessive fields and
trailing bytes fail closed with safe category chat-session-malformed.

The handler accepts only packet 0x0a as this nonprogressing notification, before
or after loading. It does not forward it to gameplay, register a chat session,
complete loading, accept a chunk batch or clear a pending teleport. Every other
packet keeps its existing decoder and refusal policy. Early coalesced input at
the configuration/bootstrap boundary remains strict; this is not a bypass.

Existing driver framing/IO/frame-count/poll/deadline limits still apply. The new
payload validator is capped at 4095 bytes, because the existing 4096-byte frame
body includes the one-byte packet ID. The signature field's 4096-byte maximum
therefore cannot override that total. No limit is raised. After Play starts,
notifications spend the same 16-envelope/native-hook credit before validation,
including malformed ones, just like other control packets.

## Evidence and remaining gate

The regression creates the observed ACK-complete/loading-pending state with an
original 834-byte notification. Critical splits cover frame-length and field
prefixes, UUID/expiry boundaries and both byte arrays. The notification leaves
loaded/batch/ready false, teleport pending, actions zero and gameplay unchanged.
Subsequent real fixture controls/teleport ACK/movement still work. Malformed input
closes once without loading progress; the 17th post-ready notification still hits
the original Play envelope cap. Codec tests cover every truncated prefix,
noncanonical/negative/oversize/empty fields, trailing bytes and exact total caps.

A fresh actual client join is still required. This repair addresses the confirmed
packet rejection; it does not prove another unsupported packet, the finite
envelope budget or an unimplemented client/gameplay requirement will not stop a
later phase. No current successful spawn/gameplay is claimed.

## Provenance

The existing official archive pins remain:

- Outer SHA256 d052f14d7a173734fba553711e5b570162e2f2a313267ee31a21b975a679be64
- Nested JAR SHA256 a362163eec5d1612d520772bc16e5b39c09e3b234fdc045f56bf544284ee8ae6

The authorized finite audit inspected named class/field/codec metadata and narrow
registration/serialization instruction references and scalar-limit wiring. It
did not execute game/reference classes, decompile source or translate method
implementations into product code. The parser and synthetic fixtures are original
implementations of the stated format/policy facts. No archive, source, key,
signature, resource dataset, asset or new dependency entered the product graph.
Prior reference exposure is disclosed accurately without a clean-room claim.
Compiler-helper and logo work remain separate; no merge/deployment is included.
