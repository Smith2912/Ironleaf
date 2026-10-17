# Original Play settings and End Tick integration

Base:6f60742dee9ef53f4d103907d90a3b956a24ab8c, based on the verified M93 original
source tip c80ee0d. This continues original Ironleaf; the imported Pumpkin main
is a separate reference checkout, not the product. Helper work remains paused.

## Versioned facts and implementation

The pinned [Dallas26.3 schema](https://github.com/DallasCarraher/minecraft-data/blob/924e26d6b3bb8f97a5d1e73d6190b09879c2e1e2/data/pc/26.3/protocol.json)
resolves the previous settings discrepancy. Its shared `packet_common_settings`
(lines4952–5001) is used for Configuration00 and Play0e (6011/12186). The body is:
UTF8 locale, signed8-bit distance, VarInt chat visibility, Boolean colors, u8 skin
mask, VarInt hand, Boolean filtering, Boolean listing, VarInt particles. Particles
maps0/1/2 to all/decreased/minimal. End Tick is Play0d with an empty body
(11054–11056/12105). These facts agree with the existing M39 Configuration body
and the separate pinned Pumpkin protocol777 ID table. Pumpkin's generic Play
settings implementation omits particles; it was not copied or used to override
version-specific facts. Derived schema/reference provenance is recorded, not an
official-client conformance claim. No schema or game implementation was vendored.

Original parsing factors the existing Configuration settings reader into a shared
body function. `ironleaf_java::play_settings::decode` returns a bounded borrowed
view, requires exact consumption including particles, and adds a conservative
96-byte operator payload cap. Locale retains16 UTF16 units/48 UTF8 bytes;
chat visibility/particles remain0..2 and hand0..1. Existing signed-distance and
nonzero-Boolean compatibility policies are unchanged.

The connection validates/discards preferences under its fixed world/radius policy.
End Tick validates emptiness and does not tick the server model. Neither event
changes identity, world, player position, loading/correction custody, output,
quotas or deadlines. Both spend the same active Play16-envelope allowance and
existing host cumulative budgets; malformed bodies are charged then close the
connection. They are accepted only after the existing Configuration boundary and
bootstrap output drain. The30-second/16-envelope limits were not enlarged.

## Source validation

New parser tests cover literal fields, particles omission, every truncation,
trailing bytes, negative/out-of-range enums, signed distances, existing Boolean
policy, UTF16 and UTF8 boundaries, invalid UTF8 and the operator cap. Connection
tests cover preloading nonprogress, every settings-frame split followed by real
movement, malformed controls, unchanged model and seventeenth-envelope refusal.

The added production-assembly regression uses the actual core KnownPacks offer,
actual Configuration registry/Finish output and all16 original bootstrap roles.
It drains output through1024-byte scripted writes, supplies loading/correction
controls, settings and End Tick, moves the original player, drains the health
output, closes and hands the actual world editor back. It does not authenticate
or construct any sealed authentication receipt; the generic existing diagnostic
transport remains a scripted test input, never a runtime admission backend.

Full default workspace tests now run in the actual product worktree:869 passed,
0 failed,135 nonempty test binaries. Full workspace all-target Clippy with
warnings denied passes. Native-http and guarded-launch/outer-controller test
compilation and linking pass with `--no-run`; guarded-launch/outer-controller
all-target Clippy also passes with warnings denied. The previous optional-getrandom index resolution blocker
was resolved through allowed Cargo network access; no lockfile/manifests changed.
Cargo.lock SHA256 remains
b99ce3257857889b9b400ae999b4cf4b179c15d8e2852e172415ebdd7b793a0f.
The prior isolated74-test result remains historical evidence, not the basis for
this full-workspace claim. Rust1.99.0, at most2 compiler jobs, no new toolchain.

Logs are `/workspace/original-settings-workspace-tests.log`,
`/workspace/original-settings-workspace-clippy.log`,
`/workspace/original-settings-native-link.log`,
`/workspace/original-settings-guarded-clippy.log`, and
`/workspace/original-settings-guarded-link.log`. Native/guarded test linking uses
`--no-run`; native, TLS, account, listener, client and supervisor runtime tests
remain UNRUN. Existing OpenSSL3.5.9 build inputs at
`/workspace/tooling/openssl-3.5.9` are explicit; no system fallback or installation.

## Actual path to the first local client test

1. `launch::serve` requires its actual private qualification permit before world,
   runtime, native or listener creation. Default builds return
   QualificationIncomplete. Guarded builds require the existing live supervisor
   lease, exact fixed environment and containment observations. No flags or saved
   receipts open this gate.
2. `runtime::serve_once` stages the original fresh/resumed world and fixed cipher
   plan, creates the native key owner, then accepts exactly one connection.
   `PendingSocketLogin` parses protocol777/next-state2 and the bounded Hello on
   that retained socket. Its name/claimed UUID are not authenticated identity.
3. `HandshakePump` progresses actual challenge/response I/O until cipher-ready.
   `run_bounded` obtains the actual sealed session service result, checks the
   configured UUID allowlist against its service UUID, writes Login Finished,
   and waits for the actual Login ACK, retaining any Configuration tail.
4. `BoundedConnection` performs the real core-pack/configuration/Finish exchange,
   drains Join/spawn/chunk output, requires batch/loaded/position acknowledgements,
   then routes bounded movement and these nonprogress controls. Terminal handling
   closes transport and checkpoints only world state with the original deadline.

The concrete current runtime blocker is unchanged containment/launch eligibility,
not a missing settings field. Read-only checks found the fixed supervisor,
controller, /usr/bin/docker, /var/lib/ironleaf-playtest and
/opt/ironleaf/native/openssl-3.5.9 absent. Current cgroup memory.max is17179869184,
pids.max is max and cpu.max is400000/100000; the guarded worker requires<=512MiB,
<=32 PIDs and<=one CPU, in addition to its remaining checks. No path, environment,
resource/security setting or gate was changed. No controller/Docker/VM/listener
was run. A reviewed rebuilt package and authorized qualifying execution owner are
needed before the actual authenticated client test; this source patch is not an
execution approval or a runtime receipt.

The first owner-run test needs an authenticated, unmodified Java26.3/protocol777
client, exactly one configured eligible service UUID, a fresh owned test world
or an explicit matching namespace/epoch resume, and the actual native/trust/CA
inputs under the qualified supervisor. Use Direct Connect as the first accepted
connection: the one-connection login prelude refuses a status-ping next-state1.
No account credential or UUID was guessed or fetched here. Observe actual Login,
Configuration, visible stone slab, loaded/teleport acknowledgement, one small
movement and disconnect within the existing bounds; retain exact refused packet
ID/phase if the client sends other controls. ChatSessionUpdate0a, PlayerInput2b
and other unimplemented kinds still fail closed. Their occurrence/timing in this
first real join is unobserved, not an assurance that this packet subset suffices.
End Tick alone can spend the16-envelope budget quickly; this remains a diagnostic
join window, not sustained play. Rejoin requires another explicit world-only
resume invocation; inventory/position are intentionally disposable. No live
client/account/native execution, helper work, push or deployment occurred.
