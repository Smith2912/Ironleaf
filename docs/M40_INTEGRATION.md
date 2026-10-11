# M40 integration and compiler-only evidence

M39 separately published and exact-ref verified at
f81c0e848bd270d75db26ecbf56462580bf41d83,
tree b3619f8c96b1d6627203773e7f52346b263fb8ce.
M40 connects readonly world and all-existing-actor geometry to guarded incoming
actor/inventory custody and fallible body catalog staging. The contract and
limitations are M40_RESIDENT_ACTOR_ADMISSION.md. The parent-reported additional
configuration facts are preserved in M41_CONFIG_FACTS_RELAY.md for the next pure
codec slice; no nested codec, generated data or negotiation is imported here.

Four-team review covered every new/modified production helper, five actor/catalog
fixture bodies including the private counter fixture, five incoming-body bodies
and three connected admission bodies. No remaining production correction was
identified. A fixture assertion explicitly reads its deliberately mutated caller
buffer, improving owned-copy source evidence and avoiding an unused-assignment
concern. Source review of unchanged admit delegation verifies its established
success/refusal behavior is retained with explicit checked count preparation.

Formatting/check, offline all-target workspace checking, fixture linking with
--no-run and warnings-denied Clippy passed with installed WindowsRust1.97.1/MSVC,
two jobs and CARGO_INCREMENTAL=0. Ten crates compile;451 authored fixture bodies,
450 Windows-enabled and one retained Unix-only body. Thirteen new M40 bodies and
the separately compiled ten M39 bodies link without execution. Prepared guard
width is statically capped512 bytes; logical slots4096/live256/pairs16384 and
bodyboxes8/offset65536 remain source policies, not physical-memory/time proof.

The ordinary full-workspace rebuild produced an unrun325120-byte status executable
SHA256 04EA03E9DDE067CB0021A63DFC25AC144268DA5BBCBB01C69CEA63550189271F.
Inputs are the reviewed original workspace source, unchanged Cargo.toml blob
8cd397a4be490d6567d40e98c4514c1225a51911 and Cargo.lock blob
51aa1f36ed2e48d7fb74abe08ec552da8299441e, installed Rust/MSVC and offline dev/test
profiles above. Status source is unchanged; no obsolete-byte reproduction or
execution claim is made. No dependency/install/credential change.

No tests, helpers, probes, geometry, filesystem scenarios, callbacks, providers,
executables, sockets, localhost, authentication, crypto, HTTP, server/client,
oracle or gameplay ran. Compilation establishes no runtime acceptance/parity.
Auth stays fail closed; recovery Unsupported and loading authority blocked.
Existing persistent partial acknowledgement limits remain. Rewrite remains
unplayable; simulation fixtures are not substitutes for user in-game tests.
Main/review branches, old fork/local edits and Railway are preserved; no PR,
merge, public release or deployment. Only the rewrite branch is published.
