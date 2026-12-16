# Railway worker modes

Run `ironleaf-railway-playtest --check-config` with the same environment as the
worker. It reports the selected mode without listening or opening storage.
The shell logs the process limits passed to `prlimit` and `timeout`. Address
space is a per-process ceiling. The platform can impose its own resource limits.

| Mode or short-worker policy | Play limit | Time from accept | Process timeout | CPU budget | Address space | Open files |
| --- | --- | --- | --- | --- | --- | --- |
| `overworld-multiplayer` | Within the connection limit | 86,400 s per connection | None | No process limit | 1.5 GiB | 1,024 |
| `railway60` | 60 s | 78 s | 215 s | 30 s | 1 GiB | 128 |
| `alpha30` | 1,800 s | 1,830 s | 2,000 s | 180 s | 1 GiB | 128 |

The persistent listener stays up across disconnects. Each new connection gets
its own deadline. Only the single-session modes use the short-worker policy.
The server reports the initial number of eligible players at levels 0, 2 and 4
without identifying them. An absent operator list retains trusted level 2.
With a list, operators start at level 4 and other eligible players at level 0.

For persistent region storage, `safety_copy=check_at_open` means verification
is pending. At open, look for the created or retained generation, or
`no_prior_checkpoint` on a new world. This copy shares the volume.
`promotion_qualification=external_required` means a maintainer must verify
the candidate separately. Follow [save recovery and release checks](PHASE1.md)
before promotion. A successful configuration check alone cannot qualify a build.

## Historical 60-second playtest candidate

The following sections record earlier test profiles and results. Use the table
above for current worker limits.

The current candidate selects the explicit Railway60 profile before authentication.
It permits up to60s after actual readiness within a predeclared78s whole lifetime,
with coordinated fixed frame/model/cipher/rate budgets. Authentication remains10s;
CPU30s, address space1GiB,128FD, fixed buffers, online UUID restriction and provider
checks remain unchanged. Workers have210s internal /215s external lifetime limits.
No merge/deployment is included. Parent retains the existing service and route;
the old/pumpkin volume remains untouched.

See [the current profile and qualification](../../docs/RAILWAY_60S_PROFILE.md),
[results](../../docs/RAILWAY_60S_RESULTS.json) and
[independent review](../../docs/RAILWAY_60S_REVIEW.md). Diagnostic defaults remain
separate. The deployed17db1db base reached real loaded/ready/Play with Railway60;
the integrated flow candidate below still needs its own approval, deployment and
client attempt.

## Integrated controlled-chunk flow candidate

The current original integrated source is documented in
[INTEGRATED_STARTER_STATUS.md](../../docs/INTEGRATED_STARTER_STATUS.md), with the
existing [packet coverage matrix](../../docs/PLAYTEST_PACKET_COVERAGE.md).
It preserves this profile and authority while adding authoritative 36-slot storage
and a carried cursor, bounded pickup/split/merge/move/hotbar-swap transactions,
selected-slot placement and terminal custody. Output preflight and stale/replay
checks preserve item conservation. Unsupported air-use, drop, shift-click, drag,
crafting, equipment/offhand and item effects remain refused; jump/flight physics
remain unfinished. See [inventory and custody](../../docs/INTEGRATED_INVENTORY_CUSTODY.md).

The actual Railway status module embeds the owner-supplied 64x64 PNG data URI in
the binary and returns it in the favicon field. Its separate bounded output cap
does not widen login admission or the existing status input/poll/deadline limits.
See [exact branding inputs and tests](../../docs/INTEGRATED_BRANDING.md).
The earlier all-click-refusal and icon-free descriptions are superseded history.
Actual client menu acceptance and displayed branding remain unproved; this
candidate still needs separate deployment approval and real-client observation.

The default Railway path is disposable. This followup's source-owned entrypoint
retains `env -i` and additionally forwards `IRONLEAF_SESSION_ROOT` and
`IRONLEAF_SESSION_EPOCH` only as an explicit validated opt-in pair. Worker exit2
means the coherent world/player/cursor checkpoint was confirmed at the exact
expected successor epoch; only then does the parent advance its configuration
using checked Rust arithmetic. Status/idle/refused-login exits never advance.
Storage uncertainty, handback failure and epoch overflow stop automatic restart.
The parent never parses log text, probes a file for an epoch or creates storage.

An operator must explicitly provision and approve a dedicated owned persistence
root before enabling this mode. After service/process restart the configured
epoch must match the last confirmed generation; stale configuration fails closed.
Actual authenticated reconnect and deployed durability remain UNPROVED. The
previous sealed integration candidate `977464e4` stripped persistence settings;
this followup is separate until its exact final checks pass. No existing
`/pumpkin` access, resource provisioning, environment change or deployment is
included. See the inventory/custody contract for failure and recovery limits.

[World-generation parity](../../docs/WORLDGEN_PARITY_INVENTORY.md) is separate:
the synthetic slab and loading halo provide no vanilla26.3 same-seed1:1 evidence.

## Historical integration and qualification record

The following preparation history describes earlier source/build attempts and
superseded Railway diagnostic limits. Current candidate behavior is specified above.


Prepared for the existing target only: project1b356c1f-9ae3-4808-a6c1-1ae35a36d812,
staging32097378-36b9-45c6-8ecc-ef9d3244a4dd, service ironleaf-test-configured
0da3f945-d423-467c-8936-863013def4dc. Parent owns platform selection/deployment.
No new project, service, domain, volume, resource limit or network route is needed.
The reported existing TCP route is zephyr.proxy.rlwy.net:59815 ->25565, with1CPU
and2000000000 bytes of memory. The existing5GB /pumpkin volume remains attached
and untouched: this code uses only an in-memory world and /app as its working
directory. It never reads, writes, migrates, chowns or clears the old volume.

The integration branch replaces the legacy baseline's entire tree with original
4fe750ca source, using the verified self-contained handoff. The replacement commit
is f34a2423d23991fd0a592c090a7074b5e9682d0f, parent6b553ead. Pumpkin stays only in
its preserved reference worktree/history; the active workspace has eleven
ironleaf-* crates and no Pumpkin crates/assets. Railway additions build the new
opt-in `ironleaf-railway-playtest`, not Pumpkin, the helper, protected host or the
loopback-only interactive development binary. Protected gates remain unchanged.

The worker is headless (no stdin/EOF cancellation), binds0.0.0.0:25565 and waits
at most120 seconds after startup for one physical connection. Startup has a
cooperative10-second limit; process scheduling stays within160 seconds. Each
accepted connection retains the original10-second authentication deadline,
30-second whole-session budget,16 active Play envelopes, byte/cipher/poll limits
and terminal reserve. Those connection budgets start at accept, before challenge,
cipher or session-service work. Waiting for the player no longer spends their
connection's30-second budget. This is an explicit hosting-lifecycle change, not
an increased gameplay allowance or admission bypass.

A small PID1 entrypoint starts workers sequentially. Fresh process custody is
necessary because the native backend permits only one initialization per process.
The parent remains running for the previously approved ongoing service; there is
no scheduled service shutdown. Idle/ordinary session exits restart after one
second. Startup/setup failure, OS resource kill or hard timeout stops the service.
Session-level refusals start a fresh attempt; no failed session is continued. No new platform restart policy is needed;
the prepared config keeps NEVER/one replica. Each worker has1GiB address-space,
30CPU-second,128-FD and zero-core limits; timeout sends TERM at165s and KILL two
seconds later. These lower per-process limits do not increase the existing Railway
1CPU/2GB limits. Their actual hosted runtime behavior remains untested.

The same retained socket/native owner performs real authentication. One
IRONLEAF_ALLOWED_UUID is required and matched only against sealed service UUID;
no offline toggle, account token, environment receipt, endpoint override or public
profile factory is added. Clean worker environment passes only PATH/LANG and that
UUID. It needs existing discovery.minecraftservices.com and sessionserver.mojang.com
DNS/HTTPS access with normal certificate checks. Native3.5.9 version/provider/
implicit-rejection checks remain intact. The inherited OpenSSL source archive
SHA256603f5602e2eef00d77fbd429d34dcd5822bb301757a1bc9cdb24c670f1eb859a was checked
against the previously publisher-checksummed local archive; no alternate download
or bypass of denied retrieval was attempted. Docker builds use its official
release URL and fail on hash mismatch. The source recipe excludes the unused
optional AFALG kernel engine (the host requires its attested default provider),
retains the full configured test suite, builds/tests OpenSSL, compiles original
Rust with one job, embeds its library RUNPATH, preserves root
notices/locked dependency notices/OpenSSL license, and runs a numeric nonroot user.
There is no ignored native-input directory required from this checkout.

Parent should explicitly select deploy/railway-original/railway.toml (Dockerfile
path deploy/railway-original/Dockerfile), verify any old start-command override
cannot select the legacy executable, preserve the existing TCP25565 route and
volume, and configure the actual eligible UUID. No HTTP/TCP health probe is added:
a connecting probe or status query consumes the worker's one physical connection.
The worker now peeks at the bounded initial handshake to separate server-list
status from login without consuming login bytes. At this superseded historical
checkpoint, status used the Java26.3 candidate with Original Ironleaf text,
protocol777 and no favicon, with request/pong bounded by a1027-byte input buffer,
500 polls and5 seconds from accept. Current integrated branding is specified above.
It ends normally, without attempting authentication; the next worker starts under
the existing sequential process policy. Login retains its original socket, Hello/
tail bytes, authentication deadline and sealed UUID membership checks. Neither a
status response nor a displayed icon establishes authenticated login success.

Diagnostics now separate pre-login/status, login introduction, retained crypto
handshake, service-admission/transfer categories and ineligible service UUID.
Logs contain only code-owned static reasons/categories: no peer addresses/names,
UUIDs, HTTP bodies or cryptographic payloads. These diagnostics are needed before
drawing a conclusion about a reported Direct Connect failure. The previous generic
unsuccessful-session log could equally mean a status request rejected by the old
login-only route. A cached icon is not proof of the server implementation.
For the user: Java26.3 Direct Connect to the existing TCP address. Connection,
ordinary-client packet timing and visible gameplay remain unobserved; unsupported
ChatSessionUpdate/PlayerInput and the16-envelope limit can still end an attempt.
World changes are disposable and reset for each worker; no persistence promise.

The Oct18 service-admission repair corrects discovery schema assumptions: current
first-party metadata has no nested discovery.product, and descriptors use uri or
validUris. The former parser required all three, rejecting the complete real
2264-byte response as Schema. The candidate accepts the observed structure while
still requiring outer prod/minecraft, every endpoint family, exact verify.uri,
strict JSON types/duplicate-key/unknown-field checks and original limits.
HTTP200, exact destination, TLS/hostname verification, head/body limits, no proxy/
redirect/retry, sealed service custody, membership and deadlines remain intact.
New fixed diagnostics distinguish discovery-http, verification-http, service-
candidate schema/selection/profile binding and service-release. Only numeric HTTP
status and static category/stage labels are logged, never queries/URLs, account
identity, HTTP bodies or reqwest error stacks. No hasJoined request or actual
login ran during the source regression checks; deployment/client validation is
still required. The prior generic Service category could represent an earlier
transport failure too, so the captured schema failure establishes a definite
blocker without asserting every deployed attempt reached that exact substage.

This source is integrated into main; it is not a verified deployment. Docker is
available locally. The first image build verified the archive hash and compiled
OpenSSL, then the optional AFALG engine test failed (`30-test_afalg.t`); that run
was canceled before its full suite completed. Excluding the unused engine passed
all 4517 configured OpenSSL tests (347 files). The next attempt exhausted the local
32GB disk before Cargo. A scratch source stage now assembles the same four input
sets and copies them once into the builder, avoiding repeated toolchain copies
with the local `vfs` driver. The Cargo.lock and all notice hash checks still run
before Cargo in /build, with notice verification isolated in a subshell.

The consolidated build reused the tested OpenSSL layer and passed every input/
notice hash check. Cargo then failed because its build container could not resolve
index.crates.io (registry config.json download, Cargo exit101). No runtime image
was produced and isolated startup/cleanup could not be attempted. No network
control was changed. The existing Railway builder must still validate its image;
DNS/TLS authentication, client join and hosted behavior remain unverified. Parent
owns platform selection/deployment. No old volume access, platform mutation,
helper rebuild or credential change occurred here. Both the Railway additions and
the AFALG/source-layer fixes received independent read-only review with no blocker.

Local validation:873 default workspace tests passed (135 nonempty test binaries);
three existing mock development/stop tests also passed on the replacement tree.
Combined railway-playtest/dev-host/guarded-launch/outer-controller all-target
Clippy passed with warnings denied. The Railway worker compiled/linked locally
with the existing workspace OpenSSL3.5.9; its debug artifact is Linux x86-64 GNU,
71084224 bytes, SHA256 a136766990c00a06b932e9344fe473701642880b855ec8e5f4bf1a6bd0bb8680.
This local artifact has workspace RUNPATH, not the image's /opt RUNPATH; use the
Docker build for the platform artifact. Shell syntax/format/whitespace checks
passed. Cargo.lock, protocol/gameplay, protected gate/controller and prior work
remain unchanged. Image completion, startup/cleanup and runtime/client checks
remain pending because of the local Docker build DNS failure.
Logs: /workspace/original-railway-{workspace-tests,clippy,worker-build}.log and
/workspace/original-integration-{workspace-tests,dev-build,stop-tests}.log.


The follow-up verification response-head repair accepts standard HTTP/1.1 chunked
framing already decoded by Reqwest/Hyper. Only one exact chunked coding is allowed,
case-insensitively with optional SP/HTAB padding, and any Content-Length alongside
it refuses. Content-Encoding, duplicate/listed/unknown transfer codings, malformed
lengths, original header/body/append limits and auth deadlines remain fail-closed.
Collection still requires successful complete HTTP body framing before parsing or
sealed transfer; truncated/oversized/malformed chunked bodies cannot yield custody.
Diagnostics distinguish encoding and framing conflicts using static labels only.
Loopback fixtures test real HTTP framing, not TLS/authenticated service behavior;
no live offending header was captured and actual deployed join remains unverified.
