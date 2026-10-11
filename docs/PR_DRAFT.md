## Description

Begins the owner-requested original Ironleaf Rust implementation in a separate
tree on an isolated rewrite branch. The imported fork previously provided a
server; this branch provides only a bounded wire library and architecture plan.
The fork remains on main/review branches and the existing Railway baseline.

Java 26.3 is the requested comparator, with release/profile evidence unresolved.
New public codecs have no inherited runtime callers. No gameplay, tick side
effects, storage or plugin events migrate in this milestone. The branch-wide
replacement intentionally removes the imported runtime and deployment files from
this tree and must not be merged as an ordinary compatibility fix.

## Testing

See docs/VALIDATION.md for exact compile-only commands and source review.
No vanilla oracle, tests, server or clients were run. No compatibility or
performance claim is made. This library-only milestone has no in-game surface,
so no gameplay capture is possible yet. Human review and PR opening are reserved
to the owner; future player-visible slices need the owner's in-game checklist
and screenshot/recording before their PRs are ready.

> This description was drafted by an AI agent (Codex, GPT-6).
