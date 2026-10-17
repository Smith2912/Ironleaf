# M52 narrow protocol -1 status discovery

Historical M52 source policy/results below remain evidence for that commit.
M53_STATUS_VERSION_AND_EARLY_PING.md supersedes the candidate's -1-only exception
with bounded status version independence and ping-first handling, following
additional finite observations. Generic/login/authentication guards stay strict.

The parent supplied bounded official observations from separate task
`01a12b5e-568a-7724-b5f8-be8727d8902a`. This executor did not launch/download an
official reference, inspect its implementation or access that executor's
`/tmp/ironleaf-reference` harness/report. Only finite wire/result evidence entered
this original repository.

## Supplied reference evidence

Parent reports official26.3, size62294556, publisher hash verification and artifact
SHA256 `d052f14d7a173734fba553711e5b570162e2f2a313267ee31a21b975a679be64`, run with
Temurin25.0.4.1. Comparison candidate was exact handoff
`0c292db2ca5678af8712ca2500f83d5047054e9c`. These are reported observations,
not locally repeated verification. Java25 there does not establish Java25 here.

Protocol777 status and exact ping echo followed by close passed both. Discovery
means protocol-1, intention1 status. Official handshake plus empty request used
localhost/port25575:

```text
1300ffffffff0f096c6f63616c686f737463e7010100
```

Official returned description string `A Minecraft Server`, players max20/online0,
version name26.3/protocol777. This ping was echoed byte-for-byte, then close:

```text
09010102030405060708
```

Old Ironleaf used port25576 (`63e8` instead of `63e7`) and closed before status.
Its ping was **not sent** in that discovery case. Only strict discovery rejection
is an established mismatch. MOTD/max/name are configuration differences;
description string/object, omitted/empty sample and key order are not proven bugs.
No broad parity follows.

Reported reference bounds:2cores,1.5GiB Java heap,180s startup,5s sockets,30s
candidate and finite cleanup. Accepted runs waited for actual startup complete
plus1s. Earlier listener-only EOF and mistaken mapped-IPv6 checks were discarded.
Official processes exited/cleaned according to the parent. These are separate
reference bounds, not this executor's original test limits.

## Original fix and regressions

Only Java26_3StatusCandidate opts into a private Session flag. Exact protocol-1
and exact status selector are accepted after complete existing field/trailing
validation; output advertises schema777. Generic experimental sessions stay
strict. Protocol-1 login/transfer/invalid selectors and other version mismatches
remain rejected with unchanged phase/error behavior. Resolver/LoginGate/identity/
authentication and live host phases are not enabled.

Three authored candidate bodies cover discovery status/pong/close, wrong protocols
and selectors, fragmentation/malformed/order boundaries. One pure replay uses
supplied official/candidate localhost port variants and exact ping, checks
consumption20+2, local protocol777 and exact echo. It asserts no configured JSON
equality. Three scripted host bodies cover bounded partial writes/output drain,
terminal closure and rejected handshakes producing no output. None opens sockets.

Pre-fix M51 commit `e0f53bf16e32732c597b87d634bf4ae53195a57b` passed562 original
tests; M51_CLOUD_VALIDATION.md records that evidence separately. M52 adds seven
bodies. Final bounded pipeline results follow below. No game implementation,
JAR, assets/registry data, dependency or secret was copied; finite wire inputs
and authored fixtures are distinct from imported implementations.

## Final original validation

Formatting, offline locked all-target checking, fixture linkage with --no-run and
warnings-denied all-target Clippy passed on Rust/Cargo1.99, with incremental
compilation disabled and at most two compiler jobs. The bounded serial workspace
run passed569 tests in93 nonempty test binaries, zero failures or ignored. It used
the same timeout/resource policy as M51 with a new owned TMPDIR. All seven new
bodies, including exact supplied-input replay, executed successfully. No test
socket, host binary, reference process or account/external call ran here.

All four teams reviewed complete changed production, seven new bodies, the
affected candidate rejection body and reused helpers; the existing generic
protocol-1 rejection body remains unchanged and passed. Root reviewed and ran
the pipeline. Passing local replay establishes this original parser/stream result;
an updated candidate has not yet been re-compared against the official process.
