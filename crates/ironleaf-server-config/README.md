# Prospective closed server configuration

Pure dependency-free parser, isolated from the production workspace for owner
review. No launcher, filesystem operations, environment reads or networking.
Admission has exactly one variant, `Closed`; no argument enables gameplay.

Required separate-token arguments: `--bind <literal IPv4/IPv6>`, `--port <1..65535>`,
`--fresh-world-root <absolute non-root path without dot components>`.
Explicit wildcard/nonloopback addresses are syntactically permitted for a future
host policy review; parsing never binds them and never changes admission.
No environment mapping, DNS, shell expansion, or implicit address/port defaults.

Optional repeated `--allow-uuid <hyphenated UUID>` supplies at most 64 distinct,
non-nil identifiers. Hex case is normalized through bytes; duplicates are refused.
An omitted allowlist is empty. Membership grants no authorization and must only
be compared with an authenticated service-bound identity by the future host.

Optional single-occurrence finite limits (defaults / upper bounds):

| Flag | Default | Upper bound |
| --- | ---: | ---: |
| `--connections` | 4 | 4 |
| `--pending-auth` | 2 | connections |
| `--auth-seconds` | 10 | 10 |
| `--session-seconds` | 30 | 30 |
| `--play-envelopes` | 16 | 16 |
| `--frame-bytes` | 4096 | 4096 |
| `--input-bytes` | 8192 | 8192 |
| `--output-bytes` | 65536 | 65536 |

All limits are positive decimal integers. Session duration must cover auth duration;
input/output limits must cover a frame plus three prefix bytes. Changing connections
to one also requires reducing pending auth to one. Limits are configuration metadata,
not enforced runtime counters or evidence that bootstrap fits these budgets.
These caps deliberately preserve bounded M80 design assumptions; extended play
requires a separately reviewed implementation and policy.

`parse(&[&str]) -> Result<ServerConfig, ConfigError>` requires all explicit fields,
rejects unknown/duplicate flags, and bounds total input to 160 tokens/4096 bytes.
`ServerConfig` has private fields and getters; debug output redacts root/UUIDs.
`validate_separation(&[&Path])` rejects lexical ancestor/descendant overlap with
caller-supplied protected roots. Host owner must invoke it with legacy/source roots
and independently prove freshness, resolve symlinks, establish owned storage and
reject existing worlds before any activation. Parser validation proves none of that.

Integrator handoff: review caps/policy, add workspace membership/dependency, remove
the isolated `[workspace]` table when adopting, and choose CLI/file/env precedence.
Do not connect allowlist membership to an admission bypass. Preserve closed gates
and the stopped M77 runtime qualification boundary. No fixture launch is provided.
No gameplay, credentials, listener, Railway or deployment authority follows.
