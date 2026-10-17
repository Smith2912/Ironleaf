# M69 isolated original candidate handoff

Two standalone source packages are published under scratch, outside the ten-crate
production workspace. The user authorized the native scratch root to deny unsafe
with a single private ffi module allowance; production forbid and all four Clippy
denies remain unchanged. Both packages use only std in their Cargo graph, have
publish=false and their own single-package locks. No OpenSSL implementation,
header, library or module, game implementation, JAR, asset, inherited code or
secret was copied. These source packages add no network admission or deployment.

## Auth JSON and private request custody

[Auth JSON README](../scratch/auth-json-candidate/README.md) records the parent's
finite Authlib10.0.77 facts and SHA, strict original policy and exact limits.
The original parser validates UTF8/JSON syntax, decoded duplicate keys, depth16,
512 tokens,64KiB input,8KiB collective decoded text and4096-byte strings. A logical
duplicate comparison allowance bounds comparisons separately from finite UTF8
revalidation/schema scans; it is not a CPU instruction or RSS budget.

Discovery requires all described families/endpoint shapes and selects only the
exact fixed verify URI. Profile parsing deliberately admits only canonical
lowercase36-byte UUID, explicit null properties and empty actions. Unknown Gson
defaults/UUID/action/property semantics were not invented. This narrow candidate
must not be presented as a complete hasJoined parser or authenticated identity.

An exclusively borrowed request guard burns its attempt after successful start.
Dropping/refusing it cannot reuse that attempt. Invalid start preserves owner
metadata. A candidate result retains its particular owner's borrow, with requested
name and returned UUID, preventing reconnect or overlapping request until release.
Actual Instant deadline checks run before parsing, after successful parsing and
on data access. Failed parses may report Candidate before postparse expiry.
This is private Rust connection custody, not HTTP/digest correlation, TLS/service
provenance, claimed-UUID matching, socket attachment or a promotion capability.
Copied UUID/name values and metadata convey no authentication authority.

## Isolated native boundary

[Native README](../scratch/native-offline-candidate/README.md) and
[ABI inventory](../scratch/native-offline-candidate/ABI_INVENTORY.md) give the
complete source contract and pinned primary references. Manual ABI is hard-scoped
to Linux x86_64 GNU/OpenSSL3.5.9. First native call in the module is
NO_LOAD_CONFIG initialization, before version access. A sticky flag permits one
context-construction attempt. These measures cannot detect prior foreign init;
fresh controlled-worker startup, loader/package/provider inventories and exclusive
native use remain independent receiver requirements.

Owned libctx/default provider retain explicitly fetched SEED-SRC and CTR-DRBG
children, transferred to checked public/private slots. The random-provider
override is cleared and built-in legacy RAND method checked. Internal RSA routing
is conditional on exact qualified native callgraph/startup/exclusivity; success
does not attest RNG quality or defeat arbitrary foreign global mutation. Provider
handle equality also does not attest executing code. Operations/keys/ciphers
retain thread-confined context ownership, with child-before-seed destruction;
abnormal detach failure deliberately leaks one nonreusable chain rather than
free a live parent. Actual native allocation/entropy/CPU limits remain external.

The safe surface accepts one structurally complete encrypted pair,128-byte inputs
for relayed legacy1024 or256 for explicitly offline2048. Both decrypts complete
before aggregate fixed16/4-byte length/challenge acceptance. Query false sentinel,
advertised/returned unsigned type, modified return width, true value and unchanged
key/data/size are required before either operation. Generic pair errors and fixed
native memcmp do not prove whole-application oracle/timing resistance. No plaintext
RSA result, arbitrary decrypt, key handle or arbitrary algorithm/provider
selector is exported. The two fixed key modes remain explicit caller choices.

Successful acceptance owns two independent retained CFB8 directions with4096-byte
segments and at most64 nonempty transforms each (256KiB maximum per direction).
Zero/partial consumes retain transformed bytes; pending backpressure cannot
overwrite them. A65th nonempty transform after drain terminally refuses without
another native call. Rust API loops/consumes, process RSS and native internal work
still need receiver limits. Any eventual transport must close on a cipher refusal.
Public RSA-key DER, signed SHA1 server hash, Login framing/cipher cutover,
HTTP/identity correlation and production consumer/admission are not implemented.

## Source-worker evidence

Installed Rust1.99.0(b940084d7,2026-09-28), Cargo1.99.0(5f94df478,2026-08-27).
System pkg-config reports OpenSSL3.5.7; no3.5.9 prefix is configured here.
No software install, security/network setting change, native linking, OpenSSL
execution, account/service/game/reference/server/client operation occurred.

Both isolated packages passed format, locked offline all-target check, no-run
linking of their default Rust graph, warnings-denied Clippy and serial original
tests. Auth JSON has10 passing runtime bodies plus2 passing compile-fail borrow
doctests; native default has6 passing original mock bodies, not RSA/AES results.
Zero failed/ignored. An initial fixture-only Clippy drop_non_drop warning was
fixed with lexical scopes, without a lint allowance, Drop implementation or
production behavior change; all changed complete bodies were rereviewed.

Native-feature library AND test source separately passed warnings-denied
clippy-driver metadata checks with unsafe deny and all four security Clippy
denies. This bypassed Cargo's prefix gate only for Rust type/lint metadata, with
no native symbol resolution or execution. Three compiler-negative files refused
unsafe under deny/forbid and refused NativeLogin:Send/NativeDuplex:Sync. Extra
metadata probes using the actual native root source refused appended unsafe
outside the private module in both default/native configurations. All ten
production manifests were checked to retain inherited forbid. The2 borrow
doctests failed specifically with E0499. These are compiler evidence, not runtime.

Native Cargo all-feature/all-target check deliberately tested an absent prefix and
refused with exact "explicit qualified 3.5.9 prefix required". That expected build
gate refusal is the remaining local native build blocker; source metadata and
mocks must never be reported as native compilation/linkage/runtime qualification.
The one private native-feature fixture is type-checked but unrun: it would create
one worker/four keys and test paired RSA modes plus actual CFB8 continuity only
under the parent's separately qualified execution handoff.

Validation used jobs2/incremental off, owned build/test roots, format60s and
check/link/Clippy/tests180s each, metadata/probes60s, five-second kill grace.
Runtime tests used serial execution,2GiB virtual-address/128MiB file/
256-descriptor per-process limits and empty-afterward owned TMPDIRs. Logs are
/tmp/ironleaf-{auth-json,native-offline}-{fmt,check,link,clippy,tests}-m69.log;
/tmp/ironleaf-native-{library,test}-metadata-m69.log;
/tmp/ironleaf-{lint_outside_boundary,lint_production_forbid,native_not_send_sync}-m69.log;
/tmp/ironleaf-actual-outside-{default,native}-m69.log;
/tmp/ironleaf-native-prefix-guard-m69.log. Owned root paths are recorded in
/tmp/ironleaf-m69-checks-root.txt and the two *-tests-root-m69.txt files.

All complete source, manifests, locks, new/affected fixture helpers/bodies,
compile-fail inputs and docs received four-team review. Each candidate's
SHA256SUMS inventories its source input files; no build output is included.
The qualified M66 HTTP seven-file inventory remains unchanged, with parent-only
fixtures recorded in M68_HTTP_QUALIFICATION_RELAY.md. DNS/NSS termination,
pre-allocation header bounds and cooperative cancellation remain unresolved.
Active configuration/client bootstrap and admission remain independent gates.
