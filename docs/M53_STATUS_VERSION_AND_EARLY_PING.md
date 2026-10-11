# M53 bounded status version independence and early ping

This continues M52's finite parent-supplied official26.3 observations; reference
artifact/toolchain provenance is recorded in M52_STATUS_DISCOVERY.md. No official
process or network/reference harness ran in this executor. Published pre-fix
`014dc4d49adcc8272e6bb5f2654553e8505ab241` passed569 original tests. The supplied
live comparison used older handoff `0c292db2ca5678af8712ca2500f83d5047054e9c`, not
the newly modified candidate.

## Transferred discriminating wire evidence

Fresh official connections used localhost/port25575. These protocol776 and778
handshake plus empty-status-request bytes produced a status response identifying
protocol777, then exact pong and EOF. Ping was sent only after status arrived.
Old Ironleaf used port25576 (`63e8` in place of `63e7`) and returned EOF without
data, so no conditional ping was sent there.

```text
776: 10008806096c6f63616c686f737463e7010100
778: 10008a06096c6f63616c686f737463e7010100
ping after status: 09010102030405060708
```

Protocol777 handshake plus early ping, with no status request, returned exact pong
then EOF from official, versus EOF without data from old Ironleaf:

```text
10008906096c6f63616c686f737463e70109010102030405060708
```

Reported collection bounds: fresh connection per case,2.5s socket timeout,
outer-length prefix at most3bytes, response at most1MiB, at most4frames. Parent
reports14cases per endpoint/28connections, all EOF with no timeout/partial result,
stable before/after baselines, exited processes and cleaned official files.
Three transport splits and two nonminimal encodings were reportedly accepted by
both; trailing-request/ping and repeated-request/ping cases had matching observed
sequences. Their exact case inputs were not transferred for new fixture replay;
no additional parser leniency is inferred or implemented from those summaries.

## Original bounded policy and ownership

The opt-in26.3 status candidate now treats the completely parsed signed i32
handshake protocol as informational only when the exact next selector is status.
Responses identify777. This finite bounded original policy is informed by observed
-1/776/777/778; it is not proof that official accepts every signed integer.
Generic experimental sessions remain strict, and nonstatus version mismatches,
login/transfer/authentication and schema resolution retain their existing guards.
Existing limits, UTF-8, frame, field and exact trailing checks remain unchanged.

Candidate-only ping in AwaitRequest accepts exactly eight signed big-endian bytes,
emits only the existing bounded pong and closes without generating status JSON.
Malformed/fragmented input and allocation/frame-limit errors preserve session
phase. Generic early ping remains rejected. A shared exact pong helper also serves
the ordinary AwaitPing path without changing its format or closure semantics.

Existing CandidateStream still clones the candidate, validates output credits
before phase/input commit, retains terminal output for draining, and discards
trailing input after PongComplete. Driver/manager production changes are unnecessary.
Partial writes, bounded processing, cancellation and retire-after-empty custody
remain explicit. No gameplay/login connection is enabled by these changes.

Exact transferred-input replays and independent scalar/malformed/ownership tests
are reviewed separately from the parent-reported live matrix. Final original
pipeline results follow after source freeze. The parent owns the subsequent
same14case live comparison against the exact newly published candidate.

## Final original validation

All576 tests passed in93 nonempty test binaries, zero failures or ignored. Seven
new bodies executed: three candidate scalar/replay bodies, three stream custody
bodies and one partial-write/retirement host body. Existing generic strict and
early-ping rejection bodies passed unchanged. Affected candidate/host rejection
bodies were deliberately revised to nonstatus guards; formerly valid early-ping
rejection assertions were replaced with unknown-packet guards.

Rust/Cargo1.99 formatting, locked offline all-target checking, fixture linkage
with --no-run and warnings-denied Clippy passed with CARGO_INCREMENTAL=0 and at
most two compiler jobs. Serial original execution used the M51 bounded resource/
timeout policy and a fresh owned TMPDIR. These local observations establish
original parser/stream behavior; at M53 validation the updated official/candidate
matrix was pending. The subsequent parent report follows.
No test sockets, account calls, host/reference process, crypto/provider operation,
dependency or software installation ran here.

All four teams reviewed complete changed production including the shared pong
helper, seven new bodies, affected existing bodies and reused helpers. Root
reviewed and ran the pipeline. Finite parent wire evidence and original fixture
inputs are the only new reference inputs; no game implementation, JAR, extracted
data/assets/registry, secret or license/dependency change was copied. Publication
remains on the isolated rewrite branch with an expected-remote-SHA lease.

## Subsequent parent-reported scoped regression

Parent later reported all15 cases (14matrix plus-1) passing against exact candidate
`392b3691005bb89734ccac89fcc1fd93225880af` and the same official26.3 artifact.
Packet sequences/EOF matched with no timeout, partial or unexpected data; known
configured/serialized JSON differences remain. The separate-executor provenance,
finite cases and artifact location are recorded in
[M54_COHERENT_IDENTITY_PERSISTENCE.md](M54_COHERENT_IDENTITY_PERSISTENCE.md).
No local reference launch or broader gameplay/authentication parity is implied.
