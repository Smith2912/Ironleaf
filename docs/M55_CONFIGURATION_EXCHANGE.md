# M55 bounded original configuration construction and exchange

This removes two concrete source gaps: typed authored host registry/tag fields
can now produce candidate payloads, and a separate configuration owner retains
actual framed output across partial writes before accepting Finish acknowledgement.
It also adds clientbound configuration frame encoding and serverbound first-frame
decoding. No crypto, guessed registry contents, Join codec, insecure authentication,
server process or live connection was introduced. LoginGate and configuration/play
activation remain closed; existing status behavior is unchanged.

## Actual packet bytes and explicit local policy

Typed RegistryInput/RegistryEntryInput produce established candidate CB07 payloads
from explicit names and structurally validated NbtValue; every value is present.
TagsInput groups/tags produce candidate CB0e payloads from explicit names and IDs.
No registry ID assignment, identifier grammar, NBT schema, membership or game
compatibility is established. Each individual count is capped at256, with the
existing aggregate text/entry/NBT/work/byte limits. Immutable two-pass validation,
including metered duplicate comparisons, precedes fallible output allocation.
Duplicate names and negative tag IDs are refused by named original policy;
duplicate nonnegative tag IDs remain opaque list data.

ConfigurationExchange owns an empty-known-pack offer (`02 0f 00`), prevalidated
caller-declared data and final Finish (`01 03`). The narrow plan permits optional
Features first, at least one RegistryData packet, then optional Tags last. Registry
and entry names are unique, values must all be present, tag groups/names are unique,
and tag IDs lie in the corresponding transmitted entry-count domain. These are
original restrictions, not established mandatory26.3 sequence or numeric assignment
semantics. Static-registry tags outside that plan are refused; live compatibility
requires the separate factual gate and may require revised policy.

The states are SendingOffer -> AwaitKnownPacks -> SendingDataAndFinish ->
AwaitFinishAck -> CandidateComplete. SB07 must select no packs; selected packs are
refused without elision. Finish SB03 is accepted only after all data and Finish
bytes have been consumed by caller-reported local write counts. Invalid counts,
malformed/incomplete frames and unexpected acknowledgements preserve state and
accepted-frame count. Only the first coalesced frame is acknowledged. Optional
ClientInformation is a borrowed nonprogress event in waiting states and counts
against the lifetime accepted-frame cap. Its values gain no gameplay authority.

Hard limits:32 caller-plan frames plus2 fixed frames,1MiB aggregate queued logical
bytes,64 accepted inbound frames,1MiB independent semantic validation work. Current
codec policies are applied before traversing captured views. Construction holds
payload/staged-frame/concatenation buffers together;1MiB is not a total allocator
peak bound. Structural codec limits are independent. Callers bound retries, malformed
or incomplete input attempts, connection time and transport work; the lifetime cap
counts successful admissions. consume_written is a trusted caller report, not proof
of peer delivery or a generational receipt. There is no reset/reuse/activation API.
CandidateComplete means only that this local transcript was acknowledged.

## Executed evidence

All612 original tests passed in99 nonempty binaries, zero failures/ignored. The14
new bodies are6 typed-builder,6 exchange and2 frame tests. Fictional literal
vectors validate actual registry/tag/offer/Finish roles, exact aggregate budgets,
duplicates, presence, negative/out-of-domain IDs, partial drain, early/duplicate/
selected-pack refusal, first-frame coalesced-tail custody and lifetime settings
limits. One end-to-end original fixture constructs typed host data, queues framed
registry/tags/Finish, drains one byte at a time, decodes all three output roles and
accepts Finish only after the final byte. It is neither a socket nor client join.

Four teams reviewed complete new/affected production and all fixture bodies/helpers.
Rust/Cargo1.99 formatting, locked offline all-target check, no-run linking and
warnings-denied Clippy passed, CARGO_INCREMENTAL=0 and at most2 compiler jobs.
Serial tests used a fresh owned TMPDIR,2GiB virtual-memory/128MiB file/256 open-file
limits,180s outer execution timeout and5s kill grace; format60s/link240s. Local logs:
`/tmp/ironleaf-{fmt,check,link,clippy,tests}-m55.log`. Test-owned roots were empty
following successful cleanup. No registry dependency or lockfile was changed.

## Exact remaining handoffs

[MINIMAL_JOIN_FACT_CONTRACT.md](MINIMAL_JOIN_FACT_CONTRACT.md) requests bounded
release-pinned facts, with provenance, to unblock actual joining. The next missing
wire capability is complete JoinGame CB0x32 layout, especially previous-game-mode
absence/presence encoding and every ordered suffix/branch. Then establish required
spawn/abilities/view/inventory bootstrap roles and fields, empty-stack/components,
position flag/acceptance semantics, configuration order/omission and cipher/
compression transition boundaries. Teleport acceptance is correlation, not motion.

Semantic data must supply the dependency-complete required registry set; explicit
dimension/biome IDs, mandatory schemas and authored values; empty/fill block states
and properties, global IDs and classifications; item/components when placement is
enabled; cardinalities/static-versus-transmitted assignments; vertical sections,
heightmap and light rules. No actual ID0 or required omission is inferred. A16-high
slab does not establish dimension height or permission to omit empty sections.

[OPENSSL_WORKSPACE_INSTALL_PLAN.md](OPENSSL_WORKSPACE_INSTALL_PLAN.md) records the
owner-approved workspace-only3.5.9 build and exact acquisition blocker. Normal
HTTPS to openssl-library.org received managed proxy CONNECT403; no archive download,
extraction, installation or crypto probe occurred. Published archive digest and
inferred publisher route are separate from downloaded-byte verification. Setup
must enable official acquisition hosts; unknown redirect hosts must be inspected
normally. No bypass, global mutation,3.5.7 fallback or disabled adapter compilation
was attempted. Adapter/link/provider/dependency/license/advisory and application
side-channel qualification remain after native acquisition, independently of exact
26.3 authentication facts and separate live-account authorization.
