# M33 occupancy-gated joint placement

Trusted immutable body policy joins the existing trusted block-shape/item policy.
Proposal first captures ordinary M31 placement and exact stack evidence, then
inspects every live actor body without changing owners. It stores aggregate actor
change revision and world session step. Both must match before action occupancy
inspection, then existing current authority/reselection/item/target staging runs.
The immutable catalog references remain identical throughout the proposal lifetime.

Any actor admission, retirement, motion or inventory change conservatively stales
the proposal. Any accepted world step also stales it, including a step whose CAS
did not change a block. These original conservative checks do not assert vanilla
tick/body rules. New proposal creation is required after either revision changes.
An unchanged proposal rejected for notice/work capacity can retain custody for a
fresh-work retry. Rejected readonly/staging work is spent, never refunded.

All occupancy failure paths precede joint staging. Existing joint preparation
errors reconstruct the occupied proposal inline, preserving item and geometry
evidence without a fallible allocation to report rejection. Successful joint commit
has no later occupancy query, callback, validation or returned error. No persistent
action is added; dirty owners and ordered partial record receipts stay explicit.

Body offsets use actor cell corners, not inferred Minecraft eye/body dimensions.
All live actors, including the placer, require an explicit body mapping. Boundary
contact blocks or allows according to trusted host TouchPolicy. Runtime, vanilla
parity, authentication and durable recovery remain unverified or blocked.
