## Description

Adds typed borrowed NBT views and bounded modified UTF-8 validation to the
original tree. Full structural validation precedes private container construction;
lazy views preserve signed values, float bits, ordering and duplicate raw names.
First-match lookup and unique-match lookup have separate explicit semantics.

Canonical encoding and documented DataInput group acceptance are separate modes.
Validated UTF-16 units preserve surrogates; optional scalar iteration reports
unpaired units without replacement. Reader helpers commit only after success.
Production parsing/inspection allocates no heap memory. Root modes remain explicit;
no Minecraft packet schema, Anvil compatibility or durability is claimed.

Verified official metadata establishes Java 26.3 protocol 777 and world data
version 5023 through a separate identity API. Supported profile selection still
fails closed because packet schemas are unverified. The experimental session
remains caller-profiled.

The imported fork previously provided a server; this branch provides seven library
crates and an architecture plan, without a runnable server.
The fork remains on main/review branches and the existing Railway baseline.

Java 26.3 is the requested comparator, with release/profile evidence unresolved.
New public codecs have no inherited runtime callers. No Minecraft gameplay,
storage format or plugin events migrate in this milestone. The branch-wide
replacement intentionally removes the imported runtime and deployment files from
this tree and must not be merged as an ordinary compatibility fix.

## Testing

Seven crates and 91 test functions compiled/linked without execution. Formatting,
workspace/all-target checks and clippy with warnings denied passed. Exact M4
compile-only commands and source-review evidence are recorded in VALIDATION.md.
Four teams
completed implementation and cross-review. See docs/VALIDATION.md for commands,
review findings and their resolution.
No vanilla oracle, tests, server or clients were run. No compatibility or
performance claim is made. This library-only milestone has no in-game surface,
so no gameplay capture is possible yet. Human review and PR opening are reserved
to the owner; future player-visible slices need the owner's in-game checklist
and screenshot/recording before their PRs are ready.

> This description was drafted by an AI agent (Codex, GPT-6).
