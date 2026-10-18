# Railway lock and notice integrity repair

Candidate base: `67f67a3a4e1ccf4a479683a2bb3a04f50b739d2d`.

The Railway build correctly rejected the lockfile because the 60-second profile
added the original local `ironleaf-session-policy` package and internal dependency
edges, but the notice bundle still bound the previous lockfile's exact bytes.
Comparison with `9e892c6a0e4d00d0c00c65035a72671e85940f2c` confirms that all
161 registry package names, versions, sources and crate checksums are unchanged.
There are no removed packages or additional external dependencies.

This repair changes only the lock digest in `CARGO_LOCK_SHA256`, the matching
top-level digest in `NOTICE_INDEX.json`, and those two files' seals in
`SHA256SUMS`. Cargo.lock, dependency manifests, all 299 indexed notice files,
Dockerfile integrity commands and locked build arguments remain unchanged.

The current Cargo.lock SHA-256 is
`0ca57ca7411d152f91746b5b10df0336a0c0329fc4e7041d027b36b4205cf532`.
The two updated binding-file hashes are:

| File | SHA-256 |
| --- | --- |
| CARGO_LOCK_SHA256 | `0faa9eee80e5ff250c8ef9a69d1db186299dc14329b9fb569663f0367c2147c4` |
| NOTICE_INDEX.json | `f04297451b28b9b4b03ecbf1763aaff3842541e89dbc838dd4b4c561ce862a1d` |

The new offline regression suite is run with:

```sh
python3 -m unittest discover -s deploy/railway-original/tests -v
```

Before the repair, it reproduced `Cargo.lock: FAILED` and the stale index digest.
After the repair, all three tests pass. The suite extracts the two actual strict
checksum commands from the Dockerfile, admits only their reviewed command text,
and executes them against staged image inputs. It preserves the build directory
for the relative Cargo.lock target and the separate notice directory for the
second command. Only the absolute container notice prefix is translated to an
owned temporary directory; this is an unprivileged staging check, not an image
build. Both commands pass, and independent temporary lockfile and notice-file
tampering cause failure. The suite also checks exact registry inventory equality,
all notice content hashes, both binding seals, and the complete sealed file set.
`cargo metadata --locked --offline --format-version 1 --no-deps` and
`git diff --check` pass.

The previous qualification checked source behavior and external dependency
identities but missed the Docker checksum prefix and the lockfile's changed exact
bytes. This regression check covers that omitted packaging boundary. Earlier
qualification documents retain their historical results; they do not establish a
successful image build for this repair. Parent-owned Railway build and live client
qualification remain pending. This branch does not authorize a merge or deployment.

Independent review found no blocking issue in the three manifest edits or the
regression suite. The reviewer independently reran all three tests successfully,
reconciled the unchanged 161 registry identity tuples against `9e892c6`, verified
all 299 indexed notice contents, and confirmed that the remaining notice seals,
Cargo.lock and Dockerfile are unchanged. This review verifies the integrity-input
repair and temporary tamper rejection; it makes no actual image-build or runtime
success claim.
