# M24 recovery proposal review

World authored the original design; root, protocol and simulation independently
read it against the current M21 storage/checkpoint boundaries. No remaining design
correction was found. An initial publication wording concern was resolved: ordinary
rename does not establish no-clobber publication. The proposed final plan and mark
use direct create_new, retain partial final files as InvalidEvidence, and never
overwrite occupied evidence. This is still a proposal, not an implemented writer.

Review covered exact raw BEFORE/AFTER envelope identity (including body and absence),
generation succession, full bounded plan identity in a mark, raw-reader/encoder and
compare gaps in current HostStore, staged dirty-owner custody, ordered partial
receipts, unknown outcomes, copied/replayed/overlapping plans, bounded discovery,
allocation/retention/work quotas and explicit operator inspection/quarantine.

The stronger proposed mode requires acknowledged plan file and directory sync
before target replacements. Current Windows std-only directory uncertainty blocks
that mode. Selecting platform capability, freezing format/API and durable namespace
issuance, raw compare implementation and recovery admission are separate future
gates. A marker or compiler cannot establish physical durability or crash atomicity.

No Rust code, utility API, dependency, fixture or filesystem behavior changed.
No test/compiler/socket/callback/provider/runtime/filesystem scenario ran for M24.
M23's already-reviewed compiled source and executable remain the exact same candidate.
No automatic data deletion, rollback, repair, replay, deployment or operator action
was authorized or performed by this proposal. No external recovery implementation
or game source/data was read or imported; existing provenance remains accurate.
