# Isolated original native offline candidate

This std-only standalone crate is outside the Ironleaf production dependency
graph. Production still forbids unsafe code and retains its four Clippy denies.
The scratch root denies unsafe code and the same four Clippy uses; only private
src/ffi.rs has the explicitly authorized unsafe allowance. There are no registry
dependencies, executable, sockets, HTTP/service calls, identity verdicts or
LoginGate consumer. No dependency or native installation is performed here.

The source worker passed default Rust format/check/link/Clippy, fourteen original
mock/format unit bodies and native-feature Rust metadata-only checks. These are not
native linking or RSA/AES runtime results; the detailed
[M70 receipt](../../docs/M70_AUTH_COMPOSITION_HANDOFF.md) separates them.
One native-feature unit body remains an unexecuted actual offline fixture;
its execution requires the parent's qualified receiver handoff. Native calls
must never run against the source executor's system3.5.7 as a fallback.

## Safe custody and finite shape

The private backend takes one complete pair: exact128-byte RSA ciphertexts for
LegacyLogin1024 or exact256 for explicit OfflineFixture2048. The latter is not
Java-client compatibility. Structural error terminally refuses the login before
decrypting. Complete structural inputs first prepare both operations, then call
both decrypts regardless of the first status or plaintext length. The initialized
256-byte arrays use exact-modulus output capacities128/256. Actual status and
length are private. A fixed4-byte challenge comparison is performed even after
a decrypt error. Aggregate acceptance requires both native successes, exactly16
secret bytes and4 challenge bytes, and challenge equality. Any failed result is
the same Rejected error. Response owners are one-use; retry returns Refused.

Preparation failures, including unsupported/unchanged implicit-rejection query
answers, reject before either decrypt. The native query requires advertised
unsigned type, actual returned type, unchanged key/data pointers and data_size, get_params status1,
modified exact native uint width and actual value1 from an initialized false
value. No success-with-unchanged sentinel is accepted. Padding is initialized
before checking the actual operation provider; no padding/policy setter runs
between query and paired decrypts. Native CRYPTO_memcmp compares exactly4 bytes.
This is not a whole-application or Rust compiler constant-time proof; native
synthetic plaintext lengths, allocation costs and service-response composition
still require receiver oracle review. No service is called on either outcome.

Successful native acceptance privately initializes two independent fetched
AES-128-CFB8 contexts, with secret as key and IV and padding disabled. The actual
fetched cipher must be from the retained default provider, block size1, key16 and
IV16. Each direction owns a fixed4096-byte output buffer and retains transformed
bytes across trusted zero/partial consume counts. Admitted nonempty input is
transformed once, never again for each write. Backpressure preserves pending
bytes. Each direction admits at most64 nonempty updates, charged before the native
call: at most256KiB over its lifetime. The65th nonempty update after draining
terminally refuses without a native call; outstanding bytes still retain
backpressure priority. Empty staging, borrowing and consume counts invoke no
native update. This is an original bounded-fixture policy, not full-session
compatibility or a bound on repeated Rust calls/OS work. Oversized input,
transform error or invalid written count terminally
refuses that direction. No context cloning, reset, secret accessor or raw handle
exists. Caller counts prove no socket delivery; any native-direction refusal
must close a future transport consumer. Stack/native deallocation and explicit
buffer filling are not guaranteed secret erasure.

## Startup and ownership gate

This is scoped only to qualified x86_64-unknown-linux-gnu and OpenSSL3.5.9.
build.rs requires an explicit absolute IRONLEAF_OPENSSL_359_PREFIX, a3.5.9 header
marker and lib/libcrypto.so. It does not discover system packages or choose a
fallback. Those checks are accidental-input guards, not native provenance. The
receiver must independently qualify exact header/library/provider hashes,
architecture, dynamic-loader resolution, exported symbols, build options,
default-provider availability and its process resource envelope. A header marker
cannot establish which library the dynamic loader actually loads.

The first OpenSSL FFI call in this module is OPENSSL_init_crypto(NO_LOAD_CONFIG), before version
access. Version must be exactly3.5.9. A sticky process-wide flag allows only one
worker context construction attempt. Neither flag nor native init detects prior
foreign initialization: a fresh controlled worker, no competing native callers,
no pre-init crypto/configuration loads and no concurrent mutation are mandatory
external startup conditions. This is not a retrospective detector or a permission
to load this candidate into an arbitrary initialized process.

An owned libctx and explicitly loaded default provider outlive their operations.
SEED-SRC plus two CTR-DRBG children are fetched using provider=default; each child
uses AES-256-CTR with the same cipher property query. The seed is retained while
successful RAND_set0_public/private transfer child ownership to this thread's
libctx slots. A per-context random-provider override is explicitly cleared.
Before key generation and pair preparation, exact installed child pointers and
built-in legacy RAND method selection are checked. No RAND_bytes_ex is used for
the4-byte challenge: it uses EVP_RAND_generate on the installed owned public
child. Internal RSA randomness still depends on the qualified provider path and
controlled-worker exclusivity; this is not asserted from libctx alone.

Native owners retain Rc<Context>, preventing cross-thread movement/sharing and
keeping provider/context alive after a login hands off ciphers. PKEY operations
drop before keys; contexts drop last. Partial construction retains the seed before
any child transfer. Final destruction detaches/frees transferred children, stops
remaining thread-local context state, frees seed, unloads provider and frees
libctx. If abnormal child detach fails, one nonreusable worker's native chain is
deliberately leaked rather than freeing a live parent. Native memory/resource
ceilings and entropy availability remain receiver qualifications.

## Fixtures and receiver commands

Default bodies cover failed-first/synthetic-length/mismatched-challenge pairs
with both operations counted, malformed pair lengths with no decrypt, explicit
2048 fixture mode, independent retained cipher streams/partial-zero writes,
terminal buffer/cipher faults and exact capacity, the64-update endpoint with
retained final output and no65th native call, and invalid implicit answers
preventing both decrypts. These are mock custody observations only.

The one native-feature body creates one controlled worker, then four keys:
positive and all-zero/all-one rejected pairs for each explicit RSA mode. Its
private encrypt helper has only4/16-byte fixture inputs and no public export.
The positive path exercises paired acceptance and actual retained CFB8 continuity
across partial and zero write counts. It prints no key, challenge, plaintext,
synthetic length or error stack. It does not establish adversarial timing,
package provenance, authenticated account or transport behavior.

Root can run bounded default format/check/link/Clippy/serial tests, locked offline,
at most two compiler jobs, incremental off and an owned temporary target/root.
Native Rust metadata-only checking is a separate source check, without executing
build.rs, resolving native libraries or running foreign code:

```sh
rustc --edition=2024 --crate-name ironleaf_native_offline_candidate \
  --crate-type lib --emit metadata --cfg 'feature="native"' src/lib.rs \
  -D warnings -o "$owned_root/libironleaf_native_offline_candidate.rmeta"
```

lint_outside_boundary.rs and lint_production_forbid.rs are deliberately isolated
compile-fail inputs, not crate modules. Root can compile each with rustc
--crate-type lib --emit metadata and require nonzero status plus the unsafe-policy
diagnostic. They demonstrate deny/forbid rejection, not runtime operations or
a changed production policy. Never add an allowance to make either compile.
native_not_send_sync.rs is a third compile-fail metadata input against the native
crate metadata, using --extern ironleaf_native_offline_candidate=<metadata path>.
It must reject NativeLogin:Send and NativeDuplex:Sync. No foreign code executes.

Actual native Cargo linking/tests require the separately qualified prefix and
loader inputs, bounded native process/worker isolation, and explicit receiver
handoff. Neither metadata success nor default mocks qualifies native execution.

M70 now stages cached public SPKI DER and a provider-checked signed SHA1
server hash; separate socket-free cutover and sealed service candidates are
documented in the M70 receipt. Their source/mock checks do not qualify native
execution, socket binding or online composition. Actual admission remains closed. No full auth adapter or playtest readiness
is claimed. See ABI_INVENTORY.md for primary-source anchors and unresolved proof.


M70 adds seven pure DER/signed-hex fixture bodies and one mock ERR-queue body
to the six earlier custody mocks, for fourteen default bodies. The one native
fixture remains unrun here and now includes an RFC3174 abc primitive vector.
The global one-construction-attempt flag remains an offline-worker limitation.
Private ERR frames are thread-confined and intentionally discard all queue entries
in their scope; first init precedes every such call. Actual native constructor
faults/destruction/ERR effects, optimized timing/oracle composition and erasure
remain receiver qualifications. Cached DER162/294 is the exact production hash
input following empty ID and secret16. SPKI/true-authentication reference-format
confirmation remains pending; standard-format policy is explicitly original.

## M78 source additions

Opaque NativeSessionNonce uses one fixed16-byte call on the existing checked
public RNG in the retained key context, with existing ERR-frame discipline and
pre/post provider checks. Version4/variant bits are applied after success. No new
FFI symbol, provider, context, key or software installation. No public constructor,
Clone or injectable randomness. Generate before successful KEY drops that backend.
NativeDuplex now reports cumulative attempted updates/bytes by direction; admitted
failed updates count, drains/refused calls do not reset or refund. Existing64
updates and4096-byte segments still imply256KiB per direction. Three new original
fixtures bring defaults to17. Native metadata compilation has no foreign linking
or execution; exact new-pin receiver qualification remains required. Earlier
M70 receipts and unresolved-at-the-time prose retain their historical scope;
resolved finite format facts are recorded in M71 and M78 handoffs.
