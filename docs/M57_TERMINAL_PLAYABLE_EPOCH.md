# M57 refuse unpublishable mutations at the terminal epoch

A coherent PlayableOwner loaded at u64::MAX previously accepted block/actor edits,
then failed every checkpoint because no next generation exists. That let confirmed
saved state become permanently unpublishable dirty state. The same condition arose
after a successful final publication from MAX-1 to MAX.

The common mutation guard now returns typed PlayableOwnerError::GenerationOverflow
before edit, inventory transfer, position staging or checkpoint effects. Existing
Frozen uncertainty takes precedence. The final confirmed snapshot remains readable
and permits existing trusted-host reconnect grants; this grants no future mutation
or authenticated identity. is_frozen retains existing conservative host-failure and unconfirmed-sync
semantics, not epoch exhaustion. A generation below MAX retains the existing behavior,
including publication of the final MAX epoch. No file format or epoch reset changes.

## Evidence and remaining gates

All626 original tests passed across103 nonempty binaries, zero failures/ignored.
Two new owned-filesystem fixtures use authored original records encoded with the
existing codec, one fictional identity, a populated actor and a two-slot inventory. The terminal
load fixture refuses all four mutation operations with exact before/after world,
actor, inventory, revisions, generation, confirmation and saved-byte comparisons;
no temp file appears. The penultimate fixture performs block/position/inventory
changes, publishes MAX, repeats refusals, drops the owner and reloads through a
fresh sync barrier. It verifies saved contents and restored metadata, then repeats
refusals. Both permit the existing trusted-host reconnect grant from the confirmed
snapshot. Both emitted final success markers in this executor, proving confirmed
filesystem branches actually ran rather than conservative uncertain-sync returns.
The encoded seed does not prove a previous clean shutdown or crash recovery.

Four-team review passed for production, both complete fixture bodies/helpers and
evidence docs. Rust/Cargo1.99 format, locked offline all-target check, no-run linking
and warnings-denied Clippy passed. Serial tests used CARGO_INCREMENTAL=0, at most
2 compiler jobs, a fresh owned TMPDIR,2GiB virtual-memory/128MiB file/256 open-file
limits and180s outer timeout with5s kill grace (format60s/link240s). Logs:
/tmp/ironleaf-{fmt,check,link,clippy,tests}-m57.log. The test root was empty after
cleanup. No dependencies, lockfile, wire codec or file format changed.

A four-team bounded source inspection otherwise found no confirmed robustness
failure in configuration, palette/actor/motion or status transport. This is a scoped
review, not exhaustive safety or runtime compatibility proof. The configuration
semantic budget counts entry/name/ID validation rather than every fixed loop visit;
structural work and plan-frame caps independently bound empty registry traversal.
The trusted-host position primitive intentionally lacks geometry checks and must
not be presented as validated client movement. Actual runtime deadline/OS cleanup
behavior was not exercised by the pure transport fixtures.

The parent reports the separately assigned reference experiment blocked before
launch because external-network/DNS containment was unavailable; no new Login,
Configuration or Join observations exist. [Acquisition plan and prerequisite
failure](PROTOCOL_FACT_ACQUISITION_PLAN.md). Public prose and existing source do
not resolve complete Join/bootstrap fields, required registry schemas/IDs or
section/light semantics. Authenticated cipher/session and compression gates remain
independent. OpenSSL acquisition is still paused pending confirmation of published
permissions. No install, native retry, game server, reference or real account ran.
