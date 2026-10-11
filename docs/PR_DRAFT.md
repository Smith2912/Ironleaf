## Description

Adds a bounded internal chunk snapshot codec and atomic decode/restore boundary
to the original Ironleaf tree. Its versioned ILCS layout preserves complete
signed coordinate and opaque state domains, rejects malformed/noncanonical input,
and caps bytes and entries before fallible allocation. It performs no file I/O
and claims no NBT/Anvil compatibility or durability.

Verified official metadata establishes Java 26.3 protocol 777 and world data
version 5023 through a separate identity API. Supported profile selection still
fails closed because packet schemas are unverified. The experimental session
remains caller-profiled.

The imported fork previously provided a server; this branch provides six library
crates and an architecture plan, without a runnable server.
The fork remains on main/review branches and the existing Railway baseline.

Java 26.3 is the requested comparator, with release/profile evidence unresolved.
New public codecs have no inherited runtime callers. No Minecraft gameplay,
storage format or plugin events migrate in this milestone. The branch-wide
replacement intentionally removes the imported runtime and deployment files from
this tree and must not be merged as an ordinary compatibility fix.

## Testing

Formatting, workspace/all-target compilation, compilation/linking of 60 test
functions with `--no-run`, and clippy with warnings denied passed. Four teams
completed implementation and cross-review. See docs/VALIDATION.md for commands,
review findings and their resolution.
No vanilla oracle, tests, server or clients were run. No compatibility or
performance claim is made. This library-only milestone has no in-game surface,
so no gameplay capture is possible yet. Human review and PR opening are reserved
to the owner; future player-visible slices need the owner's in-game checklist
and screenshot/recording before their PRs are ready.

> This description was drafted by an AI agent (Codex, GPT-6).
