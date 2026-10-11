# M70 isolated authentication composition source

M69's separate native smoke qualification is recorded in the
[exact pinned relay](M70_PINNED_M69_NATIVE_QUALIFICATION_RELAY.md). It covers no
M70 native or HTTP execution. This source worker uses installed Rust/Cargo1.99.0,
not the local unqualified OpenSSL3.5.7. No installation, network setting change,
server/client/account/reference operation, native linking or OpenSSL call ran here.
Shell commands after the22:16 disconnect succeeded; the uncommitted work remained
intact, with no alternate environment or reset.

## DER, SHA1 and paired error custody

The native scratch caches a fixed public SPKI DER assembled from its verified
positive exact1024/2048-bit public modulus and previously verified exponent65537.
The independently authored standard-format helper emits162/294 bytes with
canonical INTEGER sign padding, rsaEncryption OID/NULL and BIT STRING unused0.
It is not a generic ASN1/private-key serializer, primality proof or game-format
qualification. The public request getter borrows the same immutable cached bytes.

Successful paired processing computes SHA1 with a method fetched on the owned
libctx using provider=default. Both fetched and active initialized method provider
and size20 are checked before admitting bytes. Production inputs are exactly
empty server ID, secret16 and cached request DER in that order. A private helper
caps three segments and310 input bytes before native work; a64-byte initialized
final staging buffer must return exactly20 bytes. Digest context drops before
method. A fixed41-byte original renderer produces signed big-endian two's-
complement magnitude in minimal lowercase hex. The successful duplex carries
that opaque hash, with no raw secret or public arbitrary digest API.

The existing ONE native-worker fixture now also contains RFC3174's SHA1 abc
known-answer assertion. It remains unrun here, alongside the four-key RSA/CFB8
checks. The vector would test the primitive; it cannot establish whole random-key
request/digest correspondence or application authentication by itself.

Private thread-confined error frames destructively clear the current worker's
native ERR queue on entry/drop. The first response guard, preparation, each
decrypt, comparison, hash and cipher operations normalize their owned scope.
Both structurally admitted decrypts still complete; clearing between them prevents
the second from inheriting the first error queue. Used retries return BEFORE
constructing any frame/native call. Constructor frame starts only after successful
first NO_LOAD_CONFIG initialization. There is no preserve/mark/pop policy: the
controlled worker owns the queue exclusively. Initial native-init failure and
arbitrary later destructor/foreign-call error state are not claimed normalized.
Mock error injection is Rust custody evidence, not actual native ERR-fault
qualification or a timing/oracle/erasure proof. Global one-attempt startup is
unchanged and remains unsuitable as a reusable server factory.

## Cipher cutover custody

[Cutover README](../scratch/cipher-cutover-candidate/README.md) documents the new
socket-free consumer. It drains the plaintext request before consuming one full
canonical KEY frame. The Hello public DER cap294 is separate from KEY ciphertext
cap256; review caught and corrected their accidental reuse. Coalesced trailing
bytes stay raw and decrypt once, including the encrypted outer prefix, into
private bounded staging before any plaintext/cipher-ready state is published.
Later input continues the same stream offset. Partial crypto failure clears and
drops both directions. Pending data and zero/partial logical write counts retain
their original ownership; those counts are not verified socket receipts.

Only a fixed encrypted Login Disconnect can be staged publicly. Encoding and
outer framing precede encryption. There is no Success, SetCompression,
configuration completion or admission API. Backpressure/misuse/preencode guards
can preserve state, while native/capacity/invalid-consume/transport faults close.
The constructor's empty ID and true authentication flag are explicit original
policies pending exact reference confirmation. The caller must attach this owner
after its actual Hello/KEY state; it is not a socket/whole Login transport owner.

## Service-produced receipts with admission blocked

[Service README](../scratch/session-service-candidate/README.md) documents a sealed
optional HTTP wrapper around the unchanged M66 transport and M69 JSON owner.
It derives selection from actual transport-produced discovery bytes, then obtains
verification with its privately bound request name/hash and deadline. Public
caller bytes cannot construct a receipt. Both bodies/permits stay owned through
the candidate, and deadlines/cancellation/body freshness are rechecked before
and after awaits/parsing and on access. Two permits per completed held candidate
allow at most four in the underlying loaded crate's shared eight-slot pool.
Cross-process/global resolver/RSS or immediate-abort bounds do not follow.

The only public result is AdmissionBlocked. Name/hash inputs are bound request
values, not proof of native computation or connection/secret provenance. Returned
UUID/name copies carry no lasting freshness/authentication authority. This work
neither promotes assertions to an identity grant nor changes production LoginGate.
The optional HTTP graph preserves all161 registry blocks exactly, with three
original path roots. Its feature is not compiled/linked/executed against the
source worker's system native library. Runtime JSON properties/actions, real
socket binding, duplicate/admission policy and actual native/HTTP consumer
integration still need qualified source/receiver work.

## Source-worker validation and remaining facts

The three default standalone graphs passed format, locked offline all-target check,
default Rust no-run linking, warnings-denied Clippy and bounded serial tests:
native14 mock/format bodies, cutover6 mock bodies, service7 mock bodies plus2
private-construction compile-fail doctests. Zero failed/ignored. Native/cutover
library AND test feature source passed warnings-denied Rust metadata-only Clippy,
using their declared MSRV1.85 for lint suggestions; actual compiler was1.99.0,
so actual MSRV compilation remains unestablished. No foreign symbols resolved or
executed. HTTP-feature source/type/link/doctest qualification remains receiver-only.

Tests used jobs2/incremental off, owned build/test roots, format60s and
check/link/Clippy/tests180s with5s kill grace, serial test execution and per-process
2GiB virtual-address/128MiB file/256-descriptor bounds. Each test TMP root is empty
afterward. Logs: /tmp/ironleaf-{native-offline,cipher-cutover,session-service}-
{fmt,check,link,clippy,tests}-m70.log, /tmp/ironleaf-native-{library,test}-metadata-
m70.log and /tmp/ironleaf-cutover-native-{library,test}-metadata-m70.log. Root paths
are recorded in /tmp/ironleaf-m70-checks-root.txt and the three tests-root files.

Remaining factual questions relayed promptly: exact X509/SPKI bytes shared by
request and digest; reference EncryptionRequest authentication flag; non-null
PropertyMap/nonempty ProfileAction JSON structures/action semantics; extra
LoginSuccess UUID's client meaning. Buffered encrypted-tail/callback migration
was unproved by the reference relay; the new explicit original custody must be
qualified on its own rather than imitating an unproved implementation behavior.
Existing strict null-properties/empty-actions/no-fallback parser policy remains.
DNS/NSS termination, pre-allocation headers, cooperative deadline/cancellation,
native constructor fault injection/cleanup, actual ERR effects, mapped-code/RNG
assurance, optimized timing/oracle composition and secret destruction remain
separate gates. Production lints, ten-crate graph, main and Railway are unchanged.
