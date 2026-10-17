# M27 original resident interaction review

Reviewed `integration/src/resident_interactions.rs` against the existing authored WorldSession, simulation CAS, original terrain and point-movement contracts. No required source correction or interface blocker was found. This team authored eight independent connected fixture bodies in `integration/tests/resident_interactions.rs`; none was executed. The lead owns module exports, formatting and compile-only checks. No filesystem fixture scenario, callback, runtime, helper/oracle or external research was executed by this worker.

## Owner and mutation boundary

ResidentInteractions owns the complete WorldSession and a bounded notice FIFO. Its public session accessor is readonly. Notice constructors can be public structural values without establishing provenance because the owner exposes no ingress accepting those values or caller-supplied BlockEvents. Advance publishes from the results of its own exact private session step only. Mutable session access first cancels every pending notice and reports the count; this prevents continuing old dependency work after an external mutation. It does not undo accepted edits.

Construction fallibly reserves the full configured FIFO and returns the consumed session inline on allocation/capacity failure. A blocked finish returns the complete interaction owner, including notices and dirty residents. With no pending notices, finish returns WorldSession; it does not clear dirty editors. The session's own finish gate still returns dirty custody. Process ownership is neither authentication nor permission establishment.

## Advance and drain bounds

Advance checks command count, checked seven-per-command fanout plus existing pending count, queue capacity and every center/negative-X/positive-X/negative-Y/positive-Y/negative-Z/positive-Z coordinate before allocation or world writes. Boundary rejection is conservative even for a would-be conflict or no-op. Staging allocation and the existing session result reservation precede accepted mutation. The FIFO's constructor reservation covers every possible resulting notice, so publishing notices after an accepted CAS requires no new allocation. Actual changed Applied results create seven notices in fixed order; no-op Applied, conflict, unloaded target and other failed attempts create none. Duplicate notices remain in command order. Accepted independent errors preserve earlier successes; there is no whole-batch rollback.

Drain checks requested prefix policy, checked two-query allowance, notice/query/proposal credits and actual result capacity before charging, popping or querying. The selected prefix spends one notice, two queries and one proposal allowance per entry without refund, even for unavailable, irrelevant or boundary results. Reports distinguish charged allowances from actual queries/proposals. Evaluation queries currently resident state only; dependent cells may query checked y-1. At most one proposal results from two queries. No load, save, mutation, callback, automatic replay or recursive propagation follows from evaluation. Query arithmetic remains bounded by the checked reserved allowance.

The support policy is explicitly original: three caller-selected opaque states determine dependent, supported and replacement meanings. It supplies no vanilla tags, falling-block rule, loot, inventory, fluid/light update, entity physics or continuous collision. The returned BlockCommand carries the observed state as expected; the trusted caller must submit it in a later explicit normal advance. Intervening edits become ordinary CAS conflicts. Newly accepted changes can add future notices but cannot trigger an unbounded fixed-point loop inside either call.

## Eight connected source bodies

- Changed/no-op/conflict/unavailable attempts produce exactly fourteen ordered notices for two real changes, retaining duplicate neighborhoods and two dirty editor revisions.
- Conservative fanout, command limit, coordinate boundary and lower session step policy reject before changes; pending work, blocks and logical step remain intact.
- Insufficient drain credits preserve the FIFO; partial drain retains its suffix, charges four queries despite three actual calls, and covers both supported cells and one unsupported proposal in a subsequent prefix.
- Negative unloaded neighbors report typed errors without implicit residents or dirty-token changes. A notice at minimum y reports Boundary before a below-coordinate overflow; accepted error work is consumed.
- Readonly support proposals require a later advance; an intervening edit produces a stale CAS conflict and no additional notices.
- Generated original resident terrain connects proposals, dirty checkpoint token invalidation and original point motion: a blocked downward cell becomes clear only after explicit accepted removal.
- Impossible constructor capacity returns the dirty session/token intact; blocked finish returns pending work and then the session's dirty finish gate preserves complete custody.
- Explicit access cancels pending notices before external session edits; zero limits admit empty steps/drains and reject nonempty commands.

Prospective filesystem helpers use a canonical temp parent, checked process counter, at most 32 exclusive child creation attempts and cleanup restricted to that verified owned direct child. These are authored source scenarios, not observed filesystem results. No persisted-generation or directory-sync success is fabricated by these fixtures.

## Remaining gates

Private logical step exhaustion, allocation-fault injection and existing BTreeMap allocation behaviour remain source-reviewed or pre-existing limitations, not executed evidence. Compile success cannot establish runtime scheduling, filesystem cleanup/error behaviour, crash durability, game rule correctness or protocol interoperability. Notice work and dirty checkpoint custody remain separate from M25/M26 recovery observation and its blocked mutation authority. M28 may separately connect trusted actor binding to this owner; M27 provides no identity, revocation or authenticated play transition by itself.
