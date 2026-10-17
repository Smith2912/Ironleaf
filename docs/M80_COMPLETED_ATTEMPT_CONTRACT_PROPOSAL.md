# M80 completed-attempt contract proposal and closed continuation preparation

Status update: parent reviewed and approved the success-only contract, including
attempt-local lookup completion with residual async teardown retained by the same
bounded worker. The current consuming implementation and qualification limits
are in [M80 bounded-session source handoff](M80_BOUNDED_SESSION_SOURCE_HANDOFF.md).
The proposal below preserves the decision/source trace; earlier pending or
not-implemented wording describes the preparation phase, not the current source.


Base is accepted M79 commit `97d1bb29c179e20eb7e8b1dd44e4e262561901e9`, tree
`97fe407d5195c8a64e458a6e24305afec5245537`. Parent assigned independent contract
review after M79 acceptance. This is a concrete proposal for that review, not an
approved cleanup capability. No new resolver/backend/process/resource domain is
implemented and no admission gate is relaxed by this checkpoint.

## Success contract and bounded failure contract

The successful path needs completion of **this attempt's authentication work**,
not destruction of every runtime thread/client cache/native NSS object. Under the
exact locked graph and current transport policy, successful complete discovery
and verification responses establish completion of their awaited GAI lookup jobs.
They do not establish completion of every client background task. Treat these as
two distinct facts rather than requiring new infrastructure for a successful GET.

Proposed success preconditions: one physical same-socket/cipher owner, one burned
composition in a fresh bounded native worker, no prior or concurrent HTTP attempt
in that worker, exactly two sequential fixed-host GETs, no proxy/redirect/retry,
HTTP/1 only, disabled connection pooling, each response200/expected URL/validated
head/complete bounded body EOF, matched generation/role/name/hash custody, and
original auth deadline/cancellation checks through final consuming release.
A success capability attests completed attempt-local resolver work and released
Rust bodies/permits; it does not attest dispatcher join, native-global teardown,
worker emptiness, descriptor exclusivity or host qualification.

Cancellation, timeout, error, dropped request future or unknown completion never
produces that capability and never admits play. The same socket/cipher closes and
attempt remains burned. Outer owner retains worker/cleanup capacity until bounded
whole-worker termination, awaited reap and domain emptiness are confirmed under
the separately reviewed host contract. An auth deadline is not itself completed
cleanup. No failed worker is reused to obtain a later success capability.

## Exact pinned source trace

Source root is `/workspace/tooling/cargo/registry/src/index.crates.io-1949cf8c6b5b557f`.
The locks pin reqwest0.13.5, hyper-util0.1.21 and Tokio1.53.2; current manifest
selects rustls/query with no Hickory/custom resolver. This is read-only source
inspection, not execution or a new library qualification receipt.

| Evidence | Pinned source location |
| --- | --- |
| Default GAI resolver selected | reqwest-0.13.5/src/async_impl/client.rs:426-443 |
| Reqwest awaits GAI result | reqwest-0.13.5/src/dns/gai.rs:22-30 |
| One blocking to_socket_addrs lookup; success awaits JoinHandle | hyper-util-0.1.21/src/client/legacy/connect/dns.rs:117-148 |
| Resolution/list collection precedes connection | hyper-util-0.1.21/src/client/legacy/connect/http.rs:559-577 |
| IPv4/IPv6 race uses already resolved addresses and inline TCP futures | same http.rs:731-755,978-1007 |
| Zero idle capacity disables pool | hyper-util-0.1.21/src/client/legacy/pool.rs:114-139 |
| Disabled pool bypasses detached background-connect race | hyper-util-0.1.21/src/client/legacy/client.rs:391-400 |
| Disabled pool skips separate readiness task | same client.rs:348-362 |
| HTTP/1 dispatcher still spawned | same client.rs:569-596 |
| Tokio executor discards dispatcher join handle | hyper-util-0.1.21/src/rt/tokio.rs:117-127 |
| GAI drop aborts but cannot stop a started blocking job | hyper-util connect/dns.rs:158-161; tokio-1.53.2/src/task/blocking.rs:106-120 |
| Dropped JoinHandle detaches | tokio-1.53.2/src/runtime/task/join.rs:18-36 |

The global CLIENT in original `scratch/http-candidate/src/transport.rs` persists.
A successful current request cannot certify previous/concurrent abandoned attempts.
The fresh one-composition worker restriction is therefore part of the proposed
contract and must be enforced by private ownership, never a caller assertion.
The completion producer should own a noncloneable per-attempt transport capsule
that admits only these two sequential roles. Review either an exclusive shared-
client lease covering every request entry, or a private per-attempt Client using
the same existing builder/backend (no exported client handle). The latter naturally
excludes earlier/concurrent work on that Client without introducing a resolver
backend. Failure permanently burns the capsule and produces no completion. This
capsule is a proposed owned interface, not code introduced in this checkpoint.
Its existing externally owned runtime retains the at-most-two successful
HTTP/1 dispatchers through the finite session; their join is not claimed. If review
requires observing dispatcher completion before play, current reqwest supplies no
join producer: review that precise seam separately. An explicitly owned resolver
is only needed if adopting a contract that observes lookup completion after failure
or permits worker reuse; neither is proposed for this first successful slice.

## Concrete consuming interface for review, not implemented

1. Service produces an opaque noncloneable `CompletedAuthResponses<'a>` only from
   its actual successful two-response receipt. It owns the existing sealed profile
   and request lineage, not a copied UUID/hash/boolean/host-supplied cleanup receipt.
   Both body permits drop before publication, with auth/cancellation rechecked.
   M79 ReleasedProfile already provides that local consuming-release seam. The
   capability also consumes/retains the privately owned transport capsule above;
   no freely supplied fresh-worker flag or success counter can replace it.
2. Actual owner privately consumes that capability together with its Evidence in
   `Evidence::into_bounded_play(self)`; there is no caller-supplied deadline, socket,
   identity, cipher or cleanup parameter. Its plan was installed before first
   cipher use. It validates original auth freshness, same service/lifecycle/plan
   correspondence and actual cumulative pair counters, then moves physical socket,
   pair, listener lease, sealed profile and cancellation into bounded session custody.
3. Introduce a consuming syntactic BoundProfile-to-SessionBoundProfile move that
   preserves its private connection borrow and ParsedProfile object. It must check
   the original auth deadline before moving; only the sealed service/actual wrapper
   can publish successful-path authority. Its whole deadline comes from this
   owner's preinstalled plan, never a new duration. No expired Evidence getter is
   used after transfer and no identity fields are reconstructed into authority.
4. The private cutover switches Auth -> Bootstrap exactly once using that actual
   consuming path, with no public bool/count/UUID admission switch. Only the active
   deadline changes to the already declared whole deadline; stage usage and pair
   cumulative counters are unchanged. Original auth expiry remains immutable audit
   metadata. Bootstrap -> Play follows the actual Finished/config/Finish ACK and
   existing loading/teleport/batch controls, not a planned or mock echo.
5. Before each decoded gameplay action dispatch, consume one of sixteen action
   credits, including actions subsequently refused by the model. Polls/partial
   writes do not refund or recreate credits. Define the exact envelope set with
   the existing bounded driver at implementation review; protocol controls may
   have their own finite reserved credit but cannot enter an unlimited side path.
   Whole deadline <=30s was declared before native initialization; at most64
   updates/256KiB per direction and stage-isolated shutdown reserve remain binding.
   Any mismatch/deadline/credit failure closes; no reconnect or cipher replacement.

These signatures describe owned interfaces to be reviewed, not a demand for a
formal proof system. Independent contract review must settle whether remaining
successful async dispatchers can stay owned by the bounded worker runtime through
play, or whether another explicit completion seam is necessary. Until then all
actual transitions remain closed; pure fixture completion carries no authority.

## Independent continuation state prepared now

Cutover's private ledger compiles Auth, Bootstrap, Play and absorbing shutdown
phases, chooses immutable auth versus whole deadline by phase, and charges at most
sixteen actions only in Play. Only cfg(test) MockCleanup can enter continuation;
there is no production/native/public transition constructor. The actual cutover
still operates solely Auth/Shutdown. Three original tests check all four stages
against cumulative64-update counters, the16-action bound and post-shutdown refusal,
and distinct auth/whole expiry without resets. These are source state tests, not
successful helper cleanup, actual post-auth enforcement or gameplay evidence.

## Exact receiver handoff

M77 `ca8bf7e104d3ac2af38bdfab8d175b564d225f44` and its22-case/max19-key closed
qualification fixture remain immutable and UNRUN by this source task. M79 native-
http check/link/Clippy does not qualify M77 runtime, nor does M77 qualify M79/M80.
The existing ignored receiver stays the10s diagnostic legacy constructor.

After reviewed contract implementation, prepare a **separate named** ignored
planned receiver against that exact new commit/tree. It must select
PendingSocketLogin::new_with_plan, construct all stage/action/shutdown reservations
and both absolute deadlines before native initialization, obtain actual completed
service custody, and traverse same socket/ciphers through Finished ACK, one-core
configuration/Finish ACK,16 bootstrap roles, loading/batch/teleport and at most16
action envelopes. No compression or copied identity factory. Test fragmentation,
partial writes, reserved shutdown, auth expiry before transition, whole expiry
post-transition, action17 refusal and failed-HTTP no-transition cleanup separately.
Native transcript observer verifies cumulative counters never reset; receiver
records checks against its own exact source pin. Start/end native-map and cleanup
observations remain qualification-owner work. Any changed receiver matrix/key
count requires a new bounded reviewed accounting; do not alter M77 receipts.

The new successful whole-session deadline must be covered by a predeclared outer
supervisor bound; M77's12s auth-worker trigger cannot be called30s session coverage.
Worker cleanup remains required at session end and after failed attempts. No
external listener, live authentication, Railway change, installation or weaker
containment fallback is authorized by this proposal.

Exact inspected dependency-source SHA256 values (no third-party implementation copied):

```text
5b7e2556d122a75cd8d3ef62a33d45e430c8eff229a33bc3f53fc7e9af2d97de  reqwest-0.13.5/src/async_impl/client.rs
d078d9982d7e5e9e977e90ded62080fc3ac0b124753de508147f15ff8818aff8  reqwest-0.13.5/src/dns/gai.rs
3a4225a352ecc10c5724793697d967a58a5a6ac1e8f908eb4c0248e8e7d36657  hyper-util-0.1.21/src/client/legacy/connect/dns.rs
1b255783854e5d55e9490df682b52b1fd89e2ebb5b7f1daa39fd34720cac84ea  hyper-util-0.1.21/src/client/legacy/connect/http.rs
bc854508f0bee926f93adf5c00b0ecd4387d3047d8f748b3571a2a72dcbbb8a1  hyper-util-0.1.21/src/client/legacy/client.rs
7154a4688d94c5ac199e31560c1a6bda33dce5aaa4e3b10f38a22f9d37851191  hyper-util-0.1.21/src/client/legacy/pool.rs
143023606be7994c8ecbf538eb5816cbedd62172cb3fbb5f981ea411a1581d28  hyper-util-0.1.21/src/rt/tokio.rs
22a0cffd06dd0accdeb4f332c9636205a51214ab45d27444d623639eea4ae54b  tokio-1.53.2/src/task/blocking.rs
e1c5c5730743d901ce375f0c46eb3050a9d69b5c28ebe275fb2a585a3e22debb  tokio-1.53.2/src/runtime/task/join.rs
```

Validation of this preparation: cutover default formatting, all-target check,
no-run link and all-target Clippy `-D warnings` passed;20 pure tests passed under
an outer60s test timeout. Cutover/native and combined auth/native-http separately
passed all-target check, no-run linking and Clippy against explicit installed
OpenSSL3.5.9 with vendoring disabled. Native binaries, HTTP/TCP/TLS fixtures and
actual continuation were NOT EXECUTED. Public APIs, dependency graph, unsafe forbid
and four Clippy denies are unchanged. The narrowly scoped native dead-code
expectations mark the intentionally closed continuation states/action function;
they do not permit a production phase transition.

Relevant logs: `/tmp/ironleaf-m80-cipher-agent-observed-receipt.txt` (agent-observed preliminary preparation receipt) and
`/tmp/ironleaf-m80-native-http-*.log`; cipher owned target:
`/tmp/ironleaf-m80-cipher-check`. M79 workspace results retain their M79 pin;
unchanged workspace code was not needlessly rerun for this private ledger edit.
