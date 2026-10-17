# M28 world-team source review

Reviewed the original bound-block queue prototype and eight prospective fixture
bodies as source text. At initial review the files were outside Git/Cargo under
`task/m28-draft`, pending separate M27 publication. No compiler, helper, filesystem
scenario, callback, test, socket or runtime was executed by this reviewer. This
review establishes source properties, not observed gameplay or interoperability.

No required production correction was found. The source uses private binding
tokens selected by the trusted host, stores unresolved requested commands, and
resolves them against current immutable Bindings and Actors at dispatch. Expected
actor revision is compared exactly; the actor's current integer cell must be
resident in this interaction session. Reach is a caller-selected original Chebyshev
policy, computed with signed i64 differences and absolute values that safely cover
all i32 coordinates. Neither residency nor reach establishes game permissions.
No parsed identity, inventory cost, block rule, authentication or vanilla reach
claim is added. The host chooses the correct actor/world association externally.

The whole requested batch checks queue count, checked dispatch-step successor and
conservative operation/actor-query credits before effectful work. Four actual-count
vectors are fallibly reserved before effects. Every requested command, including
one that might later fail authority, is submitted to M27's shared pure count/fanout/
coordinate preflight before readonly authority queries. This deliberately reserves
seven possible notices per requested command and rejects world-edge coordinates
conservatively. It does not turn rejected authority into an edit.

Authority admission queries can precede a later whole session-step rejection; those
queries have no mutation, loading or saving effects. Every outer dispatch error
retains pending requests, dispatcher/world steps, notices and caller credits. The
admitted filtered commands are applied in exactly one `ResidentInteractions::advance`,
preserving normal serial CAS dependencies. Authorized conflicts, unloaded targets
and individual session failures are accepted per-command outcomes, rather than whole
rollback. Changed writes alone append the existing ordered M27 notices.

Original queue indices are constructed from bounded pending enumeration and stored
in a private mapping vector. The outcome vector already contains one entry per
requested intent. Returned M27 results replace corresponding admitted placeholders
using those private indices, and the accepted world step is copied to every output.
M27's private result-count contract returns exactly the admitted command count, so
the merge accesses initialized bounded entries. The defensive Invariant placeholder
is an individual outcome, never a fallible outer error following writes. Under the
current exact contract it is overwritten for every admitted intent. No allocations,
queries or returned whole errors occur after successful world effects; only bounded
assignments, checked-preflight-supported credit subtraction, step assignment and
queue clearing remain.

Empty or entirely rejected-authority dispatches advance only the queue's logical
step and skip the zero-command world advance. Entire accepted batches consume their
conservative operation/query credits, including rejected authority, and remove all
requests. Pending cancellation removes requests only; it cannot undo accepted world
changes or notices. Immutable Actors/Bindings borrows remain valid throughout the
synchronous admission and world step. Block CAS changes no actor position, inventory,
revision or dirty checkpoint metadata, and there are no callbacks that can revoke a
grant during that call. Revocation affects the next dispatch. Adding actor-mutating
commands or callbacks would invalidate this proof and require a new contract.

The first seven source fixtures cover revocation/regrant and foreign registries;
retirement/reuse and stale actor revisions; same-cell serial CAS/conflict/order;
whole work/fanout/boundary/session rejection; unloaded actor residency, negative
chunk routing and signed extreme exact/below reach; revoked queued support proposals;
and zero/full queue admission, cancellation and empty dispatch. Their bounded
fixture directories are owned direct children of a verified temporary root, with
cleanup limited to those owned roots. None of these scenarios was executed. A mixed
invalid/authorized batch was suggested as additional mapping-hole evidence; no
production defect was inferred from its initial absence. The eighth final body now
checks that live requests at indices zero and two execute serially around a revoked
middle request: results retain all original indices, world step remains one, the
two changed writes create 14 notices and all three requests spend credits. Both
actors' revisions remain unchanged. Final additions to earlier bodies check a zero
per-dispatch cap preserving queued work and a stale-revision world-edge request
rejected by conservative coordinate preflight before authority queries. All eight
final bodies were reviewed without required correction.

Logical queue/work limits are not allocator ceilings, elapsed-time bounds, global
termination or actual authority proof. Caller repeated scheduling may cycle under
the existing support policy. LoginGate remains blocked, the status executable has
no gameplay entry path, and recovery/durability remain independent unresolved gates.
Only original authored source and existing Ironleaf contracts were read; no game
implementation, archive, registry, extracted data or external dependency was used.
