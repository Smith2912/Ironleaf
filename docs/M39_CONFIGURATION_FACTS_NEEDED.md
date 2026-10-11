# M39 finite configuration evidence request

Provide bounded factual excerpts only from the existing pinned references, with
direction, numeric ID and exact ordered fields for each row below. These are
requested roles, not an established 26.3 packet inventory. Do not substitute
historical IDs or whole generated files/data.

| Requested role | Specific facts needed |
| --- | --- |
| Client information/settings | Every field in order, integer width/sign/endian, enum values, language/string cap, optional and Boolean rules |
| Finish and finish acknowledgement | Each direction/ID, empty versus fields, prerequisites and exact transition/flush boundary |
| Known packs | Each direction/ID, count framing/cap, ordered namespace/name/version tuple strings and caps, response/subset/matching rule |
| Enabled features | Direction/ID, count framing/cap, identifier framing and grammar requirement |
| Registry data | Direction/ID, registry identifier, entry count, entry-name framing, optional value presence, exact NBT root mode and value bounds |
| Updated tags | Direction/ID, outer registry count, registry/tag identifiers, nested count framing/caps and numeric entry domain |
| Custom payload | Direction/ID, identifier/channel fields, rest versus length-prefixed bytes, independent payload cap |
| Keepalive and ping/pong | Each direction/ID, width/sign/endian, correlation/order/time semantics separately from layout |
| Disconnect | Direction/ID, structured component versus JSON string/NBT representation, root/name mode and text/value bounds |
| Cookies | Each direction/ID, key identifier, optional payload presence, byte-array framing and cap |
| Resource-pack requests/responses | Each direction/ID, UUID/URL/hash/prompt/required fields and order, optionals, status enum domain, caps and sequencing |

For every excerpt, distinguish facts supported by both pinned sources from caps,
enum values, encodings or prerequisites supplied by one source only. State absence
or opaque/unsupported field types explicitly. Supply exact source locators and
parent retrieval/custody date; no release identity number establishes a layout.

Existing allowed locators: mj41 revision
`bb8bb65f2eb6b959ee5661c8925eef11a67e2104` tree and named
`packet_schema.json`/`packets.json`, plus Dallas revision
`924e26d6b3bb8f97a5d1e73d6190b09879c2e1e2`
`data/pc/26.3/protocol.json`. Complete file imports, game implementation and
registry assets/data are excluded. The derived provenance remains an unverified
reference candidate, not official conformance or dataset permission.

## After the bounded parent relay

The initial request is historical. M39_CONFIGURATION_EVIDENCE now records nine
SB and thirteen CB supported candidate layouts; CB02 remains an explicit
unsupported structured component. The exact remaining requests are:

- CB02 disconnect: component grammar, valid unnamed-network root/tag types,
  recursive/count/text bounds, optional/reference rules and field exactness.
- CB13 show dialog: resolve registry-holder/reference versus direct NBT shape,
  exact field order, root/presence/framing and limits from both pinned excerpts.
- SB08 custom click action: resolve length-prefixed NBT versus Boolean-optional
  structure, exact identifiers/fields, root/presence and caps from both excerpts.
- Registry data: numeric ID and direction, registry/entry identifiers, count and
  optional-entry NBT layout/root plus limits. No missing numeric ID is inferred.
- Update tags: numeric ID/direction, registry/tag nested counts and identifiers,
  numeric entry domain and per-level/aggregate limits.
- Resource-pack push/pop or other requests: exact ID/direction and ordered UUID,
  URL/hash/required/prompt fields/optionals, component representation and caps.
  SB06 response statuses do not establish the missing request layout.
- Any other configuration entries in the parent-reported21CB/10SB inventory:
  names, direction, exact ID, ordered field types and caps, rather than inferring
  contiguous IDs or packet roles from the count.
- Known-pack CB count cap and matching/subset/ordering contract; feature/post-effect
  count caps and Identifier syntax; any semantic domain for transfer port.
- Login-to-configuration and configuration-to-play prerequisites, mandatory
  bootstrap ordering/omission, finish/ack activation and flush boundary; keepalive
  correlation/deadline, resource consent/fetch, cookie trust and conduct rules.

These require bounded layout/prose facts, not registry assets or generated data.
Current helpers do not establish negotiation, authentication or playable join.

A subsequent parent relay supplies agreed registry/tag/pack/report payload facts
in [M41_CONFIG_FACTS_RELAY.md](M41_CONFIG_FACTS_RELAY.md). That later custody record
supersedes the unsupplied-layout entries above; M39 production remains unchanged.
Nested codecs are the next slice. Bootstrap order, contents/omission, component
semantics and disputed dialog/custom-click remain unresolved.