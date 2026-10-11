# M41 nested configuration subset requirements

Pure clientbound payload codecs implement only candidate IDs07 registry data,
0e tags,08 resource-pack removal,09 addition and10 report details from the bounded
M41_CONFIG_FACTS_RELAY. Payloads exclude packet ID/framing. No server links,
dialogs/custom-click discrepancies, target resolver, authentication or session
transition is enabled. Prompt/registry NBT is opaque structural evidence, not
validated component/registry meaning; scalar roots are not promoted to components.

NestedLimits independently bounds full payload, all schema list entries combined,
all outer UTF-8 and NBT-name/string bytes combined, all root bytes combined, all
root nodes combined and traversal work. Original hard ceilings are payload2097151,
entries4096, nodes65536, work134217728; text/NBT bytes cannot exceed payload.
Per-root NbtLimits adds field bytes, depth1..64, nodes<=65536, collection<=4096
and raw string<=65535. Zero aggregate/per-field quotas are valid refusal policy.

Counts are nonnegative VarInts admitted before traversal. Nested tag groups, tags
and IDs count against one entry quota, not reset per level. Ordered duplicate names
and ID bit patterns remain visible; no deduplication, registry lookup, Identifier
grammar, negative-ID meaning or known-pack semantics is invented. Report count32,
key128/value4096 and resource URL32767/hash40 unit caps follow the scoped relay.

Optional registry values and prompts use explicit Boolean presence, followed by
unnamed network NBT; TAG_End is not an absence sentinel. Before root traversal,
slice remaining input to min(field root cap, remaining aggregate root bytes).
Precharge that window length*(configured depth+3); reduce field node allowance to
remaining aggregate nodes and field string cap to remaining text quota. Structural
prefix parsing plus typed lazy traversal validates every name/string as modified
UTF-8 in original DataInputCompatible mode, retaining raw/unpaired UTF-16 units.
Reject malformed bytes without standard UTF-8 substitution or normalization.

Decode allocates no heap and consumes payload exactly. Private borrowed views can
only arise through validation; iterators return bounded Results and reparse under
captured policy per invocation. Encoded-view equality compares bytes/count, not
semantic normalization or policy equality. Caller repetition has no lifetime-wide
CPU quota. Every writer uses private Readers and CURRENT limits; it never parses
through a captured high-budget public iterator before current admission.

The first writer pass validates/counts complete fields before fallible exact Vec
reservation. It checks that the identical immutable second pass fits remaining
work before allocation; fill inherits remaining work. Thus both passes together
share one work quota. Entries/text/root byte/node caps describe the logical packet
and reset for the second validation pass. Conservative allowances are not elapsed
time or complete instruction counts; fixed scalar reads are bounded by shape.

Ten independent prospective nested fixture bodies and three parent frame bodies
remain compile-only source. No helper, test, scenario, filesystem, callback,
provider, network or game runtime is executed by this team. No registry contents,
URL fetch, consent, pack application or playable negotiation is established.
