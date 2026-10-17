# M59 bounded caller-declared configuration preamble

## Finite observation and local policy

The parent thread `01a126bf-58ed-75ba-813a-af12a7d34007` relayed a contained
Java 26.3/protocol 777 synthetic offline observation on 2026-10-11: CB01 custom
payload (reported brand), CB0d Features, CB0f KnownPacks, client SB07 selecting
zero packs, 32 CB07 RegistryData packets, CB0e Tags, CB03 Finish and client SB03.
The separate reference worker owns collection, containment and artifacts. This
executor received finite role/count/order facts, not registry or tag bodies.
That single sequence does not establish mandatory ordering, a required registry
set, permitted omission, semantic schemas, online authentication or client parity.
Previous-game-mode encoding remains unresolved and is outside this change.

M55's hard cap of 32 caller packets cannot represent even the observed registry
count plus Features and Tags. M59 raises the original hard cap to 64 caller
packets. The caller still supplies a smaller maximum_plan_frames when desired;
the combined preamble and post-reply plan count against it. The fixed empty-pack
offer and Finish are two additional frames. No separate required or maximum
32-registry rule is inferred from the observation.

The existing ConfigurationExchange::new constructor preserves M55's offer-first
behavior, including optional Features after the reply. The explicit
new_with_preamble constructor additionally permits at most one caller-supplied
minecraft:brand CustomPayload and at most one Features packet before the offer,
in either caller-declared relative order. This channel allowlist, multiplicity
and placement are narrow original policy, not a complete release requirement.
Brand rest bytes remain opaque under existing codec limits; no inner brand
format, default brand value or semantic validity is invented. Features may
appear only once across the preamble and post-reply plan.

The complete preamble and fixed offer share SendingOffer output custody.
KnownPacks is accepted only after every byte drains by caller-reported write
counts. The post-reply RegistryData/Tags/Finish buffer retains its prior drain
and acknowledgement guards. The 1 MiB aggregate queued-byte cap, 1 MiB semantic
validation-work cap and 64 accepted-inbound-frame cap remain unchanged, with
current per-packet codec limits. The queued-byte cap is not an allocator peak
bound. Requests, unknown packets and unsolicited responses remain refused;
there is no inbound custom-payload event or automatic response.

## Original verification and remaining gates

Fixtures use independently authored fictional registry names, present empty
compound values, opaque brand bytes and explicit feature/tag inputs. They are
not captured game registry data or valid-world claims. Five new regression bodies
cover the 32-registry/brand/Features/Tags shape at exactly 35 caller packets and
429 queued bytes, one-under quotas, both preamble orders, partial offer drain,
preserved legacy Features placement, duplicate/unsupported roles, current
list/rest/payload/frame limits, zero semantic work, combined 64/65 packet bounds
and refusal custody in all four active phases. The six prior exchange bodies
remain, with their old hard-limit rejection updated from 33 to 65.

Rust/Cargo 1.99 formatting, locked offline all-target check, no-run linking and
warnings-denied Clippy passed. All 631 original tests passed across 103 nonempty
binaries, zero failures or ignored. Incremental compilation was disabled and
compiler jobs capped at two; tests ran serially in a fresh owned TMPDIR with
2 GiB virtual-memory, 128 MiB file and 256 open-file limits. Format timeout was
60 seconds, check/Clippy/test 180 seconds and no-run linking 240 seconds, each
with five seconds of kill grace. The test-owned root was empty after cleanup.
Logs are /tmp/ironleaf-{fmt,check,link,clippy,tests}-m59.log; metadata is
/tmp/ironleaf-metadata-m59.json. Metadata confirms ten original internal packages,
the root proprietary license-file and disabled publication. No external dependency
or lockfile changed. Four teams review all eight changed paths before publication;
GitHub privacy and the expected rewrite/main/review refs are verified before a
normal push. The commit receipt supplies the resulting exact remote SHA.

This remains an isolated uncompressed candidate transcript. LoginGate and live
configuration/play activation are unchanged. The existing tag-ID policy still
requires a corresponding transmitted registry and an in-domain entry index;
static-registry tag semantics and actual registry requirements remain unresolved.
No game/reference launch, account operation, implementation/schema import,
dependency, lockfile, native installation or license change is part of M59.
The private proprietary scope and preserved historical notices remain as recorded
in LICENSE, THIRD_PARTY_NOTICES.md and the provenance ledger. Main, review branches,
default branch and Railway remain separate.
