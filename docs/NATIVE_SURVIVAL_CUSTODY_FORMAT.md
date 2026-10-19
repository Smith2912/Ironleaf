# Original survival custody record, proposed v1

This unactivated storage component defines `ILSR` followed by version byte 1.
It wraps a resource-free original `ILPR` v1/v2 record and complete survival
metadata. It does not modify ILPR versions 1/2/3, ILPF files, writer locks,
generation receipts, legacy profiles or launcher defaults. It supplies no native
menu, authentication, migration, fresh-world fallback or filesystem writer.

The trusted caller supplies bounded limits and an exact profile to
`decode_survival_record_for`. A saved profile never selects active policy.
The 16-byte opaque binding identifies caller-selected rules, including any
nonserialized mining timings, and has no native or cryptographic meaning.
All item and block IDs are opaque, finite and caller-bound; none are native facts.

The profile orders items as log/planks/stick/table/cobble/wooden-pick/stone-pick
and states as air/log/natural-stone/cobble/planks/table. It includes separate tool
durabilities, stack capacity 4..64 and up to eight distinct protected solid states.
Only explicit protected states are outside transform accounting; unknown states
refuse. The base contains one actor, 41 player roles plus its cursor, one identity,
and optional unchanged motion entries. Nine table cells are separate custody.
Nonempty cells represent retained withdrawal custody; active menu/context/action
permission is never serialized. Ground tick, IDs, counts and availability persist.

Original conservation vectors are log 8/0, plank 2/0, stick 1/0, table 8/0,
wooden pick 8/0, stone/cobble 0/1 and stone pick 2/3 (wood/stone).
All world/player/cursor/table/ground holdings plus explicit destruction equal
source. For each tool type independently, live+broken=issued,
remaining-wear+spent-wear=issued-wear and issued*durability=issued-wear.
All sums/products are checked; tools cannot offset another type's loss or repair.
These are original authored policy invariants, not physical mass or vanilla proof.

All integers use fixed-width big endian encoding. The fixed header is 416 bytes:

| Section | Bytes |
| --- | ---: |
| ILSR/version/base-length | 9 |
| Rule binding, 7 items, 6 states, 2 durabilities, capacity, protected count+8 states | 113 |
| Ledger revision, source/destroyed vectors, two four-counter tool budgets | 104 |
| Ground revision/tick/next-ID/count | 28 |
| Nine cells, presence plus 17-byte stack each | 162 |

The unchanged encoded ILPR base follows, then 45 bytes per ground entry, using
the existing original ground-field layout. Empty table cells and unused protected
positions are all zero; unknown version, tags, aliases, trailing bytes or excess
length/counts refuse. Outer limits never exceed existing storage limits (1 MiB,
256 ground entries). The caller separately bounds tool durability. Exact one-actor
shape and complete equations are required for encoding and decoding.

Outer count/extents are checked before nested base decoding. The existing bounded
decoder allocates the validated base world/actor record; all ground entries and
equations are validated before allocating the ground vector. This component does
not claim allocation-free validation or disk crash recovery. Output is privately
allocated and errors leave the borrowed input/typed record unchanged.

Package A2 integration types are still a separate branch. The DTO is parametric
and must be explicitly bridged after A2 freezes, with exact trusted policy and
motion restoration, generation fences and complete host output admission. This
format cannot read, convert or overwrite the protected generation-four live save.
Actual temporary-disk fault tests, Unix directory durability, native profile/menu
bindings and real-client gather-to-reconnect remain later acceptance gates.
