# M54 coherent bounded identity-file persistence

This removes one minimum-playable gap: one original chunk, its complete actor
records and a trusted host identity-to-slot/revision table now persist together
in one `playable.ilpf` replacement under the existing writer lock. Legacy `.ilcf`
and `actors.ilaf` namespaces remain separate; there is no migration/fallback.
No Minecraft source, JAR, implementation, extracted data or secret was imported.
This is an original host persistence format, not a Minecraft save/auth format.

## Custody and limits

The versioned original ILPR body nests original ILCS/ILAR records and canonical
28-byte identity entries; the ILPF host envelope supplies one nonzero epoch.
Hard policy: one chunk, at most4096 nondefault world entries,256 actors and
identities,4096 inventory slots total,1MiB body. Actor slots are0..255, keys are
opaque16-byte trusted assertions, full chunk global bounds must fit i32, and
actors must lie in that chunk. Bounded world restoration/edit staging still uses
standard BTreeMap allocation: allocator OOM can abort rather than return an error.
Complete byte/shape/order/bijection and current
actor revisions are validated before decode staging allocations. Each cross-reference pass
is bounded to256²; no checksum, authenticity or verified-account claim exists.

PlayableOwner takes fresh private ChunkEditor/Actors and complete associations;
failed admission returns intact incoming custody and its store lock. Mutable
child owners and standalone saves are not exposed. Block changes stage bounded
private candidates; position updates require the resident chunk; inventories
and actor revisions retain existing checked custody. Associations remain fixed
for this first slice: dynamic identity/actor admission and retirement are future
work. Exclusive save staging/revalidation precedes publication; the host checks
expected epoch and namespace and preallocates encoded output before writing.

After rename, both child owners acknowledge the same returned epoch through
infallible direct metadata updates. DirectoryUnconfirmed advances both visible
epochs, leaves both dirty and freezes save/mutation/new reconnect grants. Any
host failure conservatively freezes the combined owner; an uncertain rename is
explicitly classified without inferring that no replacement occurred. Partial
or complete leftover temp files block subsequent load/write; there is no silent
cleanup, retry or recovery. Read/write attempts, including Interrupted, stop at
128; this limits call counts, not native syscall latency. Trusted stable roots
and ancestors remain a required host boundary.

Reload requires an explicit expected world namespace and nonzero epoch, complete
staged decoding plus a fresh opened-file and directory sync acknowledgement.
Passive visible bytes cannot issue a durable receipt. The fresh barrier attests
the current API acknowledgement, not a previous shutdown, crash or power-loss
outcome. Complete restored custody is returned only after all construction;
actor handles are fresh, inventories/positions/actor revisions are preserved.
World edit revision, the editor simulation clock and actor-owner change revision
reset process-locally to0. No live
handle, grant or authentication verdict is serialized. Reconnect checks clean
confirmed custody, exact epoch and actor revision before a new revocable grant.
Already-issued external Bindings grants require host lifecycle revocation;
dirty/frozen state blocks new grants without automatically revoking old ones.
Dropping an owner does not save; the host explicitly owns shutdown/checkpoint.

## Executed original validation

All598 original tests passed in97 nonempty test binaries, zero failures/ignored.
The22 new bodies comprise10 combined-codec,3 snapshot validation,5 host file and
4 owner fixtures. Actual disposable files cover coherent save/reload world and
inventory state, fresh handles/grants, epoch/namespace guards, malformed targets,
retained temp refusal, partial writes and pre-rename faults. A private storage
fault forces DirectoryUnconfirmed after actual publication. The rename-error
fixture simulates an uncertain response before rename, preserving target/temp;
it does not establish behavior after a real ambiguous filesystem rename.
Private owner tests separately simulate uncertainty acknowledgement and
uncertain-host rejection branches,
verifying paired metadata and frozen new grants. No process crash/power-loss,
server/socket/reference or live-account test ran here.

Four teams reviewed complete new/affected production and fixture bodies/helpers.
Rust/Cargo1.99 format, locked offline all-target check, no-run linking and
warnings-denied Clippy passed. CARGO_INCREMENTAL=0, at most2 jobs, serial test
execution, fresh owned TMPDIR, virtual-memory2GiB/file128MiB/open-file256 limits,
180s outer execution timeout and5s kill grace were used; fmt60s/link240s bounds.
Local logs are `/tmp/ironleaf-{fmt,check,link,clippy,tests}-m54.log`; they are
executor evidence, not committed reference artifacts or reproducibility proof.

## Parent-reported reference regression, separate executor

Parent reported on2026-10-11 a PASS pinned to source candidate
`392b3691005bb89734ccac89fcc1fd93225880af` against the same official26.3 artifact
SHA256/provenance recorded for M52. All15 finite cases (14matrix plus-1) matched
packet sequences and EOF: -1/776/778 status identifies777, exact pong and EOF;
early ping returns only exact pong and EOF; three splits and two nonminimal
encodings retain baseline behavior; trailing request closes without data;
trailing ping and repeated request emit initial status then EOF without pong;
repeated ping emits one pong. No timeout, partial or unexpected data was reported.
Both processes reportedly exited normally, ports closed and official files were
removed. Known configured/serialized JSON differences remain. This establishes
no broad gameplay, authentication or universal signed-version parity.

Detailed artifacts remain in the separate reference executor at
`/tmp/ironleaf-reference/regression-392b369`; that path is not locally present
or inspected by this task. Exact three discriminating transferred inputs were
already replayed by original M53 fixtures. No extra transport inputs were
fabricated from summaries and no additional parser leniency was implemented.

## Remaining gates and native inputs

Read-only local inventory reconfirms Debian amd64 openssl/libssl-dev/libssl3t64
3.5.7-1~deb13u2; pkg-config3.5.7 and headers OpenSSL3.5.7/patch7 agree. ELF64
x86_64 native library metadata and libssl.so.3/libcrypto.so.3 linkage were
inspected; legacy provider module exists and provider activation configuration
is commented. Metadata does not validate the active provider or implicit
rejection behavior. No crypto operation, package install or resolver ran.
C/GCC/make/Perl exist; CMake/NASM/Clang were absent from inspected PATH.

The required approved pinned OpenSSL3.5.9 package/source hashes and qualified
link/provider inputs are absent. No approved resolved openssl0.10.81/sys or
reqwest0.13.5/rustls>=0.23.45/AWS-LC dependency/provider graph, advisory/license
review or native qualification exists. Cargo.lock remains ten internal crates
only. Default shell needs `/workspace/tooling/ironleaf-env.sh` for installed
Rust1.99; Java here remains Debian OpenJDK21.0.12.1, not25. Parent reference
executor qualification is separate. No network permission or installation was
changed, and no Mojang permission probe was retried in this implementation step.

Authenticated connection/cipher/provider work, lawful configuration/bootstrap
inputs, actual section/light publication, fractional Java action mapping and
owner-run acceptance remain release gates. One-chunk host persistence removes
a concrete gap without opening LoginGate, configuration/play or crash recovery.
